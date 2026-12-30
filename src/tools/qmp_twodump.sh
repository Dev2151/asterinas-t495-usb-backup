#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qmp.sock /root/asterinas/test/shot5.ppm /root/asterinas/test/shot25.ppm
cd /root/asterinas/kernel
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/qmp.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off' > /root/asterinas/test/qmp-two.log 2>&1 &
OSDK_PID=$!
for i in $(seq 1 60); do [ -S /root/asterinas/qmp.sock ] && break; sleep 1; done
sleep 5
python3 -c "
import socket,time
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.connect('/root/asterinas/qmp.sock'); f=s.makefile('rwb'); f.readline()
f.write(b'{\"execute\":\"qmp_capabilities\"}\n'); f.flush(); f.readline()
f.write(b'{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"/root/asterinas/test/shot5.ppm\"}}\n'); f.flush(); print(f.readline().readline() if False else f.readline().decode().strip())
time.sleep(1)
"
sleep 20
python3 -c "
import socket,time
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.connect('/root/asterinas/qmp.sock'); f=s.makefile('rwb'); f.readline()
f.write(b'{\"execute\":\"qmp_capabilities\"}\n'); f.flush(); f.readline()
f.write(b'{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"/root/asterinas/test/shot25.ppm\"}}\n'); f.flush(); print(f.readline().decode().strip())
time.sleep(1)
"
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
EOF