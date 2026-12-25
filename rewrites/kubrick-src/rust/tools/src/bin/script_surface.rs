fn main() {
    let actions = [
        "create",
        "improve",
        "rewrite",
        "expand",
        "compress",
        "diagnose",
        "adapt",
        "continuity",
        "continuity-check",
        "handoff",
        "scene-extract",
        "beat-validate",
        "character-consistency",
        "dialog-validate",
        "genre-validate",
        "qa",
    ];
    std::process::exit(kubrick_ports::surfaces::run("script", &actions));
}
