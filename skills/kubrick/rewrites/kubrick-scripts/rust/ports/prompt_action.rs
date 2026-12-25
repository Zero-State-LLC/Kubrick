include!("../common.rs");

fn as_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn stem(word: &str) -> String {
    word.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || *c == '-').collect()
}

fn verbs() -> &'static [&'static str] {
    &[
        "blinks", "crosses", "drops", "grabs", "holds", "hops", "leans", "lifts",
        "looks", "opens", "press", "presses", "reaches", "runs", "sits", "skids",
        "springs", "stands", "stays", "steps", "turns", "types", "walks",
    ]
}

fn authored_sentence(value: &Value) -> String {
    if let Value::Str(s) = value {
        return s.trim().to_string();
    }
    if value.as_map().is_none() {
        return String::new();
    }
    let subject = as_text(value.get("subject"));
    let verb = as_text(value.get("verb"));
    let path = {
        let a = as_text(value.get("path_or_change"));
        if !a.is_empty() { a } else {
            let b = as_text(value.get("path"));
            if !b.is_empty() { b } else { as_text(value.get("magnitude")) }
        }
    };
    if subject == "evidenced subject" && verb == "changes" && path.is_empty() {
        return String::new();
    }
    if !path.is_empty() && path != subject && path != verb {
        return path;
    }
    let parts: Vec<String> = [subject.clone(), verb.clone(), as_text(value.get("object"))]
        .into_iter().filter(|p| !p.is_empty()).collect();
    if subject == "evidenced subject" && verb == "changes" {
        return String::new();
    }
    parts.join(" ")
}

fn from_sentence(sentence: &str) -> Value {
    let words: Vec<&str> = sentence.split_whitespace().collect();
    let index = words.iter().position(|w| verbs().contains(&stem(w).as_str()));
    match index {
        None => Value::Map(vec![
            ("subject".into(), Value::Str(sentence.into())),
            ("verb".into(), Value::Str(String::new())),
            ("object".into(), Value::Str(String::new())),
            ("path_or_change".into(), Value::Str(sentence.into())),
        ]),
        Some(i) => Value::Map(vec![
            ("subject".into(), Value::Str(words[..i].join(" "))),
            ("verb".into(), Value::Str(stem(words[i]))),
            ("object".into(), Value::Str(words[i + 1..].join(" "))),
            ("path_or_change".into(), Value::Str(sentence.into())),
        ]),
    }
}

fn structured_action(value: &Value) -> Value {
    let sentence = authored_sentence(value);
    if sentence.is_empty() {
        return Value::Map(vec![
            ("subject".into(), Value::Str(String::new())),
            ("verb".into(), Value::Str(String::new())),
            ("object".into(), Value::Str(String::new())),
            ("path_or_change".into(), Value::Str(String::new())),
        ]);
    }
    if value.as_map().is_some() {
        let mut subject = as_text(value.get("subject"));
        let mut verb = as_text(value.get("verb"));
        let obj = as_text(value.get("object"));
        if subject == "evidenced subject" { subject.clear(); }
        if verb == "changes" && obj.is_empty() { verb.clear(); }
        if !subject.is_empty() || !verb.is_empty() || !obj.is_empty() {
            return Value::Map(vec![
                ("subject".into(), Value::Str(subject)),
                ("verb".into(), Value::Str(verb)),
                ("object".into(), Value::Str(obj)),
                ("path_or_change".into(), Value::Str(sentence)),
            ]);
        }
    }
    from_sentence(&sentence)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "null".into());
    let value = parse_json(&raw).unwrap_or(Value::Null);
    if call == "authored_sentence" {
        println!("{}", authored_sentence(&value));
    } else {
        println!("{}", dumps_indent2(&structured_action(&value)));
    }
}
