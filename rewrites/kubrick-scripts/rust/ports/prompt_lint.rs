include!("../common.rs");

fn finding(code: &str, message: &str, suggestion: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("message".into(), Value::Str(format!("{code}: {message}"))),
        ("suggestion".into(), Value::Str(suggestion.into())),
    ])
}

fn word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn boundary_before(text: &str, at: usize) -> bool {
    at == 0 || !word_char(text.as_bytes()[at - 1])
}

fn boundary_after(text: &str, at: usize) -> bool {
    at >= text.len() || !word_char(text.as_bytes()[at])
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let h = hay.to_lowercase();
    let n = needle.to_lowercase();
    h.find(&n)
}

fn has_word(text: &str, word: &str) -> bool {
    let folded = text.to_lowercase();
    let needle = word.to_lowercase();
    let mut i = 0;
    while i + needle.len() <= folded.len() {
        if folded.is_char_boundary(i) && folded[i..].starts_with(&needle) && boundary_before(&folded, i) && boundary_after(&folded, i + needle.len()) {
            return true;
        }
        i += 1;
    }
    false
}

fn replace_ci(text: &str, phrase: &str, replacement: &str) -> String {
    let folded = text.to_lowercase();
    let needle = phrase.to_lowercase();
    if needle.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if folded[i..].starts_with(&needle) {
            out.push_str(replacement);
            i += needle.len();
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn contains_ci(text: &str, phrase: &str) -> bool {
    find_ci(text, phrase).is_some()
}

fn brand_aliases(document: Option<&Value>) -> Vec<(String, String)> {
    let mut found = vec![
        ("black-and-red high-tops".to_string(), "unbranded canvas high-tops".to_string()),
        ("nike swoosh".to_string(), "plain canvas with no logo".to_string()),
    ];
    if let Some(Value::Map(raw)) = document.and_then(|d| d.get("brand_safe_aliases")) {
        for (key, value) in raw {
            if let Value::Str(v) = value {
                if !key.trim().is_empty() && !v.trim().is_empty() {
                    if let Some(slot) = found.iter_mut().find(|(k, _)| k == key.trim()) {
                        slot.1 = v.trim().to_string();
                    } else {
                        found.push((key.trim().to_string(), v.trim().to_string()));
                    }
                }
            }
        }
    }
    found
}

fn rewrite_surface(text: &str, aliases: Option<&Value>) -> (String, Vec<Value>) {
    let mut table = brand_aliases(None);
    if let Some(Value::Map(raw)) = aliases {
        for (key, value) in raw {
            if let Value::Str(v) = value {
                if !key.trim().is_empty() && !v.trim().is_empty() {
                    if let Some(slot) = table.iter_mut().find(|(k, _)| k == key.trim()) {
                        slot.1 = v.trim().to_string();
                    } else {
                        table.push((key.trim().to_string(), v.trim().to_string()));
                    }
                }
            }
        }
    }
    table.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let mut rewritten = text.to_string();
    let mut findings = Vec::new();
    for (phrase, replacement) in table {
        if !contains_ci(&rewritten, &phrase) {
            continue;
        }
        rewritten = replace_ci(&rewritten, &phrase, &replacement);
        findings.push(finding("BRAND_TERM", &format!("{phrase} rewritten to {replacement}"), &replacement));
    }
    if has_phrase_no_tears(&rewritten) && has_word(&rewritten, "sweatpants") {
        rewritten = replace_ci(&rewritten, "no tears", "smooth intact fabric at the knees");
        findings.push(finding(
            "WEAK_NEGATION",
            "no tears on sweatpants rewritten to the intact-fabric line",
            "smooth intact fabric at the knees",
        ));
    }
    (rewritten, findings)
}

fn has_phrase_no_tears(text: &str) -> bool {
    let folded = text.to_lowercase();
    let mut i = 0;
    while let Some(at) = folded[i..].find("no tears") {
        let at = i + at;
        if boundary_before(&folded, at) && boundary_after(&folded, at + "no tears".len()) {
            return true;
        }
        i = at + 1;
    }
    false
}

fn negated_words(text: &str) -> Vec<String> {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if folded[i..].starts_with("no") && boundary_before(&folded, i) {
            let mut j = i + 2;
            if j < bytes.len() && bytes[j].is_ascii_whitespace() {
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let start = j;
                if j < bytes.len() && (bytes[j].is_ascii_lowercase() || bytes[j].is_ascii_digit()) {
                    j += 1;
                    while j < bytes.len() && (word_char(bytes[j]) || bytes[j] == b'-') {
                        j += 1;
                    }
                    found.push(folded[start..j].to_string());
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
    }
    found
}

fn mask_declared(text: &str, declared: &[String]) -> String {
    let mut masked = text.to_string();
    let mut lines: Vec<String> = declared.iter().filter(|line| !line.trim().is_empty() && !negated_words(line).is_empty()).cloned().collect();
    lines.sort_by(|a, b| b.len().cmp(&a.len()));
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let folded = masked.to_lowercase();
        let mut i = 0;
        let mut out = String::new();
        let src = masked.clone();
        while i < src.len() {
            let mut matched = false;
            if boundary_before(&folded, i) {
                let mut cursor = i;
                let mut ok = true;
                for (wi, word) in words.iter().enumerate() {
                    if wi > 0 {
                        let start = cursor;
                        while cursor < folded.len() && folded.as_bytes()[cursor].is_ascii_whitespace() {
                            cursor += 1;
                        }
                        if cursor == start {
                            ok = false;
                            break;
                        }
                    }
                    let needle = word.to_lowercase();
                    if !folded[cursor..].starts_with(&needle) {
                        ok = false;
                        break;
                    }
                    cursor += needle.len();
                }
                if ok && boundary_after(&folded, cursor) {
                    out.push(' ');
                    i = cursor;
                    matched = true;
                }
            }
            if !matched {
                let ch = src[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        masked = out;
    }
    masked
}

fn conflicts(text: &str, declared: &[String]) -> Vec<Value> {
    let masked = mask_declared(text, declared);
    let negated = negated_words(&masked);
    if negated.is_empty() {
        return vec![];
    }
    let mut outside = masked.clone();
    // remove "no WORD" spans
    let folded = outside.to_lowercase();
    let mut rebuilt = String::new();
    let mut i = 0;
    while i < outside.len() {
        if folded[i..].starts_with("no") && boundary_before(&folded, i) {
            let mut j = i + 2;
            if j < folded.len() && folded.as_bytes()[j].is_ascii_whitespace() {
                while j < folded.len() && folded.as_bytes()[j].is_ascii_whitespace() {
                    j += 1;
                }
                let start = j;
                if j < folded.len() && (folded.as_bytes()[j].is_ascii_lowercase() || folded.as_bytes()[j].is_ascii_digit()) {
                    j += 1;
                    while j < folded.len() && (word_char(folded.as_bytes()[j]) || folded.as_bytes()[j] == b'-') {
                        j += 1;
                    }
                    rebuilt.push(' ');
                    i = j;
                    let _ = start;
                    continue;
                }
            }
        }
        let ch = outside[i..].chars().next().unwrap();
        rebuilt.push(ch);
        i += ch.len_utf8();
    }
    outside = rebuilt;
    let mut words = negated;
    words.sort();
    words.dedup();
    let mut findings = Vec::new();
    for word in words {
        if has_word(&outside, &word) {
            findings.push(finding(
                "POSITIVE_NEGATIVE_CONFLICT",
                &format!("prompt names {word} and also says no {word}"),
                &format!("keep one statement about {word}"),
            ));
        }
    }
    findings
}

fn bulbous(text: &str) -> bool {
    let folded = text.to_lowercase();
    folded.contains("bulbous head") && (has_word(&folded, "bulbous") || folded.contains("big bulbous head"))
        || has_word(&folded, "oversized") && folded.contains("oversized head")
        || {
            // big bulbous head or bulbous head
            let mut hit = false;
            if let Some(at) = folded.find("bulbous") {
                let rest = folded[at + 7..].trim_start();
                hit = rest.starts_with("head") && boundary_after(&folded, at + 7 + (folded[at + 7..].len() - rest.len()) + 4);
            }
            hit || folded.contains("oversized head")
        }
}

fn head_hold(blob: &str) -> bool {
    let folded = blob.to_lowercase();
    if folded.contains("not oversized") || folded.contains("head-size") {
        return true;
    }
    if let Some(at) = folded.find("head") {
        let rest = &folded[at + 4..];
        let window: String = rest.chars().take(24).collect();
        return window.contains("size") || window.contains("ratio") || window.contains("proportion");
    }
    false
}

fn hold_conflicts(text: &str, holds: &[String]) -> Vec<Value> {
    let blob = holds.join(" ");
    if bulbous(text) && head_hold(&blob) {
        vec![finding(
            "HOLD_CONTRADICTION",
            "big bulbous head contradicts the head-size hold",
            "state the numeric head ratio and drop the size adjective",
        )]
    } else {
        vec![]
    }
}

fn meta(text: &str) -> bool {
    has_word(text, "gibberish") || contains_ci(text, "no real words")
}

fn small_motion(text: &str) -> bool {
    has_word(text, "debris") || contains_ci(text, "small foreground") || contains_ci(text, "foreground debris")
}

fn low_res_text(text: &str) -> bool {
    has_word(text, "480p") || has_word(text, "480")
}

fn subsecond(text: &str) -> bool {
    let folded = text.to_lowercase();
    if folded.contains("sub-second") || folded.contains("subsecond") || folded.contains("half a second") {
        return true;
    }
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'0' && bytes[i + 1] == b'.' && bytes[i + 2].is_ascii_digit() && boundary_before(&folded, i) {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let mut k = j;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if folded[k..].starts_with("seconds") && boundary_after(&folded, k + 7) {
                return true;
            }
            if folded[k..].starts_with('s') && boundary_after(&folded, k + 1) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn hold_mark(text: &str) -> bool {
    let folded = text.to_lowercase();
    let mut i = 0;
    while let Some(at) = folded[i..].find("1.6") {
        let at = i + at;
        if boundary_before(&folded, at) {
            let mut k = at + 3;
            while k < folded.len() && folded.as_bytes()[k].is_ascii_whitespace() {
                k += 1;
            }
            if folded[k..].starts_with("seconds") && boundary_after(&folded, k + 7) {
                return true;
            }
            if folded[k..].starts_with('s') && boundary_after(&folded, k + 1) {
                return true;
            }
        }
        i = at + 1;
    }
    false
}

fn as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
    }
}

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn sources(frame: &Value) -> Vec<&Value> {
    let mut out = vec![frame];
    if let Some(params) = frame.get("provider_parameters").filter(|v| v.as_map().is_some()) {
        out.push(params);
    }
    out
}

fn resolution_blob(frame: Option<&Value>) -> String {
    let Some(frame) = frame.filter(|v| v.as_map().is_some()) else { return String::new() };
    let mut parts = Vec::new();
    for source in sources(frame) {
        for key in ["resolution", "quality", "height"] {
            if let Some(value) = source.get(key) {
                if !matches!(value, Value::Null) {
                    parts.push(py_str(value));
                }
            }
        }
    }
    parts.join(" ")
}

fn low_res(blob: &str, frame: Option<&Value>, resolution: Option<&Value>) -> bool {
    if low_res_text(blob) || low_res_text(&as_text(resolution)) {
        return true;
    }
    let Some(frame) = frame.filter(|v| v.as_map().is_some()) else { return false };
    for source in sources(frame) {
        if let Some(height) = as_float(source.get("height")) {
            if height > 0.0 && height <= 480.0 {
                return true;
            }
        }
    }
    false
}

fn duration_value(duration: Option<&Value>, frame: Option<&Value>) -> Option<f64> {
    if let Some(parsed) = as_float(duration) {
        return Some(parsed);
    }
    let frame = frame.filter(|v| v.as_map().is_some())?;
    for source in sources(frame) {
        for key in ["duration_seconds", "durationSeconds", "duration"] {
            if let Some(found) = as_float(source.get(key)) {
                return Some(found);
            }
        }
    }
    None
}

fn chain_source(frame: &Value) -> bool {
    let join = frame.get("join").filter(|v| !matches!(v, Value::Null)).or_else(|| {
        frame.get("provider_parameters").and_then(|p| p.get("join")).filter(|v| !matches!(v, Value::Null))
    });
    matches!(join.and_then(|j| j.get("chain_from")), Some(Value::Str(s)) if !s.trim().is_empty())
}

fn join_mitigations(items: &[String]) -> String {
    let kept: Vec<String> = items.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if kept.is_empty() {
        String::new()
    } else if kept.len() == 1 {
        kept[0].clone()
    } else {
        format!("{}, or {}", kept[..kept.len() - 1].join(", "), kept[kept.len() - 1])
    }
}

fn registry_suggestion(kind: &str, fallback: &str) -> String {
    let root = skill_root();
    let Ok(text) = fs::read_to_string(root.join("assets/drift/known_drift.yaml")) else { return fallback.to_string() };
    let Ok(loaded) = parse_yaml(&text) else { return fallback.to_string() };
    let Some(Value::List(entries)) = loaded.get("entries") else { return fallback.to_string() };
    for item in entries {
        let trigger = item.get("trigger");
        if trigger.and_then(|t| t.get("kind")).and_then(|v| v.as_str()) != Some(kind) {
            continue;
        }
        let mitigations = match item.get("mitigations") {
            Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>(),
            _ => vec![],
        };
        let text = join_mitigations(&mitigations);
        if !text.is_empty() {
            return text;
        }
    }
    fallback.to_string()
}

fn motion(text: &str, frame: Option<&Value>, resolution: Option<&Value>, duration: Option<&Value>, chained: bool) -> Vec<Value> {
    let mut findings = Vec::new();
    let mut blob = text.to_string();
    let extra = resolution_blob(frame);
    if !extra.is_empty() {
        blob.push(' ');
        blob.push_str(&extra);
    }
    let res = as_text(resolution);
    if !res.is_empty() {
        blob.push(' ');
        blob.push_str(&res);
    }
    if small_motion(text) && low_res(&blob, frame, resolution) {
        findings.push(finding(
            "SMALL_FG_MOTION_LOW_RES",
            "small foreground motion at 480p does not render",
            &registry_suggestion("small_fg_motion", "move the beat to an insert shot, render at 720p, or carry it as sound"),
        ));
    }
    let seconds = duration_value(duration, frame);
    if seconds.map(|s| s > 0.0 && s < 1.0).unwrap_or(false) || subsecond(text) {
        findings.push(finding(
            "SUBSECOND_TIMING_IGNORED",
            "a sub-second beat is dropped by the generator",
            &registry_suggestion("subsecond_timing", "plan the beat in whole seconds or move the timing into the cut"),
        ));
    }
    let frame_chained = frame.map(chain_source).unwrap_or(false);
    if chained || hold_mark(text) || frame_chained {
        findings.push(finding(
            "START_HOLD_1_6S",
            "a chained start holds about 1.6 seconds before the action",
            &registry_suggestion("start_hold", "trim the hold in the cut list"),
        ));
    }
    findings
}

fn missing_board_locks(prompt: &str, locks: &[String]) -> Vec<Value> {
    let folded = prompt.to_lowercase();
    let mut findings = Vec::new();
    for lock in locks {
        let text = lock.trim();
        if !text.is_empty() && !folded.contains(&text.to_lowercase()) {
            findings.push(finding("LOCK_MISSING_IN_BOARD", &format!("board prompt omits scoped lock {text}"), text));
        }
    }
    findings
}

fn emit_board_prompt(prompt: &str, locks: &[String]) -> String {
    let mut text = prompt.trim().to_string();
    for lock in locks {
        let clause = lock.trim();
        if clause.is_empty() || text.to_lowercase().contains(&clause.to_lowercase()) {
            continue;
        }
        text = if text.is_empty() { clause.to_string() } else { format!("{text}; {clause}") };
    }
    text
}

fn missing_board(text: &str, locks: &[String]) -> Vec<Value> {
    let named: Vec<String> = locks.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if named.is_empty() {
        return vec![];
    }
    let mut missing = missing_board_locks(text, &named);
    if missing.is_empty() {
        return vec![];
    }
    let repaired = emit_board_prompt(text, &named);
    for item in &mut missing {
        if let Value::Map(map) = item {
            map_set(map, "suggestion", Value::Str(repaired.clone()));
        }
    }
    missing
}

fn split_clauses(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let folded = text.to_lowercase();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (idx, ch) = chars[i];
        if ch == '.' || ch == ';' || ch == ',' {
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
            }
            cur.clear();
            i += 1;
            continue;
        }
        if folded[idx..].starts_with("beside") && boundary_before(text, idx) && boundary_after(text, idx + 6) {
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
            }
            cur.clear();
            i += 6;
            continue;
        }
        if folded[idx..].starts_with("next to") && boundary_before(text, idx) && boundary_after(text, idx + 7) {
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
            }
            cur.clear();
            i += 7;
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    parts
}

const PROPS: &[&str] = &[
    "smartphone", "phone", "tablet", "laptop", "marker", "pencil", "bottle", "mug", "cup", "pen", "box", "bag",
    "shoe", "sneaker", "cap", "jacket", "shirt", "hoodie", "label", "package", "carton", "can",
];

fn prop_in(clause: &str) -> Option<String> {
    let folded = clause.to_lowercase();
    let mut best: Option<(usize, String)> = None;
    for prop in PROPS {
        for plural in [prop.to_string(), format!("{prop}s")] {
            let mut i = 0;
            while i + plural.len() <= folded.len() {
                if folded[i..].starts_with(&plural) && boundary_before(&folded, i) && boundary_after(&folded, i + plural.len()) {
                    let name = clause[i..i + plural.len()].to_string();
                    if best.as_ref().map(|(at, _)| i < *at).unwrap_or(true) {
                        best = Some((i, name));
                    }
                    break;
                }
                i += 1;
            }
        }
    }
    best.map(|(_, name)| name)
}

fn unbranded(clause: &str) -> bool {
    let folded = clause.to_lowercase();
    ["unbranded", "no lettering", "no letters", "no printing", "no printed", "unlabelled", "unlabeled", "no logo", "no brand"]
        .iter()
        .any(|p| folded.contains(p))
}

fn lock_only(clause: &str) -> bool {
    if !unbranded(clause) {
        return false;
    }
    let mut rest = clause.to_lowercase();
    for phrase in ["unbranded", "no lettering", "no letters", "no printing", "no printed", "unlabelled", "unlabeled", "no logo", "no brand"] {
        rest = rest.replace(phrase, " ");
    }
    !rest.chars().any(|c| c.is_ascii_alphabetic())
}

fn end_card_space(text: &str) -> bool {
    let folded = text.to_lowercase();
    let purposes = ["end card", "end-card", "endcard", "title", "titles", "logo", "logos", "caption", "captions", "text", "overlay", "overlays", "lower third", "lower thirds", "cta", "ctas", "call to action", "graphic", "graphics"];
    let has_purpose = purposes.iter().any(|p| folded.contains(p));
    if !has_purpose {
        return false;
    }
    let spaces = ["space", "area", "room", "region", "zone", "section", "part", "gap", "third", "half", "quarter"];
    let empties = ["empty", "blank", "clear", "open", "negative", "clean", "spare"];
    if empties.iter().any(|e| folded.contains(e)) && spaces.iter().any(|s| has_word(&folded, s)) && folded.contains(" for ") {
        return true;
    }
    if spaces.iter().any(|s| has_word(&folded, s)) && folded.contains(" for ") {
        return true;
    }
    if folded.contains("leave") && ["clear", "blank", "empty", "open"].iter().any(|w| has_word(&folded, w)) {
        return true;
    }
    folded.contains("end card space") || folded.contains("end-card space") || folded.contains("end card area")
}

fn ui_contained(text: &str) -> bool {
    let folded = text.to_lowercase();
    ["inside the screen", "inside the phone screen", "inside the display", "within the screen", "within the display", "within the screen edges", "on the screen only", "stays inside", "stays within"]
        .iter()
        .any(|p| folded.contains(p))
}

fn sentences(text: &str) -> Vec<String> {
    text.split(|c| matches!(c, '.' | '!' | '?' | ';' | '\n')).map(|s| s.to_string()).collect()
}

fn ui_outside(text: &str) -> bool {
    if ui_contained(text) {
        return false;
    }
    for sentence in sentences(text) {
        let folded = sentence.to_lowercase();
        let ui = ["card", "popup", "pop-up", "notification", "banner", "dialog", "toast", "overlay", "button", "check mark", "checkmark"]
            .iter()
            .any(|w| has_word(&folded, w) || folded.contains(&format!("{w}s")));
        if !ui {
            continue;
        }
        let unambiguous = ["popup", "popups", "pop-up", "pop-ups", "notification", "notifications", "toast", "toasts", "dialog", "dialogs", "banner", "banners", "checkmark", "checkmarks", "check mark", "check marks", "ui"]
            .iter()
            .any(|w| has_word(&folded, w) || folded.contains(w));
        let screen = ["phone", "smartphone", "tablet", "laptop", "monitor", "screen", "display"].iter().any(|w| has_word(&folded, w) || has_word(&folded, &format!("{w}s")));
        let cue = folded.contains("on screen") || folded.contains("on the screen") || folded.contains("onscreen") || folded.contains("screen shows") || folded.contains("display shows") || has_word(&folded, "app") || has_word(&folded, "apps") || has_word(&folded, "appears") || folded.contains("pops up") || folded.contains("popup") || folded.contains("slides up") || folded.contains("rises from") || folded.contains("notification") || folded.contains("interface") || has_word(&folded, "ui");
        if unambiguous || (screen && cue) {
            return true;
        }
    }
    false
}

fn completion(text: &str) -> bool {
    const VERBS: &[&str] = &[
        "set", "place", "put", "lift", "raise", "lower", "press", "push", "pull", "tap", "write", "finish", "cap", "uncap", "open",
        "close", "hand", "give", "take", "pick", "drop", "turn", "slide", "stick", "tape", "tear", "hold", "fold", "wrap", "stack",
        "click", "sign", "draw", "point",
    ];
    for verb in VERBS {
        for suffix in ["", "s", "es", "ed", "d", "ing"] {
            if has_word(text, &format!("{verb}{suffix}")) {
                return true;
            }
        }
    }
    false
}

fn action_not_completed(text: &str, frame: Option<&Value>) -> bool {
    let empty = Value::Map(vec![]);
    let data = frame.filter(|v| v.as_map().is_some()).unwrap_or(&empty);
    let cast = data.get("characters").or_else(|| data.get("cast"));
    let has_cast = match cast {
        Some(Value::Str(s)) => !s.trim().is_empty(),
        Some(Value::List(items)) => !items.is_empty(),
        _ => false,
    };
    let has_hands = has_word(text, "hand") || has_word(text, "hands");
    if !has_cast && !has_hands {
        return false;
    }
    let source = if data.get("action").is_none() {
        if !has_hands {
            return false;
        }
        text.to_string()
    } else {
        match data.get("action") {
            Some(Value::Str(s)) => s.clone(),
            Some(Value::Map(_)) => {
                let action = data.get("action").unwrap();
                ["verb", "path_or_change", "subject"].iter().filter_map(|k| action.get(k).and_then(|v| v.as_str())).collect::<Vec<_>>().join(" ")
            }
            _ => String::new(),
        }
    };
    !(source.trim().len() > 0 && completion(&source))
}

fn handwritten(text: &str) -> bool {
    let folded = text.to_lowercase();
    let cues = ["handwriting", "handwritten", "written", "writes", "write", "wrote", "reads", "says", "spells", "spell", "spelled", "lettering", "label says", "sign says", "sign reading"];
    for cue in cues {
        let mut i = 0;
        while let Some(at) = folded[i..].find(cue) {
            let at = i + at;
            if boundary_before(&folded, at) && boundary_after(&folded, at + cue.len()) {
                let window = &text[at + cue.len()..text.len().min(at + cue.len() + 40)];
                if quoted(window) || joined(window) || caps_token(window) || contains_ci(window, "the word") || contains_ci(window, "the words") {
                    return true;
                }
            }
            i = at + 1;
        }
    }
    false
}

fn quoted(window: &str) -> bool {
    let chars: Vec<char> = window.chars().collect();
    for (i, ch) in chars.iter().enumerate() {
        if *ch == '"' || *ch == '\u{201c}' || *ch == '\u{201d}' {
            let mut n = 0;
            for next in chars.iter().skip(i + 1) {
                if *next == '"' || *next == '\u{201c}' || *next == '\u{201d}' {
                    return n >= 3;
                }
                n += 1;
            }
        }
    }
    false
}

fn joined(window: &str) -> bool {
    window.split_whitespace().any(|tok| {
        let clean: String = tok.chars().filter(|c| c.is_ascii_alphabetic() || *c == '-' || *c == '_').collect();
        clean.matches(|c| c == '-' || c == '_').count() >= 2 && clean.chars().all(|c| c.is_ascii_alphabetic() || c == '-' || c == '_')
    })
}

fn caps_token(window: &str) -> bool {
    window.split(|c: char| !c.is_ascii_alphabetic()).any(|tok| tok.len() >= 2 && tok.chars().all(|c| c.is_ascii_uppercase()))
}

fn guardrail_findings(text: &str, frame: Option<&Value>) -> Vec<Value> {
    let mut findings = Vec::new();
    if end_card_space(text) {
        findings.push(finding(
            "END_CARD_SPACE",
            "generators draw a literal blank panel",
            "describe the real background (wall, sky, table) and add end cards, titles and captions in post",
        ));
    }
    let mut props: Vec<(String, bool)> = Vec::new();
    for clause in split_clauses(text) {
        if let Some(name) = prop_in(&clause) {
            props.push((name, unbranded(&clause)));
        } else if !props.is_empty() && lock_only(&clause) {
            let last = props.len() - 1;
            props[last].1 = true;
        }
    }
    if let Some((name, _)) = props.iter().find(|(_, locked)| !locked) {
        findings.push(finding(
            "PROP_LETTERING_UNLOCKED",
            &format!("the prop '{name}' is named without an unbranded lock phrase, so the generator may print lettering on it"),
            "name the prop as unbranded with no printed lettering on it, or keep the printed surface out of frame",
        ));
    }
    if ui_outside(text) {
        findings.push(finding(
            "UI_OUTSIDE_SCREEN",
            "an on-screen UI element is named without a phrase that keeps it inside the device screen",
            "say the UI element stays inside the device screen edges and never extends past the frame of the device",
        ));
    }
    if action_not_completed(text, frame) {
        findings.push(finding(
            "ACTION_NOT_COMPLETED",
            "the shot shows people or hands but names no action verb the hands complete",
            "name the action as a verb the hands complete inside the shot (for example: sets the box on the stack, then caps the marker)",
        ));
    }
    if handwritten(text) {
        findings.push(finding(
            "HANDWRITTEN_TEXT_IN_PROMPT",
            "the prompt asks the generator to render specific legible written text",
            "video models garble handwriting: render the exact text as a post overlay (for example ffmpeg drawtext) in a handwriting font that supports lowercase, or film a real insert",
        ));
    }
    findings
}

fn list_strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect(),
        _ => vec![],
    }
}

fn lint_text(text: &str, holds: &[String], frame: Option<&Value>, resolution: Option<&Value>, duration: Option<&Value>, chained: bool, locks: &[String], declared: &[String]) -> Vec<Value> {
    let mut declared_all = holds.to_vec();
    declared_all.extend(declared.iter().cloned());
    let mut findings = conflicts(text, &declared_all);
    findings.extend(hold_conflicts(text, holds));
    if meta(text) {
        findings.push(finding("META_WORD", "gibberish or no-real-words would be printed as on-screen text", "describe unreadable marks without naming the word"));
    }
    findings.extend(motion(text, frame, resolution, duration, chained));
    findings.extend(missing_board(text, locks));
    findings.extend(guardrail_findings(text, frame));
    findings
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let text = payload.get_str("text");
    let result = match call.as_str() {
        "brand_aliases" => Value::Map(brand_aliases(payload.get("document")).into_iter().map(|(k, v)| (k, Value::Str(v))).collect()),
        "rewrite_surface" => {
            let (rewritten, findings) = rewrite_surface(&text, payload.get("aliases"));
            Value::List(vec![Value::Str(rewritten), Value::List(findings)])
        }
        "lint_text" => Value::List(lint_text(
            &text,
            &list_strings(payload.get("holds")),
            payload.get("frame"),
            payload.get("resolution"),
            payload.get("duration"),
            matches!(payload.get("chained"), Some(Value::Bool(true))),
            &list_strings(payload.get("locks")),
            &list_strings(payload.get("declared")),
        )),
        "review_prompt" => {
            let (rewritten, rewrites) = rewrite_surface(&text, payload.get("aliases"));
            let mut findings = rewrites;
            findings.extend(lint_text(
                &rewritten,
                &list_strings(payload.get("holds")),
                payload.get("frame"),
                payload.get("resolution"),
                payload.get("duration"),
                matches!(payload.get("chained"), Some(Value::Bool(true))),
                &list_strings(payload.get("locks")),
                &[],
            ));
            Value::List(vec![Value::Str(rewritten), Value::List(findings)])
        }
        "missing_board_locks" => Value::List(missing_board_locks(&text, &list_strings(payload.get("locks")))),
        "emit_board_prompt" => Value::Str(emit_board_prompt(&text, &list_strings(payload.get("locks")))),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
