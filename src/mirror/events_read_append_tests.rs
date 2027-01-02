//! `read_events` grows the kept log in place when no caller holds it, and
//! everything derived from the kept text (line hits, turn and combat hints, the
//! generation, the kept tile prefix) must answer exactly as a fresh read would.
use super::*;
use std::io::Write;
use std::rc::Rc;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("civvis-events-append-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("events.jsonl")
}

fn forget() {
    EVENTS_READ.with(|cell| *cell.borrow_mut() = None);
    SNAPSHOT_PREFIX.with(|cell| *cell.borrow_mut() = None);
}

fn append(path: &std::path::Path, text: &str) {
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

/// The file through its last newline: what a read on the append path answers.
fn through_last_newline(path: &std::path::Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    let keep = text.rfind('\n').map_or(0, |i| i + 1);
    text[..keep].to_string()
}

/// Line `i` of a log carrying every kind the kept readers scan: state turns,
/// tile chunks, combat (with a CRLF ending and a multibyte label), noise.
fn line(i: usize) -> String {
    let turn = i / 5;
    match i % 5 {
        0 => format!(r#"{{"kind": "state", "turn": {turn}, "frame": {}}}"#, i % 3),
        1 => format!(
            r#"{{"kind": "tiles", "turn": {turn}, "frame": 0, "delta": {}, "width": 8, "height": 8, "plots": [{{"x": {}, "y": 1, "t": "TERRAIN_GRASS"}}]}}"#,
            i % 2 == 1,
            i % 8
        ),
        2 => format!("{{\"kind\":\"combat\",\"turn\":{turn},\"label\":\"α{i}\"}}\r"),
        3 => format!(r#"{{"kind":"await","polls":{i}}}"#),
        _ => format!(r#"{{"kind":"host_move","turn":{turn},"unit":{i}}}"#),
    }
}

fn lines(range: std::ops::Range<usize>) -> String {
    range.map(|i| line(i) + "\n").collect()
}

/// The kept text's address, and how many handles to it exist.
fn kept_text() -> (*const u8, usize) {
    EVENTS_READ.with(|cell| {
        let slot = cell.borrow();
        let text = &slot.as_ref().expect("a kept log").text;
        (text.as_ptr(), Rc::strong_count(text))
    })
}

/// Every reader derived from `raw` answers as it would on a copy nobody kept.
fn check_derived(raw: &str) {
    let copy = raw.to_owned();
    for needle in ["\"state\"", "\"tiles\"", "combat", "\"kind\"", "α", ""] {
        let mut fresh = Vec::new();
        line_hits(&copy, 0, needle, &mut fresh);
        assert_eq!(line_ranges_containing(raw, needle), fresh, "{needle:?}");
        let want: Vec<&str> = raw.lines().filter(|l| l.contains(needle)).collect();
        let got: Vec<&str> = lines_containing(raw, needle).collect();
        assert_eq!(got, want, "{needle:?}");
    }
    let mut every = Vec::new();
    line_hits(&copy, 0, "", &mut every);
    for range in every {
        let text = &raw[range.0..range.1];
        for turn in [None, Some(0), Some(3), Some(7), Some(12)] {
            assert_eq!(
                state_line_can_match_turn_in_log(raw, range, turn),
                state_line_can_match_turn(text, turn),
                "{text:?} turn {turn:?}"
            );
        }
        assert_eq!(
            combat_line_may_match_in_log(raw, range),
            json_may_have_value(text, "\"kind\"", "\"combat\""),
            "{text:?}"
        );
    }
}

#[test]
fn a_log_grown_in_place_reads_like_a_fresh_read() {
    forget();
    let path = scratch("in-place");
    std::fs::write(&path, lines(0..40)).unwrap();
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, through_last_newline(&path));
    let generation = events_generation(&path, &raw).expect("the kept log");
    check_derived(&raw);
    drop(raw);
    let mut next = 40;
    let mut unfinished: Option<usize> = None;
    for step in 0..24 {
        // Room on the kept text, so an append in place cannot move it. Only
        // the cache may hold it between frames.
        EVENTS_READ.with(|cell| {
            let mut slot = cell.borrow_mut();
            let read = slot.as_mut().unwrap();
            Rc::get_mut(&mut read.text)
                .expect("no handle to the kept text outlives its reader")
                .reserve(4096);
        });
        let (before, _) = kept_text();
        let count = 1 + step % 3;
        let mut grown = String::new();
        if let Some(index) = unfinished.take() {
            // ...which this step finishes.
            grown = line(index)[7..].to_string() + "\n";
        }
        grown += &lines(next..next + count);
        next += count;
        if step % 4 == 1 {
            // A line still being written: kept out until its newline lands.
            grown.push_str(&line(next)[..7]);
            unfinished = Some(next);
            next += 1;
        }
        append(&path, &grown);
        let raw = read_events(&path).unwrap();
        assert_eq!(*raw, through_last_newline(&path), "step {step}");
        assert_eq!(
            raw.as_ptr(),
            before,
            "step {step}: the append copied the log"
        );
        assert_eq!(
            events_generation(&path, &raw),
            Some(generation),
            "step {step}: growth must keep what was derived from the old text"
        );
        check_derived(&raw);
        drop(raw);
        assert_eq!(kept_text().1, 1, "step {step}");
    }
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn an_older_text_held_across_an_append_is_left_as_it_was() {
    forget();
    let path = scratch("held");
    let first = lines(0..12);
    std::fs::write(&path, &first).unwrap();
    let old = read_events(&path).unwrap();
    check_derived(&old);
    let generation = events_generation(&path, &old).unwrap();
    append(&path, &lines(12..20));
    let new = read_events(&path).unwrap();
    assert_eq!(*old, first, "a held text never changes under its reader");
    assert_eq!(*new, first.clone() + &lines(12..20));
    assert!(!Rc::ptr_eq(&old, &new));
    assert_eq!(events_generation(&path, &new), Some(generation));
    assert_eq!(events_generation(&path, &old), None);
    check_derived(&old);
    check_derived(&new);
    // Still held two appends on, beside a second held handle.
    append(&path, &lines(20..23));
    let newer = read_events(&path).unwrap();
    assert_eq!(*old, first);
    assert_eq!(*new, first.clone() + &lines(12..20));
    assert_eq!(*newer, first.clone() + &lines(12..23));
    check_derived(&newer);
    check_derived(&old);
    drop((old, new, newer));
    // Released: the next append goes onto the kept text again.
    append(&path, &lines(23..30));
    let last = read_events(&path).unwrap();
    assert_eq!(*last, lines(0..30));
    assert_eq!(events_generation(&path, &last), Some(generation));
    check_derived(&last);
    drop(last);
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_board_rewritten_with_the_same_length_and_suffix_replaces_its_frame() {
    forget();
    let path = scratch("same-tail");
    let padding = "x".repeat(12_000);
    for ending in ["", "\n", "\r\n"] {
        let board = |frame, gold| {
            format!(
                r#"{{"kind":"state","turn":168,"frame":{frame},"gold":{gold},"padding":"{padding}"}}{ending}"#
            )
        };
        let previous = board(1, 102);
        let current = board(2, 107);
        assert_eq!(previous.len(), current.len());
        std::fs::write(&path, previous.as_bytes()).unwrap();
        let old = read_events(&path).unwrap();
        let generation = events_generation(&path, &old).unwrap();
        let first = state_from_events(&path, Some(168)).unwrap();
        assert_eq!((first.frame, first.gold), (1, 102));
        std::fs::write(&path, current.as_bytes()).unwrap();
        let next = state_from_events(&path, Some(168)).unwrap();
        assert_eq!((next.frame, next.gold), (2, 107), "ending {ending:?}");
        let raw = read_events(&path).unwrap();
        assert_eq!(*old, previous);
        assert_eq!(*raw, current);
        assert_ne!(events_generation(&path, &raw), Some(generation));
    }
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[cfg(unix)]
#[test]
fn a_new_file_can_share_the_old_tail_even_when_the_log_grows() {
    forget();
    let path = scratch("new-inode");
    let next = path.with_extension("next");
    let text = lines(0..200);
    let revised = text.replacen(r#""turn": 0"#, r#""turn": 9"#, 1);
    assert_ne!(text, revised);
    assert_eq!(text.len(), revised.len());
    for added in ["", &lines(200..207)] {
        std::fs::write(&path, &text).unwrap();
        let old = read_events(&path).unwrap();
        let generation = events_generation(&path, &old).unwrap();
        check_derived(&old);
        let replacement = revised.clone() + added;
        std::fs::write(&next, &replacement).unwrap();
        std::fs::rename(&next, &path).unwrap();
        let raw = read_events(&path).unwrap();
        assert!(raw.starts_with(&revised));
        assert_eq!(*raw, replacement);
        assert_ne!(events_generation(&path, &raw), Some(generation));
        assert_eq!(*old, text);
        check_derived(&raw);
        forget();
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_change_in_write_time_invalidates_a_same_size_prefix() {
    forget();
    let path = scratch("changed-time");
    let text = lines(0..200);
    let revised = text.replacen(r#""turn": 0"#, r#""turn": 9"#, 1);
    std::fs::write(&path, &text).unwrap();
    let old = read_events(&path).unwrap();
    let generation = events_generation(&path, &old).unwrap();
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(revised.as_bytes()).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    drop(file);
    let raw = read_events(&path).unwrap();
    assert!(raw.starts_with(&revised));
    assert_ne!(events_generation(&path, &raw), Some(generation));
    check_derived(&raw);
    assert_eq!(*old, text);
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_rewritten_log_is_read_afresh() {
    forget();
    let path = scratch("rewrite");
    let log = lines(0..30);
    std::fs::write(&path, &log).unwrap();
    let old = read_events(&path).unwrap();
    check_derived(&old);
    let mut generation = events_generation(&path, &old).unwrap();
    // Longer, but the bytes the cache holds changed near their end (the part
    // the append path re-reads): not an append.
    let rewritten = log.replace("\"polls\":28", "\"polls\":82") + &lines(30..34);
    assert_eq!(&rewritten[..20], &log[..20]);
    std::fs::write(&path, &rewritten).unwrap();
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, rewritten);
    assert_eq!(*old, log, "a held text survives a rewrite unchanged");
    let now = events_generation(&path, &raw).unwrap();
    assert_ne!(now, generation, "a rewrite drops what was derived");
    generation = now;
    check_derived(&raw);
    drop((old, raw));
    // Same length, other bytes.
    let same_length = rewritten.replace("\"polls\":82", "\"polls\":83");
    std::fs::write(&path, &same_length).unwrap();
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, same_length);
    assert_ne!(events_generation(&path, &raw), Some(generation));
    check_derived(&raw);
    drop(raw);
    // Shrunk.
    std::fs::write(&path, lines(0..6)).unwrap();
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, lines(0..6));
    check_derived(&raw);
    drop(raw);
    // A log read whole while its last line had no newline yet: what follows
    // finishes that line, so the kept text is no prefix of the next one.
    let partial = lines(0..6) + &line(6)[..9];
    std::fs::write(&path, &partial).unwrap();
    forget();
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, partial, "a whole read keeps the unfinished line");
    check_derived(&raw);
    drop(raw);
    append(&path, &(line(6)[9..].to_string() + "\n" + &lines(7..9)));
    let raw = read_events(&path).unwrap();
    assert_eq!(*raw, lines(0..9));
    check_derived(&raw);
    drop(raw);
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn the_kept_tile_prefix_advances_with_an_in_place_log() {
    forget();
    let path = scratch("prefix");
    let covered = || SNAPSHOT_PREFIX.with(|cell| cell.borrow().as_ref().map(|kept| kept.covered));
    std::fs::write(&path, lines(0..20)).unwrap();
    let warm = format!("{:?}", snapshot_from_events_at(&path, Some(3)).unwrap());
    let first = covered().expect("a kept prefix");
    // Asked again with nothing new: the same answer, the same prefix.
    let again = format!("{:?}", snapshot_from_events_at(&path, Some(3)).unwrap());
    assert_eq!(again, warm);
    assert_eq!(covered(), Some(first));
    append(&path, &lines(20..40));
    let grown = format!("{:?}", snapshot_from_events_at(&path, Some(7)).unwrap());
    let second = covered().expect("a kept prefix");
    assert!(
        second > first,
        "the grown log's tiles are kept: {first} -> {second}"
    );
    forget();
    let cold = format!("{:?}", snapshot_from_events_at(&path, Some(7)).unwrap());
    assert_eq!(grown, cold);
    forget();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
