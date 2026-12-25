include!("../common.rs");

use std::process::{Command, Stdio};

fn main() {
    let args = args();
    let script = skill_root().join("scripts").join("adapt_provider.py");
    let mut command = Command::new("python3");
    command.arg(&script);
    for arg in args.iter().skip(1) {
        command.arg(arg);
    }
    command.arg("--provider").arg("grok-imagine");
    command.stdin(Stdio::inherit());
    command.stdout(Stdio::inherit());
    command.stderr(Stdio::inherit());
    let status = command.status().unwrap_or_else(|_| std::process::exit(1));
    std::process::exit(status.code().unwrap_or(1));
}
