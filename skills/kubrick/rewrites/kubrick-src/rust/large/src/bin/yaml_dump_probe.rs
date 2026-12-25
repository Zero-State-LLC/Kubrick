use kcommon::pyyaml::safe_dump;
use kcommon::yamlload::load_structured;
use std::env;
use std::path::PathBuf;

fn main() {
    let path = env::args().nth(1).expect("path");
    let v = load_structured(&PathBuf::from(path)).expect("load");
    print!("{}", safe_dump(&v));
}
