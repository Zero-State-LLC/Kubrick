fn main() {
    let actions = [
        "build", "create", "improve", "audit", "reconcile", "drift", "update", "validate",
        "expand", "summarize", "qa",
    ];
    std::process::exit(kubrick_ports::surfaces::run("design", &actions));
}
