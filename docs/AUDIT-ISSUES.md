# Audit of USB drive ASTERINAS

Date: 2026-12-17
Scope: read-only code audit of the files on this USB drive.
No file on the drive was executed.

## Malware statement

No malware indicators were found. No autorun files, no Windows executables,
scripts or shortcuts were found at the drive root. ELF binaries exist only
inside the Linux guest root filesystem, the ISO and the chroot tar.

## Summary

The drive holds an Asterinas OS (Rust kernel) project for a ThinkPad T495
with an AMD Picasso GPU. The main risk to a computer comes from these points:

1. The kernel source tree does not compile.
2. The AMDGPU ioctl code is a stub that returns false success.
3. The memory allocator allows double free.
4. The image extract script can write outside its target folder.
5. A plaintext sudo password is in `HANDOFF.md`.

## Issues, worst first

### 1. CRITICAL: Kernel source does not compile

The AMDGPU handler file does not match the new ABI definitions.

- `asterinas-laptop/kernel/comps/drm/src/ioctl/amdgpu.rs:9-10` imports
  `AMDGPU_INFO_VIS_VRAM` and `AmdgpuVersion`. Neither name exists in
  `amdgpu/ioctl.rs`.
- `ioctl/amdgpu.rs:33-48` uses `args.value.raw`, which does not exist.
  `AmdgpuInfo` has the fields `return_pointer`, `return_size`, `query`,
  `query_data`.
- `ioctl/amdgpu.rs:61-66` uses `args.alloc_size` and `args.bo_handle`.
  `AmdgpuGemCreate` only has `data: [u64; 4]`.
- `ioctl/amdgpu.rs:79-82` uses `args.offset` and `args.handle`.
  `AmdgpuGemMmap` only has `data: u64`.
- `ioctl/amdgpu.rs:92-99` uses `args.handle` and `args.ctx_handle`.
  `AmdgpuCtx` has `ctx_id`; `AmdgpuCs` has `ctx_id`.

`HANDOFF.md` section 2 also says the tree does not build after this edit.

Also, the comment at `amdgpu/ioctl.rs:62-66` says the struct has a 24-byte
header plus a 16-byte union. The struct is 32 bytes total (16-byte header
plus 16-byte union).

### 2. HIGH: AMDGPU ioctl handlers return wrong or fake results

File: `asterinas-laptop/kernel/comps/drm/src/ioctl/amdgpu.rs`

- `drm_amdgpu_info` (lines 26-55) writes results back into the ioctl argument,
  not to the user pointer in `return_pointer`. It returns zeros for almost
  every query.
- `drm_amdgpu_ctx` (lines 86-94) ignores the operation (`ALLOC_CTX`,
  `FREE_CTX`, `QUERY_STATE`) and always returns handle `1`.
- `drm_amdgpu_cs` (lines 96-104) returns success but submits nothing. The
  comment on line 102 says it is a no-op.
- `drm_amdgpu_wait_cs` (lines 106-110) always returns success without waiting.
- `drm_amdgpu_gem_create` (lines 57-84) ignores the requested domains, flags
  and alignment. It always creates a shmem object.

A client can get "success" while no GPU work happens. This hides real errors.

### 3. HIGH: Memory allocator allows double free and overlap

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/memory.rs:92-111`

`RangeAllocator::dealloc` inserts the freed range without a check that the
range was allocated. It also does not check that the range does not overlap
an existing free range. A double free or an overlap can make the same range
be handed out twice by `alloc`.

There is no test for double free or overlapping free in `mod.rs`.

### 4. HIGH: Image extract script can write outside the target folder

File: `asterinas-image-base/extract.py`

- Line 107 calls `tf.extract(m, ROOTFS, filter="fully_trusted")`. This turns
  off Python's path safety checks.
- Lines 86, 96 and 107 build paths with `os.path.join(ROOTFS, ...)` from
  archive member names. There is no check for `..` or absolute paths.
- Lines 89-103 delete files using paths from member names. A crafted layer
  can delete files outside `ROOTFS`.

The archive comes from Docker Hub (`asterinas/dev`). This is less risky than
an unknown source, but the script must not be run as root.

### 5. HIGH: Plaintext sudo password in the handoff file

File: `HANDOFF.md:237, 258, 259, 271`

The commands contain `sudo ...`. The file shows the root
password in clear text. Anyone who has the USB drive can read it. The same
password may be used on the original host.

### 6. MEDIUM: Driver docs claim VRAM mapping that the code does not do

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/mod.rs:3-8`

The module doc says the driver "maps its BAR5 MMIO and BAR0 VRAM apertures".
The code only reads the BAR0 size (`mod.rs:107-115`). It never maps BAR0.
All buffers use shmem. `HANDOFF.md` correctly says the driver is a scaffold,
so the code comment is wrong.

### 7. MEDIUM: Unchecked offset math in the framebuffer flush

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/mod.rs:247-255`

`framebuffer_offset + (source_y + row_index) * source_pitch + source_x_bytes`
uses unchecked `usize` arithmetic. The code checks the rectangle against the
framebuffer size, but it does not check `pitch` or `offset`. A bad pitch or
offset can overflow or read outside the buffer in release builds.

### 8. MEDIUM: Fake firmware file names and weak header check

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/firmware.rs`

- Lines 37-42 use names like `raven2_smu.bin`, `raven2_gfx.bin`. The real
  files on this drive are `picasso_*.bin.zst` and `raven2_*.bin.zst` under
  `firmware/amdgpu/`.
- Line 68 defines the "AMD header" magic as `01 00 00 00`. `has_amd_header`
  (lines 84-86) only checks those 4 bytes. Almost any file passes.
- `load_firmware` (lines 97-104) is not connected to the kernel VFS.

### 9. MEDIUM: Hyprland verify script prints PASS without checking

File: `asterinas-laptop/scripts/verify_hyprland.py`

- `guest_exec` (lines 43-46) always returns `None`. It runs nothing.
- The list of checks (lines 59-63) is only printed. The commands are never
  run.
- Line 70 prints `PASS: Hyprland verification prerequisites checked` when the
  QMP connection works.

The result does not prove that Hyprland can run.

### 10. MEDIUM: Bare-metal UEFI image script cannot boot

File: `asterinas-laptop/scripts/build_baremetal_uefi.sh:31`

The script copies the kernel file directly to `EFI/BOOT/BOOTX64.EFI`. UEFI
needs a PE/COFF boot loader. The script has no boot loader, although the
header comment says it does. The `cp` also hides errors with `|| true`. The
script does not clean up the loop device or mount on failure.

### 11. MEDIUM: VFIO launcher script is stale and wrong

File: `asterinas-laptop/scripts/launch_vfio.sh`

- Line 7 uses GPU address `0000:05:00.0`. The real GPU is `0000:06:00.0`
  (`host-info.txt`).
- It does not load the `vfio-pci` module.
- The comment says it launches QEMU, but it only writes QEMU arguments to
  `/tmp/vfio_args.txt` (line 22).
- It was never tested (`HANDOFF.md` section 8).

### 12. LOW: Shell `cd` does not set `OLDPWD`

File: `asterinas-laptop/userland-rust/crates/aster-sh/src/main.rs:167-171`

After `cd`, the code gets the current directory into `old` and discards it
with `let _ = old;`. The shell never sets `OLDPWD`, so `cd -` does not work.

Also, `run_builtin` lines 214-218 has a dead branch: both `if` and `else`
return `None`.

### 13. LOW: DRM ioctl debug log on every call

File: `asterinas-laptop/kernel/comps/drm/src/ioctl/mod.rs:16`

`ostd::info!` runs for every DRM ioctl. A graphics client makes many calls.
This floods the kernel log. The test logs on the drive show it.

### 14. LOW: Dead memory accounting in `create_dumb`

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/mod.rs:318-327`

`create_dumb` allocates VRAM or GTT, then frees it in the same block. The
accounting has no effect. The object always uses shmem.

### 15. LOW: Unit tests lock in fake firmware names

File: `asterinas-laptop/kernel/comps/drm/src/amdgpu/mod.rs:457, 465`

The ktests assert names like `raven2_gfx.bin` and `raven2_smu.bin`. These
names do not match the real firmware files. The tests will block a correct
fix.

### 16. LOW: Missing tests for new logic

- No tests for the AMDGPU ioctl handlers (`ioctl/amdgpu.rs`).
- No test for `RangeAllocator` double free or overlap.
- No test for `extract.py` path handling.
- No test for the shell `cd` builtin.

### 17. LOW: Guest network services use insecure settings

Files: `asterinas-laptop/target/usb-root/etc/nginx.conf`,
`redis.conf`, `aster-init.sh`

- nginx listens on `10.0.2.15:8080` with directory listing on.
- redis listens on `10.0.2.15:6379` with `protected-mode no`.

This is guest-only and tied to the QEMU address, so the risk is low.

### 18. LOW: Unchecked page addition in mmap offset code

File: `asterinas-laptop/kernel/comps/drm/src/gem/mmap_offset.rs:105`

`let end_page = start_page + page_count;` can overflow in release builds.
The range check at lines 118-119 only catches it when the wrapped value is
larger. Use `checked_add`.

### 19. LOW: Duplicate and hardcoded scripts

- `asterinas-laptop/test/run_hypr12.sh` to `run_hypr20.sh` repeat the same
  test. `tools/qemu_arch_test.sh` and `qemu_arch_test2.sh` also repeat.
- `asterinas-image-base/devsh.sh` hardcodes `/home/hj` paths and sets
  `NIX_CONFIG` with `sandbox = false` (line 35).
- `extract.py` hardcodes `/home/hj/Downloads/...` paths.

These files only work on the original host machine.

## What was not checked

- The contents of binary files: ISO beyond its SHA-256 hash, the 6.12 GB
  `build-env-rootfs.tar`, `initramfs-hyprusb.cpio.gz`, `arch-disk.img`,
  firmware `.bin.zst` files, and ELF files inside the guest rootfs.
- Full upstream Asterinas source (about 1375 `.rs` files). Only a search for
  secrets and keys was done.
- Git objects and history.
- No build or test was run on the drive.

## What was checked

- ISO SHA-256 matches `HANDOFF.md` and `host-info.txt`:
  `5115069913ebb79dec7c6bdfc8754fb7283a171ab39cc6101b92a35bbd6fb709`.
- Drive is one NTFS partition labeled `ASTERINAS`, 15.66 GB, about 18195 files.
- No secrets or API keys were found, besides the sudo password above.
