use std::collections::HashMap;
use std::env;

#[derive(Clone, Debug, Default)]
pub struct Args {
    pub flags: HashMap<String, Vec<String>>,
    pub bools: HashMap<String, bool>,
    pub positionals: Vec<String>,
}

impl Args {
    pub fn parse(bool_flags: &[&str], multi: &[&str]) -> Self {
        let argv: Vec<String> = env::args().skip(1).collect();
        Self::parse_from(&argv, bool_flags, multi)
    }
    pub fn parse_from(argv: &[String], bool_flags: &[&str], multi: &[&str]) -> Self {
        let mut args = Args::default();
        let mut i = 0;
        while i < argv.len() {
            let tok = &argv[i];
            if tok == "--" {
                args.positionals.extend(argv[i + 1..].iter().cloned());
                break;
            }
            if tok.starts_with("--") {
                let (name, inline) = if let Some((n, v)) = tok.split_once('=') {
                    (n.to_string(), Some(v.to_string()))
                } else {
                    (tok.clone(), None)
                };
                if bool_flags.iter().any(|f| *f == name) {
                    args.bools.insert(name, true);
                    i += 1;
                    continue;
                }
                let value = if let Some(v) = inline {
                    v
                } else if i + 1 < argv.len() {
                    i += 1;
                    argv[i].clone()
                } else {
                    String::new()
                };
                args.flags.entry(name.clone()).or_default().push(value);
                if !multi.iter().any(|f| *f == name) {
                    // keep last
                    if let Some(vals) = args.flags.get_mut(&name) {
                        if vals.len() > 1 {
                            let last = vals.pop().unwrap();
                            *vals = vec![last];
                        }
                    }
                }
                i += 1;
                continue;
            }
            args.positionals.push(tok.clone());
            i += 1;
        }
        args
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.flags.get(name).and_then(|v| v.last()).map(|s| s.as_str())
    }
    pub fn get_or<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.get(name).unwrap_or(default)
    }
    pub fn all(&self, name: &str) -> Vec<String> {
        self.flags.get(name).cloned().unwrap_or_default()
    }
    pub fn flag(&self, name: &str) -> bool {
        *self.bools.get(name).unwrap_or(&false)
    }
    pub fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name) || self.flag(name)
    }
}

pub fn require<'a>(args: &'a Args, name: &str) -> Result<&'a str, String> {
    args.get(name)
        .ok_or_else(|| format!("the following arguments are required: {}", name))
}
