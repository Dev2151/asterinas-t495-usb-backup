// SPDX-License-Identifier: MPL-2.0

//! `rseq` system call.
//!
//! Restartable sequences are not implemented. We return `ENOSYS` so that
//! userland (e.g. glibc) falls back to its non-rseq code path. The call is
//! registered explicitly so that it does not spam "Unimplemented syscall"
//! warnings.

use super::SyscallReturn;
use crate::prelude::*;

pub fn sys_rseq(
    _rseq: usize,
    _rseq_len: u32,
    _flags: i32,
    _sig: u32,
    _ctx: &Context,
) -> Result<SyscallReturn> {
    Err(errno!(ENOSYS, "rseq is not supported"))
}
