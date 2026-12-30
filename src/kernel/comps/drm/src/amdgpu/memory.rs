// SPDX-License-Identifier: MPL-2.0

//! VRAM and GTT address-space management for the AMD GPU driver.
//!
//! The allocator is a small first-fit range allocator. It is used for both the
//! VRAM aperture (BAR0, GPU-visible video memory) and the GTT aperture (system
//! memory mapped for the GPU). All addresses and sizes are tracked in bytes and
//! allocations are aligned to at least one page.

use alloc::vec::Vec;

/// Alignment for GPU memory allocations (4 KiB).
pub const AMDGPU_PAGE_SIZE: u64 = 4096;

/// A simple first-fit range allocator.
#[derive(Debug, Clone)]
pub struct RangeAllocator {
    base: u64,
    size: u64,
    free: Vec<(u64, u64)>,
}

impl RangeAllocator {
    /// Creates an allocator covering `[base, base + size)`.
    ///
    /// The range is page aligned inward so the pool never hands out partial
    /// pages.
    pub fn new(base: u64, size: u64) -> Option<Self> {
        let aligned_base = base.checked_add(AMDGPU_PAGE_SIZE - 1)? & !(AMDGPU_PAGE_SIZE - 1);
        let end = base.checked_add(size)?;
        let aligned_end = end & !(AMDGPU_PAGE_SIZE - 1);
        if aligned_end <= aligned_base {
            return None;
        }
        let aligned_size = aligned_end - aligned_base;
        Some(Self {
            base: aligned_base,
            size: aligned_size,
            free: alloc::vec![(aligned_base, aligned_size)],
        })
    }

    pub fn base(&self) -> u64 {
        self.base
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn free_bytes(&self) -> u64 {
        self.free.iter().map(|(_, len)| *len).sum()
    }

    /// Allocates `size` bytes aligned to `align` (rounded up to page size).
    ///
    /// Returns the allocated address, or `None` if no free range fits.
    pub fn alloc(&mut self, size: u64, align: u64) -> Option<u64> {
        if size == 0 {
            return None;
        }
        let align = align.max(AMDGPU_PAGE_SIZE);
        if !align.is_power_of_two() {
            return None;
        }
        let size = size.checked_add(align - 1)? & !(align - 1);

        for index in 0..self.free.len() {
            let (start, len) = self.free[index];
            let aligned = start.checked_add(align - 1)? & !(align - 1);
            let end = aligned.checked_add(size)?;
            let range_end = start.checked_add(len)?;
            if end > range_end {
                continue;
            }

            self.free.remove(index);
            let mut insert = index;
            if aligned > start {
                self.free.insert(insert, (start, aligned - start));
                insert += 1;
            }
            if end < range_end {
                self.free.insert(insert, (end, range_end - end));
            }
            return Some(aligned);
        }
        None
    }

    /// Returns a previously allocated range to the pool.
    pub fn dealloc(&mut self, addr: u64, size: u64) -> bool {
        if size == 0 {
            return false;
        }
        let Some(size) = size
            .checked_add(AMDGPU_PAGE_SIZE - 1)
            .map(|s| s & !(AMDGPU_PAGE_SIZE - 1))
        else {
            return false;
        };
        let Some(end) = addr.checked_add(size) else {
            return false;
        };
        if addr < self.base || end > self.base + self.size {
            return false;
        }
        let pos = self.free.partition_point(|&(start, _)| start < addr);
        self.free.insert(pos, (addr, size));
        self.coalesce();
        true
    }

    fn coalesce(&mut self) {
        let mut i = 1;
        while i < self.free.len() {
            let (prev_start, prev_len) = self.free[i - 1];
            let (start, len) = self.free[i];
            if prev_start + prev_len == start {
                self.free[i - 1] = (prev_start, prev_len + len);
                self.free.remove(i);
            } else {
                i += 1;
            }
        }
    }
}

/// Placement domain for a GPU buffer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryDomain {
    /// Video memory (BAR0 aperture).
    Vram,
    /// Graphics translation table (system memory mapped by the GPU).
    Gtt,
}

/// GPU memory manager owning the VRAM and GTT pools.
#[derive(Debug)]
pub struct AmdgpuMemoryManager {
    vram: Option<RangeAllocator>,
    gtt: RangeAllocator,
}

impl AmdgpuMemoryManager {
    /// Creates a manager with the given VRAM size and a GTT window.
    pub fn new(vram_size: u64, gtt_base: u64, gtt_size: u64) -> Self {
        let vram = if vram_size >= AMDGPU_PAGE_SIZE {
            RangeAllocator::new(0, vram_size)
        } else {
            None
        };
        let gtt = RangeAllocator::new(gtt_base, gtt_size.max(AMDGPU_PAGE_SIZE))
            .expect("GTT size is clamped to at least one page");
        Self { vram, gtt }
    }

    pub fn vram_free_bytes(&self) -> u64 {
        self.vram.as_ref().map_or(0, |v| v.free_bytes())
    }

    pub fn gtt_free_bytes(&self) -> u64 {
        self.gtt.free_bytes()
    }

    pub fn allocate(&mut self, domain: MemoryDomain, size: u64) -> Option<u64> {
        match domain {
            MemoryDomain::Vram => self.vram.as_mut()?.alloc(size, AMDGPU_PAGE_SIZE),
            MemoryDomain::Gtt => self.gtt.alloc(size, AMDGPU_PAGE_SIZE),
        }
    }

    pub fn deallocate(&mut self, domain: MemoryDomain, addr: u64, size: u64) -> bool {
        match domain {
            MemoryDomain::Vram => self
                .vram
                .as_mut()
                .is_some_and(|pool| pool.dealloc(addr, size)),
            MemoryDomain::Gtt => self.gtt.dealloc(addr, size),
        }
    }
}
