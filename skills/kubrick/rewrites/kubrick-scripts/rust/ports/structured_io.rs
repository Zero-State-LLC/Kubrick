include!("../common.rs");

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let path = flag_value(&args, "--path").unwrap_or_default();
    match load_mapping_file(&path) {
        Ok(v) => println!("{}", dumps_indent2(&v)),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
