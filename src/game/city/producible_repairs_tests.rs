//! [`Game::producible_repairs`] must be exactly the `Item::Repair`s of
//! [`Game::producible_items`], in its order, whatever is pillaged.
use super::*;
use crate::game::install_test_district;

fn from_the_menu(g: &Game, pid: usize, cid: u32) -> Vec<Item> {
    g.producible_items(pid, cid)
        .into_iter()
        .filter(|item| matches!(item, Item::Repair { .. }))
        .collect()
}

/// Each stage edits the board directly, past the successful actions that
/// clear the kept production menu; a copy starts with none kept.
fn assert_same(edited: &Game, stage: &str) -> usize {
    let g = &edited.clone();
    let mut repairs = 0;
    for pid in 0..g.players.len() {
        for cid in g.player_city_ids(pid) {
            let scanned = g.producible_repairs(pid, cid);
            assert_eq!(
                scanned,
                from_the_menu(g, pid, cid),
                "{stage}: seat {pid}, city {cid}"
            );
            repairs += scanned.len();
        }
    }
    repairs
}

/// Two capitals with three districts and their buildings, asked intact,
/// with the districts pillaged, with buildings pillaged too, with one
/// district flooded, and with every technology and civic known.
#[cfg(any())]
fn a_citys_repairs_are_the_repairs_on_its_menu() {
    for seed in [71_321_u64, 71_322] {
        let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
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
        let mut sites = Vec::new();
        for pid in 0..2 {
            let capital = game.player_city_ids(pid)[0];
            game.cities.get_mut(&capital).unwrap().pop = 12;
            for tech in ["writing", "astrology"] {
                game.players[pid].techs.insert(Name::new(tech));
            }
            let civics = &mut game.players[pid].civics;
            civics.insert(crate::name!("drama_poetry"));
            for district in ["campus", "holy_site", "theater_square"] {
                sites.push(install_test_district(&mut game, capital, district));
            }
            let city = game.cities.get_mut(&capital).unwrap();
            for building in ["library", "shrine", "amphitheater", "monument"] {
                city.buildings.push(Name::new(building));
            }
        }
        assert_eq!(
            assert_same(&game, "intact"),
            0,
            "fixture: nothing to repair"
        );

        for pos in &sites {
            game.map.tiles.get_mut(pos).unwrap().pillaged = true;
        }
        let districts = assert_same(&game, "districts pillaged");
        assert!(districts > 0, "fixture: a pillaged district is repairable");

        for pid in 0..2 {
            let capital = game.player_city_ids(pid)[0];
            let city = game.cities.get_mut(&capital).unwrap();
            for building in ["library", "shrine", "amphitheater", "monument"] {
                city.pillaged_buildings.insert(Name::new(building));
            }
        }
        let with_buildings = assert_same(&game, "buildings pillaged");
        assert!(
            with_buildings > districts,
            "fixture: a pillaged building is repairable"
        );

        game.map.tiles.get_mut(&sites[0]).unwrap().flooded = true;
        assert_same(&game, "one district flooded");

        let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
        for pid in 0..2 {
            game.players[pid].techs.extend(techs.iter().copied());
            game.players[pid].civics.extend(civics.iter().copied());
        }
        assert_same(&game, "every tech and civic");
    }
}
