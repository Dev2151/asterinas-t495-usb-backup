# Asterinas ThinkPad T495 / Hyprland Handoff

Last updated: 2026-12-17

This document explains the current state of the project, what was done, what is
verified, what is unfinished, and how the next person can continue.

## 1. Short status

| Item | Status |
| --- | --- |
| Target laptop GPU | AMD Picasso `1002:15d8`, PCI `0000:06:00.0` |
| UEFI boot of Asterinas | Works in QEMU UEFI |
| Visible Hyprland desktop | Works in QEMU with software rendering |
| Software renderer | Mesa `kms_swrast` + `softpipe` |
| Real AMD GPU acceleration | Not implemented and not tested on hardware |
| AMD GPU passthrough | Not enabled or tested |
| Final ISO | Verified in QEMU UEFI |
| Current source tree | Has an unfinished AMDGPU ABI edit; do not rebuild until fixed |

The working ISO is:

- File: `asterinas-t495-usb.iso`
- Size: 464 MB
- SHA-256: `5115069913ebb79dec7c6bdfc8754fb7283a171ab39cc6101b92a35bbd6fb709`
- Verified screenshot: `asterinas-laptop/target/shots/hyprland-software.png`
- Screenshot result: dark Hyprland desktop (`#111111`) with a mouse cursor.
- Boot log proof: `=== hyprland alive (pid 25) ===`
- Renderer in log: `softpipe`

The screenshot was produced from QEMU UEFI using QEMU `screendump`, then viewed.

## 2. Important warning about the current source tree

The prebuilt ISO at the USB root is the verified working image.

The source tree has a newer, unfinished edit made while correcting the AMDGPU
Linux interface. Do not assume the source builds right now.

The unfinished edit is:

- `kernel/comps/drm/src/amdgpu/ioctl.rs` was rewritten with Linux-compatible
  AMDGPU structures and command numbers.
- `kernel/comps/drm/src/ioctl/mod.rs` now uses the corrected AMDGPU command
  numbers and input/output data types.
- `kernel/comps/drm/src/ioctl/amdgpu.rs` is still the old stub handler and
  still references old field names such as `args.value.raw`.
- `kernel/comps/drm/src/amdgpu/firmware.rs` still has fake firmware filenames.
- The ktests in `kernel/comps/drm/src/amdgpu/mod.rs` still mention old fake
  firmware names such as `FirmwareKind::Smu` and `FirmwareKind::Gfx`.
- No compile or ISO rebuild was done after this edit.

First task for the next person: finish connecting the handlers to the new
structures, update firmware metadata/tests, then run the build command below.

## 3. What was done

### 3.1 Upstream baseline

- Repository: `https://github.com/asterinas/asterinas.git`
- Branch: `feat/laptop-minimal-amdgpu`
- Commit: `d2b774c` (`Fix the LoongArch kernel load address for QEMU initrd boot`, author `QcN3ep`)
- The clone is shallow. Older upstream contributors are not in local git history.
- All laptop-specific changes are uncommitted in the working tree.

Working tree size at handoff time:
- 97 modified tracked files
- 266 deleted tracked files
- 87 untracked files

Most of the untracked files are test scripts, logs, screenshots, generated
initramfs files, and the new AMDGPU source files.

### 3.2 Earlier workspace work (not all done in the last session)

These changes were already present or were made by earlier work sessions:

- Added an x86 FSGSBASE fallback in OSTD so Asterinas can boot under QEMU/UEFI
  when the CPU does not enable FSGSBASE or when the instruction path fails.
  - Files include `ostd/src/arch/x86/cpu/context/mod.rs`,
    `ostd/src/arch/x86/cpu/local.rs`, and `ostd/src/arch/x86/mod.rs`.
- Added DRM userspace plumbing:
  - ioctl handling in `kernel/comps/drm/src/ioctl/`
  - KMS modeset, plane, display mode, and pixel format changes
  - minor device handling in `kernel/comps/drm/src/minor.rs`
  - DRM file/device changes in `file.rs`, `device.rs`, and `lib.rs`
- Added boot framebuffer display support through `simpledrm`:
  - `kernel/comps/simpledrm/src/lib.rs`
  - `kernel/core/comps/framebuffer/src/framebuffer.rs`
- Added the Arch compatibility userspace, init script, and Hyprland run loop.
- Added many test scripts, boot logs, QMP helpers, and debug images under
  `test/`, `tools/`, and the project root.
- Trimmed unsupported code to reduce the kernel:
  - removed ARM, LoongArch, and RISC-V architecture code
  - removed Intel TDX support
  - removed `mlsdisk`
  - removed several virtio device drivers
  - reduced Cargo, Makefile, and OSDK configuration
- Added the initial AMDGPU scaffold under `kernel/comps/drm/src/amdgpu/`.

### 3.3 Last session work

- Diagnosed the black-screen bug in the VM.
  - `modetest -M simpledrm -s 19@15:1024x768` drew a test pattern.
  - QEMU screenshot showed the pattern, proving the simpledrm display path worked.
  - Hyprland with `llvmpipe` hung after `Supported context extensions` and
    produced a black screen.
  - Hyprland with `GALLIUM_DRIVER=softpipe` rendered the desktop.
- Updated `target/usb-root/etc/aster-init.sh` to use:
  - `MESA_LOADER_DRIVER_OVERRIDE=kms_swrast`
  - `GALLIUM_DRIVER=softpipe`
  - a minimal Hyprland config with animations, blur, shadows, logo, and splash
    disabled.
- Rebuilt the final ISO and verified it in QEMU UEFI.
- Captured and inspected the working screenshot.
- Checked host passthrough state:
  - AMD IOMMU is active (`/sys/class/iommu/ivhd0` exists).
  - GPU `0000:06:00.0` is alone in IOMMU group 15.
  - Host Xorg is actively using the GPU.
  - Live unbinding would remove the host display and likely kill the active
    desktop session.
- Started the AMDGPU UAPI correction described in section 2.
- Formatted the USB drive and wrote this handoff.

## 4. AMDGPU code today

The AMDGPU code is a scaffold, not an accelerated driver.

### `kernel/comps/drm/src/amdgpu/mod.rs`

- Matches only AMD vendor `0x1002` and device `0x15d8`.
- Acquires BAR5 (MMIO) and BAR resources.
- Sets up memory and ring bookkeeping.
- Registers a DRM device.
- Falls back to KMS on the boot framebuffer.
- Reports `DrmFeatures::empty()`.
- Does not load firmware, start PSP/SMU/SDMA/GFX/RLC, program rings, submit
  PM4 packets, or provide a render node.

### `memory.rs`

- Simple first-fit range allocator for VRAM and GTT metadata.
- Not connected to real GPU page tables or VRAM/GTT hardware.

### `ring.rs`

- GFX and SDMA ring bookkeeping only.
- No ring is initialized in real GPU memory and no commands are submitted.

### `regs.rs`

- MMIO access helper and register constants.
- Not enough for full hardware bring-up.

### `firmware.rs`

- Still uses fake names such as `raven2_smu.bin`, `raven2_gfx.bin`, etc.
- Real host firmware is in `/lib/firmware/amdgpu/` and is compressed with
  zstd (`.bin.zst`).
- The actual files for this APU include:
  - `picasso_asd.bin.zst`, `picasso_ce.bin.zst`, `picasso_gpu_info.bin.zst`,
    `picasso_ip_discovery.bin.zst`, `picasso_me.bin.zst`,
    `picasso_mec2.bin.zst`, `picasso_mec.bin.zst`, `picasso_pfp.bin.zst`,
    `picasso_rlc.bin.zst`, `picasso_sdma.bin.zst`, `picasso_ta.bin.zst`,
    `picasso_vcn.bin.zst`
  - also `raven2_*` equivalents and `raven_dmcu.bin.zst` on the host.
- Copied firmware files are on the USB under `firmware/amdgpu/`.
- Decompression or uncompressed copies are still needed before a kernel loader
  can use them.

### `ioctl.rs` (new, unfinished)

Correct Linux command numbers:

- `GEM_CREATE`: `0x40`
- `GEM_MMAP`: `0x41`
- `CTX`: `0x42`
- `CS`: `0x44`
- `INFO`: `0x45`
- `WAIT_CS`: `0x49`

Correct Linux argument sizes:

- `AmdgpuInfo`: 32 bytes (`return_pointer`, `return_size`, `query`, 16-byte union)
- `AmdgpuGemCreate`: 32 bytes
- `AmdgpuGemMmap`: 8 bytes
- `AmdgpuCtx`: 16 bytes
- `AmdgpuCs`: 24 bytes
- `AmdgpuWaitCs`: 32 bytes

Correct info selectors started:

- `ACCEL_WORKING = 0x00`
- `NUM_BYTES_MOVED = 0x0f`
- `VRAM_USAGE = 0x10`
- `GTT_USAGE = 0x11`
- `VRAM_GTT = 0x14`
- `DEV_INFO = 0x16`
- `VIS_VRAM_USAGE = 0x17`

### `kernel/comps/drm/src/ioctl/amdgpu.rs`

- Old stub handler.
- Must be updated to the new `AmdgpuInfo`, `AmdgpuGemCreate`, `AmdgpuGemMmap`,
  `AmdgpuCtx`, `AmdgpuCs`, and `AmdgpuWaitCs` layouts.
- INFO results must be written to the user pointer in `return_pointer`, up to
  `return_size`, not written back into the ioctl argument.

## 5. What is verified and what is not

### Verified

- Asterinas boots under QEMU UEFI.
- Hyprland starts and remains alive with `softpipe`.
- The Hyprland desktop and cursor are visible in a QEMU screenshot.
- The ISO checksum and size match the handoff values.

### Not verified

- Real T495 hardware boot.
- Real GPU firmware loading.
- AMD GPU acceleration.
- Mesa `radeonsi` rendering.
- GPU passthrough to QEMU.
- Network and browser support; no YouTube test was possible.
- The latest source snapshot compile after the unfinished ABI edit.

## 6. Build and test commands (from the original host)

The original host used an Arch chroot at
`/home/hj/data/Downloads/asterinas-rootfs`, with the project bind-mounted at
`/mnt/proj/kernel` inside the chroot.

Build command:

```sh
sudo chroot /home/hj/data/Downloads/asterinas-rootfs /bin/bash -c '
export RUSTUP_HOME=/root/.rustup
export CARGO_HOME=/root/.cargo
export VDSO_LIBRARY_DIR=/root/linux_vdso
export PATH=/root/.cargo/bin:/nix/store/93n01lzgqn92d7k615blxp7i7isd72a3-user-environment/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export CARGO_BUILD_JOBS=4
cd /mnt/proj/kernel
CONSOLE=ttyS0 cargo osdk build \
  --initramfs=/tmp/scratchpad/hyprusb.cpio.gz \
  --kcmd-args=console=ttyS0 \
  --kcmd-args=earlycon \
  --kcmd-args=loglevel=error
'
```

Important: the chroot on the USB is stored as one uncompressed tar file,
`build-env-rootfs.tar`. It contains the chroot without `/mnt`, `/nix`,
`/proc`, `/sys`, `/run`, `/tmp`, `/dev`, and without large agent caches.
Extract it with root permissions before use, for example:

```sh
sudo mkdir -p /home/hj/data/Downloads/asterinas-rootfs
sudo tar -C /home/hj/data/Downloads/asterinas-rootfs \
  -xf /mnt/asterusb/build-env-rootfs.tar
```

Then recreate the `/mnt/proj/kernel` bind mount to the project source. The Nix
store and full original build environment were too large for the 14 GB USB and
were not copied. The original host chroot is still at
`/home/hj/data/Downloads/asterinas-rootfs`.

Repack initramfs after changing `/etc/aster-init.sh` or root files:

```sh
sudo bash -c '
cd /home/hj/data/Downloads/asterinas-laptop/target/usb-root
find . -print0 | cpio --null -o -H newc --owner 0:0 2>/dev/null | gzip -1 \
  > /home/hj/data/Downloads/asterinas-rootfs/tmp/scratchpad/hyprusb.cpio.gz
'
```

The verified ISO was built before the unfinished ABI edit. If the source is
rebuilt, first fix the AMDGPU handler/firmware compile issues.

## 7. QEMU test command

```sh
qemu-system-x86_64 \
  -bios /home/hj/data/Downloads/asterinas-rootfs/root/ovmf/release/OVMF.fd \
  -machine q35,accel=kvm -cpu host -m 4096 -smp 2 \
  -cdrom /home/hj/data/Downloads/asterinas-laptop/target/asterinas-t495-usb.iso \
  -boot d -vga std \
  -vnc 127.0.0.1:2 \
  -monitor unix:/tmp/aster-mon.sock,server,nowait \
  -serial file:/tmp/aster-final.log
```

Notes:

- QEMU boot takes about 60-90 seconds to unpack the 312 MB initramfs.
- Use 4 GB RAM.
- QEMU has no AMD Picasso GPU emulation. Do not expect amdgpu acceleration in
  this VM. Only the simpledrm fallback displays the software desktop.
- Background QEMU commands must be started with `process_type: BACKGROUND` when
  using the old tool runner; `nohup ... &` may be killed when the shell exits.
- Stop QEMU with `pkill -f '^qemu-system-x86_64 '` (not `pkill -x`).

Screenshot through the QEMU monitor:

```text
screendump /tmp/final-1.ppm
```

Then convert to PNG. The verified PNG is in
`asterinas-laptop/target/shots/hyprland-software.png`.

## 8. GPU passthrough notes

Current host facts at handoff:

- GPU: `0000:06:00.0`, vendor/device `1002:15d8`
- GPU IOMMU group: 15, containing only `0000:06:00.0`
- Host driver: `amdgpu`
- Host display: Xorg on `:0` uses this GPU
- AMD IOMMU is active.
- `vfio-pci` was not loaded and no device was bound to it.

`scripts/launch_vfio.sh` is stale and must not be used as-is:

- It uses `0000:05:00.0` and `0000:05:00.1`; actual GPU is `0000:06:00.0`.
- It does not load `vfio-pci`.
- It does not launch QEMU.
- It was never tested.

Safe passthrough procedure requires a console or SSH session and a planned
reboot, because unbinding `amdgpu` kills the active Xorg display. Sketch:

```sh
sudo modprobe vfio-pci
# Stop Xorg/display manager first and make sure you have another way to work.
echo 0000:06:00.0 | sudo tee /sys/bus/pci/drivers/amdgpu/unbind
echo 1002 15d8 | sudo tee /sys/bus/pci/drivers/vfio-pci/new_id
# Then start QEMU with:
# -device vfio-pci,host=0000:06:00.0,x-vga=on
```

Do not run this while relying on the laptop's graphical session. The audio
function `0000:06:00.1` is a separate PCI function with its own IOMMU grouping;
verify its group before passing it.

## 9. Remaining work, in order

1. Finish the AMDGPU ABI handlers.
   - Update `kernel/comps/drm/src/ioctl/amdgpu.rs` to the new structures.
   - Copy INFO results to `return_pointer` and validate `return_size`.
   - Return honest values: acceleration is not working.
   - Update firmware names and ktests.
   - Run the chroot build and fix compile errors.
2. Decide firmware loading design.
   - Kernel needs uncompressed firmware or zstd decompression support.
   - Real files are compressed `.bin.zst`.
   - List exact Picasso/Raven2 files, not fake names.
3. Implement real hardware bring-up for this laptop only.
   - MMIO/BAR setup.
   - PSP/ASD/TA firmware loading.
   - SMU/power management.
   - SDMA, GFX, RLC, MEC/PFP/ME initialization.
   - VRAM/GTT/GPUVM page tables and buffer objects.
   - Ring buffers and PM4 command submission.
   - Fences, synchronization, and context handling.
   - GPU KMS/display support, or keep simpledrm fallback until then.
   - Full Mesa/radeonsi ioctl coverage, including BO lists, VM, fences,
     wait, scheduler, and user queue paths.
4. Test in QEMU only for boot/regression with simpledrm.
5. Test real GPU only by booting the USB/ISO on the T495 or by a deliberate
   reboot into a VFIO-passthrough setup. Do not automate real hardware boot
   from this session.
6. Do not claim GPU acceleration until real hardware initialization and
   rendering are observed.

## 10. USB contents

The USB drive is a single NTFS partition, label `ASTERINAS`.

Main folders/files:

- `HANDOFF.md` - this document
- `asterinas-t495-usb.iso` - verified working ISO
- `asterinas-laptop/` - source tree with full local git history, uncommitted
  work, `arch-disk.img`, `target/usb-root`, `target/shots`, and selected logs
- `build-env-rootfs.tar` - uncompressed Arch chroot archive, without `/mnt`,
  `/nix`, `/proc`, `/sys`, `/run`, `/dev`, old `/tmp` scratch files, and some
  agent caches. Extract it on a Linux system before building.
- `firmware/amdgpu/` - host AMD GPU firmware files (compressed `.bin.zst`)
- `asterinas-image-base/` - base image tarball and metadata
- `initramfs-hyprusb.cpio.gz` - copy of the current initramfs
- `host-info.txt` - host and git state captured at handoff

Not copied because of the 14 GB limit:

- `target/` rebuild cache (about 26 GB)
- duplicate/backup ISOs
- `/mnt` bind mounts
- full `/nix` store (about 8.5 GB)
- old initramfs test variants and scratchpad dirs
- large chroot caches and agent state folders

No slow compression was used for the project copy. The USB copy keeps original
files and git data where possible.

## 11. Key files

- Final ISO: `asterinas-t495-usb.iso`
- Screenshot: `asterinas-laptop/target/shots/hyprland-software.png`
- Init script: `asterinas-laptop/target/usb-root/etc/aster-init.sh`
- Initramfs source: `asterinas-laptop/target/usb-root/`
- Initramfs archive: `initramfs-hyprusb.cpio.gz`
- Build chroot archive: `build-env-rootfs.tar`
- AMDGPU scaffold: `asterinas-laptop/kernel/comps/drm/src/amdgpu/`
- AMDGPU handlers: `asterinas-laptop/kernel/comps/drm/src/ioctl/amdgpu.rs`
- FSGSBASE changes: `asterinas-laptop/ostd/src/arch/x86/`
- SimplEDRM: `asterinas-laptop/kernel/comps/simpledrm/src/lib.rs`
- Handoff notes: `HANDOFF.md`

## 12. Honest summary

The laptop project currently has a verified bootable ISO and a visible
software-rendered Hyprland desktop in QEMU. It does not have a working AMD GPU
accelerated driver. The next person should first fix the unfinished AMDGPU ABI
handler edit, rebuild, and re-verify the software desktop. Real hardware and
passthrough testing remain separate, deliberate steps.
