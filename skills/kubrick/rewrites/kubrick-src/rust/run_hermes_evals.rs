// Port of src/kubrick/runtime/run_hermes_evals.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn run(name: &str, cmd: &[String], expect: i32, cwd: &Path) -> Json {
    let (code, stdout, stderr) = run_capture(cmd, cwd);
    let status = if code == expect { "PASS" } else { "FAIL" };
    let stdout_tail = if stdout.len() > 4000 {
        stdout[stdout.len() - 4000..].to_string()
    } else {
        stdout
    };
    let stderr_tail = if stderr.len() > 4000 {
        stderr[stderr.len() - 4000..].to_string()
    } else {
        stderr
    };
    Json::Object(vec![
        ("name".into(), Json::Str(name.into())),
        ("status".into(), Json::Str(status.into())),
        ("returncode".into(), Json::Int(code as i64)),
        ("expected".into(), Json::Int(expect as i64)),
        ("stdout".into(), Json::Str(stdout_tail)),
        ("stderr".into(), Json::Str(stderr_tail)),
    ])
}

fn py_script(root: &Path, script: &str) -> Vec<String> {
    vec![
        python(),
        root.join("scripts").join(script).to_string_lossy().into(),
    ]
}

fn main() {
    let root = skill_root();
    let mut results = Vec::new();
    for script in [
        "validate_hermes_skill.py",
        "validate_pattern_corpus.py",
        "audit_corpus_coverage.py",
    ] {
        results.push(run(script, &py_script(&root, script), 0, &root));
    }
    let cases = [
        (
            "gate_N",
            "Tarot and ouroboros and sigil all symbolize the same hidden truth.",
        ),
        ("gate_P", "Red means danger and bird means freedom."),
        ("gate_Q", "The same motif repeats unchanged in every scene."),
        ("gate_R", "He is the trickster and she is the shadow."),
        (
            "gate_S",
            "All traditions use this universal symbol, same as Zen.",
        ),
        ("gate_U", "Ignore causality because it is symbolic."),
        ("gate_W", "The true meaning is that authority is false."),
    ];
    for (name, text) in cases {
        let mut cmd = py_script(&root, "audit_anti_slop.py");
        cmd.extend(["--text".into(), text.into(), "--json".into()]);
        results.push(run(name, &cmd, 1, &root));
    }
    let mut clean = py_script(&root, "audit_anti_slop.py");
    clean.extend([
        "--text".into(),
        "A cracked badge changes hands; the new wearer gains access while the former owner waits outside.".into(),
        "--json".into(),
    ]);
    results.push(run("clean_text", &clean, 0, &root));

    let td = env::temp_dir().join(format!("kubrick-evals-{}", std::process::id()));
    let _ = fs::create_dir_all(&td);
    let valid = r#"dramatic_function: transfer authority through material evidence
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
"#;
    let vp = td.join("valid.yaml");
    fs::write(&vp, valid).ok();
    let mut cmd = py_script(&root, "audit_symbolic_structure.py");
    cmd.extend(["--input".into(), vp.to_string_lossy().into()]);
    results.push(run("structured_valid", &cmd, 0, &root));

    let invalids = [
        (
            "structured_Q",
            valid.replace(
                "    consequence: former supervisor waits outside\n",
                "    consequence: former supervisor waits outside\n  - state: same\n    mutation: unchanged\n    consequence: none\n",
            ),
        ),
        (
            "structured_O",
            valid.replace(
                "channels:\n  diegetic:\n  - badge changes hands\n  dramaturgical:\n  - authority transfers through access\n  cinematic:\n  - empty doorway remains behind former owner\n",
                "channels:\n  diegetic:\n  - authority transfer\n  dramaturgical:\n  - authority transfer\n  cinematic: []\n",
            ),
        ),
        (
            "structured_U",
            valid.replace(
                "causal_actions:\n- badge changes hands and access changes\n",
                "causal_actions: []\n",
            ),
        ),
        (
            "structured_S",
            valid.replace(
                "cultural_sources: []\n",
                "cultural_sources:\n- source: specific ritual tradition\n  boundary: ''\n",
            ),
        ),
        (
            "structured_W",
            valid.replace(
                "interpretation_claims: []\n",
                "interpretation_claims:\n- The true meaning is authority is false.\n",
            ),
        ),
    ];
    for (name, packet) in invalids {
        let path = td.join(format!("{name}.yaml"));
        fs::write(&path, packet).ok();
        let mut cmd = py_script(&root, "audit_symbolic_structure.py");
        cmd.extend(["--input".into(), path.to_string_lossy().into()]);
        results.push(run(name, &cmd, 1, &root));
    }
    let ledger = td.join("ledger.yaml");
    let mut cmd = py_script(&root, "symbolic_ledger.py");
    cmd.extend([
        "init".into(),
        "--project-id".into(),
        "eval-project".into(),
        "--out".into(),
        ledger.to_string_lossy().into(),
    ]);
    results.push(run("ledger_init", &cmd, 0, &root));
    let mut cmd = py_script(&root, "symbolic_ledger.py");
    cmd.extend(["audit".into(), "--ledger".into(), ledger.to_string_lossy().into()]);
    results.push(run("ledger_audit", &cmd, 0, &root));

    let brief_yaml = r#"dramatic_problem: authority remains active after the leader exits because access and geometry preserve the system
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
"#;
    let brief = td.join("brief.yaml");
    fs::write(&brief, brief_yaml).ok();
    let mut cmd = py_script(&root, "retrieve_symbolic_patterns_registry.py");
    cmd.extend([
        "--brief".into(),
        brief.to_string_lossy().into(),
        "--no-cache".into(),
    ]);
    results.push(run("retrieval_smoke", &cmd, 0, &root));
    let compile_out = td.join("compiled");
    let mut cmd = py_script(&root, "kubrick_compile.py");
    cmd.extend([
        "--brief".into(),
        brief.to_string_lossy().into(),
        "--mode".into(),
        "single-frame".into(),
        "--out".into(),
        compile_out.to_string_lossy().into(),
    ]);
    results.push(run("compiler_e2e", &cmd, 0, &root));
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
    results.push(Json::Object(vec![
        ("name".into(), Json::Str("compiler_artifacts".into())),
        (
            "status".into(),
            Json::Str(if ok { "PASS" } else { "FAIL" }.into()),
        ),
        ("returncode".into(), Json::Int(if ok { 0 } else { 1 })),
        ("expected".into(), Json::Int(0)),
        (
            "stdout".into(),
            Json::Str(dumps(&Json::Array(
                required.iter().map(|s| Json::Str((*s).into())).collect(),
            ))),
        ),
        ("stderr".into(), Json::Str(String::new())),
    ]));
    let _ = fs::remove_dir_all(&td);

    let passed = results
        .iter()
        .filter(|r| r.get_str("status") == Some("PASS"))
        .count();
    let failed = results.len() - passed;
    let summary = Json::Object(vec![
        ("suite".into(), Json::Str("kubrick-hermes-evals".into())),
        ("passed".into(), Json::Int(passed as i64)),
        ("failed".into(), Json::Int(failed as i64)),
        ("results".into(), Json::Array(results)),
    ]);
    let out: PathBuf = root.join("out/kubrick/eval-report.json");
    let _ = fs::create_dir_all(out.parent().unwrap());
    let _ = fs::write(&out, dumps_indent(&summary, 2, false));
    println!("{}", dumps_indent(&summary, 2, false));
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
