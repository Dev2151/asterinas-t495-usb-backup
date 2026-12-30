#!/bin/sh
# Launch QEMU with VFIO GPU passthrough for the T495 AMD GPU.
# Requires: IOMMU enabled, VFIO modules loaded, GPU bound to vfio-pci.

set -e

GPU_BDF="0000:05:00.0"  # AMD Vega iGPU on T495
GPU_AUDIO_BDF="0000:05:00.1"

# Bind GPU to vfio-pci
echo "$GPU_BDF" > /sys/bus/pci/drivers/amdgpu/unbind 2>/dev/null || true
echo "1002 15d8" > /sys/bus/pci/drivers/vfio-pci/new_id 2>/dev/null || true
echo "$GPU_BDF" > /sys/bus/pci/drivers/vfio-pci/bind 2>/dev/null || true

# QEMU args for VFIO passthrough
VFIO_ARGS="-device vfio-pci,host=$GPU_BDF,multifunction=on,x-vga=on"
if [ -e "/sys/bus/pci/devices/$GPU_AUDIO_BDF" ]; then
    VFIO_ARGS="$VFIO_ARGS -device vfio-pci,host=$GPU_AUDIO_BDF"
fi

echo "VFIO args: $VFIO_ARGS"
echo "$VFIO_ARGS" > /tmp/vfio_args.txt
