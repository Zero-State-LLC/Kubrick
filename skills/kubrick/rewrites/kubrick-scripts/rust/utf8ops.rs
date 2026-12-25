// Byte-accurate UTF-8 helpers for Blood ports. Blood 0.1.0 re-encodes bytes
// when a String is built one char at a time, so slices go through this tool.
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: utf8ops slice|lines|byte ...");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "slice" => {
            // utf8ops slice SRC START END DST
            let data = fs::read(&args[2]).expect("read src");
            let start: usize = args[3].parse().unwrap_or(0);
            let end: usize = args[4].parse().unwrap_or(data.len());
            let end = end.min(data.len());
            let start = start.min(end);
            fs::write(&args[5], &data[start..end]).expect("write dst");
        }
        "lines" => {
            // utf8ops lines SRC OUTDIR  -> writes 0.txt, 1.txt, ... and count.txt
            let data = fs::read_to_string(&args[2]).unwrap_or_default();
            let out = Path::new(&args[3]);
            fs::create_dir_all(out).ok();
            let mut count = 0usize;
            let bytes = data.as_bytes();
            let mut start = 0usize;
            let mut i = 0usize;
            while i < bytes.len() {
                if bytes[i] == b'\n' {
                    let mut end = i;
                    if end > start && bytes[end - 1] == b'\r' {
                        end -= 1;
                    }
                    fs::write(out.join(format!("{count}.txt")), &bytes[start..end]).ok();
                    count += 1;
                    start = i + 1;
                }
                i += 1;
            }
            if start < bytes.len() {
                fs::write(out.join(format!("{count}.txt")), &bytes[start..]).ok();
                count += 1;
            }
            fs::write(out.join("count.txt"), format!("{count}\n")).ok();
        }
        "byte" => {
            // utf8ops byte N DST  -> write one raw byte
            let n: u8 = args[2].parse().unwrap_or(0);
            fs::write(&args[3], [n]).ok();
        }
        other => {
            let _ = writeln!(io::stderr(), "unknown command {other}");
            std::process::exit(2);
        }
    }
}
