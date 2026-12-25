use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_text};
use kubrick_ports::json;
use kubrick_ports::value::Value;

fn main() {
    let args = Args::parse(&[], &[]);
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let Some(output) = args.get("--output") else {
        eprintln!("the following arguments are required: --output");
        std::process::exit(2);
    };
    let data = match load_structured(input) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            eprintln!("design specification root must be an object");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    };
    let markdown = match compile_markdown(&data) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    };
    if let Err(e) = write_text(output, &markdown) {
        eprintln!("{}", e);
        std::process::exit(1);
    }
    let mut receipt = Value::object();
    receipt.set("status", Value::str("PROPOSED"));
    receipt.set("output", Value::str(output));
    receipt.set(
        "project",
        data.get("project")
            .and_then(|p| p.get("name"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    println!("{}", json::dumps(&receipt, 0, true, false, true));
}

fn require<'a>(data: &'a Value, key: &str) -> Result<&'a Value, String> {
    match data.get(key) {
        None | Some(Value::Null) => Err(format!("missing required field: {}", key)),
        Some(Value::Str(s)) if s.is_empty() => Err(format!("missing required field: {}", key)),
        Some(Value::Array(a)) if a.is_empty() => Err(format!("missing required field: {}", key)),
        Some(v) => Ok(v),
    }
}

fn bullets(values: Option<&Value>, empty: &str) -> String {
    let items = values.and_then(|v| v.as_array()).unwrap_or(&[]);
    if items.is_empty() {
        return format!("- {}", empty);
    }
    items
        .iter()
        .map(|v| format!("- {}", v.py_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn table(rows: &[Vec<String>], headers: &[&str]) -> String {
    let divider: Vec<String> = headers.iter().map(|_| "---".into()).collect();
    let mut all = vec![
        headers.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        divider,
    ];
    all.extend(rows.iter().cloned());
    all.iter()
        .map(|row| {
            format!(
                "| {} |",
                row.iter()
                    .map(|c| c.replace('\n', " "))
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn compile_markdown(data: &Value) -> Result<String, String> {
    let project = require(data, "project")?;
    let authority = require(data, "authority")?;
    let intent = require(data, "design_intent")?;
    let pillars = require(data, "pillars")?;
    let invariants = require(data, "invariants")?;
    let experience = require(data, "experience")?;
    let systems = data.get("systems").cloned().unwrap_or_else(Value::array);
    let languages = require(data, "design_languages")?;
    let continuity = require(data, "continuity_contract")?;
    let risks = data.get("risks").cloned().unwrap_or_else(Value::array);
    let questions = data.get("open_questions").cloned().unwrap_or_else(Value::array);

    let pillar_rows: Vec<Vec<String>> = pillars
        .as_array()
        .unwrap_or(&[])
        .iter()
        .map(|p| {
            vec![
                p.get("id").map(|v| v.py_str()).unwrap_or_default(),
                p.get("statement").map(|v| v.py_str()).unwrap_or_default(),
                p.get("test").map(|v| v.py_str()).unwrap_or_default(),
                p.get("provenance")
                    .map(|v| v.py_str())
                    .unwrap_or_else(|| "INFERRED".into()),
            ]
        })
        .collect();
    let invariant_rows: Vec<Vec<String>> = invariants
        .as_array()
        .unwrap_or(&[])
        .iter()
        .map(|i| {
            vec![
                i.get("id").map(|v| v.py_str()).unwrap_or_default(),
                i.get("rule").map(|v| v.py_str()).unwrap_or_default(),
                i.get("verification").map(|v| v.py_str()).unwrap_or_default(),
                i.get("severity")
                    .map(|v| v.py_str())
                    .unwrap_or_else(|| "medium".into()),
            ]
        })
        .collect();
    let system_rows: Vec<Vec<String>> = systems
        .as_array()
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            vec![
                s.get("id").map(|v| v.py_str()).unwrap_or_default(),
                s.get("purpose").map(|v| v.py_str()).unwrap_or_default(),
                join_list(s.get("inputs")),
                join_list(s.get("outputs")),
                join_list(s.get("constraints")),
            ]
        })
        .collect();
    let risk_rows: Vec<Vec<String>> = risks
        .as_array()
        .unwrap_or(&[])
        .iter()
        .map(|r| {
            vec![
                r.get("risk").map(|v| v.py_str()).unwrap_or_default(),
                r.get("signal").map(|v| v.py_str()).unwrap_or_default(),
                r.get("mitigation").map(|v| v.py_str()).unwrap_or_default(),
            ]
        })
        .collect();
    let question_rows: Vec<Vec<String>> = questions
        .as_array()
        .unwrap_or(&[])
        .iter()
        .map(|q| {
            vec![
                q.get("question").map(|v| v.py_str()).unwrap_or_default(),
                if q.get("blocking").and_then(|v| v.as_bool()) == Some(true) {
                    "yes".into()
                } else {
                    "no".into()
                },
                q.get("resolution_owner")
                    .map(|v| v.py_str())
                    .unwrap_or_else(|| "unassigned".into()),
            ]
        })
        .collect();

    let mut sections = vec![
        format!(
            "# {}: Design Specification",
            project.get("name").map(|v| v.py_str()).unwrap_or_default()
        ),
        String::new(),
        "> Generated by Kubrick from a schema-validated design specification. This document is not canonical unless explicitly promoted by an authorized operator.".into(),
        String::new(),
        "## Authority".into(),
        String::new(),
        format!(
            "- **Status:** `{}`",
            authority.get("status").map(|v| v.py_str()).unwrap_or_default()
        ),
        format!(
            "- **Artifact type:** `{}`",
            project
                .get("artifact_type")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        format!(
            "- **Version:** `{}`",
            project
                .get("version")
                .map(|v| v.py_str())
                .unwrap_or_else(|| "unversioned".into())
        ),
        format!(
            "- **Source revision:** `{}`",
            authority
                .get("source_revision")
                .map(|v| v.py_str())
                .unwrap_or_else(|| "NOT_COMPUTABLE".into())
        ),
        String::new(),
        "## Design Intent".into(),
        String::new(),
        format!(
            "**Premise:** {}",
            intent.get("premise").map(|v| v.py_str()).unwrap_or_default()
        ),
        String::new(),
        format!(
            "**Governing tension:** {}",
            intent
                .get("governing_tension")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        String::new(),
        format!(
            "**Intended transformation:** {}",
            intent
                .get("intended_transformation")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        String::new(),
        "### Non-goals".into(),
        String::new(),
        bullets(intent.get("non_goals"), "None declared"),
        String::new(),
        "## Design Pillars".into(),
        String::new(),
        table(&pillar_rows, &["ID", "Pillar", "Verification test", "Provenance"]),
        String::new(),
        "## Invariants".into(),
        String::new(),
        table(
            &invariant_rows,
            &["ID", "Rule", "Verification", "Severity"],
        ),
        String::new(),
        "## Intended Experience".into(),
        String::new(),
        format!(
            "**User state:** {}",
            experience
                .get("user_state")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        String::new(),
        "### Core loop".into(),
        String::new(),
        bullets(experience.get("core_loop"), "NOT_COMPUTABLE"),
        String::new(),
        "### Emotional arc".into(),
        String::new(),
        bullets(experience.get("emotional_arc"), "NOT_COMPUTABLE"),
        String::new(),
        format!(
            "**Failure experience:** {}",
            experience
                .get("failure_experience")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        String::new(),
        format!(
            "**Success experience:** {}",
            experience
                .get("success_experience")
                .map(|v| v.py_str())
                .unwrap_or_else(|| "NOT_COMPUTABLE".into())
        ),
        String::new(),
        "## Systems".into(),
        String::new(),
        if system_rows.is_empty() {
            "- NOT_COMPUTABLE".into()
        } else {
            table(
                &system_rows,
                &["System", "Purpose", "Inputs", "Outputs", "Constraints"],
            )
        },
        String::new(),
        "## Design Languages".into(),
    ];
    for name in ["visual", "interaction", "audio", "narrative", "motion"] {
        let language = languages.get(name).cloned().unwrap_or_else(Value::object);
        let title = {
            let mut c = name.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        };
        sections.extend([
            String::new(),
            format!("### {}", title),
            String::new(),
            "**Principles**".into(),
            String::new(),
            bullets(language.get("principles"), "NOT_COMPUTABLE"),
            String::new(),
            "**Motifs**".into(),
            String::new(),
            bullets(language.get("motifs"), "None declared"),
            String::new(),
            "**Avoid**".into(),
            String::new(),
            bullets(language.get("avoid"), "NOT_COMPUTABLE"),
        ]);
    }
    sections.extend([
        String::new(),
        "## Continuity Contract".into(),
        String::new(),
        "### Locked facts".into(),
        String::new(),
        bullets(continuity.get("locked_facts"), "NOT_COMPUTABLE"),
        String::new(),
        "### Mutable variables".into(),
        String::new(),
        bullets(continuity.get("mutable_variables"), "NOT_COMPUTABLE"),
        String::new(),
        "### Prohibited drift".into(),
        String::new(),
        bullets(continuity.get("prohibited_drift"), "NOT_COMPUTABLE"),
        String::new(),
        format!(
            "**Revision protocol:** {}",
            continuity
                .get("revision_protocol")
                .map(|v| v.py_str())
                .unwrap_or_default()
        ),
        String::new(),
        "## Risks".into(),
        String::new(),
        if risk_rows.is_empty() {
            "- None declared".into()
        } else {
            table(&risk_rows, &["Risk", "Detection signal", "Mitigation"])
        },
        String::new(),
        "## Open Questions".into(),
        String::new(),
        if question_rows.is_empty() {
            "- None declared".into()
        } else {
            table(&question_rows, &["Question", "Blocking", "Owner"])
        },
        String::new(),
        "## Provenance".into(),
        String::new(),
    ]);
    for source in require(data, "observed_inputs")?
        .as_array()
        .unwrap_or(&[])
    {
        let mut line = format!(
            "- `{}`: {}: {}",
            source
                .get("provenance")
                .map(|v| v.py_str())
                .unwrap_or_default(),
            source.get("kind").map(|v| v.py_str()).unwrap_or_default(),
            source.get("source").map(|v| v.py_str()).unwrap_or_default()
        );
        if let Some(rev) = source.get("revision") {
            if rev.truthy() {
                line.push_str(&format!(" @ {}", rev.py_str()));
            }
        }
        sections.push(line);
    }
    sections.extend([
        String::new(),
        "## Drift Rule".into(),
        String::new(),
        "A revision that changes a locked fact, invariant, pillar verification test, or prohibited-drift rule must emit an explicit revision delta. Silent replacement is invalid.".into(),
        String::new(),
    ]);
    Ok(sections.join("\n"))
}

fn join_list(v: Option<&Value>) -> String {
    v.and_then(|x| x.as_array())
        .map(|a| a.iter().map(|i| i.py_str()).collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}
