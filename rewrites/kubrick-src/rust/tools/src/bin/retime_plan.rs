use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_structured};
use kubrick_ports::retime::{load_takes, retime};
use kubrick_ports::take_select::parse_take_overrides;
use kubrick_ports::yaml;

fn main() {
    let args = Args::parse(&["--accept-clock-delta"], &["--take"]);
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let overrides = match parse_take_overrides(&args.all("--take")) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(2);
        }
    };
    let document = match load_structured(input) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(4);
        }
    };
    if !document.is_object() {
        eprintln!("retime input must be a mapping");
        std::process::exit(4);
    }
    let takes = load_takes(args.get("--takes")).unwrap_or_default();
    let result = retime(
        &document,
        args.get_or("--provider", "generic"),
        &takes,
        args.flag("--accept-clock-delta"),
        &overrides,
    );
    if let Some(output) = args.get("--output") {
        let _ = write_structured(output, &result);
    } else {
        print!("{}", yaml::dump(&result));
        println!();
    }
    std::process::exit(
        if result.get("status").and_then(|v| v.as_str()) == Some("PROPOSED") {
            0
        } else {
            4
        },
    );
}
