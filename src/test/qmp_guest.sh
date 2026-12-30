#!/bin/sh
echo "=== qmp guest start ==="
ls -l /dev/dri
ls -l /dev/input
aster-compositor --cursor 300 240
echo "=== compositor exited ==="
poweroff -f
