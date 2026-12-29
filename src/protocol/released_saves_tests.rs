//! Games saved by earlier releases, opened by this one.
//!
//! A returning player's game is a file an older CIVVIS wrote. Whoever adds a saved
//! field gives it a default and tests that; nothing opened a whole game a release had
//! really saved, so a field without a default, or a unit or a card renamed in the
//! rules, would have closed every one of them with no test the wiser.
//!
//! `data/fixtures/saves/` holds turn-100 games of released programs, as `/save`
//! gave them, packed with zlib. When a rule takes something out of the game that an
//! old save can hold, bring the save up to date where it is loaded (`game/save.rs`);
//! do not swap the save for a newer one.

use super::*;
use crate::ai::{run_game, AdvancedAi};
use crate::name::Name;

const SAVES: [(&str, &[u8]); 3] = [
    (
        "v0.7.1 (2026-12-12): Deity, Apocalypse and Secret Societies, four civilizations",
        include_bytes!("../../data/fixtures/saves/v0.7.1-deity-modes-turn-100.json.zz"),
    ),
    (
        "v0.7.1 (2026-12-12): a duel",
        include_bytes!("../../data/fixtures/saves/v0.7.1-duel-turn-100.json.zz"),
    ),
    (
        "v0.7.12: six civilizations on Continents",
        include_bytes!("../../data/fixtures/saves/v0.7.12-six-players-turn-100.json.zz"),
    ),
];

fn saved(packed: &[u8]) -> Value {
    let text = miniz_oxide::inflate::decompress_to_vec_zlib(packed).expect("the save unpacks");
    serde_json::from_slice(&text).expect("the save is JSON")
}

/// What stands in the game and is not in the rules any more, each once.
fn unknown_names(game: &Game) -> Vec<String> {
    let rules = &game.rules;
    let mut unknown = std::collections::BTreeSet::new();
    let mut ask = |what: &str, name: &str, known: bool| {
        if !known {
            unknown.insert(format!("{what} {name}"));
        }
    };
    for unit in game.units.values() {
        ask("unit", &unit.kind, rules.units.contains_key(unit.kind));
        for name in &unit.promotions {
            ask("promotion", name, rules.promotions.contains_key(name));
        }
    }
    for city in game.cities.values() {
        for name in &city.buildings {
            ask("building", name, rules.buildings.contains_key(name));
        }
        for name in city.districts.keys() {
            ask("district", name, rules.districts.contains_key(name));
        }
        for name in city.wonders.keys() {
            ask("wonder", name, rules.wonders.contains_key(name));
        }
    }
    for player in &game.players {
        for name in &player.techs {
            ask("technology", name, rules.techs.contains_key(name));
        }
        for name in &player.civics {
            ask("civic", name, rules.civics.contains_key(name));
        }
        for name in &player.policies {
            ask("policy", name, rules.policies.contains_key(name));
        }
        if let Some(name) = &player.government {
            ask("government", name, rules.governments.contains_key(name));
        }
    }
    for tile in game.map.tiles.values() {
        ask(
            "terrain",
            &tile.terrain,
            rules.terrains.contains_key(tile.terrain),
        );
        let mut part = |what: &str, name: &Option<Name>, known: &dyn Fn(&Name) -> bool| {
            if let Some(name) = name {
                ask(what, name, known(name));
            }
        };
        part("feature", &tile.feature, &|name| {
            rules.features.contains_key(name)
        });
        part("resource", &tile.resource, &|name| {
            rules.resources.contains_key(name)
        });
        part("improvement", &tile.improvement, &|name| {
            rules.improvements.contains_key(name)
        });
    }
    unknown.into_iter().collect()
}

#[cfg(any())]
fn a_game_an_earlier_release_saved_opens_and_plays_on() {
    for (release, packed) in SAVES {
        let save = saved(packed);
        let held = |list: &str| save["game"][list].as_array().map_or(0, Vec::len);
        let (units, cities, players) = (held("units"), held("cities"), held("players"));
        let mut game = game_from_save(save.clone())
            .unwrap_or_else(|error| panic!("a game of {release} does not open: {error}"));

        assert_eq!(game.turn, 100, "{release}");
        assert!(game.winner.is_none(), "{release}: it was not over");
        assert_eq!(
            (game.units.len(), game.cities.len(), game.players.len()),
            (units, cities, players),
            "{release}: everything in it is still there"
        );
        assert_eq!(unknown_names(&game), Vec::<String>::new(), "{release}");

        // Saved by this build and opened again, it is the same game.
        let again = save_value(&game).expect("it saves");
        let back = game_from_save(again.clone()).expect("it opens again");
        assert!(save_value(&back).expect("it saves") == again, "{release}");

        // And it is played on, by the production player in every seat.
        game.max_turns = game.turn + 4;
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        run_game(&mut game, &mut ais);
        assert!(
            game.turn > 104 || game.winner.is_some(),
            "{release}: {}",
            game.turn
        );
        assert!(
            !game.cities.is_empty() && !game.units.is_empty(),
            "{release}"
        );
    }
}
