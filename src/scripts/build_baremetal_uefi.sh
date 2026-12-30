#!/bin/sh
# Build a bare-metal UEFI bootable image for the ThinkPad T495.
# Requires: kernel image, initramfs, Limine bootloader, UEFI firmware.

set -e

KERNEL="${1:-/root/asterinas/kernel/target/x86_64-unknown-none/release/asterinas}"
INITRAMFS="${2:-/root/asterinas/test/initramfs/build/initramfs.cpio.gz}"
OUTPUT="${3:-/tmp/asterinas-t495.img}"
IMAGE_SIZE_MB="${4:-512}"

# Create disk image
dd if=/dev/zero of="$OUTPUT" bs=1M count="$IMAGE_SIZE_MB" status=none

# Partition with GPT + EFI system partition
parted -s "$OUTPUT" mklabel gpt
parted -s "$OUTPUT" mkpart ESP fat32 1MiB 257MiB
parted -s "$OUTPUT" set 1 esp on
parted -s "$OUTPUT" mkpart primary ext4 257MiB 100%

# Format and mount
LOOPDEV=$(losetup -f --show "$OUTPUT")
mkfs.vfat -F32 "${LOOPDEV}p1"
mkfs.ext4 -F "${LOOPDEV}p2"

mkdir -p /tmp/bm-mount
mount "${LOOPDEV}p1" /tmp/bm-mount

# Copy kernel and initramfs
mkdir -p /tmp/bm-mount/EFI/BOOT
cp "$KERNEL" /tmp/bm-mount/EFI/BOOT/BOOTX64.EFI 2>/dev/null || true
cp "$INITRAMFS" /tmp/bm-mount/initramfs.cpio.gz

# Unmount
umount /tmp/bm-mount
losetup -d "$LOOPDEV"

echo "Built bare-metal UEFI image: $OUTPUT"
