use super::*;

fn mixed() -> Counters {
    let mut counters = Counters::default();
    *counters.entry("goody_huts_claimed".into()).or_insert(0) += 2;
    counters.insert("great_work:writing".into(), 1);
    *counters.entry("commit:made".into()).or_insert(0) += 3;
    counters.insert("raid_wars".into(), 1);
    counters
}

#[test]
fn the_rules_tallies_and_the_agents_notes_live_apart() {
    let counters = mixed();
    assert_eq!(
        counters
            .rules()
            .keys()
            .map(|key| &**key)
            .collect::<Vec<_>>(),
        ["goody_huts_claimed", "great_work:writing"]
    );
    assert_eq!(
        counters
            .notes()
            .keys()
            .map(|key| &**key)
            .collect::<Vec<_>>(),
        ["commit:made", "raid_wars"]
    );
    // One map to every caller.
    assert_eq!(counters["goody_huts_claimed"], 2);
    assert_eq!(counters.get("commit:made"), Some(&3));
    assert!(counters.contains_key("raid_wars"));
    assert_eq!(counters.len(), 4);
    let keys: Vec<&str> = counters.iter().map(|(key, _)| key).collect();
    assert_eq!(
        keys,
        [
            "commit:made",
            "goody_huts_claimed",
            "great_work:writing",
            "raid_wars"
        ]
    );
}

#[test]
fn a_save_writes_one_map_and_reads_it_back_apart() {
    let counters = mixed();
    let text = serde_json::to_string(&counters).unwrap();
    assert_eq!(
        text,
        r#"{"commit:made":3,"goody_huts_claimed":2,"great_work:writing":1,"raid_wars":1}"#
    );
    let back: Counters = serde_json::from_str(&text).unwrap();
    assert_eq!(back, counters);
    assert_eq!(back.notes().len(), 2);
}

#[test]
fn a_fork_shares_the_agents_notes_until_it_writes_one() {
    let counters = mixed();
    let mut fork = counters.clone();
    assert!(Arc::ptr_eq(&counters.notes, &fork.notes));
    *fork.entry("goody_huts_claimed".into()).or_insert(0) += 1;
    assert!(Arc::ptr_eq(&counters.notes, &fork.notes));
    *fork.entry("commit:made".into()).or_insert(0) += 1;
    assert!(!Arc::ptr_eq(&counters.notes, &fork.notes));
    assert_eq!(counters["commit:made"], 3);
    assert_eq!(fork["commit:made"], 4);
}

#[test]
fn a_board_adopts_the_notes_its_view_wrote_and_keeps_its_own_tallies() {
    let board = mixed();
    let mut view = board.clone();
    let mut adopted = board.clone();
    // A plan that wrote no note leaves nothing to adopt.
    assert!(!adopted.adopt_notes(&view));
    *view.entry("raid_wars".into()).or_insert(0) += 1;
    *view.entry("goody_huts_claimed".into()).or_insert(0) += 5;
    assert!(adopted.adopt_notes(&view));
    assert_eq!(adopted["raid_wars"], 2);
    assert_eq!(adopted["commit:made"], 3);
    // The world's tallies are the board's: a view's guess at them is not.
    assert_eq!(adopted["goody_huts_claimed"], 2);
    assert!(Arc::ptr_eq(&adopted.notes, &view.notes));
    assert!(!adopted.adopt_notes(&view));
}

#[test]
fn rule_tallies_are_not_mistaken_for_notes() {
    for key in [
        "kills",
        "inquisition",
        "warrior",
        "diplomatic_favor",
        "great_work:relic",
        "historic_moment_awards:first_unique_unit",
        "project_effect:nuclear_devices",
        "purchased:rock_band",
        "strongest_unit_built",
    ] {
        assert!(!is_agent_note(key), "{key} is a rules tally");
    }
}

/// Every tally the stock agents write is a note. A production seat writes
/// them on its planning view, and the board adopts only the notes
/// (`Counters::adopt_notes`); a key on the rules side was dropped with the
/// view, so its census column read 0 in every self-play row
/// (`siege-promotions:walls`, `edge_raid_wars`, `seen_pad_posts` and eight
/// more until 2026-12-12). This reads every `counters.entry("…")` and
/// `counters.insert("…")` in the agents' code (tests excluded) and fails on a
/// key `is_agent_note` does not claim. `ALLOWED` names writes that are rules
/// tallies on a board the agent simulates, never its own notes.
#[test]
fn every_tally_the_agents_write_is_a_note() {
    const ALLOWED: [&str; 2] = [
        // `victory_conversion.rs`: a Great Work housed on a hypothetical board.
        "great_work:",
        // `assault_forecast/calibration.rs`: a scenario board's rules tally.
        "strongest_unit_built",
    ];
    fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "tests") {
                    walk(&path, files);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && !path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains("tests")
            {
                files.push(path);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut keys = 0;
    let mut strays = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let text = text
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .unwrap_or_default();
        let mut rest = text;
        while let Some(at) = rest.find("counters") {
            rest = &rest[at + "counters".len()..];
            let call = rest.trim_start();
            let Some(call) = call
                .strip_prefix(".entry(")
                .or_else(|| call.strip_prefix(".insert("))
            else {
                continue;
            };
            let call = call.trim_start();
            let call = call.strip_prefix("format!(").unwrap_or(call);
            let Some(call) = call.strip_prefix('"') else {
                continue;
            };
            let key = &call[..call.find('"').unwrap_or(0)];
            let key = key.split('{').next().unwrap_or_default();
            keys += 1;
            if !is_agent_note(key) && !is_agent_note(&format!("{key}x")) && !ALLOWED.contains(&key)
            {
                strays.push(format!("{}: {key}", path.display()));
            }
        }
    }
    assert!(keys > 40, "the scan found only {keys} written keys");
    assert!(
        strays.is_empty(),
        "agent tallies on the rules side, lost with the planning view; \
         add them to `is_agent_note`:\n{}",
        strays.join("\n")
    );
}
