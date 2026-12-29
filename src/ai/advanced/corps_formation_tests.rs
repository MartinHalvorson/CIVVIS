//! Unit tests for wide-empire Corps/Armies formation, strategic-upkeep
//! compression, survivor placement, and nearby twin rendezvous
//! (`corps_formation.rs`).

use super::*;
use crate::hex::offset_to_axial;

fn wide_empire_board(cities: usize) -> Game {
    let mut g = Game::new_full(2, 48, 24, 96_201, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let all: Vec<Pos> = g.map.tiles.values().map(|tile| tile.pos).collect();
    g.players[0].explored.extend(all);
    for i in 0..cities {
        let x = 2 + (i as i32 % 6) * 6;
        let y = 2 + (i as i32 / 6) * 6;
        g.found_city_for(0, offset_to_axial(x, y), None);
    }
    g.found_city_for(1, offset_to_axial(42, 20), None);
    g.current = 0;
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].civics.insert(crate::name!("mobilization"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    g
}

#[cfg(any())]
fn wide_empire_planning_seat_forms_corps_where_legacy_reserve_blocked_it() {
    let mut g = wide_empire_board(12);
    // 10 total military units across 12 cities: legacy reserve = 12 + 3 = 15,
    // so legacy forms 0 Corps; planning caps reserve at 7 and forms Corps.
    for x in [3, 6, 9, 12, 15, 18, 21, 24] {
        g.spawn_test_unit("infantry", 0, offset_to_axial(x, 18));
    }
    let tank_a = g.spawn_test_unit("tank", 0, offset_to_axial(30, 18));
    let tank_b = g.spawn_test_unit("tank", 0, offset_to_axial(31, 18));
    g.board_written();

    let mut legacy_board = g.clone();
    AdvancedAi::legacy().advanced_formations(&mut legacy_board, 0);
    assert_eq!(
        legacy_board.units[&tank_a].formation, 0,
        "legacy reserve = cities + 3 blocks all Corps on a 12-city empire with 10 units"
    );

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    planning.advanced_formations(&mut g, 0);
    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "tank" && u.formation == 1),
        "planning seat must combine adjacent Tanks into a Tank Corps on a 12-city empire"
    );
    assert!(
        !g.units.contains_key(&tank_a) || !g.units.contains_key(&tank_b),
        "one constituent Tank should be consumed into the Corps"
    );
}

#[cfg(any())]
fn nearby_tanks_two_tiles_apart_step_together_and_merge_same_turn() {
    let mut g = wide_empire_board(4);
    for x in [3, 6, 9, 12, 15, 18] {
        g.spawn_test_unit("infantry", 0, offset_to_axial(x, 16));
    }
    let rear_tank = g.spawn_test_unit("tank", 0, offset_to_axial(24, 18));
    let front_pos = offset_to_axial(26, 18);
    let front_tank = g.spawn_test_unit("tank", 0, front_pos);
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    planning.advanced_formations(&mut g, 0);

    assert!(
        g.units
            .get(&front_tank)
            .is_some_and(|u| u.formation == 1 && u.pos == front_pos),
        "rear Tank at distance 2 should step adjacent and merge into a Corps at the forward Tank's tile"
    );
    assert!(!g.units.contains_key(&rear_tank));
}

#[cfg(any())]
fn league_planning_brings_spanish_galleys_together_only_after_mercenaries() {
    use crate::setup::BaseRuleset;
    for ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = wide_empire_board(4);
        g.base_ruleset = ruleset;
        g.rules = crate::rules::Rules::base(ruleset);
        g.players[0].civ = "Spain".into();
        g.players[0].civics.clear();
        for x in [3, 6, 9, 12, 15, 18] {
            g.spawn_test_unit("infantry", 0, offset_to_axial(x, 16));
        }
        for x in 24..=26 {
            let at = offset_to_axial(x, 18);
            let mut sea = crate::world::Tile::new(at);
            sea.terrain = crate::name!("coast");
            *g.map.tiles.get_mut(&at).unwrap() = sea;
        }
        for x in [24, 26] {
            g.spawn_test_unit("galley", 0, offset_to_axial(x, 18));
        }
        g.board_written();
        let planning = AdvancedAi::targeting(VictoryTarget::Domination);
        for (civic, expected) in [("mercantilism", false), ("mercenaries", true)] {
            let mut board = g.clone();
            board.players[0].civics.insert(Name::new(civic));
            planning.advanced_formations(&mut board, 0);
            let fleet = board
                .units
                .values()
                .any(|u| u.kind == "galley" && u.formation == 1);
            assert_eq!(fleet, expected, "{ruleset:?} {civic}");
            if !expected {
                assert!(board
                    .units
                    .values()
                    .filter(|u| u.kind == "galley")
                    .all(|u| u.pos == g.units[&u.id].pos));
            }
        }
    }
}

#[cfg(any())]
fn strategic_resource_shortage_compresses_oil_units_down_to_relief_reserve() {
    let mut g = wide_empire_board(6);
    // Only 5 military units (below ordinary reserve 7), with 0 Oil stockpile:
    // combining two Tanks halves Oil upkeep so planning merges them down to 4 bodies.
    for x in [3, 6, 9] {
        g.spawn_test_unit("infantry", 0, offset_to_axial(x, 16));
    }
    let tank_a = g.spawn_test_unit("tank", 0, offset_to_axial(20, 18));
    let tank_b = g.spawn_test_unit("tank", 0, offset_to_axial(21, 18));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 0.0);
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Culture);
    planning.advanced_formations(&mut g, 0);

    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "tank" && u.formation == 1),
        "oil-starved Tanks must combine into a Corps to halve strategic upkeep"
    );
    assert!(!g.units.contains_key(&tank_a) || !g.units.contains_key(&tank_b));
}

/// Two Tanks two tiles apart would march together: not when one of them guards
/// a Settler, and not with an enemy soldier close to either.
#[cfg(any())]
fn a_settlers_guard_and_engaged_twins_do_not_march_off_to_merge() {
    let rear = offset_to_axial(24, 18);
    let front = offset_to_axial(26, 18);
    for case in ["free", "guard", "engaged", "adjacent guard"] {
        let mut g = wide_empire_board(4);
        for x in [3, 6, 9, 12, 15, 18] {
            g.spawn_test_unit("infantry", 0, offset_to_axial(x, 16));
        }
        let start = if case == "adjacent guard" {
            offset_to_axial(25, 18)
        } else {
            rear
        };
        let rear_tank = g.spawn_test_unit("tank", 0, start);
        let front_tank = g.spawn_test_unit("tank", 0, front);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        if case.ends_with("guard") {
            let settler = g.spawn_test_unit("settler", 0, start);
            ai.settler_guards.insert(settler, rear_tank);
        }
        if case == "engaged" {
            g.spawn_test_unit("infantry", 1, offset_to_axial(28, 18));
        }
        g.board_written();
        ai.advanced_formations(&mut g, 0);
        assert_eq!(!g.units.contains_key(&rear_tank), case == "free", "{case}");
        if case != "free" {
            assert_eq!(g.units[&rear_tank].pos, start, "{case}");
            assert_eq!(g.units[&front_tank].formation, 0, "{case}");
        }
    }
}

/// Iron is paid when a Swordsman is made: an empty stock is no reason to merge
/// a small army down to three bodies.
#[cfg(any())]
fn units_that_burn_no_fuel_keep_the_ordinary_reserve() {
    let mut g = wide_empire_board(6);
    for x in [3, 6, 9] {
        g.spawn_test_unit("infantry", 0, offset_to_axial(x, 16));
    }
    let first = g.spawn_test_unit("swordsman", 0, offset_to_axial(20, 18));
    let second = g.spawn_test_unit("swordsman", 0, offset_to_axial(21, 18));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 0.0);
    g.board_written();
    assert!(g.can_combine_units(0, first, second).is_some());
    AdvancedAi::targeting(VictoryTarget::Culture).advanced_formations(&mut g, 0);
    assert!(g.units.contains_key(&first) && g.units.contains_key(&second));
}
