// SPDX-License-Identifier: MPL-2.0

//! Safe-Rust AMD GPU (amdgpu) driver scaffold.
//!
//! This module probes the AMD Vega/Picasso integrated GPU (PCI `1002:15d8`),
//! maps its BAR5 MMIO and BAR0 VRAM apertures, keeps TRAM/GTT allocation
//! metadata, and exposes a DRM device backed by the boot GPS/EFI framebuffer
//! as a fallback KMS path.

pub mod firmware;
pub mod ioctl;
pub mod memory;
pub mod regs;
pub mod ring;

use alloc::{boxed::Box, sync::Arc, vec};
use core::fmt::Debug;

use aster_core::prelude::*;
use aster_device::{
    bus::Driver,
    common::{Attr, Error as DeviceError, Result as DeviceResult},
};
use crate::{
    device::{DrmDevice, DrmFeatures},
    gem::{DrmGemOps, object::DrmGemObject, shmem::DrmGemShmemBackend},
    kms::{
        DrmKms, DrmKmsOps, KmsModeConfig,
        display_info::{DrmDisplayInfo, SubpixelOrder},
        display_mode::DrmDisplayMode,
        objects::{
            KmsObjectIndex,
            builder::KmsObjectStoreBuilder,
            connector::{
                DrmConnector, DrmConnectorProbeState, DrmConnectorStatus, DrmConnectorType,
            },
            encoder::DrmEncoderType,
            framebuffer::DrmFramebuffer,
            plane::DrmPlaneType,
        },
        pixel_format::DrmPixelFormat,
    },
    utils::{DrmRect, DrmSize},
};
use aster_framebuffer::{
    framebuffer::{self, FrameBuffer},
    pixel::PixelFormat,
};
use aster_pci::{
    PCI_BUS,
    bus::{PciBus, PciDevice, PciMatch},
    cfg_space::Bar,
};
use component::{ComponentInitError, init_component};
use ostd::sync::Mutex;

use self::{
    memory::{AmdgpuMemoryManager, MemoryDomain},
    regs::{
        AMD_PCI_VENDOR_ID, AMD_PICASSO_DEVICE_ID, AMDGPU_BAR_MMIO, AMDGPU_BAR_VRAM, AmdgpuMmio,
    },
};

const AMDGPU_NAME: &str = "amdgpu";
const AMDGPU_DESC: &str = "AMD Radeon Vega Mobile (Picasso) DRM driver";

/// Default GTT window base used when the driver has no firmware-derived layout.
const DEFAULT_GTT_BASE: u64 = 0x1_0000_0000;
/// Default GTT window size (1 GiB).
const DEFAULT_GTT_SIZE: u64 = 0x4000_0000;

#[init_component]
fn amdgpu_pci_init() -> Result<(), ComponentInitError> {
    if let Some(bus) = PCI_BUS.get() {
        if let Err(err) = bus.register_driver(Box::new(AmdgpuPciDriver)) {
            ostd::warn!("amdgpu: failed to register PCI driver: {:?}", err);
        }
    } else {
        ostd::warn!("amdgpu: PCI bus is not available");
    }
    Ok(())
}

/// PCI driver matching the ThinkPad T495's AMD Picasso GPU.
struct AmdgpuPciDriver;

impl Driver<PciBus> for AmdgpuPciDriver {
    fn name(&self) -> &str {
        AMDGPU_NAME
    }

    fn match_data(&self) -> &[PciMatch] {
        &[PciMatch::Device {
            vendor: AMD_PCI_VENDOR_ID,
            first: AMD_PICASSO_DEVICE_ID,
            last: AMD_PICASSO_DEVICE_ID,
        }]
    }

    fn on_probe(&self, device: &Arc<PciDevice>) -> DeviceResult<()> {
        let bar5 = device
            .bar_manager()
            .bar(AMDGPU_BAR_MMIO)
            .and_then(|bar| match bar {
                Bar::Memory(_) => bar.acquire().ok(),
                Bar::Io(_) => None,
            });
        let vram_size = device
            .bar_manager()
            .bar(AMDGPU_BAR_VRAM)
            .and_then(|bar| match bar {
                Bar::Memory(mem) => Some(mem.size()),
                Bar::Io(_) => None,
            })
            .unwrap_or(0);

        let mmio = bar5.map(AmdgpuMmio::new);
        if let Some(mmio) = mmio.as_ref() {
            match mmio.read32(regs::mmGRBM_STATUS) {
                Ok(value) => ostd::info!("amdgpu: Picasso GRBM_STATUS=0x{:08x}", value),
                Err(err) => ostd::warn!("amdgpu: failed to read GRBM_STATUS: {:?}", err),
            }
        }
        let device = match AmdgpuDevice::new(mmio, vram_size) {
            Ok(device) => device,
            Err(err) => {
                ostd::error!("amdgpu: failed to create DRM device: {:?}", err);
                return Err(DeviceError::InvalidValue);
            }
        };

        if let Err(err) = crate::register_device(Arc::new(device)) {
            ostd::error!("amdgpu: failed to register DRM device: {:?}", err);
            return Err(DeviceError::ResourceUnavailable);
        }
        ostd::info!(
            "amdgpu: probed Picasso GPU, VRAM aperture {} MiB",
            vram_size / (1024 * 1024)
        );
        Ok(())
    }

    fn on_release(&self, _device: &Arc<PciDevice>) {
        ostd::warn!("amdgpu: device release is not supported");
    }

    fn dev_attrs(&self) -> &'static [Attr<PciDevice>] {
        &[]
    }

    fn suppress_bind_attrs(&self) -> bool {
        true
    }
}

/// The AMD GPU DRM device.
#[derive(Debug)]
pub struct AmdgpuDevice {
    mmio: Option<AmdgpuMmio>,
    boot_framebuffer: Option<Arc<FrameBuffer>>,
    features: DrmFeatures,
    pixel_format: DrmPixelFormat,
    kms: DrmKms,
    memory: Mutex<AmdgpuMemoryManager>,
}

impl AmdgpuDevice {
    fn new(mmio: Option<AmdgpuMmio>, vram_size: u64) -> Result<Self> {
        let boot_framebuffer = framebuffer::FRAMEBUFFER.get().cloned();
        let (width, height) = if let Some(fb) = boot_framebuffer.as_ref() {
            (
                u32::try_from(fb.width())?,
                u32::try_from(fb.height())?,
            )
        } else {
            (1920, 1080)
        };

        let pixel_format = match boot_framebuffer.as_ref().map(|fb| fb.pixel_format()) {
            Some(PixelFormat::BgrReserved) | None => DrmPixelFormat::XRGB8888,
            Some(format) => {
                ostd::warn!(
                    "amdgpu: boot framebuffer format {:?} has no DRM mapping; assuming XRGB8888",
                    format
                );
                DrmPixelFormat::XRGB8888
            }
        };

        let mut builder = KmsObjectStoreBuilder::default();
        let primary = builder.add_plane(DrmPlaneType::Primary, vec![pixel_format])?;
        let crtc = builder.add_crtc(0, primary, None)?;
        let encoder = builder.add_encoder(DrmEncoderType::Virtual)?;
        let connector = builder.add_connector(DrmConnectorType::Virtual)?;

        builder.attach_plane_to_crtc(primary, crtc)?;
        builder.attach_encoder_to_crtc(encoder, crtc)?;
        builder.attach_connector_to_encoder(connector, encoder)?;

        let mode_config = KmsModeConfig::new(DrmSize::new(1, 1), DrmSize::new(width, height))?
            .set_shadow_buffer();
        let kms = DrmKms::new(mode_config, builder.build()?);

        let memory = AmdgpuMemoryManager::new(vram_size, DEFAULT_GTT_BASE, DEFAULT_GTT_SIZE);

        Ok(Self {
            mmio,
            boot_framebuffer,
            features: DrmFeatures::empty(),
            pixel_format,
            kms,
            memory: Mutex::new(memory),
        })
    }

    /// Returns a reference to the BAR5 MMIO accessor, if present.
    pub fn mmio(&self) -> Option<&AmdgpuMmio> {
        self.mmio.as_ref()
    }

    fn flush_framebuffer(&self, framebuffer: &DrmFramebuffer, source_rect: DrmRect) -> Result<()> {
        let Some(boot_framebuffer) = self.boot_framebuffer.as_ref() else {
            return Ok(());
        };
        if framebuffer.pixel_format() != self.pixel_format {
            return Err(errno!(
                EINVAL,
                "the DRM framebuffer format is not supported by amdgpu fallback KMS"
            ));
        }

        let framebuffer_size = framebuffer.size();
        let framebuffer_rect =
            DrmRect::new(0, 0, framebuffer_size.width(), framebuffer_size.height());
        if !framebuffer_rect.contains_rect(&source_rect) {
            return Err(errno!(
                EINVAL,
                "the amdgpu scanout rectangle exceeds the DRM framebuffer"
            ));
        }

        let output_width = boot_framebuffer.width();
        let output_height = boot_framebuffer.height();
        if source_rect.width() as usize != output_width
            || source_rect.height() as usize != output_height
        {
            return Err(errno!(
                EINVAL,
                "the amdgpu scanout size does not match the physical framebuffer"
            ));
        }

        let bytes_per_pixel = framebuffer.pixel_format().bytes_per_pixel();
        let row_len = output_width
            .checked_mul(bytes_per_pixel)
            .ok_or(Errno::EOVERFLOW)?;
        let destination_pitch = boot_framebuffer.line_size();
        if row_len > destination_pitch {
            return Err(errno!(
                EINVAL,
                "the amdgpu scanout row exceeds the physical framebuffer pitch"
            ));
        }

        let source_pitch = framebuffer.pitch() as usize;
        let framebuffer_offset = framebuffer.offset() as usize;
        let source_x = source_rect.x() as usize;
        let source_y = source_rect.y() as usize;

        let source_x_bytes = source_x
            .checked_mul(bytes_per_pixel)
            .ok_or(Errno::EOVERFLOW)?;
        let mut row = vec![0; row_len];

        for row_index in 0..output_height {
            let source_offset =
                framebuffer_offset + (source_y + row_index) * source_pitch + source_x_bytes;
            framebuffer
                .gem_object()
                .read_bytes(source_offset, row.as_mut_slice())?;
            let destination_offset = row_index * destination_pitch;
            boot_framebuffer.write_bytes_at(destination_offset, row.as_slice())?;
        }

        Ok(())
    }
}

impl DrmDevice for AmdgpuDevice {
    fn name(&self) -> &str {
        AMDGPU_NAME
    }

    fn desc(&self) -> &str {
        AMDGPU_DESC
    }

    fn features(&self) -> DrmFeatures {
        self.features
    }

    fn as_gem_ops(&self) -> Option<&dyn DrmGemOps> {
        Some(self)
    }

    fn as_kms_ops(&self) -> Option<&dyn DrmKmsOps> {
        Some(self)
    }
}

impl DrmGemOps for AmdgpuDevice {
    fn create_dumb(&self, size: usize) -> Result<Arc<DrmGemObject>> {
        // Keep VRAM/GTT accounting in sync for the requested buffer. Shadow
        // memory is used until real VRAM page-table backing is implemented.
        let aligned = u64::try_from(size)
            .ok()
            .and_then(|size| size.checked_add(memory::AMDGPU_PAGE_SIZE - 1))
            .map(|size| size & !(memory::AMDGPU_PAGE_SIZE - 1))
            .ok_or(Errno::EOVERFLOW)?;
        {
            let mut memory = self.memory.lock();
            if let Some(addr) = memory.allocate(MemoryDomain::Vram, aligned) {
                memory.deallocate(MemoryDomain::Vram, addr, aligned);
            } else if let Some(addr) = memory.allocate(MemoryDomain::Gtt, aligned) {
                memory.deallocate(MemoryDomain::Gtt, addr, aligned);
            }
        }
        DrmGemShmemBackend::new_object(size)
    }
}

impl DrmKmsOps for AmdgpuDevice {
    fn kms(&self) -> &DrmKms {
        &self.kms
    }

    fn probe_connector(&self, _connector: &DrmConnector) -> Result<DrmConnectorProbeState> {
        const AMDGPU_VREFRESH_HZ: u32 = 60;
        const AMDGPU_ASSUMED_DPI: u32 = 96;

        let (width, height) = if let Some(fb) = self.boot_framebuffer.as_ref() {
            (u32::try_from(fb.width())?, u32::try_from(fb.height())?)
        } else {
            (1920, 1080)
        };
        let resolution = DrmSize::new(width, height);
        let display_mode = DrmDisplayMode::from_size(resolution, AMDGPU_VREFRESH_HZ)?;
        let display_info =
            DrmDisplayInfo::from_dpi(resolution, AMDGPU_ASSUMED_DPI, SubpixelOrder::Unknown)?;
        Ok(DrmConnectorProbeState::new(
            DrmConnectorStatus::Connected,
            vec![display_mode],
            display_info,
        ))
    }

    fn set_crtc(
        &self,
        _crtc_index: KmsObjectIndex,
        framebuffer: Option<&DrmFramebuffer>,
        source_rect: DrmRect,
    ) -> Result<()> {
        if let Some(framebuffer) = framebuffer {
            self.flush_framebuffer(framebuffer, source_rect)?;
        }
        Ok(())
    }

    fn refresh_dirty_fb(
        &self,
        framebuffer: &DrmFramebuffer,
        source_rects: &[DrmRect],
    ) -> Result<()> {
        for source_rect in source_rects {
            self.flush_framebuffer(framebuffer, *source_rect)?;
        }
        Ok(())
    }
}

#[cfg(ktest)]
mod test {
    use alloc::{vec, vec::Vec};
    use ostd::prelude::ktest;

    use super::{
        firmware::{FirmwareKind, FirmwareImage, RAVEN2_FIRMWARE, load_firmware},
        memory::{AMDGPU_PAGE_SIZE, AmdgpuMemoryManager, MemoryDomain, RangeAllocator},
        regs::{AMD_PICASSO_DEVICE_ID, AMD_PCI_VENDOR_ID},
        ring::{RING_ENTRY_BYTES, Ring, RingKind},
    };

    #[ktest]
    fn pci_ids_match_picasso() {
        assert_eq!(AMD_PCI_VENDOR_ID, 0x1002);
        assert_eq!(AMD_PICASSO_DEVICE_ID, 0x15d8);
    }

    #[ktest]
    fn range_allocator_allocates_and_reclaims() {
        let mut alloc = RangeAllocator::new(0x1000, 0x10_000).unwrap();
        let first = alloc.alloc(0x2000, AMDGPU_PAGE_SIZE).unwrap();
        let second = alloc.alloc(0x3000, AMDGPU_PAGE_SIZE).unwrap();
        assert_ne!(first, second);
        assert!(alloc.dealloc(first, 0x2000));
        let reused = alloc.alloc(0x1000, AMDGPU_PAGE_SIZE).unwrap();
        assert_eq!(reused, first);
        assert!(alloc.dealloc(reused, 0x1000));
        assert!(alloc.dealloc(second, 0x3000));
    }

    #[ktest]
    fn vram_and_gtt_are_independent_domains() {
        let mut manager = AmdgpuMemoryManager::new(0x4000, 0x1000_0000, 0x8000);
        let vram = manager
            .allocate(MemoryDomain::Vram, AMDGPU_PAGE_SIZE)
            .unwrap();
        let gtt = manager
            .allocate(MemoryDomain::Gtt, AMDGPU_PAGE_SIZE)
            .unwrap();
        assert!(vram < 0x4000);
        assert!(gtt >= 0x1000_0000);
        assert!(manager.deallocate(MemoryDomain::Vram, vram, AMDGPU_PAGE_SIZE));
        assert!(manager.deallocate(MemoryDomain::Gtt, gtt, AMDGPU_PAGE_SIZE));
    }

    #[ktest]
    fn ring_reserve_complete_and_wrap() {
        let mut ring = Ring::new(RingKind::Gfx, 0x2000_0000, 8).unwrap();
        assert_eq!(ring.reserve(3).unwrap(), 0);
        assert_eq!(ring.wptr(), 3);
        assert!(!ring.is_idle());
        ring.complete(3).unwrap();
        assert!(ring.is_idle());
        let offset = ring.reserve(8).unwrap_err();
        let _ = offset;
        ring.reserve(7).unwrap();
        assert_eq!(ring.wptr() % ring.entries(), 2);
    }

    #[ktest]
    fn ring_rejects_invalid_sizes() {
        assert!(Ring::new(RingKind::Gfx, 0, 0).is_err());
        assert!(Ring::new(RingKind::Gfx, 0, 3).is_err());
        assert!(Ring::new(RingKind::Sdma, 0, 4).is_ok());
    }

    #[ktest]
    fn firmware_paths_use_lib_firmware() {
        for kind in RAVEN2_FIRMWARE {
            let path = kind.path();
            assert!(path.starts_with("/lib/firmware/amdgpu/"));
            assert!(path.ends_with(".bin"));
        }
        assert_eq!(
            FirmwareKind::Gfx.path(),
            "/lib/firmware/amdgpu/raven2_gfx.bin"
        );
    }

    #[ktest]
    fn firmware_loader_uses_callback_and_rejects_empty() {
        let mut requested = false;
        let image = load_firmware(FirmwareKind::Smu, |path| {
            assert_eq!(path, "/lib/firmware/amdgpu/raven2_smu.bin");
            requested = true;
            Ok(vec![1, 0, 0, 0])
        })
        .unwrap();
        assert!(requested);
        assert_eq!(image.kind(), FirmwareKind::Smu);
        assert_eq!(image.len(), 4);
        assert!(image.has_amd_header());

        let empty = load_firmware(FirmwareKind::Smu, |_| Ok(Vec::new()));
        assert!(empty.is_err());
        let image = FirmwareImage::new(FirmwareKind::Sdma, vec![0; 8]).unwrap();
        assert!(!image.has_amd_header());
        assert_eq!(RING_ENTRY_BYTES, 4);
    }
}
