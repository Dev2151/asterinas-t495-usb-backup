// SPDX-License-Identifier: MPL-2.0

//! AMD GPU firmware metadata and loading support.
//!
//! Firmware files live under `/lib/firmware/amdgpu/`. The loader separates the
//! path construction and image validation from the backing filesystem so tests
//! can run without a mounted root filesystem.

use alloc::{format, string::String, vec::Vec};

use aster_core::prelude::*;

/// Directory holding AMD GPU firmware images.
pub const AMDGPU_FIRMWARE_DIR: &str = "/lib/firmware/amdgpu";

/// Firmware blobs needed to bring up a Vega/Picasso (Raven 2) GPU.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FirmwareKind {
    /// System management unit microcode.
    Smu,
    /// Power-play table.
    Pptable,
    /// Graphics core microcode.
    Gfx,
    /// SDMA engine microcode.
    Sdma,
    /// Video decode engine microcode.
    Vcn,
    /// Display core microcode.
    Dmcub,
}

impl FirmwareKind {
    /// Returns the file name used under `/lib/firmware/amdgpu/` for this GPU.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Smu => "raven2_smu.bin",
            Self::Pptable => "raven2_pptable.bin",
            Self::Gfx => "raven2_gfx.bin",
            Self::Sdma => "raven2_sdma.bin",
            Self::Vcn => "raven2_vcn.bin",
            Self::Dmcub => "raven2_dmcub.bin",
        }
    }

    /// Returns the full path of this firmware file.
    pub fn path(self) -> String {
        format!("{AMDGPU_FIRMWARE_DIR}/{}", self.file_name())
    }
}

/// The standard AMD firmware header prefix.
const AMDGPU_FIRMWARE_MAGIC: &[u8; 4] = b"\x01\x00\x00\x00";

/// A loaded firmware image.
#[derive(Clone, Debug)]
pub struct FirmwareImage {
    kind: FirmwareKind,
    data: Vec<u8>,
}

impl FirmwareImage {
    /// Creates an image from raw bytes.
    pub fn new(kind: FirmwareKind, data: Vec<u8>) -> Result<Self> {
        if data.is_empty() {
            return Err(errno!(EINVAL, "the firmware image is empty"));
        }
        Ok(Self { kind, data })
    }

    pub fn kind(&self) -> FirmwareKind {
        self.kind
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Returns whether the image has an AMD firmware header prefix.
    pub fn has_amd_header(&self) -> bool {
        self.data.starts_with(AMDGPU_FIRMWARE_MAGIC)
    }
}

/// Loads a firmware image from `/lib/firmware/amdgpu/<name>`.
///
/// The caller supplies a read function so the loader can be exercised in unit
/// tests and wired to the kernel VFS once the root filesystem is mounted.
pub fn load_firmware(
    kind: FirmwareKind,
    read_path: impl FnOnce(&str) -> Result<Vec<u8>>,
) -> Result<FirmwareImage> {
    let path = kind.path();
    let data = read_path(&path)?;
    FirmwareImage::new(kind, data)
}

/// Lists all firmware files required for a Raven 2 (Picasso) GPU.
pub const RAVEN2_FIRMWARE: [FirmwareKind; 6] = [
    FirmwareKind::Smu,
    FirmwareKind::Pptable,
    FirmwareKind::Gfx,
    FirmwareKind::Sdma,
    FirmwareKind::Vcn,
    FirmwareKind::Dmcub,
];
