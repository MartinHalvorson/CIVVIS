//! The combat preview audit: the strengths the host gave both sides of a blow,
//! beside the ones the engine gives them on the same board.
//!
//! The mod answers a `preview` order with `CombatManager.SimulateAttackInto`'s
//! reading: both totals, and the text of every modifier in them. It follows the
//! `state` it was asked on, before any order of that frame, so the board
//! rebuilt from that state is the one the host read. `--audit-previews` prints
//! one JSON line a blow and then a summary line.
//!
//! The host prints whole strengths and strikes with the fractions behind them,
//! so ours are rounded to be compared. Where both agree the damage it names is
//! compared too (`blows`): the middle of its roll, 30, at those strengths.
//!
//! No `preview` is asked of a city. The mod writes the host's reading beside
//! each blow it does strike (`strike`), so the ones at a City Center are read
//! from there and counted apart (`cities`): orders given earlier in the frame
//! have moved that board a little. An aircraft over a unit is the same (`air`).

use super::*;

/// The engine's `(attacker, defender)` strengths for `uid` striking `target`,
/// or why there are none.
fn model_strengths(
    game: &civvis::game::Game,
    uid: u32,
    target: civvis::Pos,
    ranged: bool,
) -> Result<(String, usize, f64, f64), &'static str> {
    let owner = game.units[&uid].owner;
    if let Some(cid) = game
        .city_at(target)
        .filter(|cid| game.cities[cid].owner != owner)
    {
        let strengths = if ranged {
            game.ranged_city_strengths(uid, cid)
        } else {
            game.city_melee_exchange_strengths(uid, cid)
        };
        return strengths
            .map(|(attack, defense)| ("city".to_string(), game.cities[&cid].owner, attack, defense))
            .ok_or("no_city_exchange");
    }
    if game.defending_district_at(target).is_some() {
        return Err("encampment");
    }
    game.unit_ids_at(target)
        .iter()
        .copied()
        .filter(|did| {
            let unit = &game.units[did];
            unit.owner != owner && game.rules.units[unit.kind].class == "military"
        })
        .filter_map(|did| {
            let (attack, defense) = if ranged {
                game.ranged_strike_strengths(uid, did, target)?
            } else {
                game.melee_exchange_strengths(uid, did)?
            };
            let unit = &game.units[&did];
            Some((unit.kind.to_string(), unit.owner, attack, defense))
        })
        .max_by(|a, b| a.3.total_cmp(&b.3))
        .ok_or("no_defender")
}

/// A recorded log played back into a copy that stops after a chosen line, so
/// each board is read by the live game's own readers from the bytes it had.
pub(super) struct Playback {
    path: std::path::PathBuf,
    written: usize,
}

impl Playback {
    pub(super) fn new() -> std::io::Result<Self> {
        let folder = std::env::temp_dir().join(format!("civvis-previews-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let path = folder.join("events.jsonl");
        std::fs::write(&path, b"")?;
        Ok(Self { path, written: 0 })
    }

    /// The board the live game would have built after byte `end` of `raw`.
    pub(super) fn board(
        &mut self,
        raw: &str,
        end: usize,
        turn: u32,
        recording: &Recording,
    ) -> Option<civvis::mirror::LiveMirror> {
        use std::io::Write as _;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(&raw.as_bytes()[self.written..end]))
            .ok()?;
        self.written = end;
        let snapshot = civvis::mirror::snapshot_from_events_at(&self.path, Some(turn)).ok()?;
        let state = civvis::mirror::state_from_events(&self.path, Some(turn))?;
        Some(recording.board(&snapshot, &state))
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(folder) = self.path.parent() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// Where a side of the blow stands, for the rules that ask.
fn ground(game: &civvis::game::Game, at: civvis::Pos) -> serde_json::Value {
    let Some(tile) = game.map.get(at) else {
        return serde_json::Value::Null;
    };
    serde_json::json!({
        "terrain": tile.terrain.to_string(),
        "hills": tile.hills,
        "feature": tile.feature.map(|feature| feature.to_string()),
        "district": tile.district.is_some() || game.city_at(at).is_some(),
        "pillaged": tile.pillaged,
        "owner": tile
            .owner_city
            .and_then(|cid| game.cities.get(&cid))
            .map(|city| game.players[city.owner].civ.to_string()),
    })
}

/// Compare every `preview` of a recorded run with the board it was asked on.
pub(super) fn audit_previews(recording: &Recording) {
    let events = &recording.events;
    let Ok(raw) = std::fs::read_to_string(events) else {
        eprintln!("civvis-orders: cannot read {}", events.display());
        return;
    };
    let mut playback = match Playback::new() {
        Ok(playback) => playback,
        Err(error) => {
            eprintln!("civvis-orders: cannot replay {}: {error}", events.display());
            return;
        }
    };
    let mut state_end = None;
    let mut board: Option<civvis::mirror::LiveMirror> = None;
    let mut compared = 0usize;
    let mut same = [0usize; 2];
    let mut gap = [0.0f64; 2];
    let mut blows = [0usize; 2];
    let mut cities = (0usize, [0usize; 2], [0.0f64; 2]);
    let mut air = (0usize, [0usize; 2], [0.0f64; 2]);
    let mut skipped: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut end = 0;
    for line in raw.split_inclusive('\n') {
        end += line.len();
        // Most of a log is other events: parse only what is asked about.
        if line.contains("\"kind\": \"state\"") || line.contains("\"kind\":\"state\"") {
            state_end = Some(end);
            board = None;
            continue;
        }
        if !line.contains("\"preview\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let struck = match event.get("kind").and_then(|kind| kind.as_str()) {
            Some("preview") => false,
            Some("strike") => true,
            _ => continue,
        };
        if let (None, Some(end), Some(turn)) = (
            &board,
            state_end,
            event.get("turn").and_then(|turn| turn.as_u64()),
        ) {
            board = playback.board(&raw, end, turn as u32, recording);
        }
        let number = |value: &serde_json::Value, key: &str| value.get(key).and_then(|v| v.as_f64());
        let read = || -> Result<_, &'static str> {
            let mirror = board.as_ref().ok_or("no_prior_state")?;
            let host = event.get("preview").ok_or("malformed")?;
            let (unit, x, y) = (
                event
                    .get("unit")
                    .and_then(|v| v.as_i64())
                    .ok_or("malformed")?,
                number(&event, "x").ok_or("malformed")?,
                number(&event, "y").ok_or("malformed")?,
            );
            let ranged = match event.get("verb").and_then(|verb| verb.as_str()) {
                Some("RANGE_ATTACK" | "AIR_ATTACK") => true,
                Some("ATTACK") => false,
                _ => return Err("not_a_strike"),
            };
            let attack = number(host, "attacker_total_strength").ok_or("no_total")?;
            let defense = number(host, "defender_total_strength").ok_or("no_total")?;
            let uid = *mirror.uid_of.get(&unit).ok_or("unit_unmapped")?;
            let target = civvis::hex::offset_to_axial(x as i32, y as i32);
            // The host's preview of a fight leaves out all that an embarked
            // defender brings to it, and the fight does not.
            if mirror.game.unit_ids_at(target).iter().any(|did| {
                let unit = &mirror.game.units[did];
                unit.owner != mirror.game.units[&uid].owner && mirror.game.is_embarked(unit)
            }) {
                return Err("defender_at_sea");
            }
            let (kind, owner, ours, theirs) = model_strengths(&mirror.game, uid, target, ranged)?;
            let civs = [mirror.game.units[&uid].owner, owner]
                .map(|pid| mirror.game.players[pid].civ.to_string());
            let sides = [
                Some(&mirror.game.units[&uid]),
                mirror
                    .game
                    .unit_ids_at(target)
                    .iter()
                    .map(|did| &mirror.game.units[did])
                    .find(|unit| unit.owner == owner && kind == unit.kind.as_str()),
            ];
            let hp = sides.map(|unit| unit.map(|unit| unit.hp));
            let formation = sides.map(|unit| unit.map(|unit| unit.formation));
            let stand = [mirror.game.units[&uid].pos, target].map(|at| ground(&mirror.game, at));
            Ok((
                host,
                uid,
                ranged,
                kind,
                (civs, hp, formation, stand),
                [attack, defense],
                [ours, theirs],
            ))
        };
        let flown = event.get("verb").and_then(|verb| verb.as_str()) == Some("AIR_ATTACK");
        match read() {
            Err(_) if struck => {}
            Ok((_, _, _, kind, ..)) if struck && kind != "city" && !flown => {}
            Err(reason) => *skipped.entry(reason).or_default() += 1,
            Ok((host, uid, ranged, kind, (civs, hp, formation, stand), theirs, ours)) => {
                let (count, same, gap) = if struck && kind != "city" {
                    (&mut air.0, &mut air.1, &mut air.2)
                } else if struck {
                    (&mut cities.0, &mut cities.1, &mut cities.2)
                } else {
                    (&mut compared, &mut same, &mut gap)
                };
                *count += 1;
                let printed = ours.map(f64::round);
                for side in 0..2 {
                    let off = printed[side] - theirs[side];
                    same[side] += usize::from(off.abs() < 0.5);
                    gap[side] += off.abs();
                }
                let dealt = number(host, "damage_to_defender");
                let blow = (30.0 * civvis::game::blow_scale(ours[0], ours[1]))
                    .round()
                    .clamp(1.0, 100.0);
                if kind != "city" && printed == theirs {
                    blows[0] += 1;
                    blows[1] += usize::from(dealt == Some(blow));
                }
                println!(
                    "{}",
                    serde_json::json!({
                        "turn": event["turn"],
                        "unit": board.as_ref().unwrap().game.units[&uid].kind.to_string(),
                        "defender": kind,
                        "civs": civs,
                        "hp": hp,
                        "formation": formation,
                        "host_base": [host.get("attacker_strength"), host.get("defender_strength")],
                        "ground": stand,
                        "ranged": ranged,
                        "host": theirs,
                        "model": printed,
                        "damage": [dealt, Some(blow)],
                        "attacker_text": host.get("attacker_modifier_text"),
                        "defender_text": host.get("defender_modifier_text"),
                    })
                );
            }
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "compared": compared,
            "same": same,
            "gap": gap,
            "blows": blows,
            "cities": {"compared": cities.0, "same": cities.1, "gap": cities.2},
            "air": {"compared": air.0, "same": air.1, "gap": air.2},
            "skipped": skipped,
        })
    );
}
