use super::*;

use super::super::congress_seat_charts_the_rivals::CONGRESS_CHARTING_RESEARCH_FROM_STANDARD;

/// A coastal Science seat at the Congress seat's research turn with no
/// city-states and its starting units gone; player 1 holds one city and is
/// unmet.
fn coast() -> Game {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 914_700 + seed, 250, 0, false);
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
        ai.enable_congress_cartography_leads_the_beeline();
    }
    ai
}

fn names(list: &[&str]) -> Vec<Name> {
    list.iter().map(|name| Name::new(name)).collect()
}

/// See the module: on a goal Cartography leads to, the cheapest step on the
/// way to Cartography; on any other goal, and with either gene off, nothing.
#[test]
fn the_rocketry_beeline_takes_the_cartography_branch_first() {
    let mut game = coast();
    assert!(!game.has_met(0, 1), "fixture: the rival is unmet");
    let on = seat(true, true);
    assert!(on.congress_seat_charting_research_due(&game, 0));
    assert!(on.tech_leads_to(&game, "cartography", "rocketry"));
    assert!(!on.tech_leads_to(&game, "cartography", "machinery"));
    // Of these steps toward Rocketry only Currency (120) is also on the way
    // to Cartography; Astrology leads to neither.
    let available = names(&["apprenticeship", "currency", "astrology", "education"]);
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        Some(Name::new("currency"))
    );
    // Cartography itself, once it is the only step on its way.
    let last = names(&["education", "cartography", "apprenticeship"]);
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &last, "rocketry"),
        Some(Name::new("cartography"))
    );
    // A goal Cartography does not lead to: the goal's own pick stands.
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "machinery"),
        None
    );
    // No step on the way to Cartography is available: nothing.
    let none = names(&["apprenticeship", "astrology"]);
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &none, "rocketry"),
        None
    );
    // Either gene off: nothing.
    assert_eq!(
        seat(true, false).congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );
    assert_eq!(
        seat(false, true).congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );

    // Before the research turn: nothing.
    game.turn -= 1;
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );
    game.turn += 1;

    // The Diplomatic victory off: nothing.
    game.victory_conditions.diplomatic = false;
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );
    game.victory_conditions.diplomatic = true;

    // Cartography known: nothing left to lead.
    game.players[0].techs.insert(Name::new("cartography"));
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );
    game.players[0].techs.remove(&Name::new("cartography"));

    // Met: the gap is closed.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(
        on.congress_cartography_beeline_step(&game, 0, &available, "rocketry"),
        None
    );
}
