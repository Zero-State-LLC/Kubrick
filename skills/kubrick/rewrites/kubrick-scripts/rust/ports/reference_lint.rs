include!("../common.rs");
include!("../schema.rs");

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

fn negative_form(lock: &str) -> Option<String> {
    let text = strip_lock(lock);
    let lower = text.to_lowercase();
    if (lower.starts_with("no ") || lower.starts_with("without ")) && lower.split_whitespace().nth(1).is_some() {
        Some(text)
    } else {
        None
    }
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

fn hold_shot(frame: &Value, index: usize) -> String {
    match frame.get("shot_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => frame_id(frame, index),
    }
}

fn shot_name(frame: &Value, index: usize) -> String {
    if let Some(Value::Str(raw)) = frame_field(frame, "shot_id") {
        if !raw.trim().is_empty() {
            return raw.trim().to_string();
        }
    }
    frame_id(frame, index)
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

fn screen_mode(frame: &Value) -> (String, Vec<String>) {
    for key in ["cast", "characters"] {
        if let Some(Value::List(items)) = frame_field(frame, key) {
            let names = items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            return (key.to_string(), names);
        }
    }
    ("absent".into(), vec![])
}

fn warning_row(code: &str, shot: Option<&str>, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), shot.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn normalized_lock(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(text)) => {
            let text = text.trim();
            if text.is_empty() { vec![] } else { vec![text.to_string()] }
        }
        Some(Value::List(items)) => items.iter().filter_map(|item| item.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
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

fn frame_view(frame: &Value) -> Option<String> {
    let views = ["front", "rear", "pov"];
    if let Some(Value::Str(raw)) = frame.get("view") {
        let name = raw.trim().to_lowercase();
        if views.contains(&name.as_str()) {
            return Some(name);
        }
    }
    if let Some(Value::Map(_)) = frame.get("camera") {
        if let Some(Value::Str(nested)) = frame.get("camera").and_then(|c| c.get("view")) {
            let name = nested.trim().to_lowercase();
            if views.contains(&name.as_str()) {
                return Some(name);
            }
        }
    }
    None
}

fn lock_aspect(lock: &Value) -> &'static str {
    if let Some(Value::Str(raw)) = lock.get("aspect") {
        let aspect = raw.trim().to_lowercase();
        if aspect == "appearance" || aspect == "action" {
            return if aspect == "appearance" { "appearance" } else { "action" };
        }
    }
    if let Some(Value::Str(raw)) = lock.get("kind") {
        let kind = raw.trim().to_lowercase();
        if kind == "identity" || kind == "wardrobe" {
            return "appearance";
        }
    }
    "action"
}

fn pov_skips(lock: &Value, view: &str) -> bool {
    if view.trim().to_lowercase() != "pov" {
        return false;
    }
    let Some(Value::Str(character)) = lock.get("character") else { return false };
    if character.trim().is_empty() {
        return false;
    }
    lock_aspect(lock) == "appearance"
}

fn scope(hold: &Value) -> (Vec<String>, Vec<String>, Vec<String>) {
    match hold.get("scope") {
        Some(Value::Map(_)) => {
            let raw = hold.get("scope").unwrap();
            (names(raw.get("locations")), names(raw.get("shots")), names(raw.get("characters")))
        }
        _ => (vec![], vec![], vec![]),
    }
}

fn scoped_out(hold: &Value, location: &str, labels: &[String], characters: &[String], view: &str) -> bool {
    let (locs, shots, chars) = scope(hold);
    if !locs.is_empty() && !locs.iter().any(|n| n == location) {
        return true;
    }
    if !shots.is_empty() && !shots.iter().any(|n| labels.iter().any(|l| l == n)) {
        return true;
    }
    if !chars.is_empty() && !chars.iter().any(|n| characters.iter().any(|c| c == n)) {
        return true;
    }
    if pov_skips(hold, view) {
        return true;
    }
    let views = names(hold.get("views"));
    !views.is_empty() && !views.iter().any(|n| n == view)
}

fn plan_scope(document: &Value) -> String {
    match document.get("location") {
        Some(Value::Str(location)) if !location.trim().is_empty() => location.trim().to_string(),
        Some(Value::Map(_)) => {
            let location = document.get("location").unwrap();
            for key in ["id", "name"] {
                if let Some(Value::Str(value)) = location.get(key) {
                    if !value.trim().is_empty() {
                        return value.trim().to_string();
                    }
                }
            }
            if location.get("locks").map(|v| v.truthy()).unwrap_or(false) {
                "plan-location".into()
            } else {
                "plan".into()
            }
        }
        _ => "plan".into(),
    }
}

fn shot_location(document: &Value, frame: &Value) -> String {
    frame_place(frame).unwrap_or_else(|| plan_scope(document))
}

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn frame_index(document: &Value, frame: &Value) -> usize {
    for (n, item) in frames_of(document).into_iter().enumerate() {
        if item == *frame {
            return n + 1;
        }
    }
    0
}

fn hold_labels(frame: &Value, index: usize) -> Vec<String> {
    let mut labels = vec![frame_id(frame, index)];
    let shot = hold_shot(frame, index);
    if !labels.iter().any(|l| l == &shot) {
        labels.push(shot);
    }
    labels
}

fn view_clauses(document: &Value, frame: &Value) -> Vec<String> {
    if frame_view(frame).as_deref() != Some("rear") {
        return vec![];
    }
    let Some(Value::List(raw)) = document.get("locks") else { return vec![] };
    let place = frame_place(frame).unwrap_or_default();
    let mut labels = Vec::new();
    for key in ["frame_id", "shot_id"] {
        if let Some(Value::Str(s)) = frame.get(key) {
            if !s.trim().is_empty() {
                labels.push(s.trim().to_string());
            }
        }
    }
    let characters = names(frame.get("characters"));
    let mut lines = Vec::new();
    for lock in raw {
        if lock.as_map().is_none() || scoped_out(lock, &place, &labels, &characters, "rear") {
            continue;
        }
        if let Some(Value::Str(rear)) = lock.get("rear") {
            if !rear.trim().is_empty() {
                lines.push(rear.trim().to_string());
                continue;
            }
        }
        let anchor = match lock.get("anchor") {
            Some(Value::Str(a)) => a.trim().to_string(),
            _ => String::new(),
        };
        let views = names(lock.get("views"));
        if !anchor.is_empty() && (views.is_empty() || views.iter().any(|v| v == "rear")) {
            lines.push(format!("seen from behind there is NO visible light on the {anchor}"));
        }
    }
    lines
}

fn owners(document: &Value) -> Vec<(String, Vec<String>)> {
    let mut owned: Vec<(String, Vec<String>)> = Vec::new();
    for (name, spec) in characters_of(document) {
        for lock in string_list(spec.get("character_locks")) {
            let key = normalized_lock(&lock);
            if let Some(slot) = owned.iter_mut().find(|(k, _)| k == &key) {
                if !slot.1.iter().any(|n| n == &name) {
                    slot.1.push(name.clone());
                }
            } else {
                owned.push((key, vec![name.clone()]));
            }
        }
    }
    owned
}

fn kept_locks(document: &Value, cleaned: &[String], present: &[String]) -> Vec<String> {
    let owned = owners(document);
    let mut kept = Vec::new();
    for lock in cleaned {
        let owners = owned.iter().find(|(k, _)| k == &normalized_lock(lock)).map(|(_, v)| v.clone()).unwrap_or_default();
        if owners.is_empty() || owners.iter().any(|n| present.iter().any(|p| p == n)) {
            kept.push(lock.clone());
        }
    }
    kept
}

fn frame_locks(document: &Value, frame: &Value, locks: &[Value]) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    let cleaned: Vec<String> = locks.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if mode != "cast" {
        if mode == "characters" && !present.is_empty() {
            return kept_locks(document, &cleaned, &present);
        }
        return cleaned;
    }
    if present.is_empty() {
        return vec![];
    }
    kept_locks(document, &cleaned, &present)
}

fn ref_ids(refer: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for key in ["path", "mediaObjectId"] {
        if let Some(Value::Str(value)) = refer.get(key) {
            if !value.trim().is_empty() {
                found.push(value.trim().to_string());
            }
        }
    }
    found
}

fn reference_attached(frame: &Value, refer: &Value, owner: &str) -> bool {
    if let Some(Value::List(images)) = frame_field(frame, "reference_images") {
        let names: Vec<String> = images.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !names.is_empty() {
            return ref_ids(refer).iter().any(|id| names.iter().any(|n| n == id));
        }
    }
    let (_mode, present) = screen_mode(frame);
    present.iter().any(|n| n == owner)
}

fn declares_feature(declares: &[String], feature: &str) -> bool {
    let folded = feature.to_lowercase();
    let folded = folded.trim();
    for item in declares {
        let words: Vec<String> = item.to_lowercase().replace('-', " ").split_whitespace().map(|s| s.to_string()).collect();
        if folded == item.to_lowercase().trim() || words.iter().any(|w| w == folded) {
            return true;
        }
    }
    false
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

fn wardrobe_lines_for(document: &Value, frame: &Value) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    if mode == "cast" && present.is_empty() {
        return vec![];
    }
    if mode != "cast" {
        return wardrobe_lines(document, frame);
    }
    let mut limited = frame.clone();
    if let Value::Map(map) = &mut limited {
        map_set(map, "characters", Value::List(present.into_iter().map(Value::Str).collect()));
    }
    wardrobe_lines(document, &limited)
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

fn append_unique(base: &str, extras: &[String]) -> String {
    let text = base.trim().to_string();
    let mut seen: Vec<String> = split_clauses(&text).into_iter().map(|p| p.to_lowercase()).collect();
    let mut added = Vec::new();
    for clause in extras {
        for part in split_clauses(clause) {
            let key = part.to_lowercase();
            if seen.iter().any(|s| s == &key) {
                continue;
            }
            seen.push(key);
            added.push(part);
        }
    }
    if added.is_empty() {
        return text;
    }
    if text.is_empty() {
        return added.join("; ");
    }
    format!("{text}; {}", added.join("; "))
}

fn feature_pair(feature: &str) -> Option<(&'static str, &'static str)> {
    Some(match feature {
        "nose" => ("smooth featureless skin where a nose would be", "the locked character's face has no nose"),
        "eye" => ("smooth uninterrupted skin where an eye would be", "the locked character's face has no eye"),
        "eyes" => ("smooth uninterrupted skin where eyes would be", "the locked character's face has no eyes"),
        "mouth" => ("smooth uninterrupted skin where a mouth would be", "the locked character's face has no mouth"),
        "ear" => ("smooth uninterrupted skin where an ear would be", "the locked character's head has no ear"),
        "ears" => ("smooth uninterrupted skin where ears would be", "the locked character's head has no ears"),
        "hair" => ("a hairless scalp", "the locked character has no hair"),
        "lip" => ("smooth skin where a lip would be", "the locked character's face has no lip"),
        "lips" => ("smooth skin where lips would be", "the locked character's face has no lips"),
        "teeth" => ("a closed featureless mouth line", "the locked character's face has no teeth"),
        "eyebrow" => ("smooth skin where an eyebrow would be", "the locked character's face has no eyebrow"),
        "eyebrows" => ("smooth skin where eyebrows would be", "the locked character's face has no eyebrows"),
        _ => return None,
    })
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

fn stripped_lock(negative: &str) -> (String, bool) {
    let raw = negative.trim().to_string();
    let text = strip_lock(&raw);
    (text.clone(), text != raw)
}

fn character_lock_feature(negative: &str, from_lock: bool) -> Option<String> {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    let rest = no_feature(&text)?;
    let key = rest.trim().to_lowercase();
    if feature_pair(&key).is_some() {
        return Some(key);
    }
    let first = key.split(' ').next().unwrap_or("").to_string();
    if feature_pair(&first).is_some() {
        return Some(first);
    }
    if !explicit || key.is_empty() {
        return None;
    }
    Some(key)
}

fn character_lock_positive(negative: &str, from_lock: bool) -> Option<Vec<String>> {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    if no_feature(&text).is_none() {
        if explicit && !text.is_empty() && !is_blank(Some(&Value::Str(text.clone()))) {
            return Some(vec![text]);
        }
        return None;
    }
    let feature = character_lock_feature(negative, from_lock)?;
    if let Some((a, b)) = feature_pair(&feature) {
        return Some(vec![a.into(), b.into()]);
    }
    Some(vec![format!("the locked character has no {feature}; the {feature} stays absent in every frame")])
}

fn character_lock_clauses(negatives: &[Value], from_lock: bool) -> Vec<String> {
    let mut clauses = Vec::new();
    for negative in negatives {
        if let Some(found) = character_lock_positive(&py_str(negative), from_lock) {
            clauses.extend(found);
        }
    }
    dedupe_clauses(&clauses)
}

fn positive_prompt(source: &str, extras: &[Value], negatives: &[Value], locks: &[Value]) -> String {
    let mut clauses = character_lock_clauses(negatives, false);
    if !locks.is_empty() {
        let mut both = clauses;
        both.extend(character_lock_clauses(locks, true));
        clauses = dedupe_clauses(&both);
    }
    let extra_text: Vec<String> = extras.iter().map(py_str).collect();
    append_unique(&append_unique(source, &extra_text), &clauses)
}

fn form(text: &str) -> String {
    let formed = negative_form(text);
    normalized_lock(formed.as_deref().unwrap_or(text))
}

fn identity_inputs(document: &Value, frame: &Value, locks: &[Value], negatives: &[Value]) -> (Vec<String>, Vec<String>) {
    let kept = frame_locks(document, frame, locks);
    let (mode, _) = screen_mode(frame);
    if mode == "absent" {
        return (kept, negatives.iter().map(py_str).collect());
    }
    let kept_forms: Vec<String> = kept.iter().map(|item| form(item)).collect();
    let all_forms: Vec<String> = locks.iter().map(|item| form(&py_str(item))).collect();
    let mut filtered = Vec::new();
    for item in negatives {
        let text = py_str(item);
        let f = form(&text);
        if all_forms.iter().any(|x| x == &f) && !kept_forms.iter().any(|x| x == &f) {
            continue;
        }
        filtered.push(text);
    }
    (kept, filtered)
}

fn bound_positive(source: &str, extras: &[Value], negatives: &[Value], locks: &[Value], document: &Value, frame: &Value) -> String {
    let (kept_locks, kept_negatives) = identity_inputs(document, frame, locks, negatives);
    let lock_vals: Vec<Value> = kept_locks.into_iter().map(Value::Str).collect();
    let neg_vals: Vec<Value> = kept_negatives.into_iter().map(Value::Str).collect();
    positive_prompt(source, extras, &neg_vals, &lock_vals)
}

fn count_phrase(name: &str, count: i64) -> String {
    const WORDS: [&str; 11] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let word = if (0..=10).contains(&count) { WORDS[count as usize].to_string() } else { count.to_string() };
    let label = if count == 1 || name.ends_with('s') { name.to_string() } else { format!("{name}s") };
    format!("exactly {word} {label}")
}

fn int_map(value: Option<&Value>) -> Vec<(String, i64)> {
    let Some(Value::Map(items)) = value else { return vec![] };
    let mut found = Vec::new();
    for (key, raw) in items {
        if let Value::Int(n) = raw {
            found.push((key.clone(), *n));
        }
    }
    found
}

fn merged_counts(document: &Value, frame: &Value) -> Vec<(String, i64)> {
    let mut counts = int_map(document.get("counts"));
    for (key, value) in int_map(frame_field(frame, "counts")) {
        if let Some(slot) = counts.iter_mut().find(|(k, _)| k == &key) {
            slot.1 = value;
        } else {
            counts.push((key, value));
        }
    }
    counts
}

fn count_lines(document: &Value, frame: &Value) -> Vec<String> {
    merged_counts(document, frame).into_iter().map(|(name, count)| count_phrase(&name, count)).collect()
}

fn character_refs(spec: &Value) -> Vec<Value> {
    let Some(Value::List(raw)) = spec.get("references") else { return vec![] };
    let mut refs = Vec::new();
    for refer in raw {
        if refer.as_map().is_none() {
            continue;
        }
        let role = refer.get("role").map(py_str).unwrap_or_else(|| "character".into());
        let role = {
            let t = role.trim().to_lowercase();
            if t.is_empty() { "character".into() } else { t }
        };
        if role == "character" {
            refs.push(refer.clone());
        }
    }
    refs
}

fn scoped_to_one(refer: &Value, present: &[String]) -> Option<String> {
    let applies = string_list(refer.get("applies_to"));
    if applies.len() == 1 && present.iter().any(|n| n == &applies[0]) {
        Some(applies[0].clone())
    } else {
        None
    }
}

fn other_text(others: &[String]) -> String {
    if others.is_empty() {
        "anyone else".into()
    } else {
        others.iter().map(|name| format!("the {name}")).collect::<Vec<_>>().join(" or ")
    }
}

fn binding_lines(document: &Value, frame: &Value) -> Vec<String> {
    let (_mode, present) = screen_mode(frame);
    let mut lines = Vec::new();
    for (owner, spec) in characters_of(document) {
        for refer in character_refs(&spec) {
            if !reference_attached(frame, &refer, &owner) {
                continue;
            }
            let Some(target) = scoped_to_one(&refer, &present) else { continue };
            let others: Vec<String> = present.iter().filter(|n| *n != &target).cloned().collect();
            lines.push(format!(
                "reference {} defines {target} only; ignore its background; it does not apply to {}",
                reference_id(&refer),
                other_text(&others)
            ));
        }
    }
    lines
}

fn bleed_one(frame: &Value, shot: &str, owner: &str, refer: &Value, present: &[String]) -> Option<Value> {
    if present.len() < 2 || !reference_attached(frame, refer, owner) {
        return None;
    }
    if scoped_to_one(refer, present).is_some() {
        return None;
    }
    let names = present.join(", ");
    Some(warning_row(
        "REFERENCE_BLEED_RISK",
        Some(shot),
        &format!("frame {shot} reference {} can bleed onto {names}", reference_id(refer)),
        "scope the reference with applies_to naming one on-screen character, or drop it from this frame",
    ))
}

fn bleed_warnings(document: &Value, frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let (_mode, present) = screen_mode(frame);
        let shot = frame_id(frame, offset + 1);
        for (owner, spec) in characters_of(document) {
            for refer in character_refs(&spec) {
                if let Some(item) = bleed_one(frame, &shot, &owner, &refer, &present) {
                    found.push(item);
                }
            }
        }
    }
    found
}

fn count_declare(text: &str) -> Option<(String, i64)> {
    let trimmed = text.trim();
    let lower = trimmed.to_lowercase();
    if let Some(at) = lower.rfind(" x") {
        let left = trimmed[..at].trim();
        let right = trimmed[at + 2..].trim();
        if !left.is_empty() && !right.is_empty() && right.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = right.parse::<i64>() {
                return Some((left.to_string(), n));
            }
        }
    }
    if let Some(at) = lower.find(" x") {
        let left = trimmed[..at].trim();
        let rest = trimmed[at + 2..].trim();
        if !left.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
            if let Ok(n) = rest.parse::<i64>() {
                return Some((left.to_string(), n));
            }
        }
    }
    const WORDS: [&str; 11] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let first = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();
    if rest.is_empty() {
        return None;
    }
    let folded = first.to_lowercase();
    if let Some(index) = WORDS.iter().position(|w| *w == folded) {
        return Some((rest.to_string(), index as i64));
    }
    if first.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = first.parse::<i64>() {
            return Some((rest.to_string(), n));
        }
    }
    None
}

fn count_key(name: &str, counts: &[(String, i64)]) -> Option<String> {
    let token = name.to_lowercase();
    if let Some((key, _)) = counts.iter().find(|(k, _)| k.to_lowercase() == token) {
        return Some(key.clone());
    }
    if token.ends_with('s') {
        let stem = &token[..token.len() - 1];
        if let Some((key, _)) = counts.iter().find(|(k, _)| k.to_lowercase() == stem) {
            return Some(key.clone());
        }
    }
    None
}

fn no_lock_feature(lock: &str) -> Option<String> {
    let text = lock.trim();
    let lower = text.to_lowercase();
    for prefix in ["no ", "without "] {
        if lower.starts_with(prefix) {
            let mut rest = text[prefix.len()..].trim().to_string();
            let rest_lower = rest.to_lowercase();
            for article in ["a ", "an ", "the "] {
                if rest_lower.starts_with(article) {
                    rest = rest[article.len()..].trim().to_string();
                    break;
                }
            }
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn feature_hit(declare: &str, locks: &[String]) -> Option<String> {
    for lock in locks {
        if let Some(feature) = no_lock_feature(lock) {
            if normalized_lock(&feature) == normalized_lock(declare) {
                return Some(lock.clone());
            }
        }
    }
    None
}

fn contradiction(ident: &str, declare: &str, locks: &[String], counts: &[(String, i64)]) -> Option<Value> {
    if let Some((name, count)) = count_declare(declare) {
        if let Some(folded_key) = count_key(&name, counts) {
            let current = counts.iter().find(|(k, _)| k == &folded_key).map(|(_, n)| *n).unwrap_or(0);
            if current != count {
                return Some(warning_row(
                    "LOCATION_REFERENCE_CONTRADICTION",
                    None,
                    &format!("location reference {ident} declares '{declare}' against counts {folded_key}: {current}"),
                    "edit the location reference, drop the lock, or accept the drift",
                ));
            }
            return None;
        }
    }
    let hit = feature_hit(declare, locks)?;
    Some(warning_row(
        "LOCATION_REFERENCE_CONTRADICTION",
        None,
        &format!("location reference {ident} declares '{declare}' against lock '{hit}'"),
        "edit the location reference, drop the lock, or accept the drift",
    ))
}

fn location_warnings(document: &Value) -> Vec<Value> {
    let Some(location) = document.get("location") else { return vec![] };
    if location.as_map().is_none() {
        return vec![];
    }
    let locks = string_list(location.get("locks"));
    let counts = int_map(document.get("counts"));
    let mut found = Vec::new();
    let Some(Value::List(refs)) = location.get("references") else { return found };
    for refer in refs {
        if refer.as_map().is_none() {
            continue;
        }
        let ident = reference_id(refer);
        for declare in string_list(refer.get("declares")) {
            if let Some(item) = contradiction(&ident, &declare, &locks, &counts) {
                found.push(item);
            }
        }
    }
    found
}

fn feature_lines(raw: Option<&Value>) -> Vec<String> {
    let Some(Value::List(items)) = raw else { return vec![] };
    let mut lines = Vec::new();
    for item in items {
        let Some(Value::Str(feature)) = item.get("feature") else { continue };
        let Some(Value::Str(side)) = item.get("figure_side") else { continue };
        if feature.trim().is_empty() || (side != "left" && side != "right") {
            continue;
        }
        let viewer = if side == "right" { "left" } else { "right" };
        lines.push(format!("{} on the figure's {side} (viewer's {viewer}); never swap sides", feature.trim()));
    }
    lines
}

fn asymmetry_lines(document: &Value, frame: &Value) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    if mode == "absent" || (mode == "cast" && present.is_empty()) {
        return vec![];
    }
    let chars = characters_of(document);
    let mut lines = Vec::new();
    for name in present {
        if let Some((_, spec)) = chars.iter().find(|(n, _)| n == &name) {
            lines.extend(feature_lines(spec.get("asymmetry")));
        }
    }
    lines
}

fn lock_applies(document: &Value, frame: &Value, lock: &Value) -> bool {
    let owner = match lock.get("character") {
        Some(Value::Str(character)) if !character.trim().is_empty() => Some(character.trim().to_string()),
        _ => None,
    };
    let (mode, present) = screen_mode(frame);
    if let Some(character) = &owner {
        if !(!present.is_empty() || mode != "absent") && false {
            return false;
        }
        if present.is_empty() && mode == "absent" {
            // applies
        } else if !present.iter().any(|n| n == character) {
            return false;
        }
    }
    let index = frame_index(document, frame);
    let labels = if index == 0 {
        let mut found = Vec::new();
        for key in ["frame_id", "shot_id"] {
            if let Some(Value::Str(s)) = frame.get(key) {
                if !s.trim().is_empty() {
                    found.push(s.trim().to_string());
                }
            }
        }
        found
    } else {
        hold_labels(frame, index)
    };
    let characters = present.clone();
    let location = shot_location(document, frame);
    let view = frame_view(frame).unwrap_or_default();
    !scoped_out(lock, &location, &labels, &characters, &view)
}

fn lock_lines(document: &Value, frame: &Value, key: &str) -> Vec<String> {
    let Some(Value::List(locks)) = document.get("locks") else { return vec![] };
    let mut seen = Vec::new();
    let mut lines = Vec::new();
    for lock in locks {
        if lock.as_map().is_none() || !lock_applies(document, frame, lock) {
            continue;
        }
        let Some(Value::Str(text)) = lock.get(key) else { continue };
        if text.trim().is_empty() {
            continue;
        }
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let folded = line.to_lowercase();
        if seen.iter().any(|s| s == &folded) {
            continue;
        }
        seen.push(folded);
        lines.push(line);
    }
    lines
}

fn prompt_lines(document: &Value, frame: &Value, prop_lines: &[String]) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    let pov = frame_view(frame).as_deref() == Some("pov");
    let mut lines = Vec::new();
    if mode == "cast" && present.is_empty() {
        lines.push("nobody is in frame".into());
    } else if !pov {
        lines.extend(wardrobe_lines_for(document, frame));
    }
    lines.extend(prop_lines.iter().cloned());
    lines.extend(count_lines(document, frame));
    lines.extend(binding_lines(document, frame));
    if !pov {
        lines.extend(asymmetry_lines(document, frame));
    }
    lines.extend(view_clauses(document, frame));
    lines.extend(lock_lines(document, frame, "positive"));
    lines.extend(lock_lines(document, frame, "negative"));
    lines
}

fn chain_source(frame: &Value) -> Option<String> {
    if let Some(Value::Map(_)) = frame_field(frame, "join") {
        if let Some(Value::Str(s)) = frame_field(frame, "join").and_then(|j| j.get("chain_from")) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }
    None
}

fn as_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn format_seconds(value: f64) -> String {
    let s = format!("{value:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn start_warnings(frames: &[Value], provider: &str) -> Vec<Value> {
    if provider.trim().to_lowercase() != "keyframe" {
        return vec![];
    }
    let mut found = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        if chain_source(frame).is_none() {
            continue;
        }
        let shot = frame_id(frame, index);
        let label = shot_name(frame, index);
        let asset = match frame_field(frame, "start_frame") {
            Some(spec) if spec.as_map().is_some() => match spec.get("asset") {
                Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => None,
            },
            _ => None,
        };
        if asset.is_none() {
            let spec = match frame_field(frame, "start_frame") {
                Some(Value::Map(_)) => frame_field(frame, "start_frame").cloned().unwrap(),
                _ => Value::Map(vec![]),
            };
            let mut at = as_number(spec.get("at_seconds"));
            if at.is_none() {
                if let Some(join) = frame_field(frame, "join") {
                    if join.as_map().is_some() {
                        at = as_number(join.get("at_seconds"));
                    }
                }
            }
            let source = match spec.get("source_take") {
                Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
                _ => "<source>".into(),
            };
            let command = format!("ffmpeg -ss {} -i {source} -frames:v 1 {label}-start.png", format_seconds(at.unwrap_or(0.0)));
            found.push(warning_row(
                "START_FRAME_MISSING",
                Some(&shot),
                &format!("BLOCKED_PRE_SPEND shot {label} has no start_frame.asset; {command}"),
                "verify the grab against the saved timestamp, not the UI label; Kubrick does not run ffmpeg",
            ));
            continue;
        }
        let verified = matches!(frame_field(frame, "start_frame").and_then(|s| s.get("verified")), Some(Value::Bool(true)));
        if !verified {
            found.push(warning_row(
                "START_FRAME_UNVERIFIED",
                Some(&shot),
                &format!("shot {label} start_frame.asset is not verified"),
                "confirm the still matches the saved timestamp before spend",
            ));
        }
    }
    found
}

fn jsonschema_present() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn text_field(source: Option<&Value>, key: &str) -> Option<String> {
    let value = source?.get(key)?;
    match value {
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn base_caps(provider: &str) -> Vec<(String, Value)> {
    let name = {
        let n = provider.trim().to_lowercase();
        if n.is_empty() { "generic".into() } else { n }
    };
    let rows: &[(&str, bool, bool, f64, bool, bool, bool, bool, bool, bool)] = &[
        ("generic", true, true, 16.0, true, false, true, true, true, true),
        ("flux", true, false, 0.0, false, false, false, false, true, true),
        ("sd3", true, false, 0.0, false, false, false, false, true, true),
        ("midjourney", true, false, 0.0, false, false, false, false, true, true),
        ("grok-imagine", true, true, 8.0, true, false, false, true, true, true),
        ("keyframe", true, true, 30.0, true, true, true, true, true, false),
    ];
    if let Some(row) = rows.iter().find(|r| r.0 == name) {
        let mut map = vec![
            ("image".into(), Value::Bool(row.1)),
            ("video".into(), Value::Bool(row.2)),
            ("max_duration_seconds".into(), Value::Float(row.3)),
            ("camera_motion".into(), Value::Bool(row.4)),
            ("dialogue_audio".into(), Value::Bool(row.5)),
            ("multi_shot".into(), Value::Bool(row.6)),
            ("physics_hints".into(), Value::Bool(row.7)),
            ("identity_lock".into(), Value::Bool(row.8)),
            ("negative_prompt_effective".into(), Value::Bool(row.9)),
        ];
        if name == "keyframe" {
            map.insert(2, ("min_duration_seconds".into(), Value::Float(4.0)));
            map.push(("duration_integer".into(), Value::Bool(true)));
            map.push(("is_multi_shot_single_clip".into(), Value::Bool(true)));
            map.push(("short_beat_threshold_seconds".into(), Value::Float(2.0)));
            map.push(("start_frame_hold_seconds".into(), Value::Float(1.6)));
        }
        return map;
    }
    vec![
        ("image".into(), Value::Bool(true)),
        ("video".into(), Value::Bool(false)),
        ("max_duration_seconds".into(), Value::Float(0.0)),
        ("camera_motion".into(), Value::Bool(false)),
        ("dialogue_audio".into(), Value::Bool(false)),
        ("multi_shot".into(), Value::Bool(false)),
        ("physics_hints".into(), Value::Bool(false)),
        ("identity_lock".into(), Value::Bool(true)),
        ("negative_prompt_effective".into(), Value::Bool(false)),
        ("unknown_provider".into(), Value::Bool(true)),
    ]
}

fn load_models() -> Option<Value> {
    if !jsonschema_present() {
        return None;
    }
    let root = skill_root();
    let path = root.join("assets/models/capabilities.yaml");
    let schema_path = root.join("schemas/model-capabilities.schema.json");
    let text = fs::read_to_string(&path).ok()?;
    let loaded = parse_yaml(&text).ok()?;
    let schema = parse_json(&fs::read_to_string(&schema_path).ok()?).ok()?;
    if !iter_errors(&loaded, &schema, &schema_path).is_empty() {
        return None;
    }
    Some(loaded)
}

fn apply_block(base: &mut Vec<(String, Value)>, block: &Value) {
    let skip = ["source", "verified_on", "input_mode", "max_references", "native_audio"];
    let Some(items) = block.as_map() else { return };
    for (key, value) in items {
        if skip.iter().any(|s| *s == key) {
            continue;
        }
        if base.iter().any(|(k, _)| k == key) {
            map_set(base, key, value.clone());
        }
    }
}

fn capabilities_for_document(provider: &str, document: Option<&Value>) -> Value {
    let mut base = base_caps(provider);
    let Some(loaded) = load_models() else { return Value::Map(base) };
    let name = {
        let n = provider.trim().to_lowercase();
        if n.is_empty() { "generic".into() } else { n }
    };
    let Some(record) = loaded.get("providers").and_then(|p| p.get(&name)) else { return Value::Map(base) };
    let model = text_field(document, "model").or_else(|| text_field(Some(record), "default_model"));
    let Some(model) = model else { return Value::Map(base) };
    let Some(spec) = record.get("models").and_then(|m| m.get(&model)) else { return Value::Map(base) };
    let Some(Value::List(blocks)) = spec.get("blocks") else { return Value::Map(base) };
    let mode = text_field(document, "input_mode");
    let mut plain = Vec::new();
    let mut modal = Vec::new();
    for block in blocks {
        if text_field(Some(block), "input_mode").is_none() {
            plain.push(block.clone());
        } else if mode.as_ref().is_some_and(|m| text_field(Some(block), "input_mode").as_ref() == Some(m)) {
            modal.push(block.clone());
        }
    }
    for group in [plain, modal] {
        for source in ["vendor_claim", "observed"] {
            for block in &group {
                if block.get("source").and_then(|v| v.as_str()) == Some(source) {
                    apply_block(&mut base, block);
                }
            }
        }
    }
    Value::Map(base)
}

fn join_is_cut(frame: &Value) -> bool {
    let raw = frame_field(frame, "join");
    if matches!(raw, Some(Value::Str(s)) if s == "cut") {
        return true;
    }
    let Some(raw) = raw.filter(|v| v.as_map().is_some()) else { return false };
    let kind = raw.get("type").filter(|v| !matches!(v, Value::Null)).or_else(|| raw.get("join"));
    matches!(kind, Some(Value::Str(s)) if s == "cut")
}

fn inherited_start(frame: &Value) -> bool {
    let Some(raw) = frame_field(frame, "start_frame").filter(|v| v.as_map().is_some()) else { return false };
    if matches!(raw.get("inherited"), Some(Value::Bool(true))) {
        return true;
    }
    matches!(raw.get("source_shot"), Some(Value::Str(s)) if !s.trim().is_empty())
}

fn start_carries(frame: &Value) -> bool {
    if chain_source(frame).is_some() {
        return true;
    }
    if join_is_cut(frame) && inherited_start(frame) {
        return false;
    }
    frame_field(frame, "start_frame").map(|v| v.as_map().is_some()).unwrap_or(false)
}

fn refs_of(spec: &Value) -> Vec<Value> {
    match spec.get("references") {
        Some(Value::List(items)) => items.iter().filter(|i| i.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn scoped_identity(document: &Value, frame: &Value, character: &str, text: &str) -> bool {
    let feature = character_lock_feature(text, true);
    let spec = characters_of(document).into_iter().find(|(n, _)| n == character).map(|(_, v)| v).unwrap_or(Value::Map(vec![]));
    for refer in refs_of(&spec) {
        let Some(Value::List(applies)) = refer.get("applies_to") else { continue };
        let names: Vec<String> = applies.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if names != vec![character.to_string()] || !reference_attached(frame, &refer, character) {
            continue;
        }
        let declared = match refer.get("declares") {
            Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>(),
            _ => vec![],
        };
        if let Some(feature) = &feature {
            if declares_feature(&declared, feature) {
                continue;
            }
        }
        return true;
    }
    false
}

fn all_refs(document: &Value) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for (owner, spec) in characters_of(document) {
        for refer in refs_of(&spec) {
            found.push((owner.clone(), refer));
        }
    }
    if let Some(location) = document.get("location").filter(|v| v.as_map().is_some()) {
        if let Some(Value::List(refs)) = location.get("references") {
            for refer in refs {
                if refer.as_map().is_some() {
                    found.push((String::new(), refer.clone()));
                }
            }
        }
    }
    found
}

fn declare_match(document: &Value, frame: &Value, targets: &[String]) -> bool {
    if targets.is_empty() {
        return false;
    }
    for (owner, refer) in all_refs(document) {
        if !reference_attached(frame, &refer, &owner) {
            continue;
        }
        let Some(Value::List(declares)) = refer.get("declares") else { continue };
        for item in declares {
            let folded = py_str(item).to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
            if targets.iter().any(|t| t == &folded) {
                return true;
            }
        }
    }
    false
}

fn positive_targets(lock: Option<&Value>, text: &str) -> Vec<String> {
    let mut targets = vec![text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")];
    if let Some(lock) = lock {
        for key in ["id", "positive"] {
            if let Some(Value::Str(value)) = lock.get(key) {
                if !value.trim().is_empty() {
                    targets.push(value.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "));
                }
            }
        }
    }
    targets
}

fn reference_carries(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>) -> bool {
    if (kind == "identity" || kind == "wardrobe") && character.is_some() {
        return scoped_identity(document, frame, character.unwrap(), text);
    }
    if kind == "light" || kind == "prop" {
        return declare_match(document, frame, &positive_targets(lock, text));
    }
    false
}

fn is_positive(kind: &str, text: &str, lock: Option<&Value>) -> bool {
    if let Some(lock) = lock {
        if let Some(Value::Str(positive)) = lock.get("positive") {
            if !positive.trim().is_empty() {
                return true;
            }
        }
    }
    if kind == "wardrobe" || kind == "prop" {
        return true;
    }
    if kind == "identity" {
        return character_lock_positive(text, true).is_some();
    }
    false
}

fn carrier_record(lock_id: &str, carrier: &str, evidence: Option<&str>, status: &str, code: Option<&str>, detail: Option<&str>) -> Value {
    let mut record = vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("carrier".into(), Value::Str(carrier.into())),
        ("evidence".into(), evidence.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("status".into(), Value::Str(status.into())),
    ];
    if let Some(code) = code {
        record.push(("code".into(), Value::Str(code.into())));
    }
    if let Some(detail) = detail {
        record.push(("detail".into(), Value::Str(detail.into())));
    }
    if status == "contradicted" && lock_id.to_lowercase().contains("hand") {
        record.push(("recommendation".into(), Value::Str("refs-only with a material insert plus an identity ref".into())));
    }
    Value::Map(record)
}

fn explicit_status(frame: &Value, lock_id: &str) -> Option<String> {
    let Some(Value::List(raw)) = frame_field(frame, "board_evidence") else { return None };
    for item in raw {
        if item.as_map().is_none() || item.get("lock_id").map(py_str).unwrap_or_default() != lock_id {
            continue;
        }
        if let Some(Value::Str(status)) = item.get("status") {
            if status == "verified" || status == "contradicted" || status == "unverified" {
                return Some(status.clone());
            }
        }
    }
    None
}

fn hands_status(frame: &Value, text: &str, lock: Option<&Value>) -> Option<String> {
    let measured = frame_field(frame, "board_measurements").and_then(|m| m.get("hands"));
    let Some(Value::Str(measured)) = measured else { return None };
    let mut parts = vec![text.to_string()];
    if let Some(lock) = lock {
        for key in ["id", "text", "positive", "negative"] {
            if let Some(Value::Str(value)) = lock.get(key) {
                parts.push(value.clone());
            }
        }
    }
    let blob = parts.join(" ").to_lowercase();
    if !blob.contains("hand") && !blob.contains("silicon") {
        return None;
    }
    if measured.trim() == "human" {
        return Some("contradicted".into());
    }
    if measured.trim() == "silicon" {
        return Some("verified".into());
    }
    None
}

fn image_status(frame: &Value, lock_id: &str, text: &str, lock: Option<&Value>) -> (String, Option<String>, Option<String>, Option<String>) {
    let explicit = explicit_status(frame, lock_id);
    if explicit.as_deref() == Some("verified") {
        return ("verified".into(), Some("board_evidence".into()), None, None);
    }
    if explicit.as_deref() == Some("contradicted") {
        return ("contradicted".into(), Some("board_evidence".into()), Some("BOARD_LOCK_CONTRADICTED".into()), None);
    }
    if explicit.as_deref() == Some("unverified") {
        return ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None);
    }
    let hands = hands_status(frame, text, lock);
    if hands.as_deref() == Some("contradicted") {
        return ("contradicted".into(), Some("hands".into()), Some("BOARD_LOCK_CONTRADICTED".into()), Some("HUMAN_HAND_ON_SILICON_LOCK".into()));
    }
    if hands.as_deref() == Some("verified") {
        return ("verified".into(), Some("hands".into()), None, None);
    }
    ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None)
}

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn as_list(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    }
}

fn resolve_path(path: &str, base: &Path) -> PathBuf {
    let candidate = if let Some(rest) = path.strip_prefix("~/") {
        PathBuf::from(env::var("HOME").unwrap_or_default()).join(rest)
    } else {
        PathBuf::from(path)
    };
    if candidate.is_absolute() { candidate } else { base.join(candidate) }
}

fn file_sha256(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|bytes| sha256_hex(&bytes))
}

fn board_source(frame: &Value, base: &Path) -> Option<PathBuf> {
    let start = frame.get("start_frame").cloned().unwrap_or(Value::Map(vec![]));
    let explicit = {
        let a = as_text(frame.get("board_image"));
        if !a.is_empty() { a } else { as_text(start.get("board_image")) }
    };
    if !explicit.is_empty() {
        return Some(resolve_path(&explicit, base));
    }
    let asset = as_text(start.get("asset"));
    if asset.is_empty() {
        return None;
    }
    let resolved = resolve_path(&asset, base);
    let suffix = resolved.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|s| *s == format!(".{suffix}")) && resolved.is_file() {
        Some(resolved)
    } else {
        None
    }
}

fn on_screen(frame: &Value, names: &[String]) -> Vec<String> {
    if let Some(Value::List(cast)) = frame.get("cast") {
        let present: Vec<String> = cast.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        return names.iter().filter(|n| present.iter().any(|p| p == *n)).cloned().collect();
    }
    if let Some(Value::List(raw)) = frame.get("characters") {
        let present: Vec<String> = raw.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !present.is_empty() {
            return names.iter().filter(|n| present.iter().any(|p| p == *n)).cloned().collect();
        }
    }
    names.to_vec()
}

fn identity_views(spec: &Value, base: &Path) -> Vec<PathBuf> {
    let pack = spec.get("ref_pack").cloned().unwrap_or(Value::Map(vec![]));
    let mut found = Vec::new();
    for group in ["views", "head_lock"] {
        let raw = pack.get(group);
        let rows = if raw.and_then(|v| v.as_map()).is_some() {
            vec![raw.cloned().unwrap()]
        } else {
            as_list(raw)
        };
        for row in rows {
            let role = {
                let r = as_text(row.get("ref_role"));
                if r.is_empty() { "identity".into() } else { r }
            };
            let path = as_text(row.get("path"));
            if !path.is_empty() && role == "identity" {
                found.push(resolve_path(&path, base));
            }
        }
    }
    found
}

fn word_boundary_token(text: &str, token: &str) -> bool {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let needle = token.as_bytes();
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

fn split_lock_clauses(text: &str) -> Vec<String> {
    let trimmed = text.trim().trim_end_matches('.');
    let mut parts = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ',' || chars[i] == ';' {
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
            }
            cur.clear();
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() { i += 1; }
            continue;
        }
        if i + 5 <= chars.len() {
            let slice: String = chars[i..].iter().collect::<String>().to_lowercase();
            if slice.starts_with(" and ") {
                let rest = slice[5..].trim_start();
                if rest.starts_with("no ") || rest.starts_with("not ") || rest.starts_with("never ") {
                    if !cur.trim().is_empty() {
                        parts.push(cur.trim().to_string());
                    }
                    cur.clear();
                    i += 5;
                    continue;
                }
            }
        }
        cur.push(chars[i]);
        i += 1;
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    let mut clauses: Vec<String> = Vec::new();
    for part in parts {
        let lower = part.to_lowercase();
        let starts = lower.starts_with("no ") || lower.starts_with("not ") || lower.starts_with("never ") || never_match(&part).is_some();
        if !clauses.is_empty() && !starts {
            let last = clauses.pop().unwrap();
            clauses.push(format!("{last}, {part}"));
        } else {
            clauses.push(part);
        }
    }
    clauses
}

fn never_match(part: &str) -> Option<(String, String, String)> {
    let lower = part.to_lowercase();
    let at = lower.find(" never ")?;
    let subject = part[..at].trim().to_string();
    let rest = part[at + 7..].trim();
    if subject.is_empty() || rest.is_empty() {
        return None;
    }
    let mut bits = rest.splitn(2, char::is_whitespace);
    let verb = bits.next().unwrap_or("").to_string();
    let tail = bits.next().unwrap_or("").to_string();
    Some((subject, verb, if tail.is_empty() { String::new() } else { format!(" {tail}") }))
}

fn base_verb(verb: &str) -> String {
    let lowered = verb.to_lowercase();
    match lowered.as_str() {
        "has" => return "have".into(),
        "does" => return "do".into(),
        "goes" => return "go".into(),
        _ => {}
    }
    if lowered.ends_with("ies") && lowered.len() > 4 {
        return format!("{}y", &verb[..verb.len() - 3]);
    }
    for end in ["ches", "shes", "xes", "sses", "zes"] {
        if lowered.ends_with(end) {
            return verb[..verb.len() - 2].to_string();
        }
    }
    if lowered.ends_with('s') && !lowered.ends_with("ss") {
        return verb[..verb.len() - 1].to_string();
    }
    verb.to_string()
}

fn never_question(subject: &str, verb: &str, rest: &str) -> String {
    let words: Vec<&str> = subject.split_whitespace().collect();
    if words.len() > 1 {
        let last = words[words.len() - 1].to_lowercase();
        if last == "is" || last == "are" {
            let copula = {
                let mut c = last.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => last,
                }
            };
            return format!("{copula} {} {verb}{rest}?", words[..words.len() - 1].join(" "));
        }
    }
    let head = words.last().copied().unwrap_or("").to_lowercase();
    let plural = head.ends_with('s') && !head.ends_with("ss");
    let auxiliary = if plural { "Do" } else { "Does" };
    format!("{auxiliary} {subject} {}{rest}?", base_verb(verb))
}

fn clause_question(clause: &str) -> (String, String) {
    let lowered = clause.to_lowercase();
    for negator in ["no ", "not "] {
        if lowered.starts_with(negator) {
            return (format!("Does the character show any {}?", clause[negator.len()..].trim()), "no".into());
        }
    }
    if let Some((subject, verb, rest)) = never_match(clause) {
        return (never_question(&subject, &verb, &rest), "no".into());
    }
    for verb in ["is", "are", "has", "have", "stays", "stay"] {
        if word_boundary_token(clause, verb) {
            return (format!("Is it true in this image that {clause}?"), "yes".into());
        }
    }
    (format!("Does the character show {clause}?"), "yes".into())
}

fn default_severity(question: &str) -> String {
    if word_boundary_token(question, "left") || word_boundary_token(question, "right") {
        "warn".into()
    } else {
        "block".into()
    }
}

fn severity_of(row: &Value, question: &str, inherited: Option<&Value>) -> Option<String> {
    let raw = row.get("severity").or(inherited);
    let Some(raw) = raw else { return Some(default_severity(question)) };
    if matches!(raw, Value::Null) {
        return Some(default_severity(question));
    }
    let value = py_str(raw).trim().to_lowercase();
    if value == "block" || value == "warn" { Some(value) } else { None }
}

fn expect_text(raw: Option<&Value>) -> String {
    match raw {
        Some(Value::Bool(true)) => "yes".into(),
        Some(Value::Bool(false)) => "no".into(),
        None | Some(Value::Null) => "yes".into(),
        Some(Value::Str(s)) if s.is_empty() => "yes".into(),
        Some(v) => py_str(v).trim().to_lowercase(),
    }
}

fn check_row(lock_id: &str, question: &str, expect: &str, severity: &str, part: usize, source: &str) -> Value {
    Value::Map(vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("question".into(), Value::Str(question.into())),
        ("expect".into(), Value::Str(expect.into())),
        ("severity".into(), Value::Str(severity.into())),
        ("part".into(), Value::Str(part.to_string())),
        ("lock_text".into(), Value::Str(source.into())),
    ])
}

fn invalid_check(lock_id: &str, question: &str, error: &str) -> Value {
    Value::Map(vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("question".into(), Value::Str(question.into())),
        ("expect".into(), Value::Str(String::new())),
        ("severity".into(), Value::Str("block".into())),
        ("part".into(), Value::Str(String::new())),
        ("lock_text".into(), Value::Str(question.into())),
        ("error".into(), Value::Str(error.into())),
    ])
}

fn py_repr_local(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => if n.fract() == 0.0 { format!("{n:.1}") } else { format!("{n}") },
        Value::Str(s) => {
            let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            format!("{quote}{s}{quote}")
        }
        _ => py_str(v),
    }
}

fn explicit_checks(lock_id: &str, rows: &[Value], inherited: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let index = index + 1;
        if row.as_map().is_none() {
            found.push(invalid_check(lock_id, "", &format!("check {index} is not a mapping")));
            continue;
        }
        let question = row.get("question").map(py_str).unwrap_or_default().trim().to_string();
        let expect = expect_text(row.get("expect"));
        let severity = severity_of(row, &question, inherited);
        if question.is_empty() {
            found.push(invalid_check(lock_id, "", &format!("check {index} has no question")));
        } else if expect != "yes" && expect != "no" {
            found.push(invalid_check(lock_id, &question, &format!("expect must be yes or no, not {}", py_repr_local(row.get("expect").unwrap_or(&Value::Null)))));
        } else if severity.is_none() {
            let raw = row.get("severity").or(inherited).unwrap_or(&Value::Null);
            found.push(invalid_check(lock_id, &question, &format!("severity must be block or warn, not {}", py_repr_local(raw))));
        } else {
            found.push(check_row(lock_id, &question, &expect, &severity.unwrap(), index, &question));
        }
    }
    found
}

fn atomic_checks(name: &str, lock_id: &str, text: &str, severity: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for (index, clause) in split_lock_clauses(text).into_iter().enumerate() {
        let (body, expect) = clause_question(&clause);
        let question = format!("Answer only yes or no. Look at the character {name} in this image. {body}");
        let row = Value::Map(vec![("severity".into(), severity.cloned().unwrap_or(Value::Null))]);
        let level = severity_of(&row, &body, None);
        if level.is_none() {
            found.push(invalid_check(lock_id, &question, &format!("severity must be block or warn, not {}", py_repr_local(severity.unwrap_or(&Value::Null)))));
            continue;
        }
        found.push(check_row(lock_id, &question, &expect, &level.unwrap(), index + 1, text));
    }
    found
}

fn lock_text_of(row: &Value) -> String {
    let n = as_text(row.get("negative"));
    if !n.is_empty() { return n; }
    let p = as_text(row.get("positive"));
    if !p.is_empty() { return p; }
    as_text(row.get("text"))
}

fn lock_questions(document: &Value, name: &str, spec: &Value) -> Vec<Value> {
    let mut rows: Vec<(String, String, Value)> = Vec::new();
    for item in as_list(spec.get("character_locks")).into_iter().chain(as_list(spec.get("locks"))) {
        if let Value::Str(text) = &item {
            if !text.trim().is_empty() {
                rows.push((text.trim().to_string(), text.trim().to_string(), Value::Map(vec![])));
            }
        } else if item.as_map().is_some() {
            let text = lock_text_of(&item);
            if !text.is_empty() || item.get("checks").is_some() {
                let ident = as_text(item.get("id"));
                rows.push((if ident.is_empty() { text.clone() } else { ident }, text, item));
            }
        }
    }
    for item in as_list(document.get("locks")) {
        if item.as_map().is_none() || as_text(item.get("character")) != name {
            continue;
        }
        let text = lock_text_of(&item);
        if !text.is_empty() || item.get("checks").is_some() {
            let ident = as_text(item.get("id"));
            rows.push((if ident.is_empty() { text.clone() } else { ident }, text, item));
        }
    }
    let mut candidates = Vec::new();
    for (lock_id, text, row) in rows {
        let explicit = as_list(row.get("checks"));
        if !explicit.is_empty() {
            candidates.extend(explicit_checks(&lock_id, &explicit, row.get("severity")));
        } else if !text.is_empty() {
            candidates.extend(atomic_checks(name, &lock_id, &text, row.get("severity")));
        }
    }
    for item in as_list(spec.get("board_checks")) {
        if item.as_map().is_none() {
            continue;
        }
        let question = as_text(item.get("question"));
        let ident = as_text(item.get("id"));
        candidates.extend(explicit_checks(if ident.is_empty() { &question } else { &ident }, &[item], None));
    }
    let mut questions = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for check in candidates {
        let key = check.get("question").map(py_str).unwrap_or_default().to_lowercase();
        if check.get("error").is_some() {
            questions.push(check);
            continue;
        }
        if let Some((_, idx)) = seen.iter().find(|(k, _)| k == &key) {
            let first = questions[*idx].clone();
            if first.get("expect") != check.get("expect") {
                questions.push(invalid_check(
                    &check.get("lock_id").map(py_str).unwrap_or_default(),
                    &check.get("question").map(py_str).unwrap_or_default(),
                    &format!(
                        "the same question expects {} for lock {} and {} for lock {}",
                        first.get("expect").map(py_str).unwrap_or_default(),
                        py_repr_local(&Value::Str(first.get("lock_id").map(py_str).unwrap_or_default())),
                        check.get("expect").map(py_str).unwrap_or_default(),
                        py_repr_local(&Value::Str(check.get("lock_id").map(py_str).unwrap_or_default())),
                    ),
                ));
            } else if check.get("severity").and_then(|v| v.as_str()) == Some("block") {
                if let Value::Map(map) = &mut questions[*idx] {
                    map_set(map, "severity", Value::Str("block".into()));
                }
            }
        } else {
            seen.push((key, questions.len()));
            questions.push(check);
        }
    }
    questions
}

fn identity_threshold_for(document: &Value, spec: &Value, explicit: Option<&Value>) -> Value {
    let pack = spec.get("ref_pack");
    let gate = document.get("board_image_gate");
    let candidates = [
        ("--board-identity-threshold", explicit.cloned()),
        ("ref_pack.identity_threshold", pack.and_then(|p| p.get("identity_threshold")).cloned()),
        ("board_image_gate.identity_threshold", gate.and_then(|p| p.get("identity_threshold")).cloned()),
    ];
    for (source, raw) in candidates {
        let Some(raw) = raw else { continue };
        if matches!(raw, Value::Null) { continue; }
        let value = as_number(Some(&raw));
        if value.is_none() || !(value.unwrap() > 0.0 && value.unwrap() <= 1.0) {
            return Value::Str(format!("{source} must be a number above 0 and at most 1"));
        }
        return Value::Float(value.unwrap());
    }
    Value::Float(0.50)
}

fn scoped_document(document: &Value, frame: &Value) -> Value {
    let locks = as_list(document.get("locks")).into_iter().filter(|x| x.as_map().is_some() && lock_applies(document, frame, x)).collect();
    let mut out = document.as_map().cloned().unwrap_or_default();
    map_set(&mut out, "locks", Value::List(locks));
    Value::Map(out)
}

fn binding(document: &Value, frame: &Value, shot: &str, root: &Path, config: &Value) -> Option<Value> {
    let path = board_source(frame, root)?;
    let document = scoped_document(document, frame);
    let table = characters_of(&document);
    let names: Vec<String> = table.iter().map(|(n, _)| n.clone()).collect();
    let cast = on_screen(frame, &names);
    let mut references = Vec::new();
    let mut questions = Vec::new();
    let mut thresholds = Vec::new();
    for name in cast {
        let spec = table.iter().find(|(n, _)| n == &name).map(|(_, v)| v.clone()).unwrap_or(Value::Map(vec![]));
        let views = identity_views(&spec, root);
        let mut hashes = Vec::new();
        for view in views {
            hashes.push(Value::Str(file_sha256(&view)?));
        }
        references.push((name.clone(), Value::List(vec![spec.get("ref_pack").cloned().unwrap_or(Value::Null), Value::List(hashes)])));
        questions.push((name.clone(), Value::List(lock_questions(&document, &name, &spec))));
        thresholds.push((name.clone(), identity_threshold_for(&document, &spec, config.get("threshold"))));
    }
    let mut current = Vec::new();
    if let Some(items) = frame.as_map() {
        for (k, v) in items {
            if k != "board_receipt" && k != "board_evidence" {
                current.push((k.clone(), v.clone()));
            }
        }
    }
    let recorded = as_text(config.get("answers_path"));
    let answers = if recorded.is_empty() { Value::Null } else { Value::Str(file_sha256(Path::new(&recorded))?) };
    Some(Value::Map(vec![
        ("answers_sha256".into(), answers),
        ("version".into(), Value::Str("board-check/2".into())),
        ("shot".into(), Value::Str(shot.into())),
        ("board_sha256".into(), Value::Str(file_sha256(&path)?)),
        ("frame".into(), Value::Str(sha256_hex(dumps_sorted_compact(&Value::Map(current)).as_bytes()))),
        ("lock_set".into(), Value::Str(sha256_hex(dumps_sorted_compact(&Value::List(vec![Value::Map(questions), document.get("locks").cloned().unwrap_or(Value::Null)])).as_bytes()))),
        ("ref_pack".into(), Value::Str(sha256_hex(dumps_sorted_compact(&Value::Map(references)).as_bytes()))),
        ("configuration".into(), Value::Str(sha256_hex(dumps_sorted_compact(&Value::List(vec![config.clone(), Value::Map(thresholds), document.get("board_image_gate").cloned().unwrap_or(Value::Null)])).as_bytes()))),
    ]))
}

fn receipt_matches(document: &Value, frame: &Value, lock_id: &str, owner: Option<&str>) -> bool {
    let Some(receipt) = frame.get("board_receipt").filter(|v| v.as_map().is_some()) else { return false };
    if receipt.get("status").and_then(|v| v.as_str()) != Some("PASS") || receipt.get("opt_out").map(|v| v.truthy()).unwrap_or(false) {
        return false;
    }
    let shot = {
        let s = as_text(frame.get("shot_id"));
        if !s.is_empty() { s } else { as_text(frame.get("frame_id")) }
    };
    let Some(Value::List(checks)) = receipt.get("checks") else { return false };
    if checks.is_empty() || checks.iter().any(|c| c.as_map().is_none() || !matches!(c.get("status").and_then(|v| v.as_str()), Some("PASS") | Some("WARN"))) {
        return false;
    }
    let matching: Vec<&Value> = checks.iter().filter(|c| {
        c.get("check").and_then(|v| v.as_str()) == Some("lock_detail")
            && c.get("lock_id").map(py_str).unwrap_or_default() == lock_id
            && (owner.is_none() || owner == c.get("character").and_then(|v| v.as_str()))
    }).collect();
    if matching.is_empty() || matching.iter().any(|c| c.get("status").and_then(|v| v.as_str()) != Some("PASS")) {
        return false;
    }
    let Some(config) = receipt.get("config") else { return false };
    let Some(base) = receipt.get("base_dir").and_then(|v| v.as_str()) else { return false };
    let Some(current) = binding(document, frame, &shot, Path::new(base), config) else { return false };
    if receipt.get("inputs") != Some(&current) {
        return false;
    }
    let digest = sha256_hex(dumps_sorted_compact(&Value::List(vec![current, Value::List(checks.clone())])).as_bytes());
    receipt.get("digest").and_then(|v| v.as_str()) == Some(digest.as_str())
}

fn carrier_for(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>) -> Value {
    let mut lock_id = text.to_string();
    if let Some(lock) = lock {
        if let Some(Value::Str(ident)) = lock.get("id") {
            if !ident.trim().is_empty() {
                lock_id = ident.trim().to_string();
            }
        }
    }
    if start_carries(frame) {
        let (status, evidence, code, detail) = image_status(frame, &lock_id, text, lock);
        if status != "contradicted" && receipt_matches(document, frame, &lock_id, character) {
            return carrier_record(&lock_id, "start_frame", Some("board_receipt"), "verified", None, None);
        }
        if status == "contradicted" {
            return carrier_record(&lock_id, "contradicted", evidence.as_deref(), "contradicted", code.as_deref(), detail.as_deref());
        }
        return carrier_record(&lock_id, "unverified", evidence.as_deref(), "unverified", Some("BOARD_LOCK_UNVERIFIED"), None);
    }
    if reference_carries(document, frame, kind, text, character, lock) {
        return carrier_record(&lock_id, "reference", Some("reference"), "verified", None, None);
    }
    if is_positive(kind, text, lock) {
        return carrier_record(&lock_id, "prompt_positive", Some("prompt"), "verified", None, None);
    }
    carrier_record(&lock_id, "prompt_negative_only", None, "unverified", None, None)
}

fn lock_character(document: &Value, text: &str) -> Option<String> {
    let folded = text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    for (name, spec) in characters_of(document) {
        let Some(Value::List(raw)) = spec.get("character_locks") else { continue };
        for item in raw {
            if py_str(item).to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ") == folded {
                return Some(name);
            }
        }
    }
    None
}

fn wardrobe_character(line: &str) -> Option<String> {
    let marker = "WARDROBE LOCK: ";
    if !line.starts_with(marker) {
        return None;
    }
    let rest = &line[marker.len()..];
    let name = rest.split(" wears ").next().unwrap_or("").trim();
    if name.is_empty() { None } else { Some(name.to_string()) }
}

fn prop_id_of(line: &str) -> Option<String> {
    if !line.contains(" LOCK:") {
        return None;
    }
    Some(line.split(" LOCK:").next().unwrap_or("").trim().to_lowercase().replace(' ', "_"))
}

fn prop_in_place(prop: &Value, place: Option<&str>) -> bool {
    let Some(place) = place else { return true };
    let Some(Value::List(raw)) = prop.get("locations") else { return true };
    let found: Vec<String> = raw.iter().filter_map(|item| item.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    found.is_empty() || found.iter().any(|n| n == place)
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
    if by_text.len() == 1 { return Some(by_text[0].clone()); }
    let contained: Vec<&String> = states.iter().filter(|(_, desc)| folded.len() >= 4 && desc.to_lowercase().contains(&folded)).map(|(k, _)| k).collect();
    if contained.len() == 1 { return Some(contained[0].clone()); }
    None
}

fn split_declaration(value: &str) -> Option<(String, String)> {
    let text = value.trim();
    if text.is_empty() { return None; }
    if !text.contains("->") { return Some((text.to_string(), text.to_string())); }
    let (start, end) = text.split_once("->").unwrap();
    if start.trim().is_empty() || end.trim().is_empty() || end.contains("->") { return None; }
    Some((start.trim().to_string(), end.trim().to_string()))
}

fn edges_of(prop: &Value) -> Option<Vec<(String, String)>> {
    match prop.get("transitions") {
        Some(Value::List(items)) => Some(items.iter().filter(|i| i.as_map().is_some()).map(|item| {
            (item.get("from").map(py_str).unwrap_or_default().trim().to_string(), item.get("to").map(py_str).unwrap_or_default().trim().to_string())
        }).collect()),
        _ => None,
    }
}

fn reachable(order: &[String], edges: Option<&[(String, String)]>, start: &str, end: &str) -> bool {
    if start == end { return true; }
    if let Some(edges) = edges { return edges.iter().any(|(a, b)| a == start && b == end); }
    match (order.iter().position(|s| s == start), order.iter().position(|s| s == end)) {
        (Some(i), Some(j)) => j >= i,
        _ => false,
    }
}

fn lock_text_prop(prop_id: &str, states: &[(String, String)], start: &str, end: &str) -> String {
    let label = prop_id.replace('_', " ").to_uppercase();
    let start_text = states.iter().find(|(k, _)| k == start).map(|(_, v)| v.as_str()).unwrap_or(start);
    let end_text = states.iter().find(|(k, _)| k == end).map(|(_, v)| v.as_str()).unwrap_or(end);
    if start == end { format!("{label} LOCK: {end_text}") } else { format!("{label} LOCK: {start_text}; then {end_text}") }
}

fn prop_lines_for(document: &Value, frames: &[Value]) -> Vec<(String, Vec<String>)> {
    let registry: Vec<(String, Value)> = match document.get("props") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some() && v.get("states").and_then(|s| s.as_map()).is_some()).cloned().collect(),
        _ => vec![],
    };
    let mut lines = Vec::new();
    let mut carried: Vec<(String, String)> = Vec::new();
    let mut previous: Vec<(String, String)> = Vec::new();
    let mut prior_place: Option<String> = None;
    if registry.is_empty() {
        return lines;
    }
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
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
        let mapping = frame_field(frame, "prop_states").filter(|v| v.as_map().is_some());
        let mut shot_lines = Vec::new();
        for (prop_id, prop) in &registry {
            if !prop_in_place(prop, place.as_deref()) {
                continue;
            }
            let raw = mapping.and_then(|m| m.get(prop_id));
            let states = state_map(prop);
            let assigned = if let Some(Value::Str(declared)) = raw {
                let order: Vec<String> = states.iter().map(|(k, _)| k.clone()).collect();
                let edges = edges_of(prop);
                let Some((raw_start, raw_end)) = split_declaration(declared) else { continue };
                let Some(start) = resolve_state(&states, &raw_start) else { continue };
                let Some(end) = resolve_state(&states, &raw_end) else { continue };
                let prior = carried.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.clone());
                if let Some(prior) = &prior {
                    if start != *prior && !reachable(&order, edges.as_deref(), prior, &start) {
                        continue;
                    }
                }
                if !reachable(&order, edges.as_deref(), &start, &end) {
                    continue;
                }
                Some((start, end))
            } else if let Some((_, end)) = carried.iter().find(|(k, _)| k == prop_id) {
                Some((end.clone(), end.clone()))
            } else {
                None
            };
            let Some((start, end)) = assigned else { continue };
            if let Some(slot) = carried.iter_mut().find(|(k, _)| k == prop_id) { slot.1 = end.clone(); } else { carried.push((prop_id.clone(), end.clone())); }
            if let Some(slot) = previous.iter_mut().find(|(k, _)| k == prop_id) { slot.1 = shot.clone(); } else { previous.push((prop_id.clone(), shot.clone())); }
            shot_lines.push(lock_text_prop(prop_id, &states, &start, &end));
        }
        lines.push((shot, shot_lines));
    }
    lines
}

fn recorded_row(shot: &str, lock: &str, kind: &str, record: &Value, critical: bool) -> Value {
    let mut row = vec![
        ("shot".into(), Value::Str(shot.into())),
        ("lock".into(), Value::Str(lock.into())),
        ("kind".into(), Value::Str(kind.into())),
        ("carrier".into(), record.get("carrier").cloned().unwrap_or(Value::Str(String::new()))),
    ];
    if critical {
        row.push(("critical".into(), Value::Bool(true)));
    }
    if record.get("code").and_then(|v| v.as_str()) == Some("LOCK_POSITIVE_NOT_IN_PROMPT") {
        row.push(("code".into(), Value::Str("LOCK_POSITIVE_NOT_IN_PROMPT".into())));
    }
    Value::Map(row)
}

fn carrier_rows(document: &Value, frames: &[Value]) -> Vec<Value> {
    let props = prop_lines_for(document, frames);
    let mut rows = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
        let locks = match document.get("character_locks") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        };
        for text in frame_locks(document, frame, &locks) {
            let character = lock_character(document, &text);
            let chosen = carrier_for(document, frame, "identity", &text, character.as_deref(), None);
            rows.push(recorded_row(&shot, &text, "identity", &chosen, false));
        }
        for line in wardrobe_lines_for(document, frame) {
            let character = wardrobe_character(&line);
            let chosen = carrier_for(document, frame, "wardrobe", &line, character.as_deref(), None);
            rows.push(recorded_row(&shot, &line, "wardrobe", &chosen, false));
        }
        let shot_props = props.iter().find(|(s, _)| s == &shot).map(|(_, l)| l.clone()).unwrap_or_default();
        for line in shot_props {
            let prop_id = prop_id_of(&line);
            let ident = prop_id.clone().unwrap_or_else(|| line.clone());
            let lock = Value::Map(vec![("id".into(), Value::Str(ident.clone()))]);
            let chosen = carrier_for(document, frame, "prop", &ident, None, Some(&lock));
            rows.push(recorded_row(&shot, &ident, "prop", &chosen, false));
        }
        if let Some(Value::List(raw)) = document.get("locks") {
            for lock in raw {
                if lock.as_map().is_none() || !lock_applies(document, frame, lock) {
                    continue;
                }
                let owner = match lock.get("character") {
                    Some(Value::Str(c)) if !c.trim().is_empty() => Some(c.trim().to_string()),
                    _ => None,
                };
                let kind = {
                    let k = lock.get("kind").map(py_str).unwrap_or_else(|| "light".into());
                    let t = k.trim().to_string();
                    if t.is_empty() { "light".into() } else { t }
                };
                let ident = lock.get("id").map(py_str).filter(|s| !s.is_empty()).or_else(|| lock.get("negative").map(py_str)).unwrap_or_else(|| kind.clone());
                let text = lock.get("negative").map(py_str).filter(|s| !s.is_empty()).or_else(|| lock.get("positive").map(py_str)).unwrap_or_else(|| ident.clone());
                let chosen = carrier_for(document, frame, &kind, &text, owner.as_deref(), Some(lock));
                rows.push(recorded_row(&shot, &ident, &kind, &chosen, matches!(lock.get("critical"), Some(Value::Bool(true)))));
            }
        }
    }
    rows
}

fn recommendation(provider: &str, document: &Value) -> String {
    let base = "use a start frame or a reference that already shows the locked state, and add the positive restatement";
    let caps = capabilities_for_document(provider, Some(document));
    if matches!(caps.get("negative_prompt_effective"), Some(Value::Bool(true))) {
        base.into()
    } else {
        format!("{base}; {provider} negative_prompt_effective is false")
    }
}

fn negative_only_warnings(document: &Value, frames: &[Value], provider: &str) -> Vec<Value> {
    let mut found = Vec::new();
    for row in carrier_rows(document, frames) {
        if row.get("carrier").and_then(|v| v.as_str()) != Some("prompt_negative_only") || !matches!(row.get("critical"), Some(Value::Bool(true))) {
            continue;
        }
        let shot = row.get("shot").map(py_str).unwrap_or_default();
        let ident = row.get("lock").map(py_str).unwrap_or_default();
        found.push(warning_row(
            "NEGATIVE_ONLY_LOCK",
            if shot.is_empty() { None } else { Some(&shot) },
            &format!("lock {ident} on {shot} is carried only by a negative prompt"),
            &recommendation(provider, document),
        ));
    }
    found
}

fn extra_warnings(document: &Value, frames: &[Value], provider: &str) -> Vec<Value> {
    let mut found = bleed_warnings(document, frames);
    found.extend(location_warnings(document));
    found.extend(start_warnings(frames, provider));
    found.extend(negative_only_warnings(document, frames, provider));
    found
}

fn list_values(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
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
    let frame = payload.get("frame").cloned().unwrap_or(empty.clone());
    let frames = match payload.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => frames_of(&document),
    };
    let result = match call.as_str() {
        "count_phrase" => Value::Str(count_phrase(&payload.get_str("name"), match payload.get("count") { Some(Value::Int(n)) => *n, _ => 0 })),
        "merged_counts" => Value::Map(merged_counts(&document, &frame).into_iter().map(|(k, v)| (k, Value::Int(v))).collect()),
        "identity_inputs" => {
            let (locks, negs) = identity_inputs(&document, &frame, &list_values(payload.get("locks")), &list_values(payload.get("negatives")));
            Value::List(vec![Value::List(locks.into_iter().map(Value::Str).collect()), Value::List(negs.into_iter().map(Value::Str).collect())])
        }
        "bound_positive" => Value::Str(bound_positive(
            &payload.get_str("source"),
            &list_values(payload.get("extras")),
            &list_values(payload.get("negatives")),
            &list_values(payload.get("locks")),
            &document,
            &frame,
        )),
        "bleed_warnings" => Value::List(bleed_warnings(&document, &frames)),
        "location_warnings" => Value::List(location_warnings(&document)),
        "prompt_lines" => Value::List(prompt_lines(&document, &frame, &string_list(payload.get("prop_lines"))).into_iter().map(Value::Str).collect()),
        "extra_warnings" => Value::List(extra_warnings(&document, &frames, &payload.get_str("provider"))),
        "frame_locks" => Value::List(frame_locks(&document, &frame, &list_values(payload.get("locks"))).into_iter().map(Value::Str).collect()),
        "reference_attached" => Value::Bool(reference_attached(&frame, payload.get("ref").unwrap_or(&empty), &payload.get_str("owner"))),
        "declares_feature" => Value::Bool(declares_feature(&string_list(payload.get("declares")), &payload.get_str("feature"))),
        "wardrobe_lines_for" => Value::List(wardrobe_lines_for(&document, &frame).into_iter().map(Value::Str).collect()),
        "screen_mode" => {
            let (mode, present) = screen_mode(&frame);
            Value::List(vec![Value::Str(mode), Value::List(present.into_iter().map(Value::Str).collect())])
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
