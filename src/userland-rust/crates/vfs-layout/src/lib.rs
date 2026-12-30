// SPDX-License-Identifier: MPL-2.0

//! Windows-style drive/path layout over a POSIX FHS tree.
//!
//! This crate has two jobs:
//! - Convert Windows paths such as `C:\Program Files\App` into `/drives/C/Program Files/App`.
//! - Describe the directory and symlink plan used by `rust-init` to build the
//!   dual Windows/FHS personality.

use std::fmt;

/// One directory that must exist in the layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirEntry {
    pub path: &'static str,
}

/// One symbolic link in the layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SymlinkEntry {
    pub link: &'static str,
    pub target: &'static str,
}

/// Complete layout plan applied by `rust-init`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VfsPlan {
    pub dirs: &'static [&'static str],
    pub symlinks: &'static [SymlinkEntry],
}

/// Directory plan for the Windows-style hierarchy.
pub const DIRS: &[&str] = &[
    "/drives",
    "/drives/C",
    "/drives/D",
    "/This PC",
    "/drives/C/Windows",
    "/drives/C/Windows/System32",
    "/drives/C/Windows/Firmware",
    "/drives/C/Program Files",
    "/drives/C/Program Files (x86)",
    "/drives/C/ProgramData",
    "/drives/C/Temp",
    "/drives/C/Users",
    "/drives/C/Users/user",
    "/drives/C/Users/user/Desktop",
    "/drives/C/Users/user/Documents",
    "/drives/C/Users/user/Downloads",
    "/drives/C/Users/user/Music",
    "/drives/C/Users/user/Pictures",
    "/drives/C/Users/user/Videos",
    "/drives/C/Users/user/3D Objects",
    "/drives/C/Users/user/AppData",
    "/drives/C/Users/user/AppData/Roaming",
    "/drives/C/Users/user/AppData/Local",
    "/drives/C/Users/user/AppData/Local/Programs",
    "/drives/C/Users/user/AppData/Local/cache",
    "/drives/C/Users/user/.local",
    "/compat",
    "/compat/arch",
    "/compat/arch/bin",
    "/compat/arch/sbin",
    "/compat/arch/etc",
    "/compat/arch/lib",
    "/compat/arch/usr",
    "/compat/arch/usr/bin",
    "/compat/arch/usr/lib",
    "/compat/arch/var",
    "/compat/arch/var/lib",
    "/compat/arch/var/lib/pacman",
    "/compat/arch/var/cache",
    "/compat/arch/var/cache/pacman",
    "/compat/arch/var/cache/pacman/pkg",
    "/compat/arch/var/log",
    "/compat/arch/tmp",
];

/// Symbolic links that tie the Windows folders to Linux FHS and XDG paths.
pub const SYMLINKS: &[SymlinkEntry] = &[
    SymlinkEntry { link: "/drives/C/Windows/System32/bin", target: "/bin" },
    SymlinkEntry { link: "/drives/C/Windows/System32/sbin", target: "/sbin" },
    SymlinkEntry { link: "/drives/C/Windows/System32/usr-bin", target: "/usr/bin" },
    SymlinkEntry { link: "/drives/C/Windows/System32/usr-lib", target: "/usr/lib" },
    SymlinkEntry { link: "/drives/C/ProgramData/etc", target: "/etc" },
    SymlinkEntry { link: "/drives/C/ProgramData/var-lib", target: "/var/lib" },
    SymlinkEntry { link: "/drives/C/Users/user/.config", target: "AppData/Roaming" },
    SymlinkEntry { link: "/drives/C/Users/user/.local/share", target: "../AppData/Local" },
    SymlinkEntry { link: "/drives/C/Users/user/.local/bin", target: "../AppData/Local/Programs" },
    SymlinkEntry { link: "/drives/C/Users/user/.cache", target: "AppData/Local/cache" },
    SymlinkEntry { link: "/compat/arch/drives", target: "/drives" },
    SymlinkEntry { link: "/compat/arch/dev", target: "/dev" },
    SymlinkEntry { link: "/compat/arch/proc", target: "/proc" },
    SymlinkEntry { link: "/compat/arch/sys", target: "/sys" },
    SymlinkEntry { link: "/compat/arch/run", target: "/run" },
];

/// Returns the static layout plan.
pub fn plan() -> VfsPlan {
    VfsPlan { dirs: DIRS, symlinks: SYMLINKS }
}

/// Error returned when a Windows path cannot be converted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathError(pub &'static str);

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for PathError {}

/// Normalizes a POSIX or Windows path into a POSIX path.
///
/// Windows drive paths are mapped under `/drives/<DRIVE>/`. Backslashes become
/// slashes and duplicate separators, `.` and `..` are resolved.
pub fn normalize_path(input: &str) -> Result<String, PathError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(PathError("empty path"));
    }

    let bytes = input.as_bytes();
    let is_drive = bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':';
    let unprefixed = if is_drive {
        let drive = (bytes[0] as char).to_ascii_uppercase();
        let rest = &input[2..];
        if !rest.is_empty() && rest.as_bytes()[0] != b'\\' && rest.as_bytes()[0] != b'/' {
            return Err(PathError("drive-relative paths are not supported"));
        }
        format!("/drives/{drive}{}", rest.replace('\\', "/"))
    } else {
        input.replace('\\', "/")
    };

    let absolute = unprefixed.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in unprefixed.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !parts.is_empty() {
                    parts.pop();
                } else if absolute {
                    return Err(PathError("path escapes the root"));
                }
            }
            other => parts.push(other),
        }
    }

    let mut result = String::new();
    if absolute {
        result.push('/');
    }
    result.push_str(&parts.join("/"));
    if result.is_empty() {
        result.push('.');
    }
    Ok(result)
}

/// Convenience wrapper for Windows drive paths.
pub fn windows_to_posix(input: &str) -> Result<String, PathError> {
    normalize_path(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn maps_drive_root() {
        assert_eq!(windows_to_posix("C:\\").unwrap(), "/drives/C");
        assert_eq!(windows_to_posix("d:/").unwrap(), "/drives/D");
    }

    #[test]
    fn maps_program_files_and_users() {
        assert_eq!(
            windows_to_posix("C:\\Program Files\\Firefox\\firefox.exe").unwrap(),
            "/drives/C/Program Files/Firefox/firefox.exe"
        );
        assert_eq!(
            windows_to_posix("C:\\Users\\user\\AppData\\Local\\Programs").unwrap(),
            "/drives/C/Users/user/AppData/Local/Programs"
        );
    }

    #[test]
    fn keeps_posix_paths() {
        assert_eq!(windows_to_posix("/usr/bin/").unwrap(), "/usr/bin");
        assert_eq!(windows_to_posix("/home/user/../user/.config").unwrap(), "/home/user/.config");
        assert_eq!(windows_to_posix("/").unwrap(), "/");
    }

    #[test]
    fn resolves_dots_inside_drive() {
        assert_eq!(
            windows_to_posix("C:\\Users\\user\\..\\user\\.\\Documents").unwrap(),
            "/drives/C/Users/user/Documents"
        );
    }

    #[test]
    fn rejects_invalid_paths() {
        assert!(windows_to_posix("").is_err());
        assert!(windows_to_posix("C:relative").is_err());
        assert!(windows_to_posix("/../../etc").is_err());
    }

    #[test]
    fn plan_contains_required_windows_paths() {
        let p = plan();
        for required in [
            "/This PC",
            "/drives/C/Windows/System32",
            "/drives/C/Program Files",
            "/drives/C/Program Files (x86)",
            "/drives/C/ProgramData",
            "/drives/C/Temp",
            "/drives/C/Users/user/Desktop",
            "/drives/C/Users/user/3D Objects",
            "/drives/C/Users/user/AppData/Roaming",
            "/drives/C/Users/user/AppData/Local/Programs",
        ] {
            assert!(p.dirs.contains(&required), "missing {required}");
        }
        assert!(p.symlinks.iter().any(|s| s.link == "/drives/C/ProgramData/etc"));
        assert!(p.symlinks.iter().any(|s| s.link.ends_with("/.config")));
        assert!(p.dirs.contains(&"/compat/arch/var/lib/pacman"));
        assert!(p.dirs.contains(&"/compat/arch/var/cache/pacman/pkg"));
        assert!(p.symlinks.iter().any(|s| s.link == "/compat/arch/dev"));
    }

    #[test]
    fn all_paths_are_normalized_and_absolute() {
        let p = plan();
        for dir in p.dirs {
            assert!(Path::new(dir).is_absolute());
            assert_eq!(normalize_path(dir).unwrap(), *dir);
        }
        for link in p.symlinks {
            assert!(Path::new(link.link).is_absolute());
            assert_eq!(normalize_path(link.link).unwrap(), link.link);
        }
    }
}
