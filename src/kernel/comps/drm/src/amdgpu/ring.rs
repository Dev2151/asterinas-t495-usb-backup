// SPDX-License-Identifier: MPL-2.0

//! GFX and SDMA command ring bookkeeping.
//!
//! This module tracks ring buffer indices and command submission metadata. The
//! hardware doorbell and packet encoding are layered on top of these safe
//! wrappers.

use aster_core::prelude::*;

/// Size of one ring buffer entry in bytes (32-bit words).
pub const RING_ENTRY_BYTES: usize = 4;

/// Identifies one of the GPU command processors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RingKind {
    /// Graphics command processor (GFX).
    Gfx,
    /// System DMA engine (SDMA).
    Sdma,
}

/// A hardware ring buffer.
#[derive(Debug)]
pub struct Ring {
    kind: RingKind,
    gpu_addr: u64,
    entries: u32,
    wptr: u32,
    rptr: u32,
}

impl Ring {
    /// Creates a ring with `entries` 32-bit entries.
    pub fn new(kind: RingKind, gpu_addr: u64, entries: u32) -> Result<Self> {
        if entries < 2 || !entries.is_power_of_two() {
            return Err(errno!(
                EINVAL,
                "the ring entry count must be a power of two and at least two"
            ));
        }
        Ok(Self {
            kind,
            gpu_addr,
            entries,
            wptr: 0,
            rptr: 0,
        })
    }

    pub fn kind(&self) -> RingKind {
        self.kind
    }

    pub fn gpu_addr(&self) -> u64 {
        self.gpu_addr
    }

    pub fn entries(&self) -> u32 {
        self.entries
    }

    pub fn wptr(&self) -> u32 {
        self.wptr
    }

    pub fn rptr(&self) -> u32 {
        self.rptr
    }

    /// Number of entries that can still be written before the ring wraps.
    pub fn available_entries(&self) -> u32 {
        let used = self.wptr.wrapping_sub(self.rptr);
        self.entries.saturating_sub(used.saturating_add(1))
    }

    /// Reserves space for `count` entries and returns the byte offset of the
    /// first reserved entry. The producer pointer advances immediately.
    pub fn reserve(&mut self, count: u32) -> Result<u32> {
        if count == 0 || count > self.available_entries() {
            return Err(errno!(ENOSPC, "the GPU ring has not enough free space"));
        }
        let start = self.wptr % self.entries;
        self.wptr = self.wptr.wrapping_add(count);
        Ok(start * RING_ENTRY_BYTES as u32)
    }

    /// Releases completed entries by advancing the consumer pointer.
    pub fn complete(&mut self, count: u32) -> Result<()> {
        let used = self.wptr.wrapping_sub(self.rptr);
        if count > used {
            return Err(errno!(
                EINVAL,
                "cannot complete more entries than are in flight"
            ));
        }
        self.rptr = self.rptr.wrapping_add(count);
        Ok(())
    }

    /// Returns whether all submitted entries have completed.
    pub fn is_idle(&self) -> bool {
        self.rptr == self.wptr
    }
}
