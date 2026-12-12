//! Replay one original draw without producing a second batch of evidence.
use super::{present, text, Header, Row};
use serde::Serialize;
use std::io::Write;

/// The index on a row is zero-based and local to one worker. A typo here
/// would silently select a different map or draw.
pub(super) fn index(args: &[String], games: usize) -> Result<usize, String> {
    for flag in ["--analyze", "--list", "--append", "--json"] {
        if present(args, flag) {
            return Err(format!("--replay-game cannot be used with {flag}"));
        }
    }
    for flag in ["--replay-game", "--games", "--start-seed", "--out"] {
        if args.iter().filter(|a| *a == flag).count() > 1 {
            return Err(format!("provide a single {flag} for a replay"));
        }
        if present(args, flag)
            && text(args, flag).is_none_or(|s| s.is_empty() || s.starts_with("--"))
        {
            return Err(format!("{flag} needs a value"));
        }
    }
    for flag in ["--games", "--start-seed"] {
        if let Some(value) = text(args, flag) {
            let value = value
                .parse::<i64>()
                .map_err(|_| format!("invalid {flag}"))?;
            if value < 0 || (flag == "--games" && value == 0) {
                return Err(format!("invalid {flag}"));
            }
        }
    }
    let game = text(args, "--replay-game")
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or("--replay-game needs a zero-based game index")?;
    if game >= games {
        return Err(format!(
            "game {game} outside this batch of {games} games (first index 0)"
        ));
    }
    Ok(game)
}

/// A single JSON document. A replay is selected for investigation and
/// must never count as another observation in a screen or its analysis.
#[derive(Serialize)]
struct Replay<'a> {
    kind: &'static str,
    game: usize,
    seed: u64,
    batch_games: usize,
    header: &'a Header,
    rows: &'a [Row],
}

pub(super) fn write(
    out: impl Write,
    header: &Header,
    games: usize,
    game: usize,
    rows: &[Row],
) -> serde_json::Result<()> {
    serde_json::to_writer(
        out,
        &Replay {
            kind: "gene_screen_replay",
            game,
            seed: header.start_seed + game as u64,
            batch_games: games,
            header,
            rows,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_uses_the_worker_index_and_never_appends_to_a_screen() {
        let parse = |line: &str| {
            let args: Vec<_> = line.split_whitespace().map(str::to_string).collect();
            assert!(super::super::unknown_flags(&args).is_empty());
            index(&args, 625)
        };
        assert_eq!(parse("--replay-game 0").unwrap(), 0);
        assert_eq!(
            parse("--replay-game 624 --games 625 --start-seed 17").unwrap(),
            624
        );
        for bad in [
            "--replay-game",
            "--replay-game invalid",
            "--replay-game -1",
            "--replay-game 625",
            "--replay-game 1 --replay-game 0",
            "--replay-game 1 --append",
            "--replay-game 1 --analyze rows.jsonl",
            "--replay-game 1 --list",
            "--replay-game 1 --json summary.json",
            "--replay-game 1 --start-seed broken",
            "--replay-game 1 --games 0",
            "--replay-game 1 --out",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
