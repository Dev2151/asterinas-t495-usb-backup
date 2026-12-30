#!/bin/sh
echo "=== phase7 start ==="
echo "--- busybox /compat/arch ---"
ls -la /compat/arch
echo "--- busybox /drives ---"
ls -la /drives
echo "--- coreutils / ---"
aster-coreutils ls /
echo "--- coreutils /compat/arch ---"
aster-coreutils ls /compat/arch
echo "--- /dev/input ---"
ls -l /dev/input
echo "--- /sys/class/input ---"
ls -l /sys/class/input
echo "--- drm ---"
ls -l /dev/dri
ls -l /sys/class/drm
echo "=== phase7 done ==="
poweroff -f
