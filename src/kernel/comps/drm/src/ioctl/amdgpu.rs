// SPDX-License-Identifier: MPL-2.0

use aster_core::prelude::*;
use ostd::mm::PAGE_SIZE;

use crate::{
    amdgpu::ioctl::{
        AMDGPU_INFO_ACCEL_WORKING, AMDGPU_INFO_DEV_INFO, AMDGPU_INFO_GTT_USAGE,
        AMDGPU_INFO_NUM_BYTES_MOVED, AMDGPU_INFO_VIS_VRAM, AMDGPU_INFO_VRAM_GTT,
        AMDGPU_INFO_VRAM_USAGE, AmdgpuVersion,
    },
    file::DrmFile,
    ioctl::ioctl_defs,
};

impl DrmFile {
    fn ensure_amdgpu(&self) -> Result<()> {
        if self.device().name() != "amdgpu" {
            return Err(errno!(
                ENOTTY,
                "the AMDGPU ioctl is not supported by this DRM device"
            ));
        }
        Ok(())
    }

    pub(super) fn drm_amdgpu_info(&self, cmd: ioctl_defs::AmdgpuInfoCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let mut args = cmd.read()?;
        let version = AmdgpuVersion::PICASSO;
        match args.query {
            AMDGPU_INFO_ACCEL_WORKING => {
                args.value.raw[0] = 0;
            }
            AMDGPU_INFO_VRAM_GTT => {
                args.value.raw[1] = 0;
                args.value.raw[2] = 0;
            }
            AMDGPU_INFO_DEV_INFO => {
                args.value.raw[0] = version.major;
                args.value.raw[1] = version.minor;
                args.value.raw[2] = version.pci_rev;
                args.value.raw[3] = version.family;
                args.value.raw[4] = version.chip_class;
            }
            AMDGPU_INFO_VIS_VRAM | AMDGPU_INFO_NUM_BYTES_MOVED | AMDGPU_INFO_VRAM_USAGE
            | AMDGPU_INFO_GTT_USAGE => {
                args.value.raw[0] = 0;
            }
            _ => {
                return Err(errno!(EINVAL, "the AMDGPU info query is unknown"));
            }
        }
        cmd.write(&args)?;
        Ok(0)
    }

    pub(super) fn drm_amdgpu_gem_create(&self, cmd: ioctl_defs::AmdgpuGemCreateCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let mut args = cmd.read()?;
        if args.alloc_size == 0 {
            return Err(errno!(EINVAL, "the AMDGPU buffer size must be nonzero"));
        }
        let size = usize::try_from(args.alloc_size)
            .map_err(|_| errno!(EOVERFLOW, "the AMDGPU buffer size overflows usize"))?
            .checked_next_multiple_of(PAGE_SIZE)
            .ok_or(Errno::EOVERFLOW)?;
        let gem_ops = self.device().as_gem_ops().ok_or(Errno::EOPNOTSUPP)?;
        let object = gem_ops.create_dumb(size)?;
        args.bo_handle = self.add_gem_object(object)?;
        if let Err(err) = cmd.write(&args) {
            let _ = self.remove_gem_object(args.bo_handle);
            return Err(err);
        }
        Ok(0)
    }

    pub(super) fn drm_amdgpu_gem_mmap(&self, cmd: ioctl_defs::AmdgpuGemMmapCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let mut args = cmd.read()?;
        args.offset = self.map_gem_handle(args.handle)?;
        cmd.write(&args)?;
        Ok(0)
    }

    pub(super) fn drm_amdgpu_ctx(&self, cmd: ioctl_defs::AmdgpuCtxCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let mut args = cmd.read()?;
        if args.handle == 0 {
            args.handle = 1;
        }
        cmd.write(&args)?;
        Ok(0)
    }

    pub(super) fn drm_amdgpu_cs(&self, cmd: ioctl_defs::AmdgpuCsCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let args = cmd.read()?;
        if args.ctx_handle == 0 {
            return Err(errno!(EINVAL, "the AMDGPU context handle is invalid"));
        }
        // Command submission is a no-op until the GFX/SDMA rings are programmed.
        Ok(0)
    }

    pub(super) fn drm_amdgpu_wait_cs(&self, cmd: ioctl_defs::AmdgpuWaitCsCmd) -> Result<i32> {
        self.ensure_amdgpu()?;
        let _args = cmd.read()?;
        Ok(0)
    }
}
