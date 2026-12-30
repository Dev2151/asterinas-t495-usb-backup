// SPDX-License-Identifier: MPL-2.0

//! Minimal PID 1 for Asterinas.
//!
//! Builds the Windows-style/FHS VFS layout, mounts the pseudo filesystems,
//! sets XDG environment variables, and runs the init command.

use std::env;
use std::ffi::CString;
use std::fs;
use std::os::raw::c_char;
use std::os::unix::fs::{symlink, FileTypeExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

extern "C" {
    fn mount(
        source: *const c_char,
        target: *const c_char,
        filesystemtype: *const c_char,
        mountflags: u64,
        data: *const c_char,
    ) -> i32;
    fn umount(target: *const c_char) -> i32;
}

fn mount_fs(source: &str, target: &str, fstype: &str, flags: u64) {
    let Ok(source_c) = CString::new(source) else { return };
    let Ok(target_c) = CString::new(target) else { return };
    let Ok(fstype_c) = CString::new(fstype) else { return };
    let rc = unsafe { mount(source_c.as_ptr(), target_c.as_ptr(), fstype_c.as_ptr(), flags, std::ptr::null()) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        // Busy mounts are fine (already mounted by an earlier step).
        if err.raw_os_error() != Some(16) {
            eprintln!("rust-init: mount {fstype} on {target} failed: {err}");
        }
    }
}

fn rooted(root: &Path, absolute: &str) -> PathBuf {
    root.join(absolute.trim_start_matches('/'))
}

fn create_dirs(root: &Path) {
    for dir in vfs_layout::plan().dirs {
        let path = rooted(root, dir);
        if let Err(err) = fs::create_dir_all(&path) {
            eprintln!("rust-init: cannot create {}: {err}", path.display());
        }
    }
}

fn create_symlinks(root: &Path) {
    for entry in vfs_layout::plan().symlinks {
        let link_path = rooted(root, entry.link);
        if let Some(parent) = link_path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                eprintln!("rust-init: cannot create {}: {err}", parent.display());
                continue;
            }
        }
        match fs::symlink_metadata(&link_path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    let _ = fs::remove_file(&link_path);
                } else {
                    continue;
                }
            }
            Err(_) => {}
        }
        if let Err(err) = symlink(entry.target, &link_path) {
            eprintln!("rust-init: cannot symlink {} -> {}: {err}", link_path.display(), entry.target);
        }
    }
}

fn apply_layout(root: &Path) {
    create_dirs(root);
    create_symlinks(root);
}

fn mount_pseudo_filesystems() {
    for dir in ["/proc", "/sys", "/sys/fs/cgroup", "/sys/kernel/config", "/dev", "/tmp", "/ramfs"] {
        let _ = fs::create_dir_all(dir);
    }

    mount_fs("none", "/sys", "sysfs", 0);
    mount_fs("none", "/proc", "proc", 0);
    mount_fs("none", "/sys/fs/cgroup", "cgroup2", 0);
    mount_fs("none", "/sys/kernel/config", "configfs", 0);
    mount_fs("devtmpfs", "/dev", "devtmpfs", 0);

    // Create these after devtmpfs is mounted. A devtmpfs mount hides any
    // directories that existed on the root filesystem before the mount.
    let _ = fs::create_dir_all("/dev/pts");
    let _ = fs::create_dir_all("/dev/shm");
    mount_fs("tmpfs", "/dev/shm", "tmpfs", 0);
    mount_fs("devpts", "/dev/pts", "devpts", 0);
    let _ = fs::set_permissions("/dev/shm", fs::Permissions::from_mode(0o1777));
    let _ = fs::set_permissions("/dev/pts/ptmx", fs::Permissions::from_mode(0o0666));

    // Match the initramfs layout expected by the Linux devpts convention.
    let ptmx = Path::new("/dev/ptmx");
    match fs::symlink_metadata(ptmx) {
        Ok(meta) if meta.file_type().is_symlink() => {}
        Ok(_) => {}
        Err(_) => {
            let _ = symlink("pts/ptmx", ptmx);
        }
    }

    // Mount the Arch compatibility disk. It may appear as any /dev/vd* device
    // depending on how many virtio-blk drives the host attaches before it.
    let _ = fs::create_dir_all("/compat/arch");
    // Candidate block devices: virtio-blk (vd*) and NVMe (nvme*n1).
    let mut candidates: Vec<String> = Vec::new();
    for letter in b'a'..=b'z' {
        candidates.push(format!("/dev/vd{}", letter as char));
    }
    for n in 0..=4u8 {
        candidates.push(format!("/dev/nvme{}n1", n));
    }
    for dev in &candidates {
        let is_blk = Path::new(dev)
            .metadata()
            .map(|m| m.file_type().is_block_device())
            .unwrap_or(false);
        if !is_blk {
            continue;
        }
        // Already mounted and populated: stop.
        if Path::new("/compat/arch").join("usr/bin/pacman").exists() {
            break;
        }
        // Unmount any previous (wrong) disk before trying the next.
        let target_c = CString::new("/compat/arch").unwrap();
        unsafe { umount(target_c.as_ptr()) };
        mount_fs(dev, "/compat/arch", "ext2", 0);
        if Path::new("/compat/arch").join("usr/bin/pacman").exists() {
            eprintln!("rust-init: mounted Arch disk at /compat/arch from {dev}");
            // Provide the dynamic linker at the path expected by Arch binaries.
            let link = Path::new("/lib64/ld-linux-x86-64.so.2");
            if fs::symlink_metadata(link).is_err() {
                let _ = symlink("/compat/arch/lib64/ld-linux-x86-64.so.2", link);
            }
            // Expose Arch config/data at the standard paths expected by Arch tools.
            let _ = fs::create_dir_all("/usr/share");
            let _ = fs::create_dir_all("/run/dbus");
            // pacman's DownloadUser defaults to a nonexistent 'alpm' account.
            let pacman_conf = Path::new("/compat/arch/etc/pacman.conf");
            if pacman_conf.exists() {
                if let Ok(s) = fs::read_to_string(pacman_conf) {
                    let s = s.replace("DownloadUser", "#DownloadUser");
                    let _ = fs::write(pacman_conf, s);
                }
            }
            for (link, target) in [
                ("/etc/pacman.conf", "/compat/arch/etc/pacman.conf"),
                ("/etc/pacman.d", "/compat/arch/etc/pacman.d"),
                ("/usr/share/dbus-1", "/compat/arch/usr/share/dbus-1"),
            ] {
                if fs::symlink_metadata(link).is_err() {
                    let _ = symlink(target, link);
                }
            }
            break;
        }
    }
    if Path::new("/dev/vdb").metadata().map(|m| m.file_type().is_block_device()).unwrap_or(false) {
        let _ = fs::create_dir_all("/exfat");
        mount_fs("/dev/vdb", "/exfat", "exfat", 0);
    }
}

fn setup_environment() {
    const VARS: &[(&str, &str)] = &[
        ("HOME", "/drives/C/Users/user"),
        ("USER", "user"),
        ("XDG_DESKTOP_DIR", "/drives/C/Users/user/Desktop"),
        ("XDG_DOCUMENTS_DIR", "/drives/C/Users/user/Documents"),
        ("XDG_DOWNLOAD_DIR", "/drives/C/Users/user/Downloads"),
        ("XDG_MUSIC_DIR", "/drives/C/Users/user/Music"),
        ("XDG_PICTURES_DIR", "/drives/C/Users/user/Pictures"),
        ("XDG_VIDEOS_DIR", "/drives/C/Users/user/Videos"),
        ("XDG_CONFIG_HOME", "/drives/C/Users/user/AppData/Roaming"),
        ("XDG_DATA_HOME", "/drives/C/Users/user/AppData/Local"),
        ("XDG_CACHE_HOME", "/drives/C/Users/user/AppData/Local/cache"),
        ("PATH", "/usr/bin:/usr/sbin:/bin:/sbin:/drives/C/Windows/System32/usr-bin"),
        ("COMPAT_ROOT", "/compat/arch"),
        ("ARCH_ROOT", "/compat/arch"),
        ("XDG_RUNTIME_DIR", "/run/user/0"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ];
    for (key, value) in VARS {
        // SAFETY: rust-init is single-threaded here.
        unsafe { env::set_var(key, value) };
    }
}

fn run_init_script() -> Option<ExitStatus> {
    let script = Path::new("/etc/aster-init.sh");
    if !script.exists() {
        return None;
    }
    let args: Vec<String> = env::args().skip(1).collect();
    let status = Command::new("/bin/sh")
        .arg(script)
        .args(&args)
        .status();
    match status {
        Ok(status) => Some(status),
        Err(err) => {
            eprintln!("rust-init: cannot run {}: {err}", script.display());
            None
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 3 && args[1] == "--root" {
        apply_layout(Path::new(&args[2]));
        return;
    }
    if args.iter().any(|a| a == "--print-plan") {
        for dir in vfs_layout::plan().dirs {
            println!("dir {dir}");
        }
        for link in vfs_layout::plan().symlinks {
            println!("link {} -> {}", link.link, link.target);
        }
        return;
    }

    mount_pseudo_filesystems();
    apply_layout(Path::new("/"));
    setup_environment();
    println!("rust-init: mounts and VFS layout ready");

    if let Some(status) = run_init_script() {
        println!("rust-init: init script exited: {status}");
    } else {
        let args: Vec<String> = env::args().skip(1).collect();
        if !args.is_empty() {
            let status = Command::new(&args[0]).args(&args[1..]).status();
            if let Ok(status) = status {
                println!("rust-init: command exited: {status}");
            }
        }
    }

    // PID 1 must not exit. Keep the kernel alive; the test script normally powers off.
    loop {
        std::thread::park();
    }
}
