// SPDX-License-Identifier: MPL-2.0

//! A small Rust command shell for the Asterinas Rust userland.
//!
//! It supports word splitting with single and double quotes, `;` command
//! separators, `cd`, `pwd`, `export`, `unset`, `exit`, and external commands.
//! It does not implement pipelines or redirection; use `/bin/sh` for scripts.

use std::env;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::Command;

fn main() {
    let interactive = std::io::stdin().is_terminal();
    let mut status = 0;
    let mut lines = io::stdin().lock().lines();
    loop {
        if interactive {
            print!("aster> ");
            let _ = io::stdout().flush();
        }
        let line = match lines.next() {
            Some(Ok(line)) => line,
            Some(Err(_)) => break,
            None => break,
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        for command in split_commands(line) {
            let words = split_words(&command);
            if words.is_empty() {
                continue;
            }
            if let Some(code) = run_builtin(&words) {
                if code == i32::MIN {
                    return;
                }
                status = code;
                continue;
            }
            match Command::new(&words[0]).args(&words[1..]).status() {
                Ok(exit) => status = exit.code().unwrap_or(1),
                Err(err) => {
                    eprintln!("aster-sh: {}: {err}", words[0]);
                    status = 127;
                }
            }
        }
    }
    std::process::exit(status);
}

fn split_commands(line: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            current.push(ch);
            continue;
        }
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            current.push(ch);
            continue;
        }
        if ch == ';' {
            if !current.trim().is_empty() {
                commands.push(current.trim().to_string());
            }
            current.clear();
            continue;
        }
        current.push(ch);
    }
    if !current.trim().is_empty() {
        commands.push(current.trim().to_string());
    }
    commands
}

fn split_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut has_word = false;

    for ch in command.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            has_word = true;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            has_word = true;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            has_word = true;
            continue;
        }
        if ch.is_whitespace() {
            if has_word {
                words.push(std::mem::take(&mut current));
                has_word = false;
            }
            continue;
        }
        current.push(ch);
        has_word = true;
    }
    if has_word {
        words.push(current);
    }
    words
}

fn run_builtin(words: &[String]) -> Option<i32> {
    match words[0].as_str() {
        "exit" => {
            let code = words
                .get(1)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            std::process::exit(code);
        }
        "cd" => {
            let target = words.get(1).map(|s| s.as_str()).unwrap_or("/");
            let result = if target == "-" {
                env::var("OLDPWD")
                    .ok()
                    .map(env::set_current_dir)
                    .unwrap_or_else(|| Err(io::Error::other("OLDPWD is not set")))
            } else {
                env::set_current_dir(target)
            };
            if let Err(err) = result {
                eprintln!("cd: {target}: {err}");
                Some(1)
            } else {
                if let Ok(old) = env::current_dir() {
                    let _ = old;
                }
                Some(0)
            }
        }
        "pwd" => {
            match env::current_dir() {
                Ok(path) => println!("{}", path.display()),
                Err(err) => eprintln!("pwd: {err}"),
            }
            Some(0)
        }
        "export" => {
            for assignment in &words[1..] {
                if let Some((key, value)) = assignment.split_once('=') {
                    // SAFETY: The shell is single-threaded here.
                    unsafe { env::set_var(key, value) };
                }
            }
            Some(0)
        }
        "unset" => {
            for key in &words[1..] {
                // SAFETY: The shell is single-threaded here.
                unsafe { env::remove_var(key) };
            }
            Some(0)
        }
        "echo" => {
            println!("{}", words[1..].join(" "));
            Some(0)
        }
        "env" => {
            for (key, value) in env::vars() {
                println!("{key}={value}");
            }
            Some(0)
        }
        "help" => {
            println!("aster-sh builtins: cd pwd export unset echo env exit help");
            Some(0)
        }
        _ => {
            if words[0].contains('/') || Path::new(&words[0]).exists() {
                None
            } else {
                None
            }
        }
    }
}
