use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_mapping, write_text};
use kubrick_ports::json;
use kubrick_ports::value::Value;
use kubrick_ports::vision_score::{case_of, failed, score_take};

fn main() {
    let args = Args::parse(&[], &[]);
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let document = match load_mapping(input) {
        Ok(v) => v,
        Err(e) => {
            let mut closed = Value::object();
            closed.set("status", Value::str("NOT_COMPUTABLE"));
            closed.set("authority", Value::str("NOT_COMPUTABLE"));
            closed.set("shot_id", Value::str(""));
            closed.set("samples", Value::array());
            closed.set("checks", Value::array());
            closed.set("defects", Value::array());
            closed.set("message", Value::str(e));
            println!("{}", json::dumps_indent2(&closed));
            std::process::exit(2);
        }
    };
    let report = if let Some(case) = args.get("--case") {
        match case_of(&document, case) {
            Some(found) => score_take(&found),
            None => {
                let mut closed = Value::object();
                closed.set("status", Value::str("NOT_COMPUTABLE"));
                closed.set("authority", Value::str("NOT_COMPUTABLE"));
                closed.set("shot_id", Value::str(case));
                closed.set("samples", Value::array());
                closed.set("checks", Value::array());
                closed.set("defects", Value::array());
                closed.set("message", Value::str("case is not in the fixture"));
                println!("{}", json::dumps_indent2(&closed));
                std::process::exit(2);
            }
        }
    } else if matches!(document.get("cases"), Some(Value::Array(_))) {
        let items = document
            .get("cases")
            .and_then(|v| v.as_array())
            .unwrap_or(&[]);
        Value::Array(
            items
                .iter()
                .filter(|x| x.is_object())
                .map(score_take)
                .collect(),
        )
    } else {
        score_take(&document)
    };
    let text = json::dumps_indent2(&report);
    if let Some(out) = args.get("--out") {
        let _ = write_text(out, &(text.clone() + "\n"));
    }
    println!("{}", text);
    std::process::exit(if failed(&report) { 2 } else { 0 });
}
