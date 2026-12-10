//! Terminal output: colour only on a terminal, and never with `NO_COLOR`.

use std::io::IsTerminal;

fn color() -> bool {
    std::env::var_os("NO_COLOR").is_none()
        && (std::io::stdout().is_terminal()
            || std::env::var_os("SKILLSARENA_FORCE_COLOR").is_some())
}

fn paint(code: &str, s: &str) -> String {
    if color() {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str) -> String {
    paint("1", s)
}
pub fn dim(s: &str) -> String {
    paint("2", s)
}
pub fn green(s: &str) -> String {
    paint("32", s)
}
pub fn red(s: &str) -> String {
    paint("31", s)
}
pub fn yellow(s: &str) -> String {
    paint("33", s)
}
pub fn cyan(s: &str) -> String {
    paint("36", s)
}
pub fn magenta(s: &str) -> String {
    paint("35", s)
}

pub fn error(msg: &str) {
    let tag = if std::env::var_os("NO_COLOR").is_none() && std::io::stderr().is_terminal() {
        "\x1b[31merror\x1b[0m"
    } else {
        "error"
    };
    eprintln!("{tag}: {msg}");
}

/// A 0–1 value as a small bar.
pub fn bar(v: f64, width: usize) -> String {
    let filled = ((v.clamp(0.0, 1.0)) * width as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), dim(&"░".repeat(width - filled)))
}
