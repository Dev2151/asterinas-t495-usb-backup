#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qmp.sock
cd /root/asterinas/kernel
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/qmp.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off' > /root/asterinas/test/qmp-memcolors.log 2>&1 &
OSDK_PID=$!
for i in $(seq 1 60); do [ -S /root/asterinas/qmp.sock ] && break; sleep 1; done
sleep 25
python3 - <<'PY'
import socket
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.connect("/root/asterinas/qmp.sock")
f=s.makefile("rwb"); f.readline()
f.write(b'{"execute":"qmp_capabilities"}\n'); f.flush(); f.readline()
base=0x80000000
for (x,y) in [(8,300),(8,8),(200,98),(500,300),(184,112),(301,242)]:
    off=(y*1024+x)*4
    addr=base+off
    f.write(('{"execute":"human-monitor-command","arguments":{"command-line":"xp /1wx 0x%x"}}\n'%addr).encode())
    f.flush()
    print((x,y), f.readline().decode().strip())
PY
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
EOF