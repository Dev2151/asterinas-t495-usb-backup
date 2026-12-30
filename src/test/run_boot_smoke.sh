#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qemu.log /root/asterinas/qemu-serial.log
env CONSOLE=ttyS0 cargo osdk run --initramfs=/root/asterinas/test/initramfs/build/initramfs.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --init-args='/test/boot_hello.sh' --qemu-args='-accel kvm' > /root/asterinas/test/boot2.log 2>&1 &
OSDK_PID=$!
echo osdk pid=$OSDK_PID
for i in $(seq 1 60); do
  grep -q "Successfully booted\|SYS_REBOOT\|poweroff" /root/asterinas/qemu.log 2>/dev/null && break
  sleep 2
done
sleep 3
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
echo finished
