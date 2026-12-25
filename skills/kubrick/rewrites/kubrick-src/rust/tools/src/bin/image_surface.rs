fn main() {
    let actions = [
        "prompt", "generate", "improve", "sequence", "batch", "reference", "negative", "adapt",
        "composition", "lighting", "camera", "symbol-extract", "qa",
    ];
    std::process::exit(kubrick_ports::surfaces::run("image", &actions));
}
