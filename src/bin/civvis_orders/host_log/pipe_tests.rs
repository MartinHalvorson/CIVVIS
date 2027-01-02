//! Read the same movement refusals from a live journal and an ordered replay.

use crate::closed_ground::Ledger;
use civvis::mirror::{input_capture::InputCapture, read_events};
use std::fs;
use std::path::Path;

// Keep both ends open so a regression fails on the ledger contents instead
// of hanging in open(2). The pipe itself cannot be sought.
fn pipe(path: &Path) -> fs::File {
    assert!(std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap()
        .success());
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

#[test]
fn a_replay_ledger_sees_only_the_last_captured_read_of_this_request() {
    let dir = std::env::temp_dir().join(format!("ledger-pipe-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("events.jsonl");
    let capture = InputCapture::create(&dir.join("capture"), &path).unwrap();
    let request = capture.begin().unwrap();
    let first = "{\"kind\":\"war_refused\",\"verb\":\"MOVE_TO\",\"turn\":8,\"x\":4,\"y\":1}\r\n";
    let second = first.replace('8', "9");
    fs::write(&path, first).unwrap();
    read_events(&path).unwrap();
    fs::write(&path, format!("{first}{second}")).unwrap();
    // A live file still supplies new rows after the last captured read.
    let mut live = Ledger::default();
    live.refresh(&path);
    assert_eq!(live.refused[&(4, 1)].len(), 2);
    read_events(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let _pipe = pipe(&path);
    let mut replay = Ledger::default();
    replay.refresh(&path);
    replay.refresh(&path);
    assert_eq!(replay.offset, live.offset);
    assert_eq!(replay.refused, live.refused);
    let other = dir.join("other");
    let _other = pipe(&other);
    let mut unrelated = Ledger::default();
    unrelated.refresh(&other);
    assert_eq!(unrelated.offset, 0);
    let evidence = request.finish();
    assert_eq!(evidence["complete"], true);
    assert_eq!(
        evidence["reads"],
        serde_json::json!([{"snapshot_id":0,"count":1},{"snapshot_id":1,"count":1}])
    );

    let request = capture.begin().unwrap();
    let mut next = Ledger::default();
    next.refresh(&path);
    assert_eq!(next.offset, 0);
    fs::remove_file(&path).unwrap();
    fs::write(&path, first).unwrap();
    read_events(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert!(read_events(&path).is_err());
    let _again = pipe(&path);
    next.refresh(&path);
    assert_eq!(next.offset, 0);
    assert!(request.finish()["reads"][1]["error"].is_string());
    fs::remove_dir_all(dir).unwrap();
}
