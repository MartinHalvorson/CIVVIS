use super::*;

/// A coastal seat with one city, its starting units gone, at the gene's
/// first turn.
fn coast() -> Game {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 913_500 + seed, 250, 0, false);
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
        game.place_city(0, home, None);
        game.turn = game.standard_duration(STATUE_ROAD_FROM_STANDARD);
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return game;
    }
    panic!("fixture: no seed gave a coastal seat: {refusals:?}");
}

/// A seat aiming at `target` with the Statue genes the live genome carries,
/// and this gene when `gene`.
fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_diplo_seat_statue_harbor_2();
    ai.enable_science_seat_builds_the_statue();
    ai.enable_culture_and_religion_build_the_statue();
    if gene {
        ai.enable_statue_road_takes_celestial_navigation();
    }
    ai
}

/// See the module: the road to Celestial Navigation is credited for a
/// coastal seat that will reach for the Statue, and nothing else is.
#[test]
fn the_statue_seat_takes_the_road_to_the_harbor() {
    let mut game = coast();
    assert!(
        AdvancedAi::statue_still_open(&game),
        "fixture: the Statue is open"
    );
    for target in [
        VictoryTarget::Religion,
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
    ] {
        let on = seat(target, true);
        let off = seat(target, false);
        for tech in ["sailing", "astrology", "celestial_navigation"] {
            assert_eq!(
                on.statue_road_research_value(&game, 0, tech),
                STATUE_ROAD_VALUE,
                "{target:?} {tech}"
            );
            assert_eq!(off.statue_road_research_value(&game, 0, tech), 0.0);
        }
        assert_eq!(on.statue_road_research_value(&game, 0, "shipbuilding"), 0.0);
        assert_eq!(on.statue_road_research_value(&game, 0, "writing"), 0.0);
    }
    let on = seat(VictoryTarget::Religion, true);

    // A seat without the Statue's Harbor claim does not reach for it.
    let mut bare = AdvancedAi::targeting(VictoryTarget::Religion);
    bare.enable_statue_road_takes_celestial_navigation();
    assert_eq!(
        bare.statue_road_research_value(&game, 0, "celestial_navigation"),
        0.0
    );

    // Before turn 60 Online: nothing.
    game.turn -= 1;
    assert_eq!(on.statue_road_research_value(&game, 0, "sailing"), 0.0);
    game.turn += 1;

    // The Diplomatic victory off: the Statue's points count for nothing.
    game.victory_conditions.diplomatic = false;
    assert_eq!(on.statue_road_research_value(&game, 0, "sailing"), 0.0);
    game.victory_conditions.diplomatic = true;

    // Known: nothing left to credit.
    game.players[0]
        .techs
        .insert(Name::new("celestial_navigation"));
    assert_eq!(
        on.statue_road_research_value(&game, 0, "celestial_navigation"),
        0.0
    );
}

/// `production-first` studies its own list until turn 120 Online. A seat that
/// reaches for the Statue takes Celestial Navigation ahead of that list, and
/// one that does not is left with it.
#[test]
fn the_production_opening_takes_the_harbor_first() {
    let mut game = coast();
    game.players[0].techs.insert(Name::new("construction"));
    let goal = |game: &Game, gene: bool| {
        let mut ai = seat(VictoryTarget::Science, gene);
        ai.enable_production_first();
        ai.production_first_tech_goal(game, 0)
    };
    let list = Some(Name::new("apprenticeship"));
    assert_eq!(goal(&game, true), Some(Name::new("celestial_navigation")));
    assert_eq!(goal(&game, false), list);

    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    assert_eq!(goal(&closed, true), list);

    game.players[0]
        .techs
        .insert(Name::new("celestial_navigation"));
    assert_eq!(goal(&game, true), list);
}
