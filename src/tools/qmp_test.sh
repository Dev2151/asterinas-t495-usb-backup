#!/bin/bash
set -u
cd /root/asterinas
rm -rf /tmp/irq && mkdir /tmp/irq
cd /tmp/irq
zcat /root/asterinas/test/initramfs/build/initramfs.cpio.gz | cpio -id --quiet
cp /root/asterinas/test/qmp_guest.sh etc/aster-init.sh
chmod +x etc/aster-init.sh
find . -print0 | cpio --null -o -H newc --quiet | gzip > /tmp/qmp.cpio.gz
rm -f /root/asterinas/qmp.sock /root/asterinas/qemu.log /root/asterinas/qemu-serial.log /root/asterinas/test/shot_before.ppm /root/asterinas/test/shot_after.ppm
cd /root/asterinas/kernel
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/qmp.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off' > /root/asterinas/test/qmp-run.log 2>&1 &
OSDK_PID=$!
echo "osdk pid=$OSDK_PID"
for i in $(seq 1 60); do
  [ -S /root/asterinas/qmp.sock ] && break
  sleep 1
done
if [ ! -S /root/asterinas/qmp.sock ]; then
  echo "QMP socket not created"
  kill $OSDK_PID 2>/dev/null || true
  exit 1
fi
sleep 30
python3 /root/asterinas/scripts/verify_milestone2.py
PY_RC=$?
echo "python rc=$PY_RC"
# Wait briefly for guest cleanup, then stop QEMU.
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
exit $PY_RC
