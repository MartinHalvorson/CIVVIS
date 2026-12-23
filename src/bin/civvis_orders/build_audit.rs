//! The build time audit: what the host's cities really put into a build, and
//! the turns its production menu names, beside the engine's multipliers.
//!
//! Every `state` carries, for each of our cities, its Production, the item it
//! works on with the work already in it, and a menu row an item: its cost
//! (`c`), the work in it (`pr`) and the turns left (`p`). Two readings test
//! `Game::item_prod_mult` on the board rebuilt from the same state:
//!
//! - **Landed work.** The last board of a turn names the item, the first of the
//!   next its new progress. The difference over the city's Production is the
//!   multiplier that was paid. A harvest or overflow lands in it too, so read
//!   the commonest value of many turns, never one row.
//! - **The menu's turns**, for everything the city may build. They leave some
//!   bonuses out (Merchant Republic's +15% on districts lands and is not in
//!   them), so they find a gap and only landed work settles one.
//!
//! `--audit-builds` prints one JSON line a turn of landed work, one a menu row
//! whose turns differ, and then a summary. Rows of one or two turns say almost
//! nothing about the multiplier and are left out, as are formations, whose
//! discount is in the price.

use super::*;
use std::collections::BTreeMap;

/// Each thing a menu row can name, by the host's own type.
fn items_by_host_type(rules: &civvis::rules::Rules) -> BTreeMap<String, civvis::game::Item> {
    use civvis::game::Item;
    let nowhere = civvis::hex::offset_to_axial(0, 0);
    let units = rules.units.keys().map(|unit| Item::Unit {
        unit: civvis::name::Name::new(unit),
    });
    let buildings = rules.buildings.keys().map(|building| Item::Building {
        building: civvis::name::Name::new(building),
    });
    let districts = rules.districts.keys().map(|district| Item::District {
        district: civvis::name::Name::new(district),
        pos: nowhere,
    });
    let wonders = rules.wonders.keys().map(|wonder| Item::Wonder {
        wonder: civvis::name::Name::new(wonder),
        pos: nowhere,
    });
    let projects = rules.projects.keys().map(|project| Item::Project {
        project: civvis::name::Name::new(project),
    });
    units
        .chain(buildings)
        .chain(districts)
        .chain(wonders)
        .chain(projects)
        .filter_map(|item| Some((civ6_build_name(&item)?, item)))
        .collect()
}

/// `item` where the city has its foundation, for the rules that ask where.
fn on_its_plot(
    item: &civvis::game::Item,
    kind: &str,
    city: &serde_json::Value,
) -> civvis::game::Item {
    let mut item = item.clone();
    if let civvis::game::Item::District { pos, .. } = &mut item {
        let foundation = city
            .get("districts")
            .and_then(|districts| districts.as_array())
            .into_iter()
            .flatten()
            .find(|district| district.get("type").and_then(|v| v.as_str()) == Some(kind));
        let offset = |key: &str| foundation?.get(key)?.as_i64();
        if let (Some(x), Some(y)) = (offset("x"), offset("y")) {
            *pos = civvis::hex::offset_to_axial(x as i32, y as i32);
        }
    }
    item
}

/// The turns left on `work` at `rate` Production a turn.
fn turns(work: f64, rate: f64) -> f64 {
    // The host's division is not exact either: a build that divides evenly to
    // within a thousandth of a turn takes that many.
    (work / rate.max(0.01) - 0.001).ceil().max(1.0)
}

/// What a city was building when its turn ended.
struct Underway {
    kind: String,
    progress: f64,
    production: f64,
    multiplier: f64,
}

/// The item a city works on, the work in it and the city's Production.
fn underway(city: &serde_json::Value) -> Option<(i64, &str, f64, f64)> {
    let number = |at: &str| city.pointer(at).and_then(|value| value.as_f64());
    Some((
        city.get("id")?.as_i64()?,
        city.get("producing")?.as_str()?,
        number("/production_progress").filter(|progress| *progress >= 0.0)?,
        number("/yields/production").filter(|production| *production > 0.0)?,
    ))
}

/// The run's `state` events: the turn, the event and the byte it ends at.
fn states(raw: &str) -> impl Iterator<Item = (u32, serde_json::Value, usize)> + '_ {
    let mut end = 0;
    raw.split_inclusive('\n').filter_map(move |line| {
        end += line.len();
        // Most of a log is other events: parse only what is asked about.
        if !(line.contains("\"kind\": \"state\"") || line.contains("\"kind\":\"state\"")) {
            return None;
        }
        let state = serde_json::from_str::<serde_json::Value>(line).ok()?;
        let turn = state.get("turn")?.as_u64()? as u32;
        state.get("cities")?.as_array()?;
        Some((turn, state, end))
    })
}

/// Compare every build of a recorded run with the board it was read on.
pub(super) fn audit_builds(
    events: &Path,
    fallback_players: usize,
    fallback_turns: u32,
    frontier: u32,
) {
    let Ok(raw) = std::fs::read_to_string(events) else {
        eprintln!("civvis-orders: cannot read {}", events.display());
        return;
    };
    let mut playback = match preview_audit::Playback::new() {
        Ok(playback) => playback,
        Err(error) => {
            eprintln!("civvis-orders: cannot replay {}: {error}", events.display());
            return;
        }
    };
    let mut items = BTreeMap::new();
    let mut before: (u32, BTreeMap<i64, Underway>) = Default::default();
    let mut rows: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    let mut unnamed: BTreeMap<String, usize> = BTreeMap::new();
    let mut frames = states(&raw).peekable();
    let mut last_turn = None;
    while let Some((turn, state, end)) = frames.next() {
        let cities = state["cities"].as_array().unwrap();
        if last_turn != Some(turn) && before.0 + 1 == turn {
            for city in cities {
                let Some((id, kind, progress, production)) = underway(city) else {
                    continue;
                };
                // A city whose Production moved was paid at one or the other.
                let Some(was) = before
                    .1
                    .get(&id)
                    .filter(|was| was.kind == kind && (was.production - production).abs() < 0.01)
                else {
                    continue;
                };
                println!(
                    "{}",
                    serde_json::json!({
                        "turn": before.0,
                        "city": city.get("name"),
                        "item": kind,
                        "production": production,
                        "landed": progress - was.progress,
                        "model": was.multiplier,
                    })
                );
            }
        }
        last_turn = Some(turn);
        // The board a turn ends on: its cards, governors and queues are set.
        if frames.peek().is_some_and(|(next, ..)| *next == turn) {
            continue;
        }
        before = (turn, BTreeMap::new());
        let fallback = (fallback_players, fallback_turns, frontier);
        let Some(board) = playback.board(&raw, end, turn, fallback) else {
            continue;
        };
        let game = &board.game;
        if items.is_empty() {
            items = items_by_host_type(&game.rules);
        }
        for city in cities {
            let id = city.get("id").and_then(|id| id.as_i64());
            let Some(cid) = id.and_then(|id| board.cid_of.get(&id)) else {
                continue;
            };
            if let Some((id, kind, progress, production)) = underway(city) {
                if let Some(item) = items.get(kind) {
                    let was = Underway {
                        kind: kind.to_string(),
                        progress,
                        production,
                        multiplier: game.item_prod_mult(
                            0,
                            *cid,
                            Some(&on_its_plot(item, kind, city)),
                        ),
                    };
                    before.1.insert(id, was);
                }
            }
            let production = city
                .pointer("/yields/production")
                .and_then(|value| value.as_f64())
                .filter(|production| *production > 0.0);
            let menu = city.get("buildable").and_then(|menu| menu.as_array());
            let (Some(production), Some(menu)) = (production, menu) else {
                continue;
            };
            for row in menu {
                let number = |key: &str| row.get(key).and_then(|value| value.as_f64());
                let (Some(kind), Some(cost), Some(host)) = (
                    row.get("t").and_then(|kind| kind.as_str()),
                    number("c"),
                    number("p"),
                ) else {
                    continue;
                };
                let work = cost - number("pr").unwrap_or(0.0);
                if work <= 0.0 || host < 3.0 || row.get("f").is_some_and(|tier| !tier.is_null()) {
                    continue;
                }
                let Some(item) = items.get(kind) else {
                    *unnamed.entry(kind.to_string()).or_default() += 1;
                    continue;
                };
                let multiplier = game.item_prod_mult(0, *cid, Some(item));
                let ours = turns(work, production * multiplier);
                let count = rows.entry(kind.to_string()).or_default();
                count[0] += 1;
                if ours == host {
                    count[1] += 1;
                    continue;
                }
                println!(
                    "{}",
                    serde_json::json!({
                        "turn": turn,
                        "city": city.get("name"),
                        "item": kind,
                        "work": work,
                        "production": production,
                        "host_turns": host,
                        "model_turns": ours,
                        "model": multiplier,
                        "host": [work / (production * host), work / (production * (host - 1.0))],
                    })
                );
            }
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "compared": rows.values().map(|count| count[0]).sum::<usize>(),
            "same": rows.values().map(|count| count[1]).sum::<usize>(),
            "items": rows,
            "unnamed": unnamed,
        })
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_row_is_read_as_the_host_rounds_it() {
        assert_eq!(turns(60.0, 20.0), 3.0);
        assert_eq!(turns(60.5, 20.0), 4.0);
        assert_eq!(turns(5.0, 20.0), 1.0);
    }

    #[test]
    fn every_kind_of_build_is_found_by_its_host_type() {
        let items = items_by_host_type(&civvis::rules::Rules::shared());
        for (kind, wanted) in [
            ("UNIT_SETTLER", "Unit"),
            ("BUILDING_WALLS", "Building"),
            ("DISTRICT_CAMPUS", "District"),
            ("BUILDING_ORACLE", "Wonder"),
            ("PROJECT_ENHANCE_DISTRICT_CAMPUS", "Project"),
        ] {
            let found = format!("{:?}", items.get(kind));
            assert!(found.contains(wanted), "{kind}: {found}");
        }
    }
}
