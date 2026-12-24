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
//! The same menu also says WHAT a city may build, as `purchasable` does what it
//! may buy and `research_tree` what we may research. Whatever they offer and our
//! board refuses is something the decider can never order. The first pass over 26
//! games (2026-12-23) found a rival's unfinished wonder read as built, an older
//! unit gone before the newer could be paid for, and six leaders with no Galley,
//! Musketman, Line Infantry or Cuirassier.
//!
//! `--audit-builds` prints one JSON line a turn of landed work, one a menu row
//! whose turns differ, one the first time a city's board refuses an item on offer,
//! and then a summary, `refused` in it: an item's city turns on offer, those our
//! board refused, and in how many cities. Rows of one or two turns say almost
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

/// What our board lets a city build, by the host's own types. A pillaged district
/// or building is on the host's menu under its own name, which only the board knows.
fn our_menu(game: &civvis::game::Game, cid: u32) -> std::collections::BTreeSet<String> {
    game.producible_items(0, cid)
        .iter()
        .filter_map(|item| civ6_live_build_name(item, game))
        .collect()
}

/// The items a city's exported menu names. A row for a formation repeats its unit.
fn menu_kinds(menu: &[serde_json::Value]) -> impl Iterator<Item = &str> {
    menu.iter()
        .filter(|row| row.get("f").is_none_or(|tier| tier.is_null()))
        .filter_map(|row| row.get("t")?.as_str())
}

/// What our board lets each city buy now: the item by the host's type, and the
/// currency, as `UNIT_SETTLER for gold`.
fn our_shop(game: &civvis::game::Game) -> std::collections::BTreeSet<(u32, String)> {
    use civvis::game::{Action, ActionFamilies};
    // Buildings for Faith are listed with the empire's own actions.
    game.legal_actions_within(0, ActionFamilies::PURCHASES | ActionFamilies::EMPIRE)
        .iter()
        .filter_map(|action| match action {
            Action::Buy {
                city,
                unit,
                formation: 0,
                currency,
            } => Some((*city, format!("{} for {currency}", civ6_unit_type(unit)))),
            Action::BuyBuilding {
                city,
                building,
                currency,
            } => Some((
                *city,
                format!("{} for {currency}", civ6_building_type(building)),
            )),
            _ => None,
        })
        .collect()
}

/// What the host offered and our board refused, by item.
#[derive(Default)]
struct Refusals {
    /// City turns on offer, and those refused by city.
    items: BTreeMap<String, (usize, BTreeMap<i64, usize>)>,
}

impl Refusals {
    /// Count `kind` on offer in a city; the first refusal there is printed.
    fn note(
        &mut self,
        kind: &str,
        (turn, city, name): (u32, i64, Option<&serde_json::Value>),
        refused: bool,
    ) {
        let (offered, by_city) = self.items.entry(kind.to_string()).or_default();
        *offered += 1;
        if !refused {
            return;
        }
        let turns = by_city.entry(city).or_default();
        *turns += 1;
        if *turns == 1 {
            println!(
                "{}",
                serde_json::json!({"turn": turn, "city": name, "refused": kind})
            );
        }
    }

    /// Of each item refused at all: the city turns on offer, those refused, and
    /// the cities they were refused in.
    fn summary(&self) -> BTreeMap<&str, [usize; 3]> {
        self.items
            .iter()
            .filter(|(_, (_, by_city))| !by_city.is_empty())
            .map(|(kind, (offered, by_city))| {
                let refused = by_city.values().sum();
                (kind.as_str(), [*offered, refused, by_city.len()])
            })
            .collect()
    }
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
    let mut refusals = Refusals::default();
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
        let our_shop = our_shop(game);
        let ours: Vec<String> = game
            .available_techs(0)
            .iter()
            .map(|tech| civ6_tech_name(tech))
            .collect();
        for row in state["research_tree"].as_array().into_iter().flatten() {
            if row.get("can_research").and_then(|can| can.as_bool()) == Some(true) {
                if let Some(tech) = row.get("t").and_then(|tech| tech.as_str()) {
                    refusals.note(tech, (turn, 0, None), !ours.iter().any(|our| our == tech));
                }
            }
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
            let ours = our_menu(game, *cid);
            let place = (turn, id.unwrap_or_default(), city.get("name"));
            for kind in menu_kinds(menu).filter(|kind| items.contains_key(*kind)) {
                refusals.note(kind, place, !ours.contains(kind));
            }
            let shop = city.get("purchasable").and_then(|shop| shop.as_array());
            for row in shop.into_iter().flatten() {
                let Some(kind) = row.get("t").and_then(|kind| kind.as_str()) else {
                    continue;
                };
                for (key, currency) in [("g", "gold"), ("f", "faith")] {
                    let priced = row.get(key).is_some_and(|price| price.is_number());
                    if priced && items.contains_key(kind) {
                        let sale = format!("{kind} for {currency}");
                        refusals.note(&sale, place, !our_shop.contains(&(*cid, sale.clone())));
                    }
                }
            }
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
            "refused": refusals.summary(),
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
    fn refusals_are_counted_by_item_and_city() {
        let mut refusals = Refusals::default();
        for (city, refused) in [(1, false), (1, true), (1, true), (2, true)] {
            refusals.note("UNIT_GALLEY", (9, city, None), refused);
        }
        refusals.note("UNIT_SCOUT", (9, 1, None), false);
        let summary = refusals.summary();
        assert_eq!(summary["UNIT_GALLEY"], [4, 3, 2]);
        assert!(!summary.contains_key("UNIT_SCOUT"), "never refused");
    }

    #[test]
    fn a_menu_names_each_item_once() {
        let menu = [
            serde_json::json!({"t": "UNIT_WARRIOR"}),
            serde_json::json!({"t": "UNIT_WARRIOR", "f": 1}),
            serde_json::json!({"t": "BUILDING_ORACLE", "f": null}),
            serde_json::json!({"c": 3}),
        ];
        let kinds: Vec<&str> = menu_kinds(&menu).collect();
        assert_eq!(kinds, ["UNIT_WARRIOR", "BUILDING_ORACLE"]);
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
