//! Kupe opens at sea, and the computer brings him ashore.

use super::*;
use crate::setup::MapScript;

fn game(civs: &[&str], seed: u64) -> Game {
    let mut options = GameOptions::new(civs.len(), 74, 46, seed, 100, 6);
    options.map_script = MapScript::Continents;
    options.civs = civs.iter().map(|civ| civ.to_string()).collect();
    Game::new_with(options)
}

#[cfg(any())]
fn premier_kupe_sails_the_settler_first_and_has_no_voyage_gifts() {
    use crate::setup::BaseRuleset;
    let mut options = GameOptions::new(2, 54, 34, 7_151, 100, 0);
    options.base_ruleset = BaseRuleset::CplPractice;
    options.map_script = MapScript::Continents;
    options.civs = vec!["Maori".into(), "Rome".into()];
    let mut g = Game::new_with(options);
    let unit = |kind: &str| {
        g.units
            .values()
            .find(|u| u.owner == 0 && u.kind == kind)
            .unwrap()
            .id
    };
    let settler = unit("settler");
    let warrior = unit("warrior");
    let at = g.units[&settler].pos;
    assert!(!g.rules.is_water(&g.map.tiles[&at]));
    assert_eq!(g.kupes_voyage_yield(0), 0.0);
    for tech in ["sailing", "shipbuilding"] {
        assert!(!g.players[0].techs.contains(&Name::new(tech)));
    }
    let coast = g.nbrs(at)[0];
    let ocean = g.nbrs(at)[1];
    for (pos, kind) in [(coast, "coast"), (ocean, "ocean")] {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(kind);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    for level in 0..=3 {
        let mut step = g.clone();
        for tech in ["sailing", "shipbuilding", "cartography"]
            .into_iter()
            .take(level)
        {
            step.players[0].techs.insert(Name::new(tech));
        }
        assert_eq!(step.settler_can_embark(0), level >= 1);
        assert_eq!(step.unit_can_traverse(settler, coast), level >= 1);
        assert_eq!(step.unit_can_traverse(warrior, coast), level >= 2);
        assert_eq!(step.unit_can_traverse(settler, ocean), level >= 3);
        assert_eq!(step.unit_can_traverse(warrior, ocean), level >= 3);
        if level >= 1 {
            let moves = if level == 1 { 2.0 } else { 4.0 };
            assert_eq!(step.unit_max_moves_at(settler, coast), moves);
        }
        step.players[1].techs.insert(crate::name!("sailing"));
        assert!(!step.settler_can_embark(1));
    }
    let builders = |game: &Game| {
        game.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "builder")
            .count()
    };
    let before = builders(&g);
    let cid = g.found_city_for(0, at, None);
    assert_eq!(builders(&g), before);
    assert_eq!(g.cities[&cid].pop, 1);
    assert_eq!(g.leader_amenities(&g.cities[&cid]), 0.0);
    assert_eq!(g.leader_amenities_once_founded(0, at, true), Some(0.0));
}

#[cfg(any())]
fn bbgs_ocean_opening_still_has_the_means_to_reach_land() {
    let mut options = GameOptions::new(2, 74, 46, 7_101, 100, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.map_script = MapScript::Continents;
    options.civs = vec!["Maori".into(), "Rome".into()];
    let g = Game::new_with(options);
    assert!(!g.kupe_opens_on_land(0));
    assert_eq!(g.kupes_voyage_yield(0), 2.0);
    assert!(g.players[0].techs.contains(&crate::name!("sailing")));
    assert!(g.players[0].techs.contains(&crate::name!("shipbuilding")));
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .unwrap();
    assert!(g.unit_can_traverse(settler.id, settler.pos));
    assert!(g.settler_can_embark(0));
}

#[cfg(any())]
fn kupe_opens_on_the_ocean_and_everyone_else_on_land() {
    for seed in 0..4 {
        let game = game(&["Rome", "Maori", "Egypt", "Aztec"], 7_100 + seed);
        let settler = |seat: usize| {
            let mut own = game.units.values().filter(|unit| unit.owner == seat);
            own.find(|unit| unit.kind == "settler").unwrap().pos
        };
        for seat in 0..4 {
            let tile = &game.map.tiles[&settler(seat)];
            assert_eq!(
                tile.terrain == "ocean",
                seat == 1,
                "seed {seed} seat {seat}"
            );
        }
        // The water about him is open, and his Toa's forerunner is beside him.
        let start = settler(1);
        let mut near = game.map.disk(start, 3).into_iter();
        assert!(near.all(|plot| game
            .map
            .get(plot)
            .is_none_or(|tile| tile.terrain == "ocean")));
        let mut own = game.units.values().filter(|unit| unit.owner == 1);
        assert!(own.any(|unit| unit.kind == "warrior" && game.map.distance(unit.pos, start) == 1));
    }
}

/// The computer player finds land and founds there.
#[cfg(any())]
fn a_computer_player_brings_kupe_ashore() {
    use crate::ai::{run_game_observed, AdvancedAi};
    let mut founded = Vec::new();
    for seed in 0..4 {
        let mut game = game(&["Rome", "Maori", "Egypt", "Aztec"], 7_200 + seed);
        game.max_turns = 25;
        let mut players = AdvancedAi::fleet(&game);
        let mut ashore = None;
        run_game_observed(&mut game, &mut players, |game| {
            if ashore.is_none() && game.cities.values().any(|city| city.owner == 1) {
                ashore = Some(game.turn);
            }
        });
        founded.push(ashore);
    }
    println!("Kupe's capital, by turn: {founded:?}");
    assert!(founded.iter().all(Option::is_some), "{founded:?}");
}
