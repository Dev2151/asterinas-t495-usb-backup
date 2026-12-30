#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qmp.sock
cd /root/asterinas/kernel
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/qmp.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off' > /root/asterinas/test/qmp-vga.log 2>&1 &
OSDK_PID=$!
for i in $(seq 1 60); do [ -S /root/asterinas/qmp.sock ] && break; sleep 1; done
sleep 25
python3 - <<'PY'
import socket,time
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
s.connect("/root/asterinas/qmp.sock")
f=s.makefile("rwb")
f.readline()
f.write(b'{"execute":"qmp_capabilities"}\n'); f.flush(); f.readline()
for cmd in ["info vga","info registers","info display"]:
    f.write(('{"execute":"human-monitor-command","arguments":{"command-line":"%s"}}\n'%cmd).encode())
    f.flush()
    time.sleep(0.5)
    try:
        s.settimeout(0.5)
        data=s.recv(65536)
        print(cmd, "=>", data.decode(errors='replace')[:2000])
    except Exception as e:
        print(cmd, "ERR", e)
time.sleep(1)
PY
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
EOF