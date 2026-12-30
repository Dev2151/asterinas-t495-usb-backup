#!/bin/bash
set -u
cd /root/asterinas
rm -f /root/asterinas/qmp.sock /root/asterinas/test/shot_mem.ppm
cd /root/asterinas/kernel
env CONSOLE=ttyS0 cargo osdk run --initramfs=/tmp/qmp.cpio.gz --kcmd-args=console=ttyS0 --kcmd-args=earlycon --kcmd-args=loglevel=info --qemu-args='-accel kvm -qmp unix:/root/asterinas/qmp.sock,server=on,wait=off' > /root/asterinas/test/qmp-mem.log 2>&1 &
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
off = (242*1024+301)*4
addr = 0x80000000 + off
f.write(('{"execute":"human-monitor-command","arguments":{"command-line":"xp /1wx 0x%x"}}\n'%addr).encode())
f.flush(); print("xp:", f.readline().decode().strip())
f.write(b'{"execute":"human-monitor-command","arguments":{"command-line":"info mtree"}}\n')
f.flush()
r=f.readline().decode()
# collect more lines until blank
lines=[r]
import time
time.sleep(0.5)
while True:
    try:
        s.settimeout(0.2)
        chunk=s.recv(4096)
        if not chunk: break
        lines.append(chunk.decode(errors='replace'))
    except Exception:
        break
text=''.join(lines)
for ln in text.splitlines():
    if '8000' in ln or 'vga' in ln.lower() or 'framebuffer' in ln.lower():
        print("MTREE:", ln)
f.write(b'{"execute":"screendump","arguments":{"filename":"/root/asterinas/test/shot_mem.ppm"}}\n'); f.flush(); print("dump:", f.readline().decode().strip())
time.sleep(1)
PY
sleep 2
kill $OSDK_PID 2>/dev/null || true
wait $OSDK_PID 2>/dev/null || true
EOF