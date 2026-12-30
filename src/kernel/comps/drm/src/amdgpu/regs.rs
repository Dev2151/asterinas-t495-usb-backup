// SPDX-License-Identifier: MPL-2.0

//! Register definitions and MMIO access helpers for the AMD GPU driver.

use aster_core::prelude::*;
use aster_pci::cfg_space::BarAccess;

/// PCI vendor ID for AMD.
pub const AMD_PCI_VENDOR_ID: u16 = 0x1002;
/// PCI device ID for the Radeon Vega Mobile GPU in the ThinkPad T495.
pub const AMD_PICASSO_DEVICE_ID: u16 = 0x15d8;

/// BAR index of the GPU register/MMIO aperture (BAR5).
pub const AMDGPU_BAR_MMIO: u8 = 5;
/// BAR index of the video memory aperture (BAR0).
pub const AMDGPU_BAR_VRAM: u8 = 0;

// Common AMDGPU register offsets (relative to BAR5). The values below cover
// the blocks needed by the scaffold: GFX ring, SDMA ring, and firmware/PSP.
pub const mmPCIE_INDEX: usize = 0x0000_0000;
pub const mmPCIE_DATA: usize = 0x0000_0004;
pub const mmRCC_CNTL: usize = 0x0000_00B0;
pub const mmGRBM_STATUS: usize = 0x0000_2000;
pub const mmGRBM_GFX_INDEX: usize = 0x0000_2004;
pub const mmCP_RB0_CNTL: usize = 0x0000_3000;
pub const mmCP_RB0_WPTR: usize = 0x0000_3008;
pub const mmCP_RB0_RPTR: usize = 0x0000_3010;
pub const mmCP_RB_BASE: usize = 0x0000_3060;
pub const mmCP_RB_BASE_HI: usize = 0x0000_3064;
pub const mmSDMA0_RB_CNTL: usize = 0x0000_3800;
pub const mmSDMA0_IB_OFFSET: usize = 0x0000_3808;
pub const mmSDMA0_IB_BASE: usize = 0x0000_380C;
pub const mmSDMA0_IB_BASE_HI: usize = 0x0000_3810;

/// Safe 32-bit MMIO register access through the PCI BAR5 mapping.
#[derive(Clone, Debug)]
pub struct AmdgpuMmio {
    bar: BarAccess,
}

impl AmdgpuMmio {
    /// Creates an MMIO accessor from an acquired BAR5 mapping.
    pub fn new(bar: BarAccess) -> Self {
        Self { bar }
    }

    /// Reads a 32-bit register at `offset`.
    pub fn read32(&self, offset: usize) -> Result<u32> {
        self.bar
            .read_once::<u32>(offset)
            .map_err(|_| errno!(EIO, "failed to read AMDGPU MMIO register"))
    }

    /// Writes a 32-bit register at `offset`.
    pub fn write32(&self, offset: usize, value: u32) -> Result<()> {
        self.bar
            .write_once::<u32>(offset, value)
            .map_err(|_| errno!(EIO, "failed to write AMDGPU MMIO register"))
    }

    /// Returns a 64-bit register split into two 32-bit accesses.
    pub fn read64(&self, offset: usize) -> Result<u64> {
        let lo = self.read32(offset)? as u64;
        let hi = self.read32(offset + 4)? as u64;
        Ok((hi << 32) | lo)
    }

    /// Writes a 64-bit register using two 32-bit accesses.
    pub fn write64(&self, offset: usize, value: u64) -> Result<()> {
        self.write32(offset, value as u32)?;
        self.write32(offset + 4, (value >> 32) as u32)
    }
}
