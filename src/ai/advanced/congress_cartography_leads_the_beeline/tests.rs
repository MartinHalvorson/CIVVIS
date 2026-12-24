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

fn step(ai: &AdvancedAi, game: &Game, available: &[Name], goal: &str, pick: &str) -> Option<Name> {
    ai.congress_cartography_beeline_step(
        game,
        0,
        GrandStrategy::Science,
        available,
        goal,
        Some(Name::new(pick)),
    )
}

/// See the module: on a goal Cartography leads to, a pick off Cartography's
/// branch gives way to the cheapest step on it; a pick on the branch, any
/// other goal, and either gene off change nothing.
#[cfg(any())]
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
        step(&on, &game, &available, "rocketry", "apprenticeship"),
        Some(Name::new("currency"))
    );
    // Cartography itself, once it is the only step on its way (034511Z t128).
    let last = names(&["education", "cartography", "apprenticeship"]);
    assert_eq!(
        step(&on, &game, &last, "rocketry", "education"),
        Some(Name::new("cartography"))
    );
    // A pick already on the way to Cartography stands.
    let branch = names(&["shipbuilding", "mathematics", "education"]);
    assert_eq!(step(&on, &game, &branch, "rocketry", "shipbuilding"), None);
    // With goals ordered by value, the best step on the branch.
    let mut by_value = seat(true, true);
    by_value.enable_beeline_orders_by_value();
    let pick = step(&by_value, &game, &branch, "rocketry", "education")
        .expect("a step on Cartography's branch");
    assert!(
        by_value.tech_leads_to(&game, pick.as_str(), "cartography"),
        "{pick:?}"
    );
    // A goal Cartography does not lead to: the goal's own pick stands.
    assert_eq!(
        step(&on, &game, &available, "machinery", "apprenticeship"),
        None
    );
    // No step on the way to Cartography is available: nothing.
    let none = names(&["apprenticeship", "astrology"]);
    assert_eq!(step(&on, &game, &none, "rocketry", "apprenticeship"), None);
    // Either gene off: nothing.
    assert_eq!(
        step(
            &seat(true, false),
            &game,
            &available,
            "rocketry",
            "apprenticeship"
        ),
        None
    );
    assert_eq!(
        step(
            &seat(false, true),
            &game,
            &available,
            "rocketry",
            "apprenticeship"
        ),
        None
    );

    // A pick the Statue's road credits stands.
    let mut statue = seat(true, true);
    statue.enable_diplo_seat_statue_harbor_2();
    statue.enable_science_seat_builds_the_statue();
    statue.enable_statue_road_takes_celestial_navigation();
    assert!(statue.statue_road_research_value(&game, 0, "astrology") > 0.0);
    assert_eq!(
        step(&statue, &game, &available, "rocketry", "astrology"),
        None
    );
    assert_eq!(
        step(&statue, &game, &available, "rocketry", "apprenticeship"),
        Some(Name::new("currency"))
    );

    // Before the research turn: nothing.
    game.turn -= 1;
    assert_eq!(
        step(&on, &game, &available, "rocketry", "apprenticeship"),
        None
    );
    game.turn += 1;

    // The Diplomatic victory off: nothing.
    game.victory_conditions.diplomatic = false;
    assert_eq!(
        step(&on, &game, &available, "rocketry", "apprenticeship"),
        None
    );
    game.victory_conditions.diplomatic = true;

    // Cartography known: nothing left to lead.
    game.players[0].techs.insert(Name::new("cartography"));
    assert_eq!(
        step(&on, &game, &available, "rocketry", "apprenticeship"),
        None
    );
    game.players[0].techs.remove(&Name::new("cartography"));

    // Met: the gap is closed.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    assert_eq!(
        step(&on, &game, &available, "rocketry", "apprenticeship"),
        None
    );
}
