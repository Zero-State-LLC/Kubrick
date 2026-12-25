use kubrick_ports::io::skill_root;
use kubrick_ports::json;
use kubrick_ports::value::Value;
use kubrick_ports::yaml;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = skill_root().to_string_lossy().to_string();
    let py = "python3";
    let mut results = Vec::new();
    for script in [
        "validate_hermes_skill.py",
        "validate_pattern_corpus.py",
        "audit_corpus_coverage.py",
    ] {
        results.push(run_case(
            &root,
            script,
            &[py, &format!("{}/scripts/{}", root, script)],
            0,
        ));
    }
    let cases = [
        ("gate_N", "Tarot and ouroboros and sigil all symbolize the same hidden truth."),
        ("gate_P", "Red means danger and bird means freedom."),
        ("gate_Q", "The same motif repeats unchanged in every scene."),
        ("gate_R", "He is the trickster and she is the shadow."),
        ("gate_S", "All traditions use this universal symbol, same as Zen."),
        ("gate_U", "Ignore causality because it is symbolic."),
        ("gate_W", "The true meaning is that authority is false."),
    ];
    for (name, text) in cases {
        results.push(run_case(
            &root,
            name,
            &[
                py,
                &format!("{}/scripts/audit_anti_slop.py", root),
                "--text",
                text,
                "--json",
            ],
            1,
        ));
    }
    results.push(run_case(
        &root,
        "clean_text",
        &[
            py,
            &format!("{}/scripts/audit_anti_slop.py", root),
            "--text",
            "A cracked badge changes hands; the new wearer gains access while the former owner waits outside.",
            "--json",
        ],
        0,
    ));
    let temp = std::env::temp_dir().join(format!("kubrick-hermes-{}", std::process::id()));
    let _ = fs::create_dir_all(&temp);
    let valid = valid_packet();
    let vp = temp.join("valid.yaml");
    write_yaml(&vp, &valid);
    results.push(run_case(
        &root,
        "structured_valid",
        &[
            py,
            &format!("{}/scripts/audit_symbolic_structure.py", root),
            "--input",
            vp.to_str().unwrap(),
        ],
        0,
    ));
    for (name, packet) in invalid_packets(&valid) {
        let path = temp.join(format!("{}.yaml", name));
        write_yaml(&path, &packet);
        results.push(run_case(
            &root,
            &name,
            &[
                py,
                &format!("{}/scripts/audit_symbolic_structure.py", root),
                "--input",
                path.to_str().unwrap(),
            ],
            1,
        ));
    }
    let ledger = temp.join("ledger.yaml");
    results.push(run_case(
        &root,
        "ledger_init",
        &[
            py,
            &format!("{}/scripts/symbolic_ledger.py", root),
            "init",
            "--project-id",
            "eval-project",
            "--out",
            ledger.to_str().unwrap(),
        ],
        0,
    ));
    results.push(run_case(
        &root,
        "ledger_audit",
        &[
            py,
            &format!("{}/scripts/symbolic_ledger.py", root),
            "audit",
            "--ledger",
            ledger.to_str().unwrap(),
        ],
        0,
    ));
    let brief = temp.join("brief.yaml");
    write_yaml(&brief, &brief_packet());
    results.push(run_case(
        &root,
        "retrieval_smoke",
        &[
            py,
            &format!("{}/scripts/retrieve_symbolic_patterns_registry.py", root),
            "--brief",
            brief.to_str().unwrap(),
            "--no-cache",
        ],
        0,
    ));
    let compile_out = temp.join("compiled");
    results.push(run_case(
        &root,
        "compiler_e2e",
        &[
            py,
            &format!("{}/scripts/kubrick_compile.py", root),
            "--brief",
            brief.to_str().unwrap(),
            "--mode",
            "single-frame",
            "--out",
            compile_out.to_str().unwrap(),
        ],
        0,
    ));
    let required = [
        "retrieval-receipt.yaml",
        "motif-graph.private.yaml",
        "structured-symbolic-packet.yaml",
        "structured-anti-slop-report.json",
        "audience-constraints.yaml",
        "text-anti-slop-report.json",
        "schema-graph.json",
        "compile-receipt.json",
    ];
    let ok = required.iter().all(|name| compile_out.join(name).exists());
    let mut artifact = Value::object();
    artifact.set("name", Value::str("compiler_artifacts"));
    artifact.set("status", Value::str(if ok { "PASS" } else { "FAIL" }));
    artifact.set("returncode", Value::Int(if ok { 0 } else { 1 }));
    artifact.set("expected", Value::Int(0));
    artifact.set(
        "stdout",
        Value::str(format!(
            "[{}]",
            required
                .iter()
                .map(|s| format!("\"{}\"", s))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    );
    artifact.set("stderr", Value::str(""));
    results.push(artifact);
    let _ = fs::remove_dir_all(&temp);

    let passed = results
        .iter()
        .filter(|r| r.get("status").and_then(|v| v.as_str()) == Some("PASS"))
        .count();
    let failed = results.len() - passed;
    let mut summary = Value::object();
    summary.set("suite", Value::str("kubrick-hermes-evals"));
    summary.set("passed", Value::Int(passed as i64));
    summary.set("failed", Value::Int(failed as i64));
    summary.set("results", Value::Array(results));
    let text = json::dumps_indent2(&summary);
    let out = Path::new(&root).join("out/kubrick/eval-report.json");
    if let Some(parent) = out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&out, &text);
    println!("{}", text);
    std::process::exit(if failed > 0 { 1 } else { 0 });
}

fn run_case(root: &str, name: &str, cmd: &[&str], expect: i32) -> Value {
    let output = Command::new(cmd[0])
        .args(&cmd[1..])
        .current_dir(root)
        .output();
    let (code, stdout, stderr) = match output {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).to_string(),
            String::from_utf8_lossy(&o.stderr).to_string(),
        ),
        Err(e) => (1, String::new(), e.to_string()),
    };
    let mut row = Value::object();
    row.set("name", Value::str(name));
    row.set(
        "status",
        Value::str(if code == expect { "PASS" } else { "FAIL" }),
    );
    row.set("returncode", Value::Int(code as i64));
    row.set("expected", Value::Int(expect as i64));
    row.set("stdout", Value::str(tail(&stdout, 4000)));
    row.set("stderr", Value::str(tail(&stderr, 4000)));
    row
}

fn tail(text: &str, n: usize) -> &str {
    if text.len() <= n {
        text
    } else {
        &text[text.len() - n..]
    }
}

fn write_yaml(path: &PathBuf, value: &Value) {
    let _ = fs::write(path, yaml::dump(value));
}

fn valid_packet() -> Value {
    yaml::load(
        r#"
dramatic_function: transfer authority through material evidence
causal_actions:
- badge changes hands and access changes
motifs:
- motif_id: cracked-badge
  dramatic_function: record authority transfer
  observed_form: cracked access badge
  recurrences:
  - state: supervisor wears it
    mutation: initial state
    consequence: access granted
  - state: subordinate wears it
    mutation: ownership and function transfer
    consequence: former supervisor waits outside
channels:
  diegetic:
  - badge changes hands
  dramaturgical:
  - authority transfers through access
  cinematic:
  - empty doorway remains behind former owner
convergence_sites:
- site_id: doorway
  functions:
  - ownership transfer
  - access consequence
cultural_sources: []
interpretation_claims: []
production_constraints: []
"#,
    )
    .unwrap()
}

fn invalid_packets(valid: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut q = valid.clone();
    if let Some(Value::Array(motifs)) = q.get_mut("motifs") {
        if let Some(motif) = motifs.get_mut(0) {
            if let Some(Value::Array(recs)) = motif.get_mut("recurrences") {
                let mut extra = Value::object();
                extra.set("state", Value::str("same"));
                extra.set("mutation", Value::str("unchanged"));
                extra.set("consequence", Value::str("none"));
                recs.push(extra);
            }
        }
    }
    out.push(("structured_Q".into(), q));
    let mut o = valid.clone();
    let mut channels = Value::object();
    channels.set("diegetic", str_list(&["authority transfer"]));
    channels.set("dramaturgical", str_list(&["authority transfer"]));
    channels.set("cinematic", Value::array());
    o.set("channels", channels);
    out.push(("structured_O".into(), o));
    let mut u = valid.clone();
    u.set("causal_actions", Value::array());
    out.push(("structured_U".into(), u));
    let mut s = valid.clone();
    let mut src = Value::object();
    src.set("source", Value::str("specific ritual tradition"));
    src.set("boundary", Value::str(""));
    s.set("cultural_sources", Value::Array(vec![src]));
    out.push(("structured_S".into(), s));
    let mut w = valid.clone();
    w.set(
        "interpretation_claims",
        str_list(&["The true meaning is authority is false."]),
    );
    out.push(("structured_W".into(), w));
    out
}

fn brief_packet() -> Value {
    yaml::load(
        r#"
dramatic_problem: authority remains active after the leader exits because access and geometry preserve the system
desired_state_change: personal command becomes institutional pressure
character_pressure: a subordinate receives access while the former authority is excluded
observable_evidence:
- empty command chair
- cracked access badge
- controlled doorway
relations:
- source: observed_1
  target: observed_2
  relation: transfers
  pressure: 0.8
  transformation: vacant authority transfers operative access through the badge
- source: observed_2
  target: observed_3
  relation: crosses
  pressure: 0.9
  transformation: badge ownership determines doorway access
layers:
  layout_geometry:
  - repeated cells
  - peripheral checkpoint
  semantics_function:
  - institutional persistence
  - delegated control
  attributes_states:
  - vacant command
  - transferred credential
geometry:
- repeated cells around an empty center
- controlled doorway
state_differentials:
- occupied authority becomes operative vacancy
- access transfers to subordinate
causal_actions:
- badge changes hands and doorway access changes
diegetic_channel:
- cracked badge changes hands
dramaturgical_channel:
- authority transfers through access
cinematic_channel:
- empty chair remains centered while former owner waits outside
residue:
- crack remains visible
"#,
    )
    .unwrap()
}

fn str_list(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| Value::str(*s)).collect())
}
