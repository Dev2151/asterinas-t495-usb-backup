#!/usr/bin/env python3
"""Verify the Asterinas fallback compositor through QEMU QMP/screeenshot.

This script talks to a running QEMU instance over a QMP Unix socket. It:
1. Takes a screendump of the VGA display (which mirrors the simpledrm scanout).
2. Checks that distinct desktop, window frame, terminal text and cursor pixels exist.
3. Injects relative PS/2 mouse movement through QMP.
4. Takes a second screendump and verifies the cursor moved and the old spot cleared.
"""

import json
import os
import socket
import sys
import time


SOCKET_PATH = os.environ.get("QMP_SOCKET", "/root/asterinas/qmp.sock")
TEST_DIR = "/root/asterinas/test"


class Qmp:
    def __init__(self, path: str):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(path)
        self.file = self.sock.makefile("rwb")
        greeting = self._read()
        if "QMP" not in greeting:
            raise RuntimeError(f"bad QMP greeting: {greeting!r}")
        self.execute("qmp_capabilities")

    def _read(self):
        while True:
            line = self.file.readline()
            if not line:
                raise RuntimeError("QMP connection closed")
            line = line.decode("utf-8", "replace").strip()
            if not line:
                continue
            msg = json.loads(line)
            if "event" in msg:
                continue
            return msg

    def execute(self, command, arguments=None):
        payload = {"execute": command}
        if arguments is not None:
            payload["arguments"] = arguments
        self.file.write((json.dumps(payload) + "\n").encode())
        self.file.flush()
        reply = self._read()
        if "error" in reply:
            raise RuntimeError(f"QMP {command} failed: {reply['error']}")
        return reply.get("return")

    def close(self):
        try:
            self.file.close()
        finally:
            self.sock.close()


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    # Parse P6 header allowing comments.
    tokens = []
    i = 0
    while len(tokens) < 4:
        while i < len(data) and data[i:i + 1] in b" \t\r\n":
            i += 1
        if data[i:i + 1] == b"#":
            while i < len(data) and data[i:i + 1] != b"\n":
                i += 1
            continue
        start = i
        while i < len(data) and data[i:i + 1] not in b" \t\r\n":
            i += 1
        tokens.append(data[start:i])
    magic, width, height, maxval = tokens
    if magic != b"P6" or int(maxval) != 255:
        raise RuntimeError(f"unsupported PPM header: {tokens}")
    # Skip a single whitespace byte after maxval.
    i += 1
    w, h = int(width), int(height)
    pixels = data[i:]
    if len(pixels) < w * h * 3:
        raise RuntimeError(f"short PPM data: {len(pixels)} < {w * h * 3}")
    return w, h, pixels


def pixel(pixels, width, x, y):
    off = (y * width + x) * 3
    return tuple(pixels[off:off + 3])


def approx(actual, expected, tolerance=6):
    return all(abs(a - e) <= tolerance for a, e in zip(actual, expected))


def sample_region_stats(pixels, width, height):
    colors = {}
    for y in range(0, height, 8):
        for x in range(0, width, 8):
            c = pixel(pixels, width, x, y)
            colors[c] = colors.get(c, 0) + 1
    return colors


def count_color(pixels, width, height, color, tolerance=6):
    count = 0
    for y in range(height):
        row = y * width * 3
        for x in range(width):
            off = row + x * 3
            if (abs(pixels[off] - color[0]) <= tolerance
                    and abs(pixels[off + 1] - color[1]) <= tolerance
                    and abs(pixels[off + 2] - color[2]) <= tolerance):
                count += 1
    return count


def find_color_near(pixels, width, height, color, cx, cy, radius, tolerance=6):
    for y in range(max(0, cy - radius), min(height, cy + radius + 1)):
        row = y * width * 3
        for x in range(max(0, cx - radius), min(width, cx + radius + 1)):
            off = row + x * 3
            if (abs(pixels[off] - color[0]) <= tolerance
                    and abs(pixels[off + 1] - color[1]) <= tolerance
                    and abs(pixels[off + 2] - color[2]) <= tolerance):
                return (x, y)
    return None


def main():
    errors = []
    os.makedirs(TEST_DIR, exist_ok=True)
    before = os.path.join(TEST_DIR, "shot_before.ppm")
    after = os.path.join(TEST_DIR, "shot_after.ppm")
    for p in (before, after):
        try:
            os.unlink(p)
        except FileNotFoundError:
            pass

    qmp = Qmp(SOCKET_PATH)
    try:
        qmp.execute("screendump", {"filename": before})
        for _ in range(50):
            if os.path.exists(before) and os.path.getsize(before) > 1000:
                break
            time.sleep(0.1)
        time.sleep(0.3)
        w, h, pix = read_ppm(before)
        print(f"screendump before: {w}x{h}")
        if (w, h) != (1024, 768):
            errors.append(f"unexpected framebuffer size {w}x{h}")
        if w > 1024:
            w_eff = 1024
        else:
            w_eff = w

        expected = {
            "desktop_bg": (0x1a, 0x2b, 0x3c),
            "top_band": (0x24, 0x3b, 0x53),
            "window_frame": (0x40, 0x9e, 0xff),
            "terminal_bg": (0x12, 0x1a, 0x24),
            "terminal_text": (0xc8, 0xff, 0xd0),
            "title_text": (0xff, 0xff, 0xff),
            "window_close": (0xff, 0x5f, 0x56),
            "cursor_white": (0xff, 0xff, 0xff),
            "cursor_black": (0x10, 0x10, 0x10),
        }
        stats = sample_region_stats(pix, w, h)
        for name, color in expected.items():
            cnt = count_color(pix, w, h, color)
            print(f"color {name} {color}: {cnt} pixels")
            if cnt == 0:
                errors.append(f"missing color region: {name}")

        # Check explicit geometry landmarks.
        bg_at = pixel(pix, w, 8, 300)
        print("desktop bg pixel (8,300):", bg_at)
        if not approx(bg_at, expected["desktop_bg"]):
            errors.append(f"desktop bg mismatch at (8,300): {bg_at}")
        top_at = pixel(pix, w, 8, 8)
        print("top band pixel (8,8):", top_at)
        if not approx(top_at, expected["top_band"]):
            errors.append(f"top band mismatch at (8,8): {top_at}")
        # Window frame top edge is at x=170..937, y=96..99.
        frame_at = pixel(pix, w, 200, 98)
        print("window frame pixel (200,98):", frame_at)
        if not approx(frame_at, expected["window_frame"]):
            errors.append(f"window frame mismatch at (200,98): {frame_at}")
        term_at = pixel(pix, w, 500, 300)
        print("terminal bg pixel (500,300):", term_at)
        if not approx(term_at, expected["terminal_bg"]):
            errors.append(f"terminal bg mismatch at (500,300): {term_at}")
        title_at = pixel(pix, w, 184, 112)
        print("title bar pixel (184,112):", title_at)
        if not approx(title_at, (0x20, 0x30, 0x48)):
            errors.append(f"title bar mismatch at (184,112): {title_at}")
        # Cursor white pixel at initial cursor (300,240) -> (301,242).
        cur = pixel(pix, w, 301, 242)
        print("cursor white pixel at (301,242):", cur)
        if not approx(cur, (255, 255, 255)):
            # Search a small neighborhood in case of off-by-one shape.
            found = find_color_near(pix, w, h, (255, 255, 255), 300, 240, 8)
            print("cursor white near (300,240):", found)
            if found is None:
                errors.append("initial cursor sprite not found near (300,240)")

        # Move the mouse with a real QMP input event (PS/2 relative motion).
        try:
            qmp.execute("input-send-event", {
                "events": [
                    {"type": "rel", "data": {"axis": "x", "value": 120}},
                    {"type": "rel", "data": {"axis": "y", "value": 90}},
                ]
            })
            print("sent QMP rel mouse event +120,+90")
        except Exception as exc:
            print("input-send-event failed, trying HMP mouse_move:", exc)
            qmp.execute("human-monitor-command", {"command-line": "mouse_move 120 90"})
        time.sleep(0.8)
        qmp.execute("screendump", {"filename": after})
        for _ in range(50):
            if os.path.exists(after) and os.path.getsize(after) > 1000:
                break
            time.sleep(0.1)
        time.sleep(0.3)
        w2, h2, pix2 = read_ppm(after)
        print(f"screendump after: {w2}x{h2}")

        old_cur = pixel(pix2, w, 301, 242)
        print("old cursor pixel after move (301,242):", old_cur)
        new_cur = pixel(pix2, w, 421, 332)
        print("new cursor pixel after move (421,332):", new_cur)
        if approx(old_cur, (255, 255, 255)):
            errors.append("old cursor pixel still white after mouse move")
        if not approx(new_cur, (255, 255, 255)):
            # Search for white cursor near expected new position.
            found = find_color_near(pix2, w, h, (255, 255, 255), 420, 330, 20)
            print("cursor white near new position (420,330):", found)
            if found is None:
                errors.append("cursor did not move to expected area after input")
        else:
            print("cursor moved to (421,332)")

        # The movement marker (yellow square) should also appear near the new cursor.
        marker = find_color_near(pix2, w, h, (0xff, 0xea, 0x00), 420, 330, 40)
        print("movement marker near new cursor:", marker)
        if marker is None:
            errors.append("cursor movement marker missing")
        before_marker = find_color_near(pix, w, h, (0xff, 0xea, 0x00), 420, 330, 1000)
        print("movement marker before move:", before_marker)
    finally:
        try:
            qmp.execute("quit")
        except Exception:
            pass
        qmp.close()

    if errors:
        print("FAIL:")
        for error in errors:
            print(" -", error)
        return 1
    print("PASS: QMP framebuffer and input checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
