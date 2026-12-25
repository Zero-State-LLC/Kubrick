include!("../common.rs");

use std::cell::Cell;

thread_local! {
    static STRICT: Cell<bool> = Cell::new(false);
}

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in s.chars() {
        if ch == quote || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push(quote);
    out
}

fn is_blank(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(v) => {
            let text = py_str(v).trim().to_lowercase();
            text.is_empty() || text == "none" || text == "not_computable"
        }
    }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) => {
            if is_blank(Some(&Value::Str(s.clone()))) { vec![] } else { vec![s.trim().to_string()] }
        }
        Some(Value::List(items)) => items.iter().filter_map(|item| {
            if is_blank(Some(item)) { None } else { Some(py_str(item).trim().to_string()) }
        }).collect(),
        _ => vec![],
    }
}

fn strip_lock(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    for prefix in ["character-lock:", "identity-lock:", "identity:"] {
        if lower.starts_with(prefix) {
            return t[prefix.len()..].trim().to_string();
        }
    }
    t.to_string()
}

fn unique_casefolded(items: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for item in items {
        let key = item.to_lowercase();
        if key.is_empty() || seen.iter().any(|s| s == &key) {
            continue;
        }
        seen.push(key);
        out.push(item.clone());
    }
    out
}

fn collect_character_locks(source: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for item in string_list(source.get("character_locks")) {
        found.push(strip_lock(&item));
    }
    for item in string_list(source.get("production_constraints")) {
        let lower = item.trim().to_lowercase();
        if lower.starts_with("character-lock:") || lower.starts_with("identity-lock:") {
            let rest = item.splitn(2, ':').nth(1).unwrap_or("").trim();
            found.push(strip_lock(rest));
        }
    }
    unique_casefolded(&found)
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !matches!(v, Value::Null) {
            return Some(v);
        }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn characters_of(document: &Value) -> Vec<(String, Value)> {
    match document.get("characters") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn reference_id(refer: &Value) -> String {
    for key in ["path", "mediaObjectId"] {
        if let Some(Value::Str(value)) = refer.get(key) {
            if !value.trim().is_empty() {
                return value.trim().to_string();
            }
        }
    }
    "reference".into()
}

fn warning_row(code: &str, shot: Option<&str>, message: &str, recommendation: &str, character: Option<&str>) -> Value {
    let mut row = vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), shot.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ];
    if let Some(character) = character {
        row.push(("character".into(), Value::Str(character.into())));
    }
    Value::Map(row)
}

fn normalized_lock(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn introduces(added: &str, pending: &str) -> bool {
    let left = normalized_lock(added);
    let right = normalized_lock(pending);
    !left.is_empty() && !right.is_empty() && (right.contains(&left) || left.contains(&right))
}

fn introduced_residue(prior: &[String], added: &[Value], pending: &[String]) -> Value {
    let fresh: Vec<String> = added.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut kept = Vec::new();
    let mut still = Vec::new();
    for item in pending {
        let text = item.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if fresh.iter().any(|piece| introduces(piece, &text)) {
            kept.push(text);
        } else {
            still.push(text);
        }
    }
    let mut combined = prior.to_vec();
    combined.extend(fresh);
    combined.extend(kept);
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for item in combined {
        if seen.iter().any(|s| s == &item) {
            continue;
        }
        seen.push(item.clone());
        ordered.push(Value::Str(item));
    }
    Value::List(vec![Value::List(ordered), Value::List(still.into_iter().map(Value::Str).collect())])
}

fn present_characters(frame: &Value) -> Option<Vec<String>> {
    match frame_field(frame, "characters") {
        Some(Value::List(items)) => Some(items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
        _ => None,
    }
}

fn wardrobe_text(table: &[(String, Value)], frame: &Value, character: &str, present: &[String]) -> Option<String> {
    let override_v = frame_field(frame, "wardrobe");
    if let Some(Value::Str(text)) = override_v {
        if !text.trim().is_empty() && present.len() == 1 {
            return Some(text.trim().to_string());
        }
    }
    if let Some(Value::Map(_)) = override_v {
        if let Some(Value::Str(value)) = override_v.and_then(|v| v.get(character)) {
            if !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    let spec = table.iter().find(|(n, _)| n == character).map(|(_, v)| v)?;
    match spec.get("wardrobe") {
        Some(Value::Str(base)) if !base.trim().is_empty() => Some(base.trim().to_string()),
        _ => None,
    }
}

fn wardrobe_lines(document: &Value, frame: &Value) -> Vec<String> {
    let Some(present) = present_characters(frame) else { return vec![] };
    if present.is_empty() {
        return vec![];
    }
    let table = characters_of(document);
    let mut lines = Vec::new();
    for character in &present {
        if let Some(text) = wardrobe_text(&table, frame, character, &present) {
            lines.push(format!("WARDROBE LOCK: {character} wears {text}"));
        }
    }
    lines
}

fn frame_place(frame: &Value) -> Option<String> {
    match frame.get("location") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => Some(raw.trim().to_string()),
        Some(Value::Map(_)) => {
            let raw = frame.get("location").unwrap();
            for key in ["id", "name"] {
                if let Some(Value::Str(value)) = raw.get(key) {
                    if !value.trim().is_empty() {
                        return Some(value.trim().to_string());
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn prop_in_place(prop: &Value, place: Option<&str>) -> bool {
    let Some(place) = place else { return true };
    let Some(Value::List(raw)) = prop.get("locations") else { return true };
    let found: Vec<String> = raw.iter().filter_map(|item| item.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    found.is_empty() || found.iter().any(|n| n == place)
}

fn prop_registry(document: &Value) -> Vec<(String, Value)> {
    match document.get("props") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some() && v.get("states").and_then(|s| s.as_map()).is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn state_map(prop: &Value) -> Vec<(String, String)> {
    match prop.get("states") {
        Some(Value::Map(items)) => items.iter().map(|(k, v)| (k.clone(), py_str(v))).collect(),
        _ => vec![],
    }
}

fn resolve_state(states: &[(String, String)], token: &str) -> Option<String> {
    let text = token.trim();
    if states.iter().any(|(k, _)| k == text) {
        return Some(text.to_string());
    }
    let folded = text.to_lowercase();
    let by_text: Vec<&String> = states.iter().filter(|(_, desc)| desc.to_lowercase() == folded).map(|(k, _)| k).collect();
    if by_text.len() == 1 {
        return Some(by_text[0].clone());
    }
    let contained: Vec<&String> = states.iter().filter(|(_, desc)| folded.len() >= 4 && desc.to_lowercase().contains(&folded)).map(|(k, _)| k).collect();
    if contained.len() == 1 {
        return Some(contained[0].clone());
    }
    None
}

fn split_declaration(value: &str) -> Option<(String, String)> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if !text.contains("->") {
        return Some((text.to_string(), text.to_string()));
    }
    let (start, end) = text.split_once("->").unwrap();
    if start.trim().is_empty() || end.trim().is_empty() || end.contains("->") {
        return None;
    }
    Some((start.trim().to_string(), end.trim().to_string()))
}

fn edges_of(prop: &Value) -> Option<Vec<(String, String)>> {
    match prop.get("transitions") {
        Some(Value::List(items)) => {
            let mut edges = Vec::new();
            for item in items {
                if item.as_map().is_some() {
                    let from = item.get("from").map(py_str).unwrap_or_default().trim().to_string();
                    let to = item.get("to").map(py_str).unwrap_or_default().trim().to_string();
                    edges.push((from, to));
                }
            }
            Some(edges)
        }
        _ => None,
    }
}

fn reachable(order: &[String], edges: Option<&[(String, String)]>, start: &str, end: &str) -> bool {
    if start == end {
        return true;
    }
    if let Some(edges) = edges {
        return edges.iter().any(|(a, b)| a == start && b == end);
    }
    match (order.iter().position(|s| s == start), order.iter().position(|s| s == end)) {
        (Some(i), Some(j)) => j >= i,
        _ => false,
    }
}

fn lock_text(prop_id: &str, states: &[(String, String)], start: &str, end: &str) -> String {
    let label = prop_id.replace('_', " ").to_uppercase();
    let start_text = states.iter().find(|(k, _)| k == start).map(|(_, v)| v.as_str()).unwrap_or(start);
    let end_text = states.iter().find(|(k, _)| k == end).map(|(_, v)| v.as_str()).unwrap_or(end);
    if start == end {
        format!("{label} LOCK: {end_text}")
    } else {
        format!("{label} LOCK: {start_text}; then {end_text}")
    }
}

fn prop_error(prop_id: &str, earlier: &str, later: &str, detail: &str) -> String {
    format!("prop {prop_id} on {earlier} and {later} is not reachable: {detail}")
}

fn assign_declared(
    prop_id: &str,
    states: &[(String, String)],
    order: &[String],
    edges: Option<&[(String, String)]>,
    declared: &str,
    shot: &str,
    previous: Option<&str>,
    prior_end: Option<&str>,
) -> Result<(String, String), String> {
    let earlier = previous.unwrap_or(shot);
    let Some((raw_start, raw_end)) = split_declaration(declared) else {
        return Err(prop_error(prop_id, earlier, shot, &format!("declaration {} is invalid", py_repr_str(declared))));
    };
    let start = resolve_state(states, &raw_start);
    let end = resolve_state(states, &raw_end);
    if start.is_none() || end.is_none() {
        let missing = if start.is_none() { raw_start } else { raw_end };
        return Err(prop_error(prop_id, earlier, shot, &format!("unknown state {missing}")));
    }
    let start = start.unwrap();
    let end = end.unwrap();
    if let Some(prior) = prior_end {
        if start != prior && !reachable(order, edges, prior, &start) {
            return Err(prop_error(prop_id, earlier, shot, &format!("start {start} does not continue end {prior}")));
        }
    }
    if !reachable(order, edges, &start, &end) {
        return Err(prop_error(prop_id, earlier, shot, &format!("{start} cannot move to {end}")));
    }
    Ok((start, end))
}

fn one_prop(
    prop_id: &str,
    prop: &Value,
    raw: Option<&Value>,
    shot: &str,
    carried: &[(String, String)],
    previous: &[(String, String)],
) -> Option<Result<(String, String), String>> {
    let states = state_map(prop);
    if let Some(Value::Str(declared)) = raw {
        let order: Vec<String> = states.iter().map(|(k, _)| k.clone()).collect();
        let edges = edges_of(prop);
        let prev = previous.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.as_str());
        let prior = carried.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.as_str());
        return Some(assign_declared(prop_id, &states, &order, edges.as_deref(), declared, shot, prev, prior));
    }
    if let Some((_, end)) = carried.iter().find(|(k, _)| k == prop_id) {
        return Some(Ok((end.clone(), end.clone())));
    }
    None
}

fn prop_assignments(document: &Value, frames: &[Value]) -> Value {
    let registry = prop_registry(document);
    let mut lines: Vec<(String, Value)> = Vec::new();
    let mut errors = Vec::new();
    let mut carried: Vec<(String, String)> = Vec::new();
    let mut previous: Vec<(String, String)> = Vec::new();
    let mut prior_place: Option<String> = None;
    if registry.is_empty() {
        return Value::List(vec![Value::Map(vec![]), Value::List(vec![])]);
    }
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        let shot = frame_id(frame, index);
        let place = frame_place(frame);
        if let (Some(place), Some(prior)) = (&place, &prior_place) {
            if place != prior {
                carried.clear();
                previous.clear();
            }
        }
        if place.is_some() {
            prior_place = place.clone();
        }
        let declared = frame_field(frame, "prop_states");
        let mapping = declared.filter(|v| v.as_map().is_some());
        let mut shot_lines = Vec::new();
        for (prop_id, prop) in &registry {
            if !prop_in_place(prop, place.as_deref()) {
                continue;
            }
            let raw = mapping.and_then(|m| m.get(prop_id));
            let Some(assigned) = one_prop(prop_id, prop, raw, &shot, &carried, &previous) else { continue };
            match assigned {
                Err(err) => errors.push(Value::Str(err)),
                Ok((start, end)) => {
                    if let Some(slot) = carried.iter_mut().find(|(k, _)| k == prop_id) {
                        slot.1 = end.clone();
                    } else {
                        carried.push((prop_id.clone(), end.clone()));
                    }
                    if let Some(slot) = previous.iter_mut().find(|(k, _)| k == prop_id) {
                        slot.1 = shot.clone();
                    } else {
                        previous.push((prop_id.clone(), shot.clone()));
                    }
                    shot_lines.push(Value::Str(lock_text(prop_id, &state_map(prop), &start, &end)));
                }
            }
        }
        lines.push((shot, Value::List(shot_lines)));
    }
    Value::List(vec![Value::Map(lines), Value::List(errors)])
}

fn action_text(frame: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["action", "prompt"] {
        if let Some(Value::Str(value)) = frame_field(frame, key) {
            if !value.trim().is_empty() {
                parts.push(value.clone());
            }
        }
    }
    if let Some(Value::Map(nodes)) = frame.get("node_states") {
        for (_, value) in nodes {
            let text = py_str(value);
            if !text.trim().is_empty() {
                parts.push(text);
            }
        }
    }
    parts.join(" ")
}

fn word_boundary(text: &str, verb: &str) -> bool {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let needle = verb.as_bytes();
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let before = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let after = i + needle.len() == bytes.len() || !(bytes[i + needle.len()].is_ascii_alphanumeric() || bytes[i + needle.len()] == b'_');
            if before && after {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn has_motion(text: &str) -> bool {
    const MOTION: &[&str] = &[
        "stand", "stands", "standing", "jump", "jumps", "jumping", "spring", "springs",
        "springing", "run", "runs", "running", "turn", "turns", "turning",
    ];
    MOTION.iter().any(|verb| word_boundary(text, verb))
}

fn has_logo_word(text: &str) -> bool {
    word_boundary(text, "logo")
}

fn has_plain_logo(text: &str) -> bool {
    let folded = text.to_lowercase();
    for prefix in ["no logo", "no a logo", "without logo", "without a logo"] {
        if let Some(at) = folded.find(prefix) {
            let before_ok = at == 0 || !folded.as_bytes()[at - 1].is_ascii_alphanumeric();
            let end = at + prefix.len();
            let after_ok = end == folded.len() || !folded.as_bytes()[end].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

fn is_plain_top(wardrobe: &str) -> bool {
    let text = wardrobe.to_lowercase();
    if !text.contains("plain") && !text.contains("solid") {
        return false;
    }
    !(has_logo_word(&text) && !has_plain_logo(&text))
}

fn drift_for(entries: &[Value], provider: &str, shot: &str, character: &str) -> Vec<Value> {
    let mut found = Vec::new();
    for entry in entries {
        if let Some(Value::List(providers)) = entry.get("providers") {
            let allowed: Vec<String> = providers.iter().map(|v| py_str(v).to_lowercase()).collect();
            if !allowed.is_empty() && !allowed.iter().any(|p| p == provider) {
                continue;
            }
        }
        let pattern = entry.get("pattern").map(py_str).filter(|s| !s.is_empty()).unwrap_or_else(|| "plain top + motion".into());
        let effect = entry.get("effect").map(py_str).filter(|s| !s.is_empty()).unwrap_or_else(|| "known wardrobe drift".into());
        found.push(warning_row(
            "KNOWN_DRIFT",
            Some(shot),
            &format!("{character} on {shot} matches {pattern} and can show {effect}"),
            "use a start frame that already shows the plain top in the moving pose, retouch after generation, or accept the drift",
            None,
        ));
    }
    found
}

fn drift_warnings(document: &Value, frames: &[Value], provider: &str, entries: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    let table = characters_of(document);
    let name = provider.trim().to_lowercase();
    for (offset, frame) in frames.iter().enumerate() {
        let present = present_characters(frame).unwrap_or_default();
        if present.is_empty() || !has_motion(&action_text(frame)) {
            continue;
        }
        let shot = frame_id(frame, offset + 1);
        for character in present.clone() {
            if let Some(text) = wardrobe_text(&table, frame, &character, &present) {
                if is_plain_top(&text) {
                    found.extend(drift_for(entries, &name, &shot, &character));
                }
            }
        }
    }
    found
}

fn stripped_lock(negative: &str) -> (String, bool) {
    let raw = negative.trim().to_string();
    let text = strip_lock(&raw);
    let changed = text != raw;
    (text, changed)
}

fn no_feature(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for prefix in ["no ", "without "] {
        if lower.starts_with(prefix) {
            let rest = text[prefix.len()..].trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
}

fn character_lock_feature(negative: &str, from_lock: bool) -> Option<String> {
    const FEATURES: &[&str] = &[
        "nose", "eye", "eyes", "mouth", "ear", "ears", "hair", "lip", "lips", "teeth", "eyebrow", "eyebrows",
    ];
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    let Some(rest) = no_feature(&text) else { return None };
    let key = rest.trim().to_lowercase();
    if FEATURES.iter().any(|f| *f == key) {
        return Some(key);
    }
    let first = key.split(' ').next().unwrap_or("").to_string();
    if FEATURES.iter().any(|f| *f == first) {
        return Some(first);
    }
    if !explicit || key.is_empty() {
        return None;
    }
    Some(key)
}

fn declared_feature(declares: &[String], feature: &str) -> bool {
    for item in declares {
        let words: Vec<String> = item.to_lowercase().replace('-', " ").split_whitespace().map(|s| s.to_string()).collect();
        if feature == item.to_lowercase().trim() || words.iter().any(|w| w == feature) {
            return true;
        }
    }
    false
}

fn locks_for(document: &Value, spec: &Value, extra: &[String]) -> Vec<String> {
    let mut own = string_list(spec.get("character_locks"));
    own.extend(collect_character_locks(document));
    own.extend(extra.iter().cloned());
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for item in own {
        if seen.iter().any(|s| s == &item) {
            continue;
        }
        seen.push(item.clone());
        out.push(item);
    }
    out
}

fn reference_hits(character: &str, refer: &Value, locks: &[String]) -> Vec<Value> {
    let role = refer.get("role").map(py_str).unwrap_or_else(|| "character".into()).trim().to_lowercase();
    let role = if role.is_empty() { "character".into() } else { role };
    if role != "character" {
        return vec![];
    }
    let declares = string_list(refer.get("declares"));
    if declares.is_empty() {
        return vec![];
    }
    let ident = reference_id(refer);
    let mut found = Vec::new();
    for lock in locks {
        let Some(feature) = character_lock_feature(lock, true) else { continue };
        if !declared_feature(&declares, &feature) {
            continue;
        }
        found.push(warning_row(
            "REFERENCE_LOCK_CONTRADICTION",
            None,
            &format!("character lock '{lock}' contradicts reference {ident} which declares {feature}"),
            "edit the reference, drop the lock, or accept the drift",
            Some(character),
        ));
    }
    found
}

fn reference_warnings(document: &Value, extra_locks: &[String]) -> Vec<Value> {
    let mut found = Vec::new();
    for (name, spec) in characters_of(document) {
        let Some(Value::List(raw_refs)) = spec.get("references") else { continue };
        let locks = locks_for(document, &spec, extra_locks);
        for refer in raw_refs {
            if refer.as_map().is_some() {
                found.extend(reference_hits(&name, refer, &locks));
            }
        }
    }
    found
}

fn reference_block(warnings: &[Value], enabled: bool) -> Vec<String> {
    if !enabled {
        return vec![];
    }
    let blocking = ["REFERENCE_LOCK_CONTRADICTION", "LOCATION_REFERENCE_CONTRADICTION", "START_FRAME_MISSING"];
    let mut messages = Vec::new();
    for item in warnings {
        let code = item.get("code").and_then(|v| v.as_str()).unwrap_or("");
        if !blocking.iter().any(|c| *c == code) {
            continue;
        }
        let message = item.get("message").map(py_str).unwrap_or_default();
        if !message.is_empty() && !messages.iter().any(|m| m == &message) {
            messages.push(message);
        }
    }
    messages
}

fn split_clauses(text: &str) -> Vec<String> {
    text.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn dedupe_clauses(clauses: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for clause in clauses {
        for part in split_clauses(clause) {
            let key = part.to_lowercase();
            if seen.iter().any(|s| s == &key) {
                continue;
            }
            seen.push(key);
            ordered.push(part);
        }
    }
    ordered
}

fn join_clauses(clauses: &[String]) -> String {
    dedupe_clauses(clauses).join("; ")
}

fn render_with_locks(base: &str, lock_lines: &[String], opted: &[String]) -> String {
    let mut clauses = lock_lines.to_vec();
    clauses.extend(opted.iter().cloned());
    clauses.push(base.to_string());
    join_clauses(&clauses)
}

fn strict_enabled(source: Option<&Value>) -> bool {
    if STRICT.with(|s| s.get()) {
        return true;
    }
    matches!(source.and_then(|v| v.get("strict")), Some(Value::Bool(true)))
}

fn list_strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().map(py_str).collect(),
        _ => vec![],
    }
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let empty = Value::Map(vec![]);
    let document = payload.get("document").cloned().unwrap_or(empty.clone());
    let frames = match payload.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => match document.get("frames") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        },
    };
    if matches!(payload.get("strict"), Some(Value::Bool(true))) {
        STRICT.with(|s| s.set(true));
    }
    let result = match call.as_str() {
        "normalized_lock" => Value::Str(normalized_lock(&payload.get_str("text"))),
        "resolve_state" => {
            let states = state_map(&Value::Map(vec![("states".into(), payload.get("states").cloned().unwrap_or(Value::Map(vec![])))]));
            resolve_state(&states, &payload.get_str("token")).map(Value::Str).unwrap_or(Value::Null)
        }
        "introduced_residue" => introduced_residue(
            &list_strings(payload.get("prior")),
            payload.get("added").and_then(|v| v.as_list()).cloned().unwrap_or_default().as_slice(),
            &list_strings(payload.get("pending")),
        ),
        "wardrobe_lines" => Value::List(wardrobe_lines(&document, payload.get("frame").unwrap_or(&empty)).into_iter().map(Value::Str).collect()),
        "prop_assignments" => prop_assignments(&document, &frames),
        "is_plain_top" => Value::Bool(is_plain_top(&payload.get_str("wardrobe"))),
        "drift_warnings" => Value::List(drift_warnings(
            &document,
            &frames,
            &payload.get_str("provider"),
            payload.get("entries").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
        )),
        "reference_warnings" => Value::List(reference_warnings(&document, &list_strings(payload.get("extra_locks")))),
        "reference_block" => Value::List(reference_block(
            payload.get("warnings").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
            matches!(payload.get("enabled"), Some(Value::Bool(true))),
        ).into_iter().map(Value::Str).collect()),
        "render_with_locks" => Value::Str(render_with_locks(
            &payload.get_str("base"),
            &list_strings(payload.get("lock_lines")),
            &list_strings(payload.get("opted")),
        )),
        "strict_enabled" => Value::Bool(strict_enabled(payload.get("source"))),
        "set_strict" => {
            STRICT.with(|s| s.set(matches!(payload.get("enabled"), Some(Value::Bool(true)))));
            Value::Bool(strict_enabled(None))
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
