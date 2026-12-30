#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qemu.log /root/asterinas/qemu-serial.log
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/scratchpad/archcheck.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -drive file=/root/asterinas/arch-disk.img,format=raw,if=none,id=arch -device nvme,drive=arch,serial=arch,addr=0x5' > /root/asterinas/test/arch-boot.log 2>&1 &
OSDK_PID=$!
echo osdk pid=$OSDK_PID
for i in $(seq 1 120); do
  [ -f /root/asterinas/qemu.log ] && grep -q 'arch check done\|poweroff\|reboot' /root/asterinas/qemu.log 2>/dev/null && break
  sleep 2
done
sleep 3
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
echo finished
