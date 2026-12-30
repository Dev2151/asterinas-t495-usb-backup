#!/bin/sh
# Launch Hyprland on the Asterinas target.
# Requires: /compat/arch mounted, seatd, dbus, Hyprland installed.

set -e

export XDG_RUNTIME_DIR=/run/user/0
export WAYLAND_DISPLAY=wayland-0
export WLR_BACKENDS=drm
export WLR_NO_HARDWARE_CURSORS=1
export LD_LIBRARY_PATH=/compat/arch/usr/lib:/compat/arch/lib

mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"

# Start seatd
if [ -x /compat/arch/usr/bin/seatd ]; then
    /compat/arch/usr/bin/seatd -u root &
    SEATD_PID=$!
    sleep 1
fi

# Start dbus
if [ -x /compat/arch/usr/bin/dbus-daemon ]; then
    /compat/arch/usr/bin/dbus-daemon --system
fi

# Launch Hyprland
if [ -x /compat/arch/usr/bin/Hyprland ]; then
    /compat/arch/usr/bin/Hyprland
else
    echo "Hyprland not found at /compat/arch/usr/bin/Hyprland"
    exit 1
fi
