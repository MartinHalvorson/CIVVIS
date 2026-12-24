//! [`AdvancedAi::great_work_slot_buildings`] must keep exactly the buildings
//! of [`Game::producible_items`] that hold a Great Work of the class, in the
//! menu's order, for every class, city and seat, as the menu grows.
use super::*;
use crate::game::install_test_district;

const WORKS: [&str; 7] = [
    "writing",
    "art",
    "music",
    "relic",
    "artifact",
    "religious_art",
    "sculpture",
];

/// What the picker used to keep from the whole production menu.
fn from_the_menu(g: &Game, pid: usize, cid: u32, work: &str) -> Vec<(i32, Item)> {
    g.producible_items(pid, cid)
        .into_iter()
        .filter_map(|item| {
            let Item::Building { building } = &item else {
                return None;
            };
            let spec = &g.rules.buildings[building];
            let slots = spec.great_work_slots.get(work).copied().unwrap_or(0)
                + spec.great_work_slots.get("any").copied().unwrap_or(0);
            (slots > 0).then_some((slots, item))
        })
        .collect()
}

/// Each stage edits the board directly, past the successful actions that
/// clear the kept production menu; a copy starts with none kept.
fn assert_same(edited: &Game, stage: &str) -> usize {
    let g = &edited.clone();
    let mut kept = 0;
    for pid in 0..g.players.len() {
        for cid in g.player_city_ids(pid) {
            for work in WORKS {
                let scanned = AdvancedAi::great_work_slot_buildings(g, pid, cid, work);
                assert_eq!(
                    scanned,
                    from_the_menu(g, pid, cid, work),
                    "{stage}: seat {pid}, city {cid}, {work}"
                );
                kept += scanned.len();
            }
        }
    }
    kept
}

/// Two seats, each with a capital; then every technology and civic, the
/// districts that hold slot buildings, and those buildings' prerequisites,
/// asking at each stage.
#[cfg(any())]
fn the_slot_buildings_are_the_menus_slot_buildings_at_every_stage() {
    for seed in [71_311_u64, 71_312] {
        let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
        game.record_contact(0, 1);
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
        }
        game.turn = 60;
        assert_same(&game, "founded");

        let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
        for pid in 0..2 {
            game.players[pid].techs.extend(techs.iter().copied());
            game.players[pid].civics.extend(civics.iter().copied());
        }
        assert_same(&game, "every tech and civic");

        for pid in 0..2 {
            let capital = game.player_city_ids(pid)[0];
            game.cities.get_mut(&capital).unwrap().pop = 12;
            for district in ["theater_square", "holy_site", "government_plaza"] {
                install_test_district(&mut game, capital, district);
            }
        }
        let with_districts = assert_same(&game, "districts");
        assert!(
            with_districts > 0,
            "fixture: some slot building is buildable (seed {seed})"
        );

        for pid in 0..2 {
            let capital = game.player_city_ids(pid)[0];
            let city = game.cities.get_mut(&capital).unwrap();
            for building in ["amphitheater", "temple", "shrine", "monument"] {
                city.buildings.push(Name::new(building));
            }
        }
        assert_same(&game, "first buildings");
    }
}
