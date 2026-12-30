// SPDX-License-Identifier: MPL-2.0

//! A simple DRM/KMS software compositor and terminal fallback.
//!
//! It opens `/dev/dri/card0`, creates a dumb buffer, programs the CRTC through
//! the legacy DRM mode-setting ioctls, and draws a desktop, a terminal window
//! with text, and an ARGB-style cursor. When `/dev/input/event*` devices are
//! present, relative mouse events move the cursor and redraw the frame.

use std::env;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::thread;
use std::time::Duration;

const DRM_IOCTL_MODE_GETRESOURCES: u64 = 0xc040_64a0;
const DRM_IOCTL_MODE_SETCRTC: u64 = 0xc068_64a2;
const DRM_IOCTL_MODE_ADDFB: u64 = 0xc01c_64ae;
const DRM_IOCTL_MODE_CREATE_DUMB: u64 = 0xc020_64b2;
const DRM_IOCTL_MODE_MAP_DUMB: u64 = 0xc010_64b3;
const DRM_IOCTL_MODE_DIRTYFB: u64 = 0xc018_64b1;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;

extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
    fn mmap(
        addr: *mut u8,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut u8;
    fn munmap(addr: *mut u8, length: usize) -> i32;
}

#[repr(C)]
#[derive(Default)]
struct GetResources {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Default)]
struct CreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Default)]
struct MapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Default)]
struct AddFb {
    fb_id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bpp: u32,
    depth: u32,
    handle: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    type_: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct SetCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

#[repr(C)]
#[derive(Default)]
struct DirtyFb {
    fb_id: u32,
    flags: u32,
    color: u32,
    num_clips: u32,
    clips_ptr: u64,
}

fn check_ioctl(fd: i32, request: u64, arg: *mut u8, what: &str) -> Result<(), String> {
    // SAFETY: `arg` points to a live `#[repr(C)]` structure that matches the
    // DRM ioctl ABI for `request`.
    let result = unsafe { ioctl(fd, request, arg) };
    if result < 0 {
        Err(format!(
            "{what} failed: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

struct DrmSurface {
    file: File,
    width: u32,
    height: u32,
    pitch: u32,
    fb_id: u32,
    mapped: *mut u8,
    mapped_len: usize,
}

impl Drop for DrmSurface {
    fn drop(&mut self) {
        if !self.mapped.is_null() {
            // SAFETY: The mapping was created by `mmap` with `mapped_len` bytes.
            unsafe { munmap(self.mapped, self.mapped_len) };
        }
    }
}

impl DrmSurface {
    fn open(path: &str) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("cannot open {path}: {e}"))?;
        let fd = file.as_raw_fd();

        let mut resources = GetResources::default();
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_GETRESOURCES,
            &mut resources as *mut _ as *mut u8,
            "GETRESOURCES",
        )?;
        if resources.count_crtcs == 0 || resources.count_connectors == 0 {
            return Err("the DRM device has no CRTC or connector".to_string());
        }

        let mut crtc_ids = vec![0u32; resources.count_crtcs as usize];
        let mut connector_ids = vec![0u32; resources.count_connectors as usize];
        let mut encoder_ids = vec![0u32; resources.count_encoders as usize];
        let mut fb_ids = vec![0u32; resources.count_fbs as usize];
        resources.crtc_id_ptr = crtc_ids.as_mut_ptr() as u64;
        resources.connector_id_ptr = connector_ids.as_mut_ptr() as u64;
        resources.encoder_id_ptr = encoder_ids.as_mut_ptr() as u64;
        resources.fb_id_ptr = fb_ids.as_mut_ptr() as u64;
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_GETRESOURCES,
            &mut resources as *mut _ as *mut u8,
            "GETRESOURCES (ids)",
        )?;
        let crtc_id = crtc_ids[0];
        let connector_id = connector_ids[0];

        // Query the connector first so the kernel probes its current mode.
        #[repr(C)]
        #[derive(Default)]
        struct GetConnector {
            encoders_ptr: u64,
            modes_ptr: u64,
            props_ptr: u64,
            prop_values_ptr: u64,
            count_modes: u32,
            count_props: u32,
            count_encoders: u32,
            encoder_id: u32,
            connector_id: u32,
            connector_type: u32,
            connector_type_id: u32,
            connection: u32,
            mm_width: u32,
            mm_height: u32,
            subpixel: u32,
        }
        let mut connector = GetConnector {
            connector_id,
            ..Default::default()
        };
        let _ = check_ioctl(
            fd,
            0xc044_64a7,
            &mut connector as *mut _ as *mut u8,
            "GETCONNECTOR",
        );

        let width = if resources.max_width > 0 {
            resources.max_width
        } else {
            1024
        };
        let height = if resources.max_height > 0 {
            resources.max_height
        } else {
            768
        };

        let mut dumb = CreateDumb {
            width,
            height,
            bpp: 32,
            ..Default::default()
        };
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_CREATE_DUMB,
            &mut dumb as *mut _ as *mut u8,
            "CREATE_DUMB",
        )?;
        let mut fb = AddFb {
            width,
            height,
            pitch: dumb.pitch,
            bpp: 32,
            depth: 24,
            handle: dumb.handle,
            ..Default::default()
        };
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_ADDFB,
            &mut fb as *mut _ as *mut u8,
            "ADDFB",
        )?;
        let mut map = MapDumb {
            handle: dumb.handle,
            ..Default::default()
        };
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_MAP_DUMB,
            &mut map as *mut _ as *mut u8,
            "MAP_DUMB",
        )?;

        let mapped_len = dumb.size as usize;
        // SAFETY: `mmap` maps the dumb buffer at the kernel-provided offset.
        let mapped = unsafe {
            mmap(
                std::ptr::null_mut(),
                mapped_len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                map.offset as i64,
            )
        };
        if mapped.is_null() || mapped as isize == -1 {
            return Err(format!(
                "mmap failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut mode = ModeInfo {
            clock: (u64::from(width) * u64::from(height) * 60 / 1000) as u32,
            hdisplay: width as u16,
            hsync_start: width as u16,
            hsync_end: width as u16,
            htotal: width as u16,
            hskew: 0,
            vdisplay: height as u16,
            vsync_start: height as u16,
            vsync_end: height as u16,
            vtotal: height as u16,
            vscan: 0,
            vrefresh: 60,
            flags: 0,
            type_: 0,
            name: [0; 32],
        };
        let label = b"aster-compositor";
        mode.name[..label.len()].copy_from_slice(label);

        let mut connector_list = [connector_id];
        let mut set_crtc = SetCrtc {
            set_connectors_ptr: connector_list.as_mut_ptr() as u64,
            count_connectors: 1,
            crtc_id,
            fb_id: fb.fb_id,
            x: 0,
            y: 0,
            gamma_size: 0,
            mode_valid: 1,
            mode,
        };
        check_ioctl(
            fd,
            DRM_IOCTL_MODE_SETCRTC,
            &mut set_crtc as *mut _ as *mut u8,
            "SETCRTC",
        )?;

        Ok(Self {
            file,
            width,
            height,
            pitch: dumb.pitch,
            fb_id: fb.fb_id,
            mapped,
            mapped_len,
        })
    }

    fn pixel_ptr(&mut self, x: u32, y: u32) -> *mut u32 {
        // SAFETY: The caller keeps x < width and y < height.
        unsafe {
            (self.mapped as *mut u8)
                .add((y * self.pitch + x * 4) as usize)
                .cast::<u32>()
        }
    }

    fn put_pixel(&mut self, x: u32, y: u32, color: u32) {
        if x < self.width && y < self.height {
            // SAFETY: `pixel_ptr` returns a valid pointer inside the mapped buffer.
            unsafe {
                self.pixel_ptr(x, y).write_volatile(color);
            }
        }
    }

    fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        let x0 = x.min(self.width);
        let y0 = y.min(self.height);
        let x1 = x.saturating_add(w).min(self.width);
        let y1 = y.saturating_add(h).min(self.height);
        for py in y0..y1 {
            for px in x0..x1 {
                self.put_pixel(px, py, color);
            }
        }
    }

    fn stroke_rect(&mut self, x: u32, y: u32, w: u32, h: u32, thickness: u32, color: u32) {
        self.fill_rect(x, y, w, thickness, color);
        self.fill_rect(x, y + h.saturating_sub(thickness), w, thickness, color);
        self.fill_rect(x, y, thickness, h, color);
        self.fill_rect(x + w.saturating_sub(thickness), y, thickness, h, color);
    }

    fn draw_text(&mut self, x: u32, y: u32, text: &str, color: u32, scale: u32) {
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = glyph_for(ch);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if bits & (0x80 >> col) != 0 {
                        self.fill_rect(
                            cursor_x + col as u32 * scale,
                            y + row as u32 * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
            cursor_x += 6 * scale;
        }
    }

    fn draw_cursor(&mut self, x: u32, y: u32) {
        const SHAPE: [&str; 16] = [
            "X           ",
            "XX          ",
            "X#X         ",
            "X##X        ",
            "X###X       ",
            "X####X      ",
            "X#####X     ",
            "X######X    ",
            "X#######X   ",
            "X########X  ",
            "X#####XXXXX ",
            "X##X##X     ",
            "X#X X##X    ",
            "XX  X##X    ",
            "X    X##X   ",
            "     X##X   ",
        ];
        for (row, line) in SHAPE.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                let color = match ch {
                    'X' => 0x0010_1010,
                    '#' => 0x00ff_ffff,
                    _ => continue,
                };
                self.put_pixel(
                    x + col as u32,
                    y + row as u32,
                    color,
                );
            }
        }
    }

    fn draw_desktop(&mut self, cursor_x: u32, cursor_y: u32, frame: u32) {
        let width = self.width;
        let height = self.height;

        // Desktop background: deep blue with a lighter top band.
        self.fill_rect(0, 0, width, height, 0x001a_2b_3c);
        self.fill_rect(0, 0, width, 36, 0x0024_3b_53);

        // Top panel label and clock marker.
        self.draw_text(16, 12, "ASTERINAS DESKTOP", 0x00e6_f0ff, 2);
        self.draw_text(width.saturating_sub(120), 12, "12:00", 0x00e6_f0ff, 2);

        // Desktop icons on the left.
        for i in 0..4u32 {
            let x = 24;
            let y = 64 + i * 96;
            let colors = [0x00c0_394b, 0x003d_8b5a, 0x00b0_6a2b, 0x006a_4bb0];
            self.fill_rect(x, y, 52, 52, colors[i as usize % colors.len()]);
            self.stroke_rect(x, y, 52, 52, 2, 0x00f0_f0f0);
            self.draw_text(x, y + 58, "ICON", 0x00df_e7f0, 1);
        }

        // Window frame and terminal interior.
        let win_x = (width / 6).max(80);
        let win_y = (height / 8).max(64);
        let win_w = (width * 3 / 4).min(width.saturating_sub(win_x + 24));
        let win_h = (height * 3 / 5).min(height.saturating_sub(win_y + 24));
        self.fill_rect(win_x + 8, win_y + 8, win_w, win_h, 0x0008_1018);
        self.fill_rect(win_x, win_y, win_w, win_h, 0x0012_1a24);
        self.stroke_rect(win_x, win_y, win_w, win_h, 4, 0x0040_9eff);
        self.fill_rect(win_x + 4, win_y + 4, win_w - 8, 34, 0x0020_3048);
        self.draw_text(win_x + 16, win_y + 12, "TERMINAL - ASTER-SH", 0x00ff_ffff, 2);
        // Window controls.
        let controls = [0x00ff_5f56, 0x00ff_bd2e, 0x0027_c93f];
        for (i, color) in controls.iter().enumerate() {
            self.fill_rect(
                win_x + win_w - 96 + i as u32 * 28,
                win_y + 12,
                18,
                18,
                *color,
            );
        }
        let text_x = win_x + 24;
        let mut text_y = win_y + 60;
        let lines = [
            "aster> uname -a",
            "Asterinas rust-host 6.6.0 x86_64",
            "aster> ls /drives/C",
            "Program Files  ProgramData  Users  Windows",
            "aster> compositor running on /dev/dri/card0",
            "aster> _",
        ];
        for line in lines {
            self.draw_text(text_x, text_y, line, 0x00c8_ffd0, 2);
            text_y += 28;
        }

        // Cursor sprite and a small movement marker.
        if frame > 0 {
            self.fill_rect(
                cursor_x.saturating_sub(24),
                cursor_y.saturating_sub(24),
                6,
                6,
                0x00ff_ea00,
            );
        }
        self.draw_cursor(cursor_x, cursor_y);
    }

    fn read_pixel(&self, x: u32, y: u32) -> u32 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        // SAFETY: The pointer is inside the mapped dumb buffer.
        unsafe { (self.mapped as *const u32).add((y * (self.pitch / 4) + x) as usize).read_volatile() }
    }

    fn present(&mut self) -> Result<(), String> {
        let mut dirty = DirtyFb {
            fb_id: self.fb_id,
            ..Default::default()
        };
        check_ioctl(
            self.file.as_raw_fd(),
            DRM_IOCTL_MODE_DIRTYFB,
            &mut dirty as *mut _ as *mut u8,
            "DIRTYFB",
        )
    }
}

fn glyph_for(ch: char) -> [u8; 7] {
    match ch {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '-' => [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        ':' => [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        '0'..='9' => {
            const DIGITS: [[u8; 7]; 10] = [
                [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
                [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
                [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
                [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
                [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
                [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
                [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
                [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
                [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
                [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
            ];
            DIGITS[(ch as u8 - b'0') as usize]
        }
        'A'..='Z' => {
            let index = (ch as u8 - b'A') as usize;
            const LETTERS: [[u8; 7]; 26] = [
                [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
                [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
                [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
                [0x1c, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1c],
                [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
                [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
                [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
                [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
                [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
                [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
                [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
                [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
                [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
                [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
                [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
                [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
                [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
                [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
                [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
                [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
                [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
                [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
                [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
                [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
                [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
                [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
            ];
            LETTERS[index]
        }
        'a'..='z' => {
            let upper = ch.to_ascii_uppercase();
            glyph_for(upper)
        }
        _ => [0x1f, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1f],
    }
}

struct InputState {
    files: Vec<File>,
}

impl InputState {
    fn open() -> Self {
        let mut files = Vec::new();
        for index in 0..8 {
            let path = format!("/dev/input/event{index}");
            if let Ok(file) = OpenOptions::new()
                .read(true)
                .custom_flags(0x800) // O_NONBLOCK
                .open(&path)
            {
                files.push(file);
            }
        }
        Self { files }
    }

    fn poll_mouse(&mut self, x: u32, y: u32, width: u32, height: u32) -> Option<(u32, u32)> {
        let mut moved = false;
        let mut new_x = x;
        let mut new_y = y;
        let mut buffer = [0u8; 24 * 16];
        for file in &mut self.files {
            let Ok(n) = file.read(&mut buffer) else {
                continue;
            };
            for chunk in buffer[..n].chunks_exact(24) {
                let event_type = u16::from_ne_bytes([chunk[16], chunk[17]]);
                let code = u16::from_ne_bytes([chunk[18], chunk[19]]);
                let value = i32::from_ne_bytes([
                    chunk[20], chunk[21], chunk[22], chunk[23],
                ]);
                if event_type == 2 {
                    match code {
                        0 => {
                            new_x = (new_x as i32 + value).clamp(0, width as i32 - 1) as u32;
                            moved = true;
                        }
                        1 => {
                            new_y = (new_y as i32 + value).clamp(0, height as i32 - 1) as u32;
                            moved = true;
                        }
                        _ => {}
                    }
                } else if event_type == 1 && code == 0x110 && value == 1 {
                    moved = true;
                }
            }
        }
        moved.then_some((new_x, new_y))
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let once = args.iter().any(|a| a == "--once");
    let mut cursor_x = args
        .iter()
        .position(|a| a == "--cursor")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(160);
    let mut cursor_y = args
        .iter()
        .position(|a| a == "--cursor")
        .and_then(|i| args.get(i + 2))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(120);

    let mut surface = match DrmSurface::open("/dev/dri/card0") {
        Ok(surface) => surface,
        Err(err) => {
            eprintln!("aster-compositor: {err}");
            std::process::exit(1);
        }
    };

    let mut frame = 0u32;
    surface.draw_desktop(cursor_x, cursor_y, frame);
    let present_rc = surface.present();
    println!(
        "aster-compositor: initialized {}x{} card0 cursor=({}, {}) present={:?} pixel(301,242)={:#x}",
        surface.width, surface.height, cursor_x, cursor_y, present_rc, surface.read_pixel(301, 242)
    );
    let _ = std::io::stdout().flush();

    if once {
        thread::sleep(Duration::from_millis(100));
        return;
    }

    let mut input = InputState::open();
    loop {
        if let Some((nx, ny)) = input.poll_mouse(cursor_x, cursor_y, surface.width, surface.height)
        {
            cursor_x = nx;
            cursor_y = ny;
            frame = frame.wrapping_add(1);
            surface.draw_desktop(cursor_x, cursor_y, frame);
            let present_rc = surface.present();
            println!(
                "aster-compositor: cursor=({cursor_x}, {cursor_y}) present={:?} pixel(301,242)={:#x}",
                present_rc, surface.read_pixel(301, 242)
            );
        } else if frame == 0 {
            // Keep the initial frame deterministic until an input event arrives.
            thread::sleep(Duration::from_millis(16));
        } else {
            thread::sleep(Duration::from_millis(8));
        }
    }
}
