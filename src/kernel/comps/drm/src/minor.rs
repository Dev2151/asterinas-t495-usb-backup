// SPDX-License-Identifier: MPL-2.0

use alloc::{
    boxed::Box,
    collections::BTreeMap,
    format,
    sync::{Arc, Weak},
};

use aster_core::{
    device::{Device, DeviceType},
    fs::{
        devtmpfs::DevtmpfsNodeMeta,
        file::{MappedObject, PerOpenFileOps},
    },
    prelude::*,
};
use aster_device::{
    bus::{self, Bus, BusDevice},
    class::{self, Class, ClassDevice, ClassHandle},
    common::{AnyDevice, Attr, DevNode, DevNum, SysStr},
    uevent::UeventVars,
};
use device_id::{DeviceId, MajorId, MinorId};
use ostd::sync::Mutex;
use spin::Once;

use crate::{
    device::{DrmDevice, DrmMaster, RegisteredDrmDevice},
    file::DrmFile,
    gem::object::DrmGemObject,
};

const DRM_MAJOR_ID: u16 = 226;
const PRIMARY_MINOR_BASE: u32 = 0;
const RENDER_MINOR_BASE: u32 = 128;

/// Represents a DRM minor node exposed to userspace.
///
/// A `DrmMinor` corresponds to a single character device registered under
/// `/dev/dri/` (such as `/dev/dri/cardX` or `/dev/dri/renderDX`). It does not
/// own hardware state by itself; instead, it provides a userspace-facing
/// access point with a specific permission and usage model.
///
/// Multiple `DrmMinor` instances may reference the same underlying
/// `DrmDevice`, sharing the same driver instance and global device state.
/// The semantic differences between minors (e.g. authentication requirements,
/// ioctl visibility, access restrictions) are expressed via `type_` and
/// enforced by the minor and ioctl layers.
#[derive(Debug)]
pub(super) struct DrmMinor {
    type_: DrmMinorType,
    registered_device: Arc<RegisteredDrmDevice>,
    weak_self: Weak<Self>,
}

impl DrmMinor {
    pub(super) fn new(
        registered_device: Arc<RegisteredDrmDevice>,
        type_: DrmMinorType,
    ) -> Arc<Self> {
        Arc::new_cyclic(move |weak_ref| Self {
            type_,
            registered_device,
            weak_self: weak_ref.clone(),
        })
    }

    pub(super) fn type_(&self) -> DrmMinorType {
        self.type_
    }

    pub(super) fn device(&self) -> &Arc<dyn DrmDevice> {
        self.registered_device.device()
    }

    /// Opens a client through this minor and returns its master context, if applicable.
    pub(super) fn open_client(&self, client_id: u64) -> Option<Arc<DrmMaster>> {
        match self.type_ {
            DrmMinorType::Primary => Some(self.registered_device.open_primary_client(client_id)),
            _ => None,
        }
    }

    pub(super) fn is_client_master(&self, client_id: u64) -> bool {
        match self.type_ {
            DrmMinorType::Primary => self.registered_device.is_client_master(client_id),
            _ => false,
        }
    }

    pub(super) fn authenticate_magic(&self, client_id: u64, magic: u32) -> Result<()> {
        self.check_primary()?;
        self.registered_device.authenticate_magic(client_id, magic)
    }

    pub(super) fn set_master(
        &self,
        client_id: u64,
        retained_master: Option<&Arc<DrmMaster>>,
    ) -> Result<Arc<DrmMaster>> {
        self.check_primary()?;
        self.registered_device
            .set_master(client_id, retained_master)
    }

    pub(super) fn drop_master(&self, client_id: u64) -> Result<()> {
        self.check_primary()?;
        self.registered_device.drop_master(client_id)
    }

    fn check_primary(&self) -> Result<()> {
        if !matches!(self.type_, DrmMinorType::Primary) {
            return Err(errno!(EACCES, "the DRM operation requires a primary node"));
        }

        Ok(())
    }

    pub(super) fn gem_mmap_offset(&self, object: &Arc<DrmGemObject>) -> Result<u64> {
        self.registered_device.gem_mmap_offset(object)
    }

    pub(super) fn create_gem_mapped_object(
        &self,
        client_id: u64,
        offset: usize,
        size: usize,
    ) -> Result<Box<dyn MappedObject>> {
        self.registered_device
            .create_gem_mapped_object(client_id, offset, size)
    }
}

impl DrmMinor {
    pub(super) fn device_id(&self) -> DeviceId {
        let index = self.registered_device.index();
        let minor_id = match self.type_ {
            DrmMinorType::Primary => PRIMARY_MINOR_BASE + index,
            DrmMinorType::Render => RENDER_MINOR_BASE + index,
        };
        DeviceId::new(MajorId::new(DRM_MAJOR_ID), MinorId::new(minor_id))
    }

    pub(super) fn node_name(&self) -> alloc::string::String {
        let index = self.registered_device.index();
        match self.type_ {
            DrmMinorType::Primary => format!("card{}", index),
            DrmMinorType::Render => format!("renderD{}", index + RENDER_MINOR_BASE),
        }
    }
}

impl Device for DrmMinor {
    fn id(&self) -> DeviceId {
        self.device_id()
    }

    fn type_(&self) -> DeviceType {
        DeviceType::Char
    }

    fn devtmpfs_meta(&self) -> Option<DevtmpfsNodeMeta> {
        // The device model creates the `/dev` node when the class device is added.
        None
    }

    fn open(&self) -> Result<Box<dyn PerOpenFileOps>> {
        let drm_minor = self.weak_self.upgrade().unwrap();
        Ok(Box::new(DrmFile::new(drm_minor)))
    }
}


/// A minimal bus for DRM parent devices. libdrm treats devices on `/sys/bus/faux`
/// as valid DRM devices without requiring PCI or platform firmware data.
struct FauxBus;

impl Bus for FauxBus {
    const NAME: &'static str = "faux";
    type Device = ();
    type MatchData = ();

    fn matches(&self, _dev: &Self::Device, _data: &Self::MatchData) -> bool {
        false
    }

    fn dev_attrs(&self) -> &'static [Attr<BusDevice<Self>>] {
        &[]
    }

    fn append_uevent_vars(
        &self,
        _dev: &BusDevice<Self>,
        _vars: &mut UeventVars,
    ) -> aster_device::common::Result<()> {
        Ok(())
    }
}

static FAUX_BUS: Once<Arc<bus::BusHandle<FauxBus>>> = Once::new();

fn faux_bus() -> Result<Arc<bus::BusHandle<FauxBus>>> {
    if let Some(bus) = FAUX_BUS.get() {
        return Ok(bus.clone());
    }
    let bus = bus::register(FauxBus)
        .map_err(|_| errno!(EIO, "failed to register the DRM faux bus"))?;
    let _ = FAUX_BUS.call_once(|| bus.clone());
    Ok(FAUX_BUS.get().unwrap().clone())
}

/// The DRM device class exposed under `/sys/class/drm`.
pub(super) struct DrmClass;

impl Class for DrmClass {
    const NAME: &'static str = "drm";
    type Device = Arc<DrmMinor>;

    fn devnode(&self, dev: &ClassDevice<Self>) -> Option<DevNode> {
        let minor = dev.payload();
        let path = format!("dri/{}", minor.node_name());
        Some(DevNode {
            path: Some(SysStr::from(path)),
            mode: Some(0o660),
        })
    }

    fn dev_attrs(&self) -> &'static [Attr<ClassDevice<Self>>] {
        &[]
    }

    fn append_uevent_vars(
        &self,
        _dev: &ClassDevice<Self>,
        vars: &mut UeventVars,
    ) -> aster_device::common::Result<()> {
        vars.add("DEVTYPE", "drm_minor")?;
        Ok(())
    }
}

/// The class device wrapper registered in the char-device number registry.
pub(super) struct DrmClassDevice {
    class_device: Arc<ClassDevice<DrmClass>>,
}

impl DrmClassDevice {
    pub(super) fn new(minor: Arc<DrmMinor>) -> Result<Arc<Self>> {
        let class = DRM_CLASS.get().ok_or(Errno::ENODEV)?;
        let name = minor.node_name();
        let devnum = DevNum::char(minor.device_id());
        // libdrm's drmNodeIsDRM() checks `/sys/dev/char/<maj>:<min>/device/drm`
        // and drmGetDevice2() reads `<device>/subsystem`. Give each DRM class
        // device a parent on a tiny `faux` bus so both are present.
        let faux_bus = faux_bus()?;
        // The primary and render nodes of one DRM device must share the same
        // parent so that libdrm folds them into a single drmDevice.
        let parent_index = minor.registered_device.index();
        let parent_device = {
            static DRM_PARENTS: Once<Mutex<BTreeMap<u32, Arc<dyn AnyDevice>>>> = Once::new();
            let parents = DRM_PARENTS.call_once(|| Mutex::new(BTreeMap::new()));
            let mut parents = parents.lock();
            if let Some(parent) = parents.get(&parent_index) {
                parent.clone()
            } else {
                let parent = BusDevice::builder(&faux_bus, format!("drm-{parent_index}"), ()).build();
                aster_device::add_device(&parent)
                    .map_err(|_| errno!(EIO, "failed to register the DRM parent device"))?;
                let parent: Arc<dyn AnyDevice> = parent;
                parents.insert(parent_index, parent.clone());
                parent
            }
        };
        let class_device = ClassDevice::builder(class, name, minor)
            .parent(parent_device)
            .devnum(devnum)
            .build();
        aster_device::add_device(&class_device)
            .map_err(|_| errno!(EIO, "failed to register the DRM class device"))?;
        Ok(Arc::new(Self { class_device }))
    }

    pub(super) fn class_device(&self) -> &Arc<ClassDevice<DrmClass>> {
        &self.class_device
    }
}

impl Device for DrmClassDevice {
    fn id(&self) -> DeviceId {
        self.class_device.payload().device_id()
    }

    fn type_(&self) -> DeviceType {
        DeviceType::Char
    }

    fn devtmpfs_meta(&self) -> Option<DevtmpfsNodeMeta> {
        None
    }

    fn open(&self) -> Result<Box<dyn PerOpenFileOps>> {
        let minor = self.class_device.payload().clone();
        Device::open(minor.as_ref())
    }
}

static DRM_CLASS: Once<Arc<ClassHandle<DrmClass>>> = Once::new();

pub(super) fn init_class() -> Result<Arc<ClassHandle<DrmClass>>> {
    if let Some(class) = DRM_CLASS.get() {
        return Ok(class.clone());
    }
    let class = class::register(DrmClass)?;
    DRM_CLASS.call_once(|| class.clone());
    Ok(class)
}

/// The userspace-facing role of a DRM device node.
///
/// Primary nodes provide display-management and authenticated legacy
/// operations, while render nodes provide unprivileged rendering access.
#[derive(Clone, Copy, Debug)]
pub(super) enum DrmMinorType {
    Primary,
    Render,
}
