#!/bin/sh
echo "=== asterinas hyprland start ==="
L=/compat/arch/lib64/ld-linux-x86-64.so.2
LP=/compat/arch/usr/lib:/compat/arch/lib
mkdir -p /run/user/0 /run/dbus
chmod 700 /run/user/0
export XDG_RUNTIME_DIR=/run/user/0
unset WAYLAND_DISPLAY WLR_BACKENDS WLR_NO_HARDWARE_CURSORS DISPLAY
export MESA_LOADER_DRIVER_OVERRIDE=kms_swrast
export GALLIUM_DRIVER=softpipe
mkdir -p /usr/share /etc
[ -e /usr/share/xkeyboard-config-2 ] || ln -sfn /compat/arch/usr/share/xkeyboard-config-2 /usr/share/xkeyboard-config-2
[ -e /usr/share/X11 ] || ln -sfn /compat/arch/usr/share/X11 /usr/share/X11
for d in fonts icons hypr glvnd drirc.d dbus-1 cursors wayland-sessions file misc mime; do
    [ -e /usr/share/$d ] || ln -sfn /compat/arch/usr/share/$d /usr/share/$d
done
for d in fonts xdg fontconfig; do
    [ -e /etc/$d ] || ln -sfn /compat/arch/etc/$d /etc/$d
done
CFG=/drives/C/Users/user/AppData/Roaming/hypr
mkdir -p "$CFG"
cat > "$CFG/hyprland.lua" <<'CFGEOF'
hl.config({
    debug = { enable_stdout_logs = true },
    misc = { disable_hyprland_logo = true, disable_splash_rendering = true },
    animations = { enabled = false },
    decoration = { blur = { enabled = false }, shadow = { enabled = false } },
})
CFGEOF
echo "--- start seatd ---"
$L --library-path $LP /compat/arch/usr/bin/seatd -u root -l info >/tmp/seatd.log 2>&1 &
sleep 1
echo "--- start dbus ---"
$L --library-path $LP /compat/arch/usr/bin/dbus-daemon --system --nofork >/tmp/dbus.log 2>&1 &
sleep 1
while true; do
    echo "--- launch hyprland ---"
    $L --library-path $LP /compat/arch/usr/bin/Hyprland --i-am-really-stupid >/tmp/hypr.log 2>&1 &
    HYPR_PID=$!
    (
        sleep 35
        if kill -0 "$HYPR_PID" 2>/dev/null; then
            echo "=== hyprland alive (pid $HYPR_PID) ==="
        else
            echo "=== hyprland dead ==="
        fi
        tail -3 /tmp/hypr.log 2>&1 | cut -c1-200
    ) &
    WATCH_PID=$!
    wait "$HYPR_PID"
    kill "$WATCH_PID" 2>/dev/null
    echo "=== hyprland exited; restarting in 2s ==="
    sleep 2
done
