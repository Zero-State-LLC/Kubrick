include!("../common.rs");

fn field_label(field: &str) -> String {
    if field == "motif_ownership" {
        return "motif ownership".into();
    }
    if let Some(stem) = field.strip_suffix("_states") {
        return format!("{} state", stem.replace('_', " "));
    }
    field.replace('_', " ")
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let field = flag_value(&args, "--field").unwrap_or_default();
    println!("{}", field_label(&field));
}
