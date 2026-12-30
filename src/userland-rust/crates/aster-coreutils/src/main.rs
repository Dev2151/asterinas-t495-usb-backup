// SPDX-License-Identifier: MPL-2.0

//! Small multi-call coreutils for the Asterinas Rust userland.
//!
//! Run as `aster-coreutils <command> [args...]` or through a symlink whose
//! file name is the command.

use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().collect();
    let invoked = Path::new(&args[0])
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("aster-coreutils")
        .to_string();

    let (cmd, rest): (String, Vec<String>) = if invoked == "aster-coreutils" {
        if args.len() < 2 {
            eprintln!("usage: aster-coreutils <command> [args...]");
            return ExitCode::from(2);
        }
        let cmd = args.remove(1);
        args.remove(0);
        (cmd, args)
    } else {
        (invoked, args.split_off(1))
    };

    let result = match cmd.as_str() {
        "ls" => cmd_ls(&rest),
        "cat" => cmd_cat(&rest),
        "echo" => cmd_echo(&rest),
        "mkdir" => cmd_mkdir(&rest),
        "rm" => cmd_rm(&rest),
        "cp" => cmd_cp(&rest),
        "mv" => cmd_mv(&rest),
        "touch" => cmd_touch(&rest),
        "pwd" => cmd_pwd(),
        "uname" => cmd_uname(&rest),
        "sleep" => cmd_sleep(&rest),
        "wc" => cmd_wc(&rest),
        "head" => cmd_head(&rest),
        "true" => Ok(()),
        "false" => Err("false".to_string()),
        "help" | "--help" => {
            println!("aster-coreutils commands: ls cat echo mkdir rm cp mv touch pwd uname sleep wc head true false");
            Ok(())
        }
        _ => Err(format!("unknown command: {cmd}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            if !err.is_empty() {
                eprintln!("{cmd}: {err}");
            }
            ExitCode::from(1)
        }
    }
}

fn cmd_ls(args: &[String]) -> Result<(), String> {
    let long = args.iter().any(|a| a == "-l" || a == "-la" || a == "-al");
    let all = args.iter().any(|a| a == "-a" || a == "-la" || a == "-al");
    let targets: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let targets: Vec<String> = if targets.is_empty() {
        vec![".".to_string()]
    } else {
        targets.iter().map(|s| (*s).clone()).collect()
    };

    for (idx, target) in targets.iter().enumerate() {
        if targets.len() > 1 {
            if idx != 0 {
                println!();
            }
            println!("{target}:");
        }
        let meta = fs::symlink_metadata(target).map_err(|e| e.to_string())?;
        if !meta.is_dir() {
            print_entry(target, meta, long);
            continue;
        }
        let mut entries: Vec<_> = fs::read_dir(target)
            .map_err(|e| e.to_string())?
            .filter_map(|entry| entry.ok())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        if all {
            print_entry(".", fs::symlink_metadata(target).map_err(|e| e.to_string())?, long);
            if let Some(parent) = Path::new(target).parent() {
                if !parent.as_os_str().is_empty() {
                    if let Ok(m) = fs::symlink_metadata(parent) {
                        print_entry("..", m, long);
                    }
                }
            }
        }
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !all && name.starts_with('.') {
                continue;
            }
            let meta = entry.metadata().or_else(|_| fs::symlink_metadata(entry.path()));
            if let Ok(meta) = meta {
                print_entry(&name, meta, long);
            }
        }
    }
    Ok(())
}

fn print_entry(name: &str, meta: fs::Metadata, long: bool) {
    if long {
        let kind = if meta.is_dir() {
            'd'
        } else if meta.file_type().is_symlink() {
            'l'
        } else {
            '-'
        };
        let size = meta.len();
        println!("{kind} {:>8} {name}", size);
    } else {
        println!("{name}");
    }
}

fn cmd_cat(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("missing file operand".to_string());
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for path in args {
        let mut file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let mut buf = [0u8; 8192];
        loop {
            let n = file.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn cmd_echo(args: &[String]) -> Result<(), String> {
    let mut newline = true;
    let mut start = 0;
    if args.first().map(|s| s.as_str()) == Some("-n") {
        newline = false;
        start = 1;
    }
    let line = args[start..].join(" ");
    if newline {
        println!("{line}");
    } else {
        print!("{line}");
        let _ = std::io::stdout().flush();
    }
    Ok(())
}

fn cmd_mkdir(args: &[String]) -> Result<(), String> {
    let parents = args.iter().any(|a| a == "-p");
    let dirs: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if dirs.is_empty() {
        return Err("missing operand".to_string());
    }
    for dir in dirs {
        if parents {
            fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
        } else {
            fs::create_dir(dir).map_err(|e| format!("{dir}: {e}"))?;
        }
    }
    Ok(())
}

fn cmd_rm(args: &[String]) -> Result<(), String> {
    let recursive = args.iter().any(|a| a.starts_with('-') && a.contains('r'));
    let force = args.iter().any(|a| a.starts_with('-') && a.contains('f'));
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if paths.is_empty() && !force {
        return Err("missing operand".to_string());
    }
    for path in paths {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(_) if force => continue,
            Err(e) => return Err(format!("{path}: {e}")),
        };
        let result = if meta.is_dir() {
            if !meta.file_type().is_symlink() && recursive {
                fs::remove_dir_all(path)
            } else {
                fs::remove_dir(path)
            }
        } else {
            fs::remove_file(path)
        };
        if let Err(e) = result {
            if !force {
                return Err(format!("{path}: {e}"));
            }
        }
    }
    Ok(())
}

fn copy_path(src: &Path, dst: &Path, recursive: bool) -> Result<(), String> {
    let meta = fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if meta.is_dir() {
        if !recursive {
            return Err(format!("{}: is a directory (use -r)", src.display()));
        }
        fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_path(&entry.path(), &dst.join(entry.file_name()), true)?;
        }
        return Ok(());
    }
    let data = fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
    fs::write(dst, data).map_err(|e| format!("{}: {e}", dst.display()))?;
    Ok(())
}

fn cmd_cp(args: &[String]) -> Result<(), String> {
    let recursive = args.iter().any(|a| a.starts_with('-') && a.contains('r'));
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if paths.len() != 2 {
        return Err("usage: cp [-r] source dest".to_string());
    }
    let dst = Path::new(paths[1]);
    copy_path(Path::new(paths[0]), dst, recursive)
}

fn cmd_mv(args: &[String]) -> Result<(), String> {
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if paths.len() != 2 {
        return Err("usage: mv source dest".to_string());
    }
    let src = Path::new(paths[0]);
    let dst = Path::new(paths[1]);
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_path(src, dst, true)?;
            let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
            if meta.is_dir() && !meta.file_type().is_symlink() {
                fs::remove_dir_all(src).map_err(|e| e.to_string())
            } else {
                fs::remove_file(src).map_err(|e| e.to_string())
            }
        }
    }
}

fn cmd_touch(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("missing file operand".to_string());
    }
    for path in args {
        if Path::new(path).exists() {
            let _ = fs::OpenOptions::new()
                .read(true)
                .append(true)
                .open(path)
                .map_err(|e| format!("{path}: {e}"))?;
        } else {
            File::create(path).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    Ok(())
}

fn cmd_pwd() -> Result<(), String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    println!("{}", cwd.display());
    Ok(())
}

fn cmd_uname(args: &[String]) -> Result<(), String> {
    let all = args.iter().any(|a| a == "-a");
    let any_flag = args.iter().any(|a| a.starts_with('-'));
    let uname = |field: &str| -> String {
        let _ = field;
        String::new()
    };
    let _ = uname;
    if all {
        println!("Asterinas rust-host 6.6.0 asterinas x86_64");
    } else if !any_flag {
        println!("Asterinas");
    } else {
        let mut parts = Vec::new();
        for arg in args {
            match arg.as_str() {
                "-s" => parts.push("Asterinas".to_string()),
                "-n" => parts.push("rust-host".to_string()),
                "-r" => parts.push("6.6.0".to_string()),
                "-m" => parts.push("x86_64".to_string()),
                "-o" => parts.push("Asterinas".to_string()),
                _ => {}
            }
        }
        println!("{}", parts.join(" "));
    }
    Ok(())
}

fn cmd_sleep(args: &[String]) -> Result<(), String> {
    let seconds: f64 = args
        .first()
        .ok_or_else(|| "missing operand".to_string())?
        .parse()
        .map_err(|_| "invalid duration".to_string())?;
    if seconds < 0.0 || !seconds.is_finite() {
        return Err("invalid duration".to_string());
    }
    std::thread::sleep(Duration::from_secs_f64(seconds));
    Ok(())
}

fn cmd_wc(args: &[String]) -> Result<(), String> {
    let only_lines = args.iter().any(|a| a == "-l");
    let only_words = args.iter().any(|a| a == "-w");
    let only_bytes = args.iter().any(|a| a == "-c");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if files.is_empty() {
        let mut input = String::new();
        std::io::stdin()
            .read_to_string(&mut input)
            .map_err(|e| e.to_string())?;
        let lines = input.lines().count();
        let words = input.split_whitespace().count();
        let bytes = input.len();
        if only_lines {
            println!("{lines}");
        } else if only_words {
            println!("{words}");
        } else if only_bytes {
            println!("{bytes}");
        } else {
            println!("{lines} {words} {bytes}");
        }
        return Ok(());
    }
    for path in files {
        let data = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let text = String::from_utf8_lossy(&data);
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let bytes = data.len();
        if only_lines {
            println!("{lines} {path}");
        } else if only_words {
            println!("{words} {path}");
        } else if only_bytes {
            println!("{bytes} {path}");
        } else {
            println!("{lines} {words} {bytes} {path}");
        }
    }
    Ok(())
}

fn cmd_head(args: &[String]) -> Result<(), String> {
    let mut count = 10usize;
    let mut file: Option<&String> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "-n" {
            let n = iter
                .next()
                .ok_or_else(|| "-n requires a number".to_string())?;
            count = n.parse().map_err(|_| "invalid number".to_string())?;
        } else if !arg.starts_with('-') {
            file = Some(arg);
        }
    }
    if let Some(path) = file {
        let data = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        for line in data.lines().take(count) {
            println!("{line}");
        }
    } else {
        let mut data = String::new();
        std::io::stdin()
            .read_to_string(&mut data)
            .map_err(|e| e.to_string())?;
        for line in data.lines().take(count) {
            println!("{line}");
        }
    }
    Ok(())
}
