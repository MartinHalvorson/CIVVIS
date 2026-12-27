//! Experiment only, never merged: plays a few games with the far refuge rule and prints what its
//! Settlers did. It fails on purpose, so that the runner shows the notes.

use std::process::Command;

#[test]
fn far_refuge_settlers_are_watched() {
    let out = std::env::temp_dir().join("far_refuge_watch.jsonl");
    let args = "--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
                --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 560 \
                --rival-luxury-sales 60 --rival-live-yields --rival-peace-rate 65 \
                --rival-victory-pace 700 --turns 142 --trace --rival-statue 100:89-116 \
                --deployment-genome --target-mix diplomatic --assigned-lanes-stay --games 20 \
                --start-seed 1226300000 --far-refuge 45,12,45,7,11 --jobs 4 --quiet";
    let played = Command::new(env!("CARGO_BIN_EXE_gene_screen"))
        .args(args.split_whitespace())
        .args(["--live-genome", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/far_refuge_rules.txt")])
        .arg("--out")
        .arg(&out)
        .env("REFUGE", "1")
        .output()
        .expect("the games start");
    let notes = String::from_utf8_lossy(&played.stderr);
    for line in notes.lines().filter(|line| {
        !line.starts_with("REFUGE hold") && !line.starts_with("REFUGE step") && !line.starts_with("REFUGE march")
    }) {
        println!("{line}");
    }
    panic!("watched: {}", played.status);
}
