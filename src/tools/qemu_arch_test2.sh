#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qmp.sock /tmp/serial.log
cd /root/asterinas/kernel
export QEMU_EXTRA_ARGS="-drive if=none,format=raw,id=archdisk,file=/root/asterinas/arch-disk.img -device nvme,bus=pcie.0,addr=0x5,drive=archdisk,serial=archdisk"
env CONSOLE=ttyS0 cargo osdk run \
  --initramfs=/root/asterinas/test/initramfs/build/initramfs.cpio.gz \
  --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info \
  --qemu-args="-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off" \
  > /root/asterinas/test/qemu-arch.log 2>&1 &
OSDK_PID=$!
echo "osdk pid=$OSDK_PID"
for i in $(seq 1 60); do [ -S /root/asterinas/qmp.sock ] && break; sleep 1; done
sleep 30
echo "=== serial tail ==="
tail -40 /tmp/serial.log 2>/dev/null || tail -40 /root/asterinas/test/qemu-arch.log
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true