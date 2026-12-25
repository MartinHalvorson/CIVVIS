//! Replay one original draw without producing a second batch of evidence.
use super::gene_draw::GeneDraw;
use super::options::Run;
use super::{pinned_seats, present, rival_offset, text, Header, Profile, Row};
use civvis::ai::player::SeatPlan;
use civvis::game::VictoryConditions;
use serde::Serialize;
use std::io::Write;

#[path = "replay/family.rs"]
mod family;
pub(super) use family::Family;

const FLAGS: [&str; 4] = [
    "--replay-game",
    "--replay-flip",
    "--replay-target",
    "--replay-family",
];

/// Whether the command line asks for a replay instead of a batch.
pub(super) fn asked(args: &[String]) -> bool {
    FLAGS.iter().any(|flag| present(args, flag))
}

/// The index on a row is zero-based and local to one worker. A typo here
/// would silently select a different map or draw.
pub(super) fn index(args: &[String], games: usize) -> Result<usize, String> {
    let changes = ["--replay-flip", "--replay-target", "--replay-family"];
    if changes.iter().filter(|flag| present(args, flag)).count() > 1 {
        return Err(
            "choose only one replay change: --replay-flip, --replay-target or --replay-family"
                .into(),
        );
    }
    for flag in ["--analyze", "--list", "--append", "--json", "--slice"] {
        if present(args, flag) {
            return Err(format!("--replay-game cannot be used with {flag}"));
        }
    }
    for flag in FLAGS
        .into_iter()
        .chain(["--games", "--start-seed", "--out"])
    {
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

/// The game to play again, and at most one change to it: [`index`] refuses a
/// second.
pub(super) struct Request {
    pub(super) game: usize,
    pub(super) edit: Option<Edit>,
    pub(super) target: Option<Target>,
}

/// A change to one measured seat's genome.
pub(super) enum Edit {
    Flip(Flip),
    Family(Family),
}

impl Edit {
    pub(super) fn apply(self, genomes: &mut [Vec<bool>]) -> Change {
        match self {
            Edit::Flip(flip) => flip.apply(genomes),
            Edit::Family(family) => family.apply(genomes),
        }
    }
}

impl Request {
    /// The request for game `game`, checked against the seats the batch
    /// measures in it: the field and the rivals rotate with the game's index.
    pub(super) fn from_args(
        args: &[String],
        game: usize,
        run: &Run,
        profile: &Profile,
        draw: &GeneDraw,
    ) -> Result<Request, String> {
        let players = profile.players;
        let pinned = pinned_seats(players, game, &profile.field);
        let measured = |seat: usize| {
            seat < players
                && pinned[seat].is_none()
                && !(profile.rivals
                    && rival_offset(players, game, profile.rival_chairs, seat).is_some())
        };
        let edit = if let Some(value) = text(args, "--replay-flip") {
            let flip = Flip::parse(&value, &draw.tags, &draw.families, measured)?;
            Some(Edit::Flip(flip))
        } else if let Some(value) = text(args, "--replay-family") {
            let family = Family::parse(&value, &draw.tags, &draw.families, measured)?;
            Some(Edit::Family(family))
        } else {
            None
        };
        let target = text(args, "--replay-target")
            .map(|value| {
                let seed = run.seed(game);
                let victories = profile.victories;
                let enabled = profile
                    .victory_mask
                    .as_ref()
                    .map_or(victories, |mask| mask.apply(seed, victories));
                Target::parse(&value, seed, &profile.target_mix, enabled, measured)
            })
            .transpose()?;
        Ok(Request { game, edit, target })
    }

    /// Where the replay is written when `--out` does not say.
    pub(super) fn default_path(&self, start_seed: u64) -> String {
        let change = match (&self.edit, &self.target) {
            (Some(Edit::Flip(_)), _) => "-flip",
            (Some(Edit::Family(_)), _) => "-family",
            (None, Some(_)) => "-target",
            (None, None) => "",
        };
        format!("gene_screen-replay-{start_seed}-{}{change}.json", self.game)
    }
}

/// A column in the original draw. Changing the draw probabilities instead
/// would move the random stream and could change the other five seats.
pub(super) struct Flip {
    seat: usize,
    column: usize,
    tag: String,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Change {
    Flip {
        seat: usize,
        tag: String,
        before: bool,
        after: bool,
    },
    Family {
        seat: usize,
        tag: String,
        enabled: bool,
        members: Vec<String>,
        before: Option<String>,
        after: Option<String>,
    },
}

impl Flip {
    pub(super) fn parse(
        value: &str,
        tags: &[String],
        families: &[Vec<usize>],
        measured: impl FnOnce(usize) -> bool,
    ) -> Result<Self, String> {
        let usage = "--replay-flip needs SEAT:TAG with a zero-based seat";
        let (seat, tag) = value.split_once(':').ok_or(usage)?;
        let seat = seat.parse::<usize>().map_err(|_| usage)?;
        if !measured(seat) {
            return Err(format!(
                "--replay-flip seat {seat} is not a measured seat in this game"
            ));
        }
        let column = tags
            .iter()
            .position(|t| t == tag)
            .ok_or_else(|| format!("--replay-flip unknown gene {tag:?}"))?;
        // Versions are one categorical choice. A single bit cannot safely
        // switch versions without also checking or changing its siblings.
        if families.iter().any(|family| family.contains(&column)) {
            return Err(format!(
                "--replay-flip requires a gene outside a version family, got {tag:?}"
            ));
        }
        Ok(Self {
            seat,
            column,
            tag: tag.to_owned(),
        })
    }

    pub(super) fn apply(self, genomes: &mut [Vec<bool>]) -> Change {
        let bit = &mut genomes[self.seat][self.column];
        let before = *bit;
        *bit = !before;
        Change::Flip {
            seat: self.seat,
            tag: self.tag,
            before,
            after: *bit,
        }
    }
}

/// Override one request after sampling. Replacing the target mix instead
/// can also change the batch's genome probabilities.
#[derive(Serialize)]
pub(super) struct Target {
    seat: usize,
    #[serde(serialize_with = "write_lane")]
    before: SeatPlan,
    #[serde(serialize_with = "write_lane")]
    after: SeatPlan,
}

fn write_lane<S: serde::Serializer>(lane: &SeatPlan, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(lane.as_str())
}

impl Target {
    pub(super) fn parse(
        value: &str,
        seed: u64,
        mix: &[SeatPlan],
        enabled: VictoryConditions,
        measured: impl FnOnce(usize) -> bool,
    ) -> Result<Self, String> {
        let usage = "--replay-target needs SEAT:LANE with a zero-based seat";
        let (seat, lane) = value.split_once(':').ok_or(usage)?;
        let seat = seat.parse::<usize>().map_err(|_| usage)?;
        if !measured(seat) {
            return Err(format!(
                "--replay-target seat {seat} is not a measured seat in this game"
            ));
        }
        let after = lane.parse::<SeatPlan>()?;
        if let SeatPlan::Lane(target) = after {
            if !enabled.is_enabled(target.as_str()) {
                return Err(format!("--replay-target {lane} is disabled in this game"));
            }
        }
        Ok(Self {
            seat,
            before: civvis::ai::player::target_for(seed, seat, mix),
            after,
        })
    }
}

pub(super) fn target_for(
    seed: u64,
    seat: usize,
    mix: &[SeatPlan],
    change: Option<&Target>,
) -> SeatPlan {
    match change {
        Some(target) if target.seat == seat => target.after,
        _ => civvis::ai::player::target_for(seed, seat, mix),
    }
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
    #[serde(flatten)]
    change: Option<Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<&'a Target>,
}

pub(super) fn write(
    out: impl Write,
    header: &Header,
    games: usize,
    game: usize,
    rows: &[Row],
    change: Option<Change>,
    target: Option<&Target>,
) -> serde_json::Result<()> {
    serde_json::to_writer(
        out,
        &Replay {
            kind: match (&change, target) {
                (Some(Change::Flip { .. }), None) => "gene_screen_replay_flip",
                (Some(Change::Family { .. }), None) => "gene_screen_replay_family",
                (None, Some(_)) => "gene_screen_replay_target",
                (None, None) => "gene_screen_replay",
                (Some(_), Some(_)) => unreachable!("replay changes are mutually exclusive"),
            },
            game,
            seed: header.start_seed + game as u64,
            batch_games: games,
            header,
            rows,
            change,
            target,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::ai::VictoryTarget;

    #[test]
    fn replay_uses_the_worker_index_and_never_appends_to_a_screen() {
        let parse = |line: &str| {
            let args: Vec<_> = line.split_whitespace().map(str::to_string).collect();
            assert!(super::super::flags::unknown(&args).is_empty());
            index(&args, 625)
        };
        assert_eq!(parse("--replay-game 0").unwrap(), 0);
        assert_eq!(
            parse("--replay-game 2 --replay-family 1:tag=on").unwrap(),
            2
        );
        assert_eq!(
            parse("--replay-game 624 --games 625 --start-seed 17").unwrap(),
            624
        );
        for bad in [
            "--replay-family 1:tag=on",
            "--replay-game 1 --replay-family",
            "--replay-game 1 --replay-family 1:a=on --replay-family 1:a=off",
            "--replay-game 1 --replay-family 1:a=on --replay-flip 2:tag",
            "--replay-game 1 --replay-family 1:a=on --replay-target 1:civvis",
            "--replay-flip 1:tag",
            "--replay-target 1:science",
            "--replay-game 0 --replay-target",
            "--replay-game 0 --replay-target 2:science --replay-target 2:civvis",
            "--replay-game 0 --replay-flip 1:tag --replay-target 2:culture",
            "--replay-game 0 --replay-flip",
            "--replay-game 0 --replay-flip 1:tag --replay-flip 0:tag",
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

    #[test]
    fn replay_target_changes_only_the_measured_chair_and_respects_the_game_mask() {
        let original = SeatPlan::Lane(VictoryTarget::Science);
        let mix = [original];
        let mask = super::super::VictoryMask::parse("cycle:none,diplomatic").unwrap();
        let enabled = mask.apply(1, VictoryConditions::default());
        assert!(!enabled.diplomatic);
        let parse = |value: &str| Target::parse(value, 1, &mix, enabled, |seat| seat == 2);
        for bad in [
            "1:culture",
            "2",
            "2:",
            "7:score",
            "-2:score",
            "2:civvis,culture",
            "2:unknown",
            "2:diplomacy",
            "2:diplomatic",
            "2:science:culture",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for (lane, expected) in [
            ("civvis", SeatPlan::Open),
            ("religion", SeatPlan::Lane(VictoryTarget::Religion)),
            ("production", SeatPlan::Production),
            ("science", original),
        ] {
            let change = parse(&format!("2:{lane}")).unwrap();
            assert_eq!(change.before, original);
            for seat in 0..6 {
                assert_eq!(target_for(1, seat, &mix, None), original);
                assert_eq!(
                    target_for(1, seat, &mix, Some(&change)),
                    if seat == 2 { expected } else { original },
                );
            }
        }
    }

    #[test]
    fn the_flip_requires_one_measured_seat_and_an_independent_gene() {
        let tags = ["grain", "fruit", "fruit-2"].map(str::to_owned);
        let families = super::super::families_of(&tags);
        let parse = |value| Flip::parse(value, &tags, &families, |seat| seat == 1);
        assert!(parse("1:grain").is_ok());
        for bad in [
            "grain",
            "1",
            "1:",
            ":grain",
            "-1:grain",
            "0:grain",
            "1:missing",
            "1:grain:fruit",
            "1:fruit",
            "1:fruit-2",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
