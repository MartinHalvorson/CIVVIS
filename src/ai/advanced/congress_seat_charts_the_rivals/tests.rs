use super::*;

use super::super::religion_seat_charts_the_rivals::CARTOGRAPHY_VALUE;

/// A coastal Science seat at turn 60 standard with no city-states and its
/// starting units gone; player 1 holds one city and is unmet.
fn coast() -> Game {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 912_400 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let Some(home) = land.iter().copied().find(|pos| {
            game.nbrs(*pos).into_iter().any(|next| {
                game.map
                    .get(next)
                    .is_some_and(|tile| game.rules.is_water(tile))
            })
        }) else {
            refusals.push(format!("{seed}: no coastal site"));
            continue;
        };
        let Some(site) = land.iter().copied().find(|pos| game.wdist(*pos, home) >= 8) else {
            refusals.push(format!("{seed}: no room for the rival"));
            continue;
        };
        game.place_city(0, home, None);
        game.place_city(1, site, None);
        game.players[0].met.remove(&1);
        game.players[1].met.remove(&0);
        game.turn = 60;
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return game;
    }
    panic!("fixture: no seed gave a coastal seat and an unmet rival: {refusals:?}");
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_congress_seat_charts_the_rivals();
    }
    ai
}

/// See the module: the gene's seat is a lane charting seat while a living
/// major is unmet, the Diplomatic victory is on and the opening is past.
#[cfg(any())]
fn an_unmet_major_makes_a_congress_seat_chart() {
    let mut game = coast();
    assert!(!game.has_met(0, 1), "fixture: the rival is unmet");
    assert_eq!(BasicAi::contact_fleet_missing_majors(&game, 0).0, 1);
    let on = seat(true);
    let off = seat(false);
    assert!(on.congress_seat_charts_the_rivals_active(&game, 0));
    assert!(on.lane_charts_the_water(&game, 0));
    assert!(on.seat_charts_the_water(&game, 0));
    assert!(!off.lane_charts_the_water(&game, 0));
    assert!(!off.seat_charts_the_water(&game, 0));
    // A Science seat on its own has no other lane gene here.
    assert!(!seat(true).religion_seat_charts_the_rivals_active(&game, 0));

    // The Diplomatic victory off: nothing.
    game.victory_conditions.diplomatic = false;
    assert!(!on.congress_seat_charts_the_rivals_active(&game, 0));
    assert!(!on.seat_charts_the_water(&game, 0));
    game.victory_conditions.diplomatic = true;

    // Before the opening is past: nothing.
    game.turn = game.standard_duration(CHARTING_FROM_STANDARD) - 1;
    assert!(!on.congress_seat_charts_the_rivals_active(&game, 0));
    game.turn = 60;

    // Met (located or not): the ballot offers the rival, the gene stands
    // down.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert!(!on.congress_seat_charts_the_rivals_active(&game, 0));
    assert!(!on.seat_charts_the_water(&game, 0));
}

/// The Religion seat's charting parts act for the gene's seat: Cartography's
/// road from its own research turn, the hull at Buttress.
#[cfg(any())]
fn the_way_to_cartography_and_the_early_hull() {
    let mut game = coast();
    let on = seat(true);
    let off = seat(false);
    // Past the opening, before the research turn: the hull parts act, the
    // Science seat's own research comes first.
    game.turn = game.standard_duration(CONGRESS_CHARTING_RESEARCH_FROM_STANDARD) - 1;
    assert!(on.congress_seat_charts_the_rivals_active(&game, 0));
    assert!(!on.congress_seat_charting_research_due(&game, 0));
    assert_eq!(
        on.religion_seat_cartography_value(&game, 0, "shipbuilding"),
        0.0
    );
    game.turn = game.standard_duration(CONGRESS_CHARTING_RESEARCH_FROM_STANDARD);
    assert!(on.congress_seat_charting_research_due(&game, 0));
    for tech in ["shipbuilding", "buttress", "cartography"] {
        assert_eq!(
            on.religion_seat_cartography_value(&game, 0, tech),
            CARTOGRAPHY_VALUE,
            "{tech}"
        );
        assert_eq!(off.religion_seat_cartography_value(&game, 0, tech), 0.0);
    }
    assert_eq!(on.religion_seat_cartography_value(&game, 0, "archery"), 0.0);
    assert!(!on.religion_seat_hull_before_cartography(&game, 0));
    game.players[0].techs.insert(Name::new("buttress"));
    assert!(on.religion_seat_hull_before_cartography(&game, 0));
    assert!(!off.religion_seat_hull_before_cartography(&game, 0));
    game.players[0].techs.insert(Name::new("cartography"));
    assert_eq!(
        on.religion_seat_cartography_value(&game, 0, "shipbuilding"),
        0.0
    );
    // Met: the credit ends with the gap.
    game.players[0].techs.remove(&Name::new("cartography"));
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(
        on.religion_seat_cartography_value(&game, 0, "shipbuilding"),
        0.0
    );
}
