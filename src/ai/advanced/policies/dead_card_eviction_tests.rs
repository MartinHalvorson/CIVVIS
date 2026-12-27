//! Unit tests for all-lane dead policy eviction (`dead_card_eviction.rs`).

use super::*;

fn base_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 32, 20, 77_311, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
    }
    let cap = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
    g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
    g.turn = 55;
    for civic in [
        "code_of_laws",
        "craftsmanship",
        "foreign_trade",
        "early_empire",
        "state_workforce",
        "political_philosophy",
        "games_and_recreation",
        "military_tradition",
    ] {
        if g.rules.civics.contains_key(civic) {
            g.players[0].civics.insert(Name::new(civic));
        }
    }
    g.board_written();
    (g, cap)
}

#[test]
fn post_pantheon_god_king_is_evicted_on_diplomacy_seat() {
    let (mut g, cap) = base_board();
    g.players[0].government = Some("classical_republic".into());
    g.players[0].pantheon = Some("religious_settlements".into());
    g.players[0].policies = [
        "urban_planning",
        "god_king",
        "charismatic_leader",
        "strategos",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    // Give the capital a Campus so Natural Philosophy is a live Economic replacement.
    crate::game::install_test_district(&mut g, cap, "campus");
    g.players[0].civics.insert(crate::name!("recorded_history"));
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Diplomacy);

    assert!(
        !g.players[0].policies.contains(&crate::name!("god_king")),
        "post-Pantheon dead god_king must be evicted when a live Economic card is available; got {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("natural_philosophy")),
        "natural_philosophy should claim the evicted god_king slot; got {:?}",
        g.players[0].policies
    );
}

#[test]
fn pre_pantheon_god_king_stays_protected_for_expansion_pantheon() {
    let (mut g, cap) = base_board();
    g.players[0].government = Some("chiefdom".into());
    g.players[0].pantheon = None;
    g.players[0].faith = 5.0;
    g.players[0].policies = ["discipline", "god_king"]
        .into_iter()
        .map(Name::new)
        .collect();
    crate::game::install_test_district(&mut g, cap, "campus");
    g.players[0].civics.insert(crate::name!("recorded_history"));
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_expansion_pantheon();
    ai.strategic_policies(&mut g, 0, GrandStrategy::Diplomacy);

    assert!(
        g.players[0].policies.contains(&crate::name!("god_king")),
        "god_king must stay protected while it is still buying the Pantheon; got {:?}",
        g.players[0].policies
    );
}

#[test]
fn zero_ship_maritime_industries_is_evicted_on_domination_seat() {
    let (mut g, cap) = base_board();
    g.players[0].government = Some("chiefdom".into());
    g.players[0].policies = ["maritime_industries", "urban_planning"]
        .into_iter()
        .map(Name::new)
        .collect();
    g.cities.get_mut(&cap).unwrap().queue = vec![Item::Building {
        building: crate::name!("monument"),
    }];
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);

    assert!(
        !g.players[0]
            .policies
            .contains(&crate::name!("maritime_industries")),
        "maritime_industries must be evicted when zero cities train a naval unit; got {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("discipline")),
        "discipline should replace zero-ship maritime_industries in the Military slot; got {:?}",
        g.players[0].policies
    );
}

#[test]
fn active_galley_build_keeps_maritime_industries() {
    let (mut g, cap) = base_board();
    g.players[0].government = Some("chiefdom".into());
    g.players[0].policies = ["maritime_industries", "urban_planning"]
        .into_iter()
        .map(Name::new)
        .collect();
    g.cities.get_mut(&cap).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("galley"),
    }];
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);

    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("maritime_industries")),
        "an actively queued Galley must keep maritime_industries; got {:?}",
        g.players[0].policies
    );
}

#[test]
fn dead_slotted_wonder_and_veterancy_cards_are_evicted_for_planning_seats() {
    let (mut g, cap) = base_board();
    g.players[0].government = Some("classical_republic".into());
    g.players[0].policies = [
        "corvee",
        "urban_planning",
        "charismatic_leader",
        "veterancy",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.cities.get_mut(&cap).unwrap().queue = vec![Item::Building {
        building: crate::name!("granary"),
    }];
    crate::game::install_test_district(&mut g, cap, "campus");
    g.players[0].civics.insert(crate::name!("recorded_history"));
    g.board_written();

    let mut legacy_board = g.clone();
    AdvancedAi::legacy().strategic_policies(&mut legacy_board, 0, GrandStrategy::Diplomacy);
    assert!(
        legacy_board.players[0]
            .policies
            .contains(&crate::name!("corvee")),
        "frozen legacy chair keeps slotted corvee untouched"
    );

    let planning = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    planning.strategic_policies(&mut g, 0, GrandStrategy::Diplomacy);
    assert!(
        !g.players[0].policies.contains(&crate::name!("corvee")),
        "zero-wonder slotted corvee must be evicted; got {:?}",
        g.players[0].policies
    );
    assert!(
        !g.players[0].policies.contains(&crate::name!("veterancy")),
        "zero-encampment/harbor slotted veterancy must be evicted; got {:?}",
        g.players[0].policies
    );
}
