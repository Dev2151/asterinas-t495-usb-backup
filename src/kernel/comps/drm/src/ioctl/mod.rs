// SPDX-License-Identifier: MPL-2.0

mod amdgpu;
mod gem;
mod general;
mod kms;

use aster_core::{dispatch_ioctl, prelude::*, util::ioctl::RawIoctl};

use crate::{file::DrmFile, has_current_sys_admin, minor::DrmMinorType};

impl DrmFile {
    pub(super) fn dispatch_ioctl(&self, raw_ioctl: RawIoctl) -> Result<i32> {
        use ioctl_defs::*;

        ostd::info!("drm ioctl client={} cmd={:#x}", self.client_id(), raw_ioctl.cmd());

        // User space (Aquamarine/wlroots) tries an empty DRM lease to reopen the
        // node. simple DRM has no lease support; return EOPNOTSUPP so it falls back.
        if raw_ioctl.cmd() == 0xc01864c6 {
            return Err(errno!(EOPNOTSUPP, "DRM leases are not supported"));
        }

        let raw_ioctl_cmd = raw_ioctl.cmd();
        let result = dispatch_ioctl!(match raw_ioctl {
            // General ioctl cmds.
            cmd @ Version => {
                self.check_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_get_version(cmd)
            }
            cmd @ GetUnique => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_get_unique(cmd)
            }
            cmd @ GetMagic => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_get_magic(cmd)
            }
            cmd @ GetCap => {
                self.check_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_get_cap(cmd)
            }
            cmd @ AuthMagic => {
                self.check_ioctl_access(DrmIoctlAccess::MASTER)?;
                self.drm_auth_magic(cmd)
            }
            cmd @ SetMaster => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_set_master(cmd)
            }
            cmd @ DropMaster => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_drop_master(cmd)
            }
            cmd @ PrimeHandleToFd => {
                self.check_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_prime_handle_to_fd(cmd)
            }
            cmd @ PrimeFdToHandle => {
                self.check_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_prime_fd_to_handle(cmd)
            }
            // GEM ioctl cmds.
            cmd @ GemClose => {
                self.check_gem_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_gem_close(cmd)
            }
            cmd @ ModeCreateDumb => {
                self.check_gem_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_mode_create_dumb(cmd)
            }
            cmd @ ModeMapDumb => {
                self.check_gem_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_mode_map_dumb(cmd)
            }
            cmd @ ModeDestroyDumb => {
                self.check_gem_ioctl_access(DrmIoctlAccess::RENDER_ALLOW)?;
                self.drm_mode_destroy_dumb(cmd)
            }
            // AMDGPU driver ioctl cmds.
            cmd @ AmdgpuInfoCmd => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_info(cmd)
            }
            cmd @ AmdgpuGemCreateCmd => {
                self.check_gem_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_gem_create(cmd)
            }
            cmd @ AmdgpuGemMmapCmd => {
                self.check_gem_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_gem_mmap(cmd)
            }
            cmd @ AmdgpuCtxCmd => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_ctx(cmd)
            }
            cmd @ AmdgpuCsCmd => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_cs(cmd)
            }
            cmd @ AmdgpuWaitCsCmd => {
                self.check_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_amdgpu_wait_cs(cmd)
            }
            // KMS ioctl cmds.
            cmd @ SetClientCap => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_set_client_cap(cmd)
            }
            cmd @ ModeGetResources => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_resources(cmd)
            }
            cmd @ ModeGetCrtc => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_crtc(cmd)
            }
            cmd @ ModeSetCrtc => {
                self.check_kms_ioctl_access(DrmIoctlAccess::MASTER)?;
                self.drm_mode_set_crtc(cmd)
            }
            cmd @ ModeGetEncoder => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_encoder(cmd)
            }
            cmd @ ModeGetConnector => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_connector(cmd)
            }
            cmd @ ModeGetProperty => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_property(cmd)
            }
            cmd @ ModeGetPropBlob => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_blob(cmd)
            }
            cmd @ ModeAddFb => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_add_fb(cmd)
            }
            cmd @ ModeAddFb2 => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_add_fb2(cmd)
            }
            cmd @ ModeRmFb => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_rm_fb(cmd)
            }
            cmd @ ModeDirtyFb => {
                self.check_kms_ioctl_access(DrmIoctlAccess::MASTER)?;
                self.drm_mode_dirty_fb(cmd)
            }
            cmd @ ModeGetPlaneResources => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_plane_resources(cmd)
            }
            cmd @ ModeGetPlane => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_get_plane(cmd)
            }
            cmd @ ModeAtomic => {
                self.check_kms_ioctl_access(DrmIoctlAccess::MASTER)?;
                self.drm_mode_atomic(cmd)
            }
            cmd @ ModeObjectGetProps => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_object_get_props(cmd)
            }
            cmd @ ModeCreatePropBlob => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_create_prop_blob(cmd)
            }
            cmd @ ModeDestroyPropBlob => {
                self.check_kms_ioctl_access(DrmIoctlAccess::empty())?;
                self.drm_mode_destroy_prop_blob(cmd)
            }
            _ => {
                ostd::warn!(
                    "unknown ioctl minor={:?} cmd={:#x}",
                    self.minor_type(),
                    raw_ioctl.cmd()
                );
                Err(errno!(ENOTTY, "the DRM ioctl command is unknown"))
            }
        });
        if let Err(err) = &result {
            ostd::warn!(
                "drm ioctl failed minor={:?} cmd={:#x} err={:?}",
                self.minor_type(),
                raw_ioctl_cmd,
                err
            );
        }
        result
    }

    fn check_gem_ioctl_access(&self, required_access: DrmIoctlAccess) -> Result<()> {
        if self.device().as_gem_ops().is_none() {
            return Err(errno!(EOPNOTSUPP, "the DRM device does not support GEM"));
        }

        self.check_ioctl_access(required_access)
    }

    fn check_kms_ioctl_access(&self, required_access: DrmIoctlAccess) -> Result<()> {
        if self.device().as_kms_ops().is_none() {
            return Err(errno!(EOPNOTSUPP, "the DRM device does not support KMS"));
        }

        self.check_ioctl_access(required_access)
    }

    fn check_ioctl_access(&self, required_access: DrmIoctlAccess) -> Result<()> {
        match self.minor_type() {
            DrmMinorType::Primary => {
                if required_access.contains(DrmIoctlAccess::AUTH) && !self.is_authenticated() {
                    return Err(errno!(
                        EACCES,
                        "the DRM ioctl requires an authenticated primary client"
                    ));
                }
            }
            DrmMinorType::Render => {
                if !required_access.contains(DrmIoctlAccess::RENDER_ALLOW) {
                    return Err(errno!(
                        EACCES,
                        "the DRM ioctl is not allowed on a render node"
                    ));
                }
            }
        }

        if required_access.contains(DrmIoctlAccess::ROOT_ONLY) && !has_current_sys_admin() {
            return Err(errno!(EACCES, "the DRM ioctl requires CAP_SYS_ADMIN"));
        }
        if required_access.contains(DrmIoctlAccess::MASTER) && !self.is_master() {
            return Err(errno!(EACCES, "the DRM client is not the current master"));
        }

        Ok(())
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug)]
    struct DrmIoctlAccess: u32 {
        /// Requires the client to be authenticated or the current master.
        const AUTH         = 1 << 0;
        /// Requires the current file to be the DRM master.
        const MASTER       = 1 << 1;
        /// Requires the caller to have `CAP_SYS_ADMIN`.
        const ROOT_ONLY    = 1 << 2;
        /// Allows the ioctl on a render node.
        const RENDER_ALLOW = 1 << 3;
    }
}

mod ioctl_defs {
    use aster_core::{
        ioc,
        util::ioctl::{InData, InOutData, NoData, OutData},
    };

    use crate::{
        amdgpu::ioctl::{
            AmdgpuCs, AmdgpuCtx, AmdgpuGemCreate, AmdgpuGemMmap, AmdgpuInfo, AmdgpuWaitCs,
        },
        ioctl::{
            gem::{DrmGemClose, DrmModeCreateDumb, DrmModeDestroyDumb, DrmModeMapDumb},
            general::{DrmAuth, DrmGetCap, DrmPrimeHandle, DrmUnique, DrmVersion},
            kms::{
                DrmModeCreateBlob, DrmModeCrtc, DrmModeDestroyBlob, DrmModeFbCmd,
                DrmModeFbCmd2, DrmModeFbDirtyCmd, DrmModeGetBlob, DrmModeGetConnector, DrmModeGetEncoder,
                DrmModeAtomic, DrmModeGetPlane, DrmModeGetPlaneRes, DrmModeGetProperty,
                DrmModeGetResources, DrmModeObjectGetProps, DrmSetClientCap,
            },
        },
        kms::objects::KmsObjectId,
    };

    // Reference: <https://elixir.bootlin.com/linux/v6.17/source/include/uapi/drm/drm.h>
    pub(super) type Version                 = ioc!(DRM_IOCTL_VERSION,                   b'd', 0x00, InOutData<DrmVersion>);
    pub(super) type GetUnique               = ioc!(DRM_IOCTL_GET_UNIQUE,                b'd', 0x01, InOutData<DrmUnique>);
    pub(super) type GetMagic                = ioc!(DRM_IOCTL_GET_MAGIC,                 b'd', 0x02, OutData<DrmAuth>);
    pub(super) type GemClose                = ioc!(DRM_IOCTL_GEM_CLOSE,                 b'd', 0x09, InData<DrmGemClose>);
    pub(super) type GetCap                  = ioc!(DRM_IOCTL_GET_CAP,                   b'd', 0x0c, InOutData<DrmGetCap>);
    pub(super) type SetClientCap            = ioc!(DRM_IOCTL_SET_CLIENT_CAP,            b'd', 0x0d, InData<DrmSetClientCap>);
    pub(super) type AuthMagic               = ioc!(DRM_IOCTL_AUTH_MAGIC,                b'd', 0x11, InData<DrmAuth>);
    pub(super) type SetMaster               = ioc!(DRM_IOCTL_SET_MASTER,                b'd', 0x1e, NoData);
    pub(super) type DropMaster              = ioc!(DRM_IOCTL_DROP_MASTER,               b'd', 0x1f, NoData);
    pub(super) type PrimeHandleToFd         = ioc!(DRM_IOCTL_PRIME_HANDLE_TO_FD,        b'd', 0x2d, InOutData<DrmPrimeHandle>);
    pub(super) type PrimeFdToHandle         = ioc!(DRM_IOCTL_PRIME_FD_TO_HANDLE,        b'd', 0x2e, InOutData<DrmPrimeHandle>);
    pub(super) type ModeCreateDumb          = ioc!(DRM_IOCTL_MODE_CREATE_DUMB,          b'd', 0xb2, InOutData<DrmModeCreateDumb>);
    pub(super) type ModeMapDumb             = ioc!(DRM_IOCTL_MODE_MAP_DUMB,             b'd', 0xb3, InOutData<DrmModeMapDumb>);
    pub(super) type ModeDestroyDumb         = ioc!(DRM_IOCTL_MODE_DESTROY_DUMB,         b'd', 0xb4, InOutData<DrmModeDestroyDumb>);
    pub(super) type ModeGetResources        = ioc!(DRM_IOCTL_MODE_GETRESOURCES,         b'd', 0xa0, InOutData<DrmModeGetResources>);
    pub(super) type ModeGetCrtc             = ioc!(DRM_IOCTL_MODE_GETCRTC,              b'd', 0xa1, InOutData<DrmModeCrtc>);
    pub(super) type ModeSetCrtc             = ioc!(DRM_IOCTL_MODE_SETCRTC,              b'd', 0xa2, InOutData<DrmModeCrtc>);
    pub(super) type ModeGetEncoder          = ioc!(DRM_IOCTL_MODE_GETENCODER,           b'd', 0xa6, InOutData<DrmModeGetEncoder>);
    pub(super) type ModeGetConnector        = ioc!(DRM_IOCTL_MODE_GETCONNECTOR,         b'd', 0xa7, InOutData<DrmModeGetConnector>);
    pub(super) type ModeGetProperty         = ioc!(DRM_IOCTL_MODE_GETPROPERTY,          b'd', 0xaa, InOutData<DrmModeGetProperty>);
    pub(super) type ModeGetPropBlob         = ioc!(DRM_IOCTL_MODE_GETPROPBLOB,          b'd', 0xac, InOutData<DrmModeGetBlob>);
    pub(super) type ModeAddFb               = ioc!(DRM_IOCTL_MODE_ADDFB,                b'd', 0xae, InOutData<DrmModeFbCmd>);
    pub(super) type ModeAddFb2              = ioc!(DRM_IOCTL_MODE_ADDFB2,               b'd', 0xb8, InOutData<DrmModeFbCmd2>);
    pub(super) type ModeRmFb                = ioc!(DRM_IOCTL_MODE_RMFB,                 b'd', 0xaf, InOutData<KmsObjectId>);
    pub(super) type ModeDirtyFb             = ioc!(DRM_IOCTL_MODE_DIRTYFB,              b'd', 0xb1, InOutData<DrmModeFbDirtyCmd>);
    pub(super) type ModeGetPlaneResources   = ioc!(DRM_IOCTL_MODE_GETPLANERESOURCES,    b'd', 0xb5, InOutData<DrmModeGetPlaneRes>);
    pub(super) type ModeGetPlane            = ioc!(DRM_IOCTL_MODE_GETPLANE,             b'd', 0xb6, InOutData<DrmModeGetPlane>);
    pub(super) type ModeAtomic             = ioc!(DRM_IOCTL_MODE_ATOMIC,               b'd', 0xbc, InOutData<DrmModeAtomic>);
    pub(super) type ModeObjectGetProps      = ioc!(DRM_IOCTL_MODE_OBJ_GETPROPERTIES,    b'd', 0xb9, InOutData<DrmModeObjectGetProps>);
    pub(super) type ModeCreatePropBlob      = ioc!(DRM_IOCTL_MODE_CREATEPROPBLOB,       b'd', 0xbd, InOutData<DrmModeCreateBlob>);
    pub(super) type ModeDestroyPropBlob     = ioc!(DRM_IOCTL_MODE_DESTROYPROPBLOB,      b'd', 0xbe, InOutData<DrmModeDestroyBlob>);
    pub(super) type AmdgpuInfoCmd           = ioc!(DRM_IOCTL_AMDGPU_INFO,              b'd', 0x45, InData<AmdgpuInfo>);
    pub(super) type AmdgpuGemCreateCmd      = ioc!(DRM_IOCTL_AMDGPU_GEM_CREATE,       b'd', 0x40, InOutData<AmdgpuGemCreate>);
    pub(super) type AmdgpuGemMmapCmd        = ioc!(DRM_IOCTL_AMDGPU_GEM_MMAP,         b'd', 0x41, InOutData<AmdgpuGemMmap>);
    pub(super) type AmdgpuCtxCmd            = ioc!(DRM_IOCTL_AMDGPU_CTX,               b'd', 0x42, InOutData<AmdgpuCtx>);
    pub(super) type AmdgpuCsCmd             = ioc!(DRM_IOCTL_AMDGPU_CS,                b'd', 0x44, InOutData<AmdgpuCs>);
    pub(super) type AmdgpuWaitCsCmd         = ioc!(DRM_IOCTL_AMDGPU_WAIT_CS,           b'd', 0x49, InOutData<AmdgpuWaitCs>);
}
