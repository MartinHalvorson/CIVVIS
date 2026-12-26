//! Compare the Workshop's indexed receipt rows with a sequential host reader.

use super::{indexed_events, BarterShortLedger};
use std::path::Path;

#[derive(Default)]
struct Reader {
    offset: u64,
    rows: Vec<Vec<u8>>,
}

impl Reader {
    fn refresh(&mut self, file: &Path) -> bool {
        indexed_events(
            self,
            file,
            &["_refused", "unit_lost"],
            |r| &mut r.offset,
            |r, line| r.rows.push(line.to_vec()),
        )
    }
}

#[test]
fn keep_original_bytes_order_and_cursor_across_compaction() {
    let file = std::env::temp_dir().join(format!("civvis-index-{}.jsonl", std::process::id()));
    let first = "é unit_lost\r\n";
    let full = "{\"kind\":\"state\",\"turn\":5,\"cities\":[]}\n";
    let next = "order_refused (unit_lost)\n";
    let prefix = [first, full].concat();
    std::fs::write(&file, &prefix).unwrap();
    let mut reader = Reader::default();
    assert!(reader.refresh(&file));
    assert_eq!(reader.offset, prefix.len() as u64);
    assert_eq!(reader.rows, [first.as_bytes()]);

    let appended = [prefix.as_str(), next, "irrelevant\n"].concat();
    std::fs::write(&file, &appended).unwrap();
    assert!(reader.refresh(&file));
    assert!(reader.refresh(&file));
    assert_eq!(reader.offset, appended.len() as u64);
    assert_eq!(reader.rows, [first.as_bytes(), next.as_bytes()]);

    // Retirement shortens the already consumed prefix. The session shifts
    // this reader's cursor by precisely the removed bytes.
    let more = "war_refused\r\n";
    let compact = appended.replace(full, "{}\n");
    reader.offset -= (appended.len() - compact.len()) as u64;
    std::fs::write(&file, format!("{compact}{more}")).unwrap();
    assert!(reader.refresh(&file));
    assert_eq!(reader.offset, (compact.len() + more.len()) as u64);
    assert_eq!(
        reader.rows,
        [first.as_bytes(), next.as_bytes(), more.as_bytes()]
    );

    // An invalid boundary, truncated file, or partial final line must leave
    // *all* the work to the ordinary stream reader.
    for cursor in [1, 3, u64::MAX] {
        reader.offset = cursor;
        assert!(!reader.refresh(&file));
        assert_eq!(reader.offset, cursor);
    }
    std::fs::write(&file, "unit_lost\npartial_refused").unwrap();
    reader.offset = 0;
    assert!(!reader.refresh(&file));
    assert_eq!(reader.offset, 0);
    assert_eq!(reader.rows.len(), 3);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn the_two_marker_barter_ledger_agrees_with_the_native_stream() {
    let file = std::env::temp_dir().join(format!("civvis-index-deal-{}.jsonl", std::process::id()));
    let lines = concat!(
        "{\"kind\":\"deal_offer\",\"turn\":13,\"target\":1,\"reason\":\"barter_short\",\"verb\":\"LUXURY_ANY;SALT\"}\r\n",
        "{\"kind\":\"state\",\"turn\":13,\"gold\":120}\n",
        "{\"kind\":\"order_failed\",\"order_kind\":\"buy\",\"turn\":13,\"subject\":1,\"verb\":\"LUXURY_ANY;SALT\"}\n",
        "malformed barter_short\n",
        "{\"kind\": \"deal_offer\", \"turn\": 14, \"target\": 2, \"reason\": \"barter_short\"}\n",
    );
    std::fs::write(&file, lines).unwrap();
    let mut stream = BarterShortLedger::default();
    stream.refresh(&file);
    let mut indexed = BarterShortLedger::default();
    assert!(indexed_events(
        &mut indexed,
        &file,
        &["barter_short", "LUXURY_ANY;"],
        |r| &mut r.offset,
        BarterShortLedger::read
    ));
    assert_eq!(indexed.shorts, [(13, 1), (14, 2)]);
    assert_eq!(indexed.shorts, stream.shorts);
    assert_eq!(indexed.offered, stream.offered);
    assert_eq!(indexed.offset, stream.offset);
    std::fs::remove_file(file).unwrap();
}
