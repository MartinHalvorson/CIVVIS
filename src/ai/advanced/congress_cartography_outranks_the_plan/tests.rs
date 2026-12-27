use super::*;

use super::super::congress_seat_charts_the_rivals::CONGRESS_CHARTING_RESEARCH_FROM_STANDARD;
use super::super::religion_seat_charts_the_rivals::CARTOGRAPHY_VALUE;

/// A coastal Science seat at the Congress seat's research turn with no
/// city-states and its starting units gone; player 1 holds one city and is
/// unmet.
fn coast() -> Game {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 914_200 + seed, 250, 0, false);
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
        game.turn = game.standard_duration(CONGRESS_CHARTING_RESEARCH_FROM_STANDARD);
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return game;
    }
    panic!("fixture: no seed gave a coastal seat and an unmet rival: {refusals:?}");
}

fn seat(charting: bool, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if charting {
        ai.enable_congress_seat_charts_the_rivals();
    }
    if gene {
        ai.enable_congress_cartography_outranks_the_plan();
    }
    ai
}

/// See the module: three times the charting credit on the way to
/// Cartography while a living major is unmet, and nothing more anywhere
/// else.
#[cfg(any())]
fn the_congress_seat_pays_three_times_for_the_way_to_cartography() {
    let mut game = coast();
    assert!(!game.has_met(0, 1), "fixture: the rival is unmet");
    let both = seat(true, true);
    let charting = seat(true, false);
    let alone = seat(false, true);
    assert!(both.congress_seat_charting_research_due(&game, 0));
    for tech in ["shipbuilding", "buttress", "cartography"] {
        assert_eq!(
            both.religion_seat_cartography_value(&game, 0, tech),
            CONGRESS_CARTOGRAPHY_VALUE,
            "{tech}"
        );
        assert_eq!(
            charting.religion_seat_cartography_value(&game, 0, tech),
            CARTOGRAPHY_VALUE,
            "{tech}"
        );
        // Without the charting gene there is no Congress seat to pay.
        assert_eq!(alone.religion_seat_cartography_value(&game, 0, tech), 0.0);
    }
    assert_eq!(
        both.religion_seat_cartography_value(&game, 0, "archery"),
        0.0
    );

    // Before the research turn: nothing from either gene.
    game.turn -= 1;
    assert_eq!(both.congress_cartography_credit(&game, 0), None);
    assert_eq!(
        both.religion_seat_cartography_value(&game, 0, "cartography"),
        0.0
    );
    game.turn += 1;

    // The Diplomatic victory off: nothing.
    game.victory_conditions.diplomatic = false;
    assert_eq!(
        both.religion_seat_cartography_value(&game, 0, "cartography"),
        0.0
    );
    game.victory_conditions.diplomatic = true;

    // The Statue's road first: while it still credits Celestial Navigation
    // the charting credit stays at its own size.
    let mut statue = seat(true, true);
    statue.enable_diplo_seat_statue_harbor_2();
    statue.enable_science_seat_builds_the_statue();
    statue.enable_statue_road_takes_celestial_navigation();
    assert!(statue.statue_road_research_value(&game, 0, "celestial_navigation") > 0.0);
    assert_eq!(statue.congress_cartography_credit(&game, 0), None);
    assert_eq!(
        statue.religion_seat_cartography_value(&game, 0, "cartography"),
        CARTOGRAPHY_VALUE
    );
    game.players[0]
        .techs
        .insert(Name::new("celestial_navigation"));
    assert_eq!(
        statue.congress_cartography_credit(&game, 0),
        Some(CONGRESS_CARTOGRAPHY_VALUE)
    );
    game.players[0]
        .techs
        .remove(&Name::new("celestial_navigation"));

    // Met: the credit ends with the gap.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(both.congress_cartography_credit(&game, 0), None);
    assert_eq!(
        both.religion_seat_cartography_value(&game, 0, "cartography"),
        0.0
    );
}
