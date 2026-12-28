//! Experiment only, never merged: plays a few games with the far refuge rule, at two prices of a
//! raider on the way, and prints what its Settlers did. It fails on purpose, so that
//! the runner shows the notes.

use std::process::{Command, Stdio};

const GAMES: &str =
    "--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
    --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 560 --rival-luxury-sales 60 \
    --rival-live-yields --rival-peace-rate 65 --rival-victory-pace 700 --turns 200 --trace \
    --rival-statue 100:89-116 --deployment-genome --target-mix diplomatic --assigned-lanes-stay \
    --games 12 --start-seed 1226300000 --gift-favor 148,500 --jobs 4 --quiet";

#[test]
fn far_refuge_settlers_are_watched() {
    let arms = ["rule"];
    let playing: Vec<_> = arms
        .iter()
        .map(|arm| {
            let out = std::env::temp_dir().join(format!("far_refuge_{arm}.jsonl"));
            let child = Command::new(env!("CARGO_BIN_EXE_gene_screen"))
                .args(GAMES.split_whitespace())
                .args([
                    "--live-genome",
                    concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/tests/fixtures/far_refuge_rules.txt"
                    ),
                ])
                .arg("--out")
                .arg(&out)
                .env("REFUGE", "1")
                .stderr(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .expect("the games start");
            (
                arm,
                out,
                std::thread::spawn(move || child.wait_with_output().expect("the games end")),
            )
        })
        .collect();
    for (arm, out, games) in playing {
        let played = games.join().expect("the reader ends");
        for line in String::from_utf8_lossy(&played.stderr).lines() {
            if !line.starts_with("REFUGE step")
                && (!line.starts_with("REFUGE march") || !line.contains(" GO "))
            {
                println!("{arm} {line}");
            }
        }
        for line in std::fs::read_to_string(&out).unwrap_or_default().lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            if row["kind"] == "game" {
                println!(
                    "ROW {arm} {} {} alive {} win {} dvp {} votes {}",
                    row["seed"],
                    row["civ"],
                    row["alive"],
                    row["win"],
                    row["dvp"],
                    row["world_leader_votes"]
                );
            }
        }
        println!("{arm}: {}", played.status);
    }
    panic!("watched");
}
