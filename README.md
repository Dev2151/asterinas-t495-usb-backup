# Asterinas T495 — USB backup (2026-12-30)

Backup of USB drive `ASTERINAS` (NTFS, 15,663,624,192 bytes, label ASTERINAS),
saved to GitHub on 2026-12-30 before the drive was wiped.

**This is a public backup, not a release.** Secrets from the original drive
were redacted from the copies here (see "Redactions" below). The current
source tree **does not compile** — see "What to make next".

## What this repo contains

| Path | What it is |
|---|---|
| `src/` | The Asterinas source tree from `asterinas-laptop\` on the USB: upstream `asterinas/asterinas` branch `feat/laptop-minimal-amdgpu` @ `d2b774c`, shallow clone, plus all uncommitted working-tree changes (97 modified, 266 deleted, 87 untracked at handoff). `target/` and `.git/` were not copied (see below). |
| `docs/HANDOFF.md` | Project handoff: status, verified vs unverified, build/QEMU/passthrough commands (password redacted). |
| `docs/AUDIT-ISSUES.md` | Read-only code audit of the drive (19 issues, worst first). |
| `docs/host-info.txt` | Host capture at handoff (machine UUIDs / machine-id redacted). |
| `firmware/amdgpu/` | 593 of 743 host AMDGPU firmware files (`.bin.zst`, 29.5 MB total on the drive). The 150 missing are 40–60 byte placeholder files the drive refused to read (see below). |
| `guest-root/etc/` | `aster-init.sh`, `nginx.conf`, `redis.conf` copied out of `target/usb-root/etc/` — the initramfs guest config actually used to boot. |
| `screenshots/` | `hyprland-software.png`, `soft-1.png` (QEMU screenshots proving the software desktop). |
| `root-files/` | `uefi-hyprland-boot.log` from `target/`. |

## Redactions

The original `HANDOFF.md` contained a plaintext sudo/root password
(in `sudo -S` build commands at lines 237, 258, 259, 271) and `host-info.txt`
contained the disk UUID, machine-id and kernel cmdline identifiers.
All of these are replaced with `[REDACTED]` in the copies in this repo.
**Change that password on the original host if it is still in use** — it was
stored in plaintext on a removable drive.

## What is NOT in this repo (and why)

GitHub rejects files >100 MB in normal commits, and the repo would be
unusable with multi-gigabyte blobs. The following stayed off GitHub:

| Item | Size on drive | SHA-256 | How to recreate |
|---|---|---|---|
| `build-env-rootfs.tar` | 6,121,318,400 B | `6C7B5A5F686FC221C78801660DB6BC369C33F92ED94D6B73A9BA16C1BA5B5C9D` | Arch chroot built on the original Linux host at `/home/hj/data/Downloads/asterinas-rootfs` (still exists there). Extract with root: `sudo tar -C <dir> -xf build-env-rootfs.tar`, then recreate the `/mnt/proj/kernel` bind mount to `src/`. The full `/nix` store (~8.5 GB) was never copied. |
| `asterinas-t495-usb.iso` | 485,611,520 B | `5115069913EBB79DEC7C6BDFC8754FB7283A171AB39CC6101B92A35BBD6FB709` | Verified working ISO (QEMU UEFI + Hyprland on `softpipe`). Rebuild after fixing the AMDGPU ABI edit (below) — do not rebuild from this tree until it compiles. |
| `initramfs-hyprusb.cpio.gz` | 326,941,306 B | `89B3FBEB785F4DD99423D68E3A3F810F3D3F62839B7E35BA8090DE7D22608B47` | Repack from the guest root: `cd target/usb-root && find . -print0 \| cpio --null -o -H newc --owner 0:0 \| gzip -1 > hyprusb.cpio.gz` (see HANDOFF §6; the full guest rootfs was 740 MB / 12,768 files of Arch packages + libs and was not committed). |
| `asterinas-laptop/target/` | 776,861,052 B | — | Build output: `usb-root/` guest rootfs (recreatable from Arch packages), `shots/` (copied here), logs (copied here). |
| `asterinas-laptop/.git/` | 465,615,885 B | — | Shallow upstream clone (pack 3.84 MiB) plus a 439.5 MiB garbage temp pack (`tmp_pack_o87NdW`) left by an interrupted fetch. History is upstream `asterinas/asterinas` @ `d2b774c` on branch `feat/laptop-minimal-amdgpu` — re-clone `--depth 1` and re-apply the working tree in `src/`. |
| `asterinas-laptop/test_ext2.img` | 67,108,864 B | — | Test disk image, recreatable. |
| 150 firmware placeholders | ~7 KB total | — | Tiny 40–60 byte `.bin.zst` stubs (e.g. `aldebaran_mec2.bin.zst`) that returned access-denied on read. Real firmware lives in `linux-firmware` (`amdgpu/picasso_*.bin.zst`, `raven2_*.bin.zst`) if needed. |
| `System Volume Information` | 0 B | — | Windows metadata, never committed. |

If any of the big items are ever needed on GitHub, the right vehicle is a
**Release asset** (up to 2 GB each) or **Git LFS** — not a normal commit.
The ISO would fit as a release asset; the 5.8 GB rootfs tar would need
splitting or LFS.

## Verified state of the project (from HANDOFF.md)

- Target: ThinkPad T495, AMD Picasso `1002:15d8` at PCI `0000:06:00.0`.
- Verified: Asterinas boots under QEMU UEFI; Hyprland desktop + cursor
  visible with Mesa `softpipe` software rendering; ISO checksum matches.
- NOT verified: real T495 hardware boot, real GPU firmware loading, AMD GPU
  acceleration, Mesa `radeonsi`, GPU passthrough, network/browser.
- Current source tree does **not** compile (unfinished AMDGPU ABI edit).

## What to make next (in order)

1. **Fix the AMDGPU ABI compile break** (HANDOFF §2, AUDIT issue 1):
   `kernel/comps/drm/src/ioctl/amdgpu.rs` still references old fields
   (`args.value.raw`, `args.alloc_size`, `args.bo_handle`, `args.offset`,
   `args.handle`, imports `AMDGPU_INFO_VIS_VRAM`/`AmdgpuVersion`) that do
   not exist in the rewritten `kernel/comps/drm/src/amdgpu/ioctl.rs`.
   Rewrite the handlers against the new structs (`AmdgpuInfo` 32 B,
   `AmdgpuGemCreate` 32 B, `AmdgpuGemMmap` 8 B, `AmdgpuCtx` 16 B,
   `AmdgpuCs` 24 B, `AmdgpuWaitCs` 32 B); INFO results go to the user
   pointer in `return_pointer` (bounded by `return_size`), not back into
   the ioctl argument. Fix the wrong size comment at `ioctl.rs:62-66`.
2. **Stop fake success** (AUDIT issue 2): `drm_amdgpu_ctx`/`cs`/`wait_cs`
   return success without doing work; `gem_create` ignores domains/flags.
   Return honest `ACCEL_WORKING = 0` style results until acceleration exists.
3. **Fix `RangeAllocator`** (`kernel/comps/drm/src/amdgpu/memory.rs:92-111`):
   reject double-free and overlapping frees; add tests (AUDIT issue 3).
4. **Real firmware names** (AUDIT issues 8/15): replace fake names
   (`raven2_smu.bin`, `raven2_gfx.bin`, `FirmwareKind::Smu/Gfx` in ktests)
   with the real `picasso_*`/`raven2_*` `.bin.zst` files, decide zstd
   decompression vs uncompressed copies, and strengthen the header check
   (current magic check is 4 weak bytes).
5. **Rebuild and re-verify**: extract/recreate the build chroot, run the
   HANDOFF §6 build, re-run the QEMU UEFI test (HANDOFF §7), and confirm
   the software Hyprland desktop still appears before touching hardware.
6. **Then** hardware bring-up in HANDOFF §9 order (PSP/SMU/SDMA/GFX/RLC,
   GPUVM, PM4 submission, fences) — only on the real T495 or a deliberate
   VFIO-passthrough reboot, never automated from a desktop session.
7. Housekeeping from AUDIT: fix `extract.py` path traversal before running
   it as root, fix `launch_vfio.sh` (wrong PCI address `0000:05:00.0`),
   make `verify_hyprland.py` actually check, fix the bare-metal UEFI script.

## License note

`src/` is the Asterinas upstream tree (MPL-2.0 for the kernel/OSDK parts —
see `src/LICENSE-MPL` and `src/COPYRIGHT`) with local uncommitted changes.
The backup docs/screenshots in this repo are the author's own handoff
material. Firmware blobs remain under `linux-firmware` (AMD) terms.
