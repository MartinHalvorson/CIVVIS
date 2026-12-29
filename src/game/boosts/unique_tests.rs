//! What the host counts for a boost, as `docs/FIDELITY.md` has it in "What a
//! boost counts".
use super::super::combat_scenarios::controlled_game;
use super::*;

fn met(game: &Game, node: &str) -> bool {
    let techs = game.rules.techs.get(node);
    let spec = techs.or_else(|| game.rules.civics.get(node)).unwrap();
    game.boost_met(0, spec.boost.as_ref().unwrap())
}

/// A board of plains with a city of ours on it, at peace with everyone.
fn board(civ: &str) -> (Game, u32, Vec<Pos>) {
    let (mut game, center, ring) = controlled_game(727_811);
    game.players[0].civ = civ.into();
    let city = game.found_city_for(0, center, None);
    (game, city, ring)
}

#[cfg(any())]
fn a_civilization_s_own_unit_counts_and_the_one_it_replaces_does_not() {
    for (civ, unit, node, needed, counts) in [
        ("Rome", "archer", "machinery", 3, true),
        ("Nubia", "pitati_archer", "machinery", 3, true),
        ("Nubia", "archer", "machinery", 3, false),
        ("Rome", "pitati_archer", "machinery", 3, false),
        ("England", "redcoat", "replaceable_parts", 3, true),
        ("Korea", "hwacha", "scorched_earth", 2, true),
        ("Portugal", "nau", "exploration", 2, true),
    ] {
        let (mut game, _, ring) = board(civ);
        if unit == "redcoat" {
            let home = Arc::make_mut(&mut game.host);
            Arc::make_mut(&mut home.observed_leader_types).insert(0, "LEADER_VICTORIA".into());
        }
        for &pos in &ring[..needed] {
            assert!(!met(&game, node), "{civ} {unit}");
            game.spawn_test_unit(unit, 0, pos);
        }
        assert_eq!(met(&game, node), counts, "{civ} {unit}");
    }
}

#[cfg(any())]
fn a_civilization_s_own_building_counts_as_the_one_it_replaces() {
    for (building, plain, node) in [
        ("palgum", "water_mill", "construction"),
        ("sukiennice", "market", "guilds"),
        ("film_studio", "broadcast_center", "satellites"),
    ] {
        let (mut game, city, _) = board("Rome");
        let far = *(game.map.tiles.keys())
            .find(|&&pos| game.wdist(pos, game.cities[&city].pos) == 6)
            .unwrap();
        let second = game.found_city_for(0, far, None);
        let mut held = [city, second].into_iter();
        let needed = if node == "construction" { 1 } else { 2 };
        for (n, id) in held.by_ref().take(needed).enumerate() {
            assert!(!met(&game, node), "{building} {n}");
            let built = [building, plain][n];
            let city = game.cities.get_mut(&id).unwrap();
            city.buildings.push(Name::new(built));
        }
        assert!(met(&game, node), "{building}");
    }
}

#[cfg(any())]
fn a_boost_by_government_asks_for_its_tier_and_not_for_slots() {
    let (mut game, city, _) = board("Rome");
    for (government, castles, computers, governance) in [
        ("classical_republic", false, false, false),
        ("monarchy", true, false, false),
        ("communism", false, true, false),
        ("digital_democracy", false, false, true),
    ] {
        game.players[0].government = Some(government.into());
        // Two Wonders with a slot each, and a Monarchy holds eight.
        let pos = game.cities[&city].pos;
        for wonder in ["alhambra", "forbidden_city"] {
            let city = game.cities.get_mut(&city).unwrap();
            city.wonders.insert(Name::new(wonder), pos);
        }
        game.board_written();
        let slots = game.gov_slots(0);
        let held = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        assert!(government != "monarchy" || held >= 8, "{held}");
        assert_eq!(met(&game, "castles"), castles, "{government}");
        assert_eq!(met(&game, "computers"), computers, "{government}");
        assert_eq!(
            met(&game, "near_future_governance"),
            governance,
            "{government}"
        );
    }
}

#[cfg(any())]
fn three_corps_are_corps_on_land_and_three_armies_may_be_armadas() {
    let check = |units: [(&str, u8); 3], corps, armies| {
        let (mut game, _, ring) = board("Rome");
        for (n, (kind, formation)) in units.into_iter().enumerate() {
            let id = game.spawn_test_unit(kind, 0, ring[n]);
            game.units.get_mut(&id).unwrap().formation = formation;
        }
        assert_eq!(met(&game, "mobilization"), corps, "{units:?}");
        assert_eq!(met(&game, "combined_arms"), armies, "{units:?}");
    };
    check([("infantry", 1); 3], true, false);
    check(
        [("infantry", 1), ("infantry", 1), ("infantry", 2)],
        false,
        false,
    );
    check(
        [("infantry", 1), ("infantry", 1), ("ironclad", 1)],
        false,
        false,
    );
    check(
        [("infantry", 2), ("infantry", 2), ("ironclad", 2)],
        false,
        true,
    );
}

#[cfg(any())]
fn craftsmanship_counts_the_tiles_that_stand_improved() {
    let (mut game, _, ring) = board("Rome");
    for pos in &ring[..3] {
        assert!(!met(&game, "craftsmanship"));
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.improvement = Some(crate::name!("farm"));
    }
    assert!(met(&game, "craftsmanship"));
    game.map.tiles.get_mut(&ring[0]).unwrap().pillaged = true;
    assert!(!met(&game, "craftsmanship"));
}

#[cfg(any())]
fn plastics_asks_for_an_oil_well_and_not_for_a_rig_at_sea() {
    let (mut game, _, ring) = board("Rome");
    game.players[0].techs.insert(crate::name!("refining"));
    for (improvement, brings) in [("offshore_oil_rig", false), ("oil_well", true)] {
        let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
        tile.resource = Some(crate::name!("oil"));
        tile.improvement = Some(Name::new(improvement));
        assert_eq!(met(&game, "plastics"), brings, "{improvement}");
    }
}

#[cfg(any())]
fn a_kill_by_a_civilization_s_own_unit_is_the_plain_unit_s_too() {
    for (civ, unit, node) in [
        ("Greece", "hoplite", "military_tactics"),
        ("Mali", "mandekalu_cavalry", "military_science"),
        ("Spain", "conquistador", "square_rigging"),
    ] {
        for searching in [false, true] {
            let (mut game, _, ring) = board(civ);
            game.visibility_suppressed = searching;
            let victim = game.spawn_test_unit("warrior", 1, ring[0]);
            let victim = game.units[&victim].clone();
            game.record_kill(0, Some("swordsman"), &victim);
            assert!(!met(&game, node), "{unit}");
            game.record_kill(0, Some(unit), &victim);
            assert!(met(&game, node), "{unit}");
        }
    }
    let (mut game, _, ring) = board("Rome");
    let victim = game.spawn_test_unit("p51_mustang", 1, ring[0]);
    let victim = game.units[&victim].clone();
    game.record_kill(0, None, &victim);
    assert!(met(&game, "guidance_systems"));
}

#[cfg(any())]
fn guidance_systems_follows_the_fighter_on_the_correct_side_in_search_too() {
    use crate::setup::BaseRuleset;

    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut board, _, ring) = board("America");
        board.base_ruleset = base;
        board.rules = Rules::base(base);
        for (weapon, victim, expected) in [
            ("fighter", "warrior", base.uses_bbg()),
            ("p51_mustang", "warrior", base.uses_bbg()),
            ("bomber", "p51_mustang", !base.uses_bbg()),
            ("bomber", "warrior", false),
        ] {
            for mut game in [board.clone(), board.speculative_clone()] {
                let id = game.spawn_test_unit(victim, 1, ring[0]);
                let fallen = game.units[&id].clone();
                game.record_kill(0, Some(weapon), &fallen);
                game.check_boosts(0);
                assert_eq!(
                    game.players[0]
                        .boosted_techs
                        .contains(&crate::name!("guidance_systems")),
                    expected,
                    "{base:?} {weapon} vs {victim}, search={}",
                    game.visibility_suppressed
                );
            }
        }
    }
}

#[cfg(any())]
fn a_knight_that_takes_a_city_has_its_kill() {
    let (mut game, center, ring) = controlled_game(727_812);
    let city = game.found_city_for(1, center, None);
    let guard = game.cities.get_mut(&city).unwrap();
    (guard.hp, guard.wall_hp) = (1, 0);
    let knight = game.spawn_test_unit("knight", 0, ring[0]);
    game.at_war.insert(pair(0, 1));
    assert!(!met(&game, "military_science"));
    let attack = Action::Attack {
        unit: knight,
        target: center,
    };
    game.apply(0, &attack).unwrap();
    assert_eq!(game.cities[&city].owner, 0);
    assert!(met(&game, "military_science"));
}
