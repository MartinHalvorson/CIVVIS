//! The same leaders by the rules league games are played on.

use super::tests::{board_by, edge, observe, set, OURS, THEIRS};
use super::*;
use crate::setup::BaseRuleset;

fn league(civ: &str) -> Game {
    board_by(BaseRuleset::Bbg, civ)
}

/// What `kind` has of its leader's trait whatever it fights.
fn of_itself(game: &mut Game, kind: &str) -> f64 {
    let unit = game.spawn_test_unit(kind, 0, OURS);
    let strength = game.leader_unit_strength(&game.units[&unit]);
    game.remove_unit(unit);
    strength
}

#[cfg(any())]
fn ba_trieu_has_four_at_home_two_abroad_and_only_elephants_run_there() {
    let mut game = league("Vietnam");
    set(&mut game, THEIRS, |tile| {
        tile.feature = Some("forest".into())
    });
    assert_eq!(edge(&game), [2.0, 2.0, 0.0, 0.0]);
    let moves = |game: &Game, kind: &str| {
        [game.clone(), {
            let mut rome = game.clone();
            rome.players[0].civ = "Rome".into();
            rome
        }]
        .map(|mut game| {
            let unit = game.spawn_test_unit(kind, 0, OURS);
            game.unit_base_max_moves_at(unit, THEIRS)
        })
    };
    let gained = |game: &Game, kind: &str| {
        let [hers, theirs] = moves(game, kind);
        hers - theirs
    };
    assert_eq!(gained(&game, "warrior"), 0.0);
    assert_eq!(gained(&game, "voi_chien"), 1.0);
    let home = game.found_city_for(0, (9, 4), None);
    set(&mut game, THEIRS, |tile| tile.owner_city = Some(home));
    assert_eq!(edge(&game)[..2], [4.0, 4.0]);
    assert_eq!(gained(&game, "warrior"), 2.0);
    let robot = game.spawn_test_unit("giant_death_robot", 0, OURS);
    assert_eq!(game.ground_strength(&game.units[&robot], THEIRS), 4.0);
}

#[cfg(any())]
fn a_leaders_own_strength_is_smaller_and_reaches_other_units() {
    let mut game = league("Maya");
    game.found_city_for(0, (10, 4), None);
    assert_eq!(edge(&game), [3.0; 4]);
    assert_eq!(of_itself(&mut game, "warrior_monk"), 3.0);

    // Ambiorix has Warrior Monks where the game has Ranged units.
    let mut game = league("Gaul");
    game.spawn_test_unit("warrior", 0, (3, 4));
    assert_eq!(edge(&game), [2.0, 0.0, 2.0, 2.0], "it and the enemy");
    assert_eq!(of_itself(&mut game, "warrior_monk"), 1.0);

    let mut game = league("Japan");
    set(&mut game, (6, 4), |tile| tile.terrain = "coast".into());
    assert_eq!(edge(&game), [3.0, 3.0, 0.0, 0.0]);

    // Menelik has none.
    let mut game = league("Ethiopia");
    set(&mut game, THEIRS, |tile| tile.hills = true);
    assert_eq!(edge(&game), [0.0; 4]);
}

#[cfg(any())]
fn who_the_enemy_is_counts_for_other_amounts() {
    let mut game = league("Mapuche");
    game.players[1].age = "golden".into();
    assert_eq!(edge(&game), [3.0; 4]);
    game.players[1].age = "normal".into();
    game.players[1].civ = "Free Cities".into();
    assert_eq!(edge(&game), [0.0; 4]);

    let mut game = league("Spain");
    game.players[0].religion = Some("Catholicism".into());
    game.players[1].religion = Some("Islam".into());
    assert_eq!(edge(&game), [3.0; 4]);
    let robot = game.spawn_test_unit("giant_death_robot", 0, OURS);
    assert_eq!(game.leader_strength_against(&game.units[&robot], 1), 3.0);
}

/// 3 until she is in the Medieval Era and 5 from then on, for every unit.
#[cfg(any())]
fn tomyris_grows_with_her_era() {
    let mut game = league("Scythia");
    game.turn = 99;
    assert_eq!(edge(&game), [3.0, 3.0, 0.0, 0.0]);
    game.players[0].techs.insert(crate::name!("castles"));
    assert_eq!(game.player_era(0), MEDIEVAL);
    assert_eq!(edge(&game), [5.0, 5.0, 0.0, 0.0]);
}

#[cfg(any())]
fn barbarossa_has_seven_against_unique_units() {
    let against = |ruleset, kind: &str| {
        let mut game = board_by(ruleset, "Germany");
        let ours = game.spawn_test_unit("warrior", 0, OURS);
        let theirs = game.spawn_test_unit(kind, 1, THEIRS);
        let (ours, theirs) = (&game.units[&ours], &game.units[&theirs]);
        [true, false].map(|attacking| game.leader_strength_against_unit(ours, theirs, attacking))
    };
    assert_eq!(against(BaseRuleset::Bbg, "legion"), [7.0; 2]);
    assert_eq!(against(BaseRuleset::Bbg, "swordsman"), [0.0; 2]);
    assert_eq!(against(BaseRuleset::Civ6, "legion"), [0.0; 2]);
}

/// 3 for every attack, on a city too, and no Movement after a Surprise War.
#[cfg(any())]
fn cyrus_attacks_better_in_any_war() {
    let mut game = league("Persia");
    assert_eq!(edge(&game), [3.0, 3.0, 0.0, 0.0]);
    let warrior = game.spawn_test_unit("warrior", 0, OURS);
    // The Ancient Warrior also has BBG's -5 against districts.
    assert_eq!(game.ability_against_district(&game.units[&warrior]), -2.0);
    game.players[0].techs.insert(crate::name!("iron_working"));
    assert_eq!(game.ability_against_district(&game.units[&warrior]), 3.0);
    game.leader_declared_war(0, "surprise_war");
    game.turn += 1;
    assert_eq!(game.leader_war_movement(0), 0.0);
    // Nader Shah is somebody else.
    observe(&mut game, "LEADER_NADER_SHAH");
    assert_eq!(game.cyrus_attack_strength(0), 0.0);
}

#[cfg(any())]
fn genghis_khans_strength_is_for_light_cavalry_and_keshigs() {
    let mut game = league("Mongolia");
    for (kind, strength) in [("horseman", 3.0), ("keshig", 3.0), ("knight", 0.0)] {
        let unit = game.spawn_test_unit(kind, 0, OURS);
        let has = |game: &Game| game.unit_strength(&game.units[&unit], false);
        let with = has(&game);
        game.players[0].civ = "Rome".into();
        assert_eq!(with - has(&game), strength, "{kind}");
        assert_eq!(game.mongolian_cavalry_strength(&game.units[&unit]), 0.0);
        game.players[0].civ = "Mongolia".into();
        game.remove_unit(unit);
    }
}

/// An alliance pays Gilgamesh for its level, whoever he fights, and his ally
/// nothing.
#[cfg(any())]
fn gilgamesh_is_paid_for_the_level_of_an_alliance() {
    let mut game = league("Sumeria");
    let foe = game.spawn_test_unit("warrior", 1, THEIRS);
    let ours = game.spawn_test_unit("warrior", 0, OURS);
    game.players[0].government = Some("chiefdom".into());
    let influence = |game: &Game| {
        let mut game = game.clone();
        let before = game.players[0].influence;
        game.process_influence(0);
        game.players[0].influence - before
    };
    let alone = influence(&game);
    for (one, other) in [(0, 1), (1, 0)] {
        let alliance = AllianceState {
            kind: "research".to_string(),
            points: 0.0,
            level: 2,
            ends: game.turn + 30,
        };
        game.players[one].alliances.insert(other, alliance);
    }
    let strength = |game: &Game, unit: u32| game.leader_unit_strength(&game.units[&unit]);
    assert_eq!(strength(&game, ours), 2.0);
    assert_eq!(strength(&game, foe), 0.0);
    assert_eq!(influence(&game) - alone, 4.0);
    game.turn += 30;
    assert_eq!(strength(&game, ours), 0.0);
}

#[cfg(any())]
fn a_nihang_has_twelve_from_each_building() {
    for (ruleset, each) in [(BaseRuleset::Bbg, 12.0), (BaseRuleset::Civ6, 15.0)] {
        let mut game = board_by(ruleset, "Rome");
        let city = game.found_city_for(0, (9, 4), None);
        let nihang = game.spawn_test_unit("nihang", 0, OURS);
        let before = game.unit_strength(&game.units[&nihang], false);
        let city = game.cities.get_mut(&city).unwrap();
        city.buildings.push(crate::name!("barracks"));
        game.board_written();
        let after = game.unit_strength(&game.units[&nihang], false);
        assert_eq!(after - before, each, "{ruleset:?}");
    }
}
