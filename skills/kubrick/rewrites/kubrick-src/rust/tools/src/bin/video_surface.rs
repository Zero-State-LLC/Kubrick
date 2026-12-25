fn main() {
    let actions = [
        "shot",
        "prompt",
        "motion",
        "blocking",
        "sequence",
        "transition",
        "animation",
        "timeline",
        "continuity",
        "adapt",
        "qa",
    ];
    std::process::exit(kubrick_ports::surfaces::run("video", &actions));
}
