use std::process::Command;
use std::sync::OnceLock;

pub fn python_keeps_option_with_metavar() -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    *KEEP.get_or_init(|| {
        let output = Command::new("python3")
            .args(["-c", "import sys; print(sys.version_info[0], sys.version_info[1])"])
            .output();
        match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut parts = text.split_whitespace();
                let major = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(3);
                let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(12);
                major > 3 || (major == 3 && minor >= 13)
            }
            Err(_) => false,
        }
    })
}

pub fn wrap_usage(prog: &str, parts: &[&str], width: usize) -> String {
    let prefix = "usage: ";
    let usage = format!("{} {}", prog, parts.join(" "));
    if prefix.len() + usage.len() <= width {
        return format!("{}{}\n\n", prefix, usage);
    }
    let indent = " ".repeat(prefix.len() + prog.len() + 1);
    let mut lines: Vec<String> = Vec::new();
    let mut line: Vec<&str> = Vec::new();
    let mut line_len = prefix.len() as i32 - 1;
    let mut all: Vec<&str> = vec![prog];
    all.extend_from_slice(parts);
    for part in all {
        if line_len + 1 + part.len() as i32 > width as i32 && !line.is_empty() {
            lines.push(format!("{}{}", indent, line.join(" ")));
            line.clear();
            line_len = indent.len() as i32 - 1;
        }
        line.push(part);
        line_len += part.len() as i32 + 1;
    }
    if !line.is_empty() {
        lines.push(format!("{}{}", indent, line.join(" ")));
    }
    if let Some(first) = lines.first_mut() {
        *first = first[indent.len()..].to_string();
    }
    format!("{}{}\n\n", prefix, lines.join("\n"))
}

pub fn argparse_width() -> usize {
    let cols = terminal_columns().unwrap_or(80);
    cols.saturating_sub(2).max(1)
}

fn terminal_columns() -> Option<usize> {
    if let Ok(raw) = std::env::var("COLUMNS") {
        if let Ok(cols) = raw.parse::<usize>() {
            if cols > 0 {
                return Some(cols);
            }
        }
    }
    if unsafe { libc_isatty(1) } == 0 {
        return None;
    }
    let mut size = Winsize {
        row: 0,
        col: 0,
        x: 0,
        y: 0,
    };
    let rc = unsafe { libc_ioctl(1, 0x5413, &mut size) };
    if rc == 0 && size.col > 0 {
        Some(size.col as usize)
    } else {
        None
    }
}

#[repr(C)]
struct Winsize {
    row: u16,
    col: u16,
    x: u16,
    y: u16,
}

extern "C" {
    #[link_name = "isatty"]
    fn libc_isatty(fd: i32) -> i32;
    #[link_name = "ioctl"]
    fn libc_ioctl(fd: i32, req: u64, size: *mut Winsize) -> i32;
}
