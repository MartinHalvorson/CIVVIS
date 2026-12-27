use super::*;

/// Three majors with one coastal city of ours; we have met player 1 and not
/// player 2, and founded a religion.
fn founder() -> Game {
    for seed in 0..60u64 {
        let mut game = Game::new_full(3, 40, 24, 911_300 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        land.sort_unstable();
        let is_water = |pos: Pos| {
            game.map
                .get(pos)
                .is_some_and(|tile| game.rules.is_water(tile))
        };
        let Some(home) = land
            .into_iter()
            .find(|pos| game.nbrs(*pos).into_iter().any(is_water))
        else {
            continue;
        };
        game.place_city(0, home, None);
        game.players[0].religion = Some("Buddhism".to_string());
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        game.turn = 40;
        if BasicAi::empire_is_coastal(&game, 0) {
            return game;
        }
    }
    panic!("no seed gave a coastal founder");
}

fn seat(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_religion_founder_heads_for_the_ocean();
    ai
}

#[cfg(any())]
fn a_coastal_founder_with_a_rival_to_meet_needs_the_ocean() {
    let game = founder();
    let ai = seat(VictoryTarget::Religion);
    assert!(ai.religion_founder_needs_the_ocean(&game, 0));

    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!off.religion_founder_needs_the_ocean(&game, 0));
    assert!(!seat(VictoryTarget::Culture).religion_founder_needs_the_ocean(&game, 0));

    let mut unfounded = game.clone();
    unfounded.players[0].religion = None;
    assert!(!ai.religion_founder_needs_the_ocean(&unfounded, 0));

    let mut known = game.clone();
    known.players[0].techs.insert(crate::name!("cartography"));
    assert!(!ai.religion_founder_needs_the_ocean(&known, 0));

    let mut all_met = game.clone();
    all_met.players[0].met.insert(2);
    all_met.players[2].met.insert(0);
    assert!(!ai.religion_founder_needs_the_ocean(&all_met, 0));

    let mut at_war = game;
    at_war.at_war.insert((0, 1));
    assert!(at_war.at_war_with_a_major(0));
    assert!(!ai.religion_founder_needs_the_ocean(&at_war, 0));
}

#[cfg(any())]
fn its_research_walks_the_way_to_cartography_unless_a_city_is_threatened() {
    let mut game = founder();
    for tech in ["pottery", "mining", "animal_husbandry", "astrology"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.board_written();
    let ai = seat(VictoryTarget::Religion);
    let choose = |ai: &AdvancedAi, game: &Game, threatened_city| {
        let mut turn = game.clone();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Religion,
            target_player: None,
            target_city: None,
            threatened_city,
            desired_cities: 1,
            assessed_turn: turn.turn,
        };
        ai.clone().advanced_research(&mut turn, 0, &plan);
        turn.players[0].research.clone().expect("a technology")
    };
    // Research until Cartography is known; how many steps led elsewhere.
    let detours = |ai: &AdvancedAi| {
        let mut game = game.clone();
        let mut elsewhere = 0;
        for _ in 0..80 {
            let step = choose(ai, &game, None);
            elsewhere += usize::from(!ai.tech_leads_to(&game, step.as_str(), "cartography"));
            game.players[0].techs.insert(Name::new(step.as_str()));
            game.board_written();
            if step.as_str() == "cartography" {
                return elsewhere;
            }
        }
        panic!("Cartography was never learned");
    };
    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(detours(&ai), 0);
    assert!(detours(&off) > 0);

    let city = game.player_city_ids(0)[0];
    assert_eq!(
        choose(&ai, &game, Some(city)),
        choose(&off, &game, Some(city))
    );
}
