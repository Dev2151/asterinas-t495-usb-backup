// SPDX-License-Identifier: MPL-2.0

//! Linux-compatible `DRM_IOCTL_AMDGPU_*` command definitions.
//!
//! Only the ioctls needed by the ThinkPad T495 Picasso GPU (`1002:15d8`) are
//! defined here. The numbers and layouts follow Linux
//! `include/uapi/drm/amdgpu_drm.h`.

use ostd_pod::Pod;

/// Driver command number for `DRM_IOCTL_AMDGPU_GEM_CREATE`.
pub const AMDGPU_CMD_GEM_CREATE: u8 = 0x00;
/// Driver command number for `DRM_IOCTL_AMDGPU_GEM_MMAP`.
pub const AMDGPU_CMD_GEM_MMAP: u8 = 0x01;
/// Driver command number for `DRM_IOCTL_AMDGPU_CTX`.
pub const AMDGPU_CMD_CTX: u8 = 0x02;
/// Driver command number for `DRM_IOCTL_AMDGPU_CS`.
pub const AMDGPU_CMD_CS: u8 = 0x04;
/// Driver command number for `DRM_IOCTL_AMDGPU_INFO`.
pub const AMDGPU_CMD_INFO: u8 = 0x05;
/// Driver command number for `DRM_IOCTL_AMDGPU_WAIT_CS`.
pub const AMDGPU_CMD_WAIT_CS: u8 = 0x09;

/// Encoded `DRM_IOCTL_AMDGPU_INFO` (`DRM_IOW`, 32-byte argument).
pub const DRM_IOCTL_AMDGPU_INFO: u32 = 0x4020_6445;
/// Encoded `DRM_IOCTL_AMDGPU_GEM_CREATE` (`DRM_IOWR`, 32-byte argument).
pub const DRM_IOCTL_AMDGPU_GEM_CREATE: u32 = 0xc020_6440;
/// Encoded `DRM_IOCTL_AMDGPU_GEM_MMAP` (`DRM_IOWR`, 8-byte argument).
pub const DRM_IOCTL_AMDGPU_GEM_MMAP: u32 = 0xc008_6441;
/// Encoded `DRM_IOCTL_AMDGPU_CTX` (`DRM_IOWR`, 16-byte argument).
pub const DRM_IOCTL_AMDGPU_CTX: u32 = 0xc010_6442;
/// Encoded `DRM_IOCTL_AMDGPU_CS` (`DRM_IOWR`, 24-byte argument).
pub const DRM_IOCTL_AMDGPU_CS: u32 = 0xc018_6444;
/// Encoded `DRM_IOCTL_AMDGPU_WAIT_CS` (`DRM_IOWR`, 32-byte argument).
pub const DRM_IOCTL_AMDGPU_WAIT_CS: u32 = 0xc020_6449;

/// Query selector for `AmdgpuInfo`.
pub const AMDGPU_INFO_ACCEL_WORKING: u32 = 0x00;
/// Query selector for bytes moved.
pub const AMDGPU_INFO_NUM_BYTES_MOVED: u32 = 0x0f;
/// Query selector for VRAM usage.
pub const AMDGPU_INFO_VRAM_USAGE: u32 = 0x10;
/// Query selector for GTT usage.
pub const AMDGPU_INFO_GTT_USAGE: u32 = 0x11;
/// Query selector for VRAM/GTT sizes.
pub const AMDGPU_INFO_VRAM_GTT: u32 = 0x14;
/// Query selector for device information.
pub const AMDGPU_INFO_DEV_INFO: u32 = 0x16;
/// Query selector for visible VRAM usage.
pub const AMDGPU_INFO_VIS_VRAM_USAGE: u32 = 0x17;

/// Placement flags for `DRM_IOCTL_AMDGPU_GEM_CREATE`.
pub const AMDGPU_GEM_DOMAIN_CPU: u64 = 1 << 0;
pub const AMDGPU_GEM_DOMAIN_GTT: u64 = 1 << 1;
pub const AMDGPU_GEM_DOMAIN_VRAM: u64 = 1 << 2;

/// Operations for `DRM_IOCTL_AMDGPU_CTX`.
pub const AMDGPU_CTX_OP_ALLOC_CTX: u32 = 1;
pub const AMDGPU_CTX_OP_FREE_CTX: u32 = 2;
pub const AMDGPU_CTX_OP_QUERY_STATE: u32 = 3;

/// ABI argument for `DRM_IOCTL_AMDGPU_INFO`.
///
/// Linux `struct drm_amdgpu_info`: a 24-byte header followed by a 16-byte
/// union. Query results are written to user memory at `return_pointer`, not
/// back into this structure.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuInfo {
    pub return_pointer: u64,
    pub return_size: u32,
    pub query: u32,
    pub query_data: [u32; 4],
}

/// ABI argument for `DRM_IOCTL_AMDGPU_GEM_CREATE`.
///
/// Linux `union drm_amdgpu_gem_create`, 32 bytes:
/// input `{ bo_size, alignment, domains, domain_flags }`, output
/// `{ handle, pad }` in the first 8 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuGemCreate {
    pub data: [u64; 4],
}

impl AmdgpuGemCreate {
    pub fn bo_size(&self) -> u64 {
        self.data[0]
    }

    pub fn domains(&self) -> u64 {
        self.data[2]
    }

    pub fn domain_flags(&self) -> u64 {
        self.data[3]
    }

    pub fn set_handle(&mut self, handle: u32) {
        self.data[0] = (self.data[0] & !0xffff_ffff) | u64::from(handle);
    }
}

/// ABI argument for `DRM_IOCTL_AMDGPU_GEM_MMAP`.
///
/// Linux `union drm_amdgpu_gem_mmap`, 8 bytes: input `{ handle, pad }`, output
/// `{ addr_ptr }`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuGemMmap {
    pub data: u64,
}

impl AmdgpuGemMmap {
    pub fn handle(&self) -> u32 {
        self.data as u32
    }

    pub fn set_addr_ptr(&mut self, addr: u64) {
        self.data = addr;
    }
}

/// ABI argument for `DRM_IOCTL_AMDGPU_CTX`.
///
/// Linux `union drm_amdgpu_ctx`, 16 bytes: input
/// `{ op, flags, ctx_id, priority }`, output overlaps the same storage.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuCtx {
    pub op: u32,
    pub flags: u32,
    pub ctx_id: u32,
    pub priority: i32,
}

/// ABI argument for `DRM_IOCTL_AMDGPU_CS`.
///
/// Linux `union drm_amdgpu_cs`, 24 bytes: input
/// `{ ctx_id, bo_list_handle, num_chunks, flags, chunks }`, output `{ handle }`
/// overlaps the first 8 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuCs {
    pub ctx_id: u32,
    pub bo_list_handle: u32,
    pub num_chunks: u32,
    pub flags: u32,
    pub chunks: u64,
}

/// ABI argument for `DRM_IOCTL_AMDGPU_WAIT_CS`.
///
/// Linux `union drm_amdgpu_wait_cs`, 32 bytes: input
/// `{ handle, timeout, ip_type, ip_instance, ring, ctx_id }`, output
/// `{ status }` overlaps the first 8 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub struct AmdgpuWaitCs {
    pub handle: u64,
    pub timeout: u64,
    pub ip_type: u32,
    pub ip_instance: u32,
    pub ring: u32,
    pub ctx_id: u32,
}
