// SPDX-License-Identifier: MPL-2.0

use alloc::{boxed::Box, string::String, sync::Arc};
use core::{
    any::Any,
    sync::atomic::{AtomicUsize, Ordering},
};

use aster_core::{
    current,
    events::IoEvents,
    fs::{
        file::{
            AccessMode, FileCommon, FileLike, Mappable, MappableObject, MappedObject,
            PerOpenFileOps, SeekFrom, StatusFlags,
        },
        vfs::{inode::FileOps, path::Path},
    },
    prelude::*,
    process::{signal::{PollHandle, Pollable}},
    util::ioctl::RawIoctl,
    vm::vmar::{FileMmapRequest, MapHandle},
};
use ostd::mm::{PAGE_SIZE, VmReader, VmWriter};

use crate::gem::object::DrmGemObject;

/// A minimal dma-buf file wrapping a GEM object.
///
/// This represents an exported GEM buffer as a file descriptor. It is created
/// by `DRM_IOCTL_PRIME_HANDLE_TO_FD` and can be imported back via
/// `DRM_IOCTL_PRIME_FD_TO_HANDLE`.
pub(crate) struct DmaBufFile {
    gem_object: Arc<DrmGemObject>,
    offset: AtomicUsize,
    common: FileCommon,
}

impl DmaBufFile {
    pub(crate) fn new(gem_object: Arc<DrmGemObject>) -> Self {
        let pseudo_path = aster_core::fs::AnonInodeFs::new_path(|_| {
            String::from("anon_inode:dmabuf")
        });
        Self {
            gem_object,
            offset: AtomicUsize::new(0),
            common: FileCommon::new(pseudo_path, AccessMode::O_RDWR, StatusFlags::empty()),
        }
    }

    pub(crate) fn gem_object(&self) -> Arc<DrmGemObject> {
        Arc::clone(&self.gem_object)
    }
}

impl PerOpenFileOps for DmaBufFile {
    fn check_seekable(&self) -> Result<()> {
        Ok(())
    }

    fn is_offset_aware(&self) -> bool {
        true
    }

    fn seek_end(&self) -> Result<Option<usize>> {
        Ok(Some(self.gem_object.size()))
    }

    fn mappable(&self, request: FileMmapRequest) -> Result<MappableObject<'_>> {
        if !request.is_shared() {
            return Err(errno!(EINVAL, "private dma-buf mappings are not supported"));
        }
        Ok(MappableObject::Device(self as &dyn Mappable))
    }

    fn ioctl(&self, _path: &Path, _raw_ioctl: RawIoctl) -> Result<i32> {
        Err(errno!(ENOTTY, "dma-buf ioctl is not supported"))
    }
}

impl Mappable for DmaBufFile {
    fn map(&self, offset: usize, handle: MapHandle) -> Result<Box<dyn MappedObject>> {
        let size = handle.size();
        debug_assert!(offset.is_multiple_of(PAGE_SIZE));
        debug_assert!(size.is_multiple_of(PAGE_SIZE));
        self.gem_object.create_mapped_object(offset, size)
    }
}

impl FileOps for DmaBufFile {
    fn read_at(
        &self,
        _offset: usize,
        _writer: &mut VmWriter,
        _status_flags: StatusFlags,
    ) -> Result<usize> {
        Err(errno!(EINVAL, "reading from a dma-buf is not supported"))
    }

    fn write_at(
        &self,
        _offset: usize,
        _reader: &mut VmReader,
        _status_flags: StatusFlags,
    ) -> Result<usize> {
        Err(errno!(EINVAL, "writing to a dma-buf is not supported"))
    }
}

impl FileLike for DmaBufFile {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn common(&self) -> &FileCommon {
        &self.common
    }

    fn seek(&self, seek_from: SeekFrom) -> Result<usize> {
        let end = self.gem_object.size();
        let current = self.offset.load(Ordering::Relaxed);
        let new_offset = match seek_from {
            SeekFrom::Start(offset) => offset.cast_signed(),
            SeekFrom::End(diff) => end.cast_signed().wrapping_add(diff),
            SeekFrom::Current(diff) => current.cast_signed().wrapping_add(diff),
        };
        if new_offset < 0 {
            return Err(errno!(EINVAL, "the dma-buf offset cannot be negative"));
        }
        let new_offset = new_offset as usize;
        self.offset.store(new_offset, Ordering::Relaxed);
        Ok(new_offset)
    }

    fn mappable(&self, request: FileMmapRequest) -> Result<MappableObject<'_>> {
        if !request.is_shared() {
            return Err(errno!(EINVAL, "private dma-buf mappings are not supported"));
        }
        Ok(MappableObject::Device(self as &dyn Mappable))
    }

    fn dump_proc_fdinfo(self: Arc<Self>, fd_flags: aster_core::fs::file::file_table::FdFlags) -> Box<dyn core::fmt::Display> {
        struct FdInfo {
            fd_flags: aster_core::fs::file::file_table::FdFlags,
        }
        impl core::fmt::Display for FdInfo {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                writeln!(f, "pos:\t0")?;
                writeln!(f, "flags:\t0{:o}", 0)?;
                Ok(())
            }
        }
        Box::new(FdInfo { fd_flags })
    }
}

impl Pollable for DmaBufFile {
    fn poll(&self, mask: IoEvents, _poller: Option<&mut PollHandle>) -> IoEvents {
        let events = IoEvents::IN | IoEvents::OUT;
        events & mask
    }
}

impl Drop for DmaBufFile {
    fn drop(&mut self) {
        // Release the GEM object reference.
    }
}
