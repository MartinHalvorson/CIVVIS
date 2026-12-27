use super::{AdvancedAi, RaidPrize, RaidWar, VictoryTarget, RAID_WAR_MIN_VALUE, SETTLER_PRIZE};
use crate::game::Game;
use crate::Pos;
use std::sync::Arc;

/// A two-major board with six visible enemy mines inside a warrior's
/// two-turn reach.  It is deliberately a pillage-only opportunity: the
/// score guard, rather than a missing prize or power gate, must decide it.
fn pillage_raid_board() -> Game {
    let mut game = Game::new_full(2, 28, 18, 8_133, 250, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
        game.remove_unit(settler);
    }
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }

    let ours = game.cities[&capitals[0]].pos;
    let theirs = game.cities[&capitals[1]].pos;
    let second_city = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.wdist(*position, ours) >= 3
                && game.wdist(*position, theirs) >= 3)
                .then_some(*position)
        })
        .expect("fixture has a legal second-city tile");
    game.found_city_for(0, second_city, None);

    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for position in positions {
        let water = {
            let tile = game.map.tiles.get(&position).unwrap();
            game.rules.is_water(tile)
        };
        if !water {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.wonder = None;
        }
        game.players[0].explored.insert(position);
    }
    game.record_contact(0, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 30;
    game.current = 0;

    let enemy_city = game.player_city_ids(1)[0];
    let mines: Vec<Pos> = game.cities[&enemy_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| {
            *position != theirs
                && game
                    .map
                    .tiles
                    .get(position)
                    .is_some_and(|tile| !game.rules.is_water(tile))
        })
        .take(6)
        .collect();
    assert_eq!(mines.len(), 6, "fixture capital owns six usable mine tiles");
    for position in mines {
        game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("mine"));
    }
    let warrior_at = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.units_at(*position).is_empty()
                && game.wdist(*position, theirs) == 2)
                .then_some(*position)
        })
        .expect("fixture has a nearby warrior post");
    game.spawn_test_unit("warrior", 0, warrior_at);
    game.world_era = 2;
    game
}

#[cfg(any())]
fn pillage_only_raids_do_not_challenge_a_score_leader() {
    let pillage = [RaidPrize::Pillage {
        pos: (0, 0),
        value: 125.0,
    }];
    assert!(
        !AdvancedAi::raid_prizes_can_challenge_score_leader(272, 479, &pillage),
        "three pillage tiles must not reopen the 272-to-479 live-run loss"
    );
    assert!(
        AdvancedAi::raid_prizes_can_challenge_score_leader(479, 272, &pillage),
        "a score lead still permits a bounded pillage raid"
    );

    let decisive_settler = [RaidPrize::Settler {
        pos: (0, 0),
        value: SETTLER_PRIZE,
    }];
    assert!(
        AdvancedAi::raid_prizes_can_challenge_score_leader(272, 479, &decisive_settler),
        "a capturable Settler remains worth a bounded opportunity against a leader"
    );
}

#[cfg(any())]
fn pillage_raid_selection_respects_the_public_score_lead() {
    let mut game = pillage_raid_board();
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();

    Arc::make_mut(&mut game.observed_score).insert(0, 272);
    Arc::make_mut(&mut game.observed_score).insert(1, 479);
    assert!(
        ai.raid_opportunity(&game, 0).is_none(),
        "a three-mine raid must not reopen the 272-to-479 score-leader loss"
    );

    Arc::make_mut(&mut game.observed_score).insert(0, 479);
    Arc::make_mut(&mut game.observed_score).insert(1, 272);
    assert!(
        ai.raid_opportunity(&game, 0).is_some(),
        "the same legal, power-safe pillage raid remains available at score parity or better"
    );
}

#[cfg(any())]
fn science_target_does_not_open_an_opportunistic_raid() {
    let game = pillage_raid_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();

    assert!(
        ai.raid_opportunity(&game, 0).is_none(),
        "an explicit Science lane must not trade its research race for a raid"
    );
}

#[cfg(any())]
fn peaceful_victory_lanes_do_not_open_an_opportunistic_raid_while_domination_keeps_it() {
    let game = pillage_raid_board();
    for target in [
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
    ] {
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_opportunistic_war();
        ai.enable_raid_pillage_prizes();
        assert!(
            ai.raid_opportunity(&game, 0).is_none(),
            "peaceful lane {target:?} must not trade its lane for an opportunistic surprise raid"
        );
    }
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_opportunistic_war();
    dom.enable_raid_pillage_prizes();
    assert!(
        dom.raid_opportunity(&game, 0).is_some(),
        "Domination keeps opportunistic raids"
    );
}

#[cfg(any())]
fn mountains_between_the_army_and_prizes_do_not_justify_a_war() {
    let mut game = pillage_raid_board();
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war_2();
    ai.enable_raid_pillage_prizes();
    assert!(ai.raid_opportunity(&game, 0).is_some());
    let warrior = game.player_unit_ids(0)[0];
    let here = game.units[&warrior].pos;
    for position in game.nbrs(here) {
        game.map.tiles.get_mut(&position).unwrap().terrain = crate::name!("mountain");
    }
    // The old straight-line valuation still clears the declaration bar.
    let prizes = ai.raid_prizes_against(&game, 0, 1, &ai.raid_strikers(&game, 0));
    assert!(prizes.iter().map(|prize| prize.value()).sum::<f64>() >= super::RAID_WAR_MIN_VALUE);
    assert!(ai.raid_opportunity(&game, 0).is_none());
    ai.enable_opportunistic_war();
    assert!(
        ai.raid_opportunity(&game, 0).is_some(),
        "v1 retains its measured distance-only behavior"
    );
    assert!(!game.is_at_war(0, 1));
}

#[cfg(any())]
fn hypothetical_raid_opens_closed_borders_without_changing_the_real_board() {
    let mut game = pillage_raid_board();
    game.players[1].civics.insert(crate::name!("early_empire"));
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war_2();
    ai.enable_raid_pillage_prizes();
    let warrior = game.player_unit_ids(0)[0];
    let prizes = ai.raid_prizes_against(&game, 0, 1, &ai.raid_strikers(&game, 0));
    assert!(prizes
        .iter()
        .any(|prize| { game.route_distance(warrior, prize.pos(), 0).is_none() }));
    let treasury = game.players[0].gold;
    let position = game.units[&warrior].pos;
    let opportunity = ai
        .raid_opportunity(&game, 0)
        .expect("war opens access to the mines");
    assert!(!opportunity.prizes.is_empty());
    assert!(!game.is_at_war(0, 1));
    assert_eq!(game.players[0].gold, treasury);
    assert_eq!(game.units[&warrior].pos, position);
    assert!(ai.raid_war.is_none());
}

#[cfg(any())]
fn a_visible_settler_behind_an_impassable_ring_is_not_a_war_opportunity() {
    let mut game = pillage_raid_board();
    let mut ai = AdvancedAi::new();
    ai.disable_raid_pillage_prizes();
    ai.enable_opportunistic_war_2();
    let warrior = game.player_unit_ids(0)[0];
    let here = game.units[&warrior].pos;
    let position = game
        .wdisk(here, 2)
        .into_iter()
        .find(|position| {
            game.wdist(here, *position) == 2
                && game.city_at(*position).is_none()
                && game
                    .map
                    .get(*position)
                    .is_some_and(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
                && game.player_can_see(0, *position)
                && game.player_city_ids(0).iter().any(|cid| {
                    game.wdist(game.cities[cid].pos, *position) <= super::RAID_SETTLER_HOME_RADIUS
                })
        })
        .expect("a visible land tile near home");
    game.spawn_test_unit("settler", 1, position);
    assert!(
        ai.raid_opportunity(&game, 0).is_some(),
        "the open route offers a settler"
    );
    // Isolate the soldier rather than the prize: its existing sight still
    // supplies the candidate, but no legal first step can leave this tile.
    for neighbor in game.nbrs(here) {
        game.map.tiles.get_mut(&neighbor).unwrap().terrain = crate::name!("mountain");
    }
    let observer =
        game.nbrs(position)
            .into_iter()
            .find(|neighbor| {
                game.wdist(here, *neighbor) > 1
                    && game.city_at(*neighbor).is_none()
                    && game.map.get(*neighbor).is_some_and(|tile| {
                        !game.rules.is_water(tile) && game.rules.is_passable(tile)
                    })
            })
            .expect("an observer outside the ring");
    game.spawn_test_unit("builder", 0, observer);
    // Civilian vision keeps the target visible without adding a striker.
    let prizes = ai.raid_prizes_against(&game, 0, 1, &ai.raid_strikers(&game, 0));
    assert!(matches!(prizes.as_slice(), [RaidPrize::Settler { .. }]));
    assert!(ai.raid_opportunity(&game, 0).is_none());
}

#[cfg(any())]
fn raid_versions_are_independent_and_mutually_exclusive() {
    use super::super::test_support::opt_in_off_in_both_controllers;
    opt_in_off_in_both_controllers("opportunistic-war-2", |ai| ai.opportunistic_war_2);
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    assert!(ai.opportunistic_war);
    assert!(!ai.opportunistic_war_2);
    ai.enable_opportunistic_war_2();
    assert!(!ai.opportunistic_war);
    assert!(ai.opportunistic_war_2);
    ai.disable_opportunistic_war();
    assert!(ai.opportunistic_war_2, "disabling v1 preserves v2");
    ai.enable_opportunistic_war();
    assert!(!ai.opportunistic_war_2);
    ai.disable_opportunistic_war_2();
    assert!(ai.opportunistic_war, "disabling v2 preserves v1");
}

#[cfg(any())]
fn raid_pursuit_holds_when_the_next_step_is_lethal() {
    let mut game = pillage_raid_board();
    let warrior = game.player_unit_ids(0)[0];
    let origin = game.units[&warrior].pos;
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();
    let goal = ai
        .raid_prizes_against(
            &game,
            0,
            1,
            &[super::RaidStriker {
                uid: warrior,
                pos: origin,
                reach: super::RAID_PURSUIT_RADIUS,
                lone_garrison: false,
            }],
        )
        .into_iter()
        .next()
        .expect("the fixture has a raid prize")
        .pos();
    let next = game
        .route_step(warrior, goal, 0)
        .expect("the raid prize has a legal first step");
    let archer_at =
        game.nbrs(next)
            .into_iter()
            .find(|position| {
                game.wdist(*position, goal) > 1
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*position).is_empty()
            })
            .expect("the fixture has a ranged firing position beside the route");
    for _ in 0..6 {
        let archer = game.spawn_test_unit("archer", 1, archer_at);
        assert!(
            game.unit_visible_to(archer, 0),
            "the firing position must be visible to the raider"
        );
        assert!(
            game.attack_reach(archer).contains(&next),
            "the enemy archer must be able to strike the proposed step"
        );
    }
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    let prize_count = ai
        .raid_prizes_against(
            &game,
            0,
            1,
            &[super::RaidStriker {
                uid: warrior,
                pos: origin,
                reach: super::RAID_PURSUIT_RADIUS,
                lone_garrison: false,
            }],
        )
        .len();
    ai.raid_war = Some(RaidWar {
        target: 1,
        declared: game.turn,
        value: RAID_WAR_MIN_VALUE,
        settlers: 0,
        builders: 0,
        pillage_tiles: prize_count,
    });
    let plan = ai.assess(&game, 0);
    let hp = game.units[&warrior].hp;
    assert!(
        super::super::battle_planner::danger(&game, 0, next, warrior) >= f64::from(hp),
        "the fixture must be lethal before testing the raid guard"
    );
    assert_eq!(
        ai.raid_prize_step(&mut game, 0, warrior, &plan, false),
        None,
        "a raid prize must not spend the soldier on a lethal step"
    );
    assert_eq!(game.units[&warrior].pos, origin);
}

#[cfg(any())]
fn a_raid_with_only_a_lethal_prize_offers_peace() {
    let mut game = pillage_raid_board();
    let warrior = game.player_unit_ids(0)[0];
    let origin = game.units[&warrior].pos;
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();
    let prizes = ai.raid_prizes_against(
        &game,
        0,
        1,
        &[super::RaidStriker {
            uid: warrior,
            pos: origin,
            reach: super::RAID_PURSUIT_RADIUS,
            lone_garrison: false,
        }],
    );
    let goal = prizes.first().expect("the fixture has a raid prize").pos();
    for prize in prizes.iter().filter(|prize| prize.pos() != goal) {
        game.map.tiles.get_mut(&prize.pos()).unwrap().pillaged = true;
    }
    let next = game
        .route_step(warrior, goal, 0)
        .expect("the remaining prize has a legal first step");
    let archer_at =
        game.nbrs(next)
            .into_iter()
            .find(|position| {
                game.wdist(*position, goal) > 1
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*position).is_empty()
            })
            .expect("the fixture has a ranged firing position beside the route");
    for _ in 0..6 {
        let archer = game.spawn_test_unit("archer", 1, archer_at);
        assert!(game.unit_visible_to(archer, 0));
        assert!(game.attack_reach(archer).contains(&next));
    }
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    assert!(
        super::super::battle_planner::danger(&game, 0, next, warrior)
            >= f64::from(game.units[&warrior].hp),
        "the remaining prize must be lethal to approach"
    );
    ai.raid_war = Some(RaidWar {
        target: 1,
        declared: game.turn,
        value: RAID_WAR_MIN_VALUE,
        settlers: 0,
        builders: 0,
        pillage_tiles: 1,
    });
    game.turn += game.standard_duration(super::RAID_PEACE_EARLIEST);
    let plan = ai.assess(&game, 0);
    ai.opportunistic_war_diplomacy(&mut game, 0, &plan);
    assert!(
        game.pending_deals
            .iter()
            .any(|deal| deal.peace && deal.from == 0 && deal.to == 1),
        "a prize that cannot be approached safely must not hold the raid open"
    );
}

#[cfg(any())]
fn a_guarded_prize_gives_way_to_the_next_one_that_can_be_reached_alive() {
    let (guarded, cut_off, open) = ((3, 0), (0, 3), (-3, 0));
    let step = |goal: crate::Pos| (goal != cut_off).then_some((goal.0.signum(), goal.1.signum()));
    let danger = |next: crate::Pos| if next == (1, 0) { 100.0 } else { 40.0 };
    let pick = |goals: &[crate::Pos], hp: f64| {
        super::first_safe_prize(goals.iter().copied(), hp, step, danger)
    };
    // The best prize wins while its step is survivable.
    assert_eq!(pick(&[open, guarded], 100.0), Ok((open, (-1, 0))));
    // A deadly step and a prize with no legal step are passed over.
    assert_eq!(pick(&[guarded, cut_off, open], 100.0), Ok((open, (-1, 0))));
    // Nothing safe: hold, and say what stands before the best prize.
    assert_eq!(
        pick(&[cut_off, guarded, open], 40.0),
        Err(Some(((1, 0), 100.0)))
    );
    assert_eq!(pick(&[cut_off], 100.0), Err(None));
    assert_eq!(pick(&[], 100.0), Err(None));
}

/// A raid on player 1 declared on this turn, with the board still at peace.
fn declared_raid(game: &Game) -> (AdvancedAi, RaidWar) {
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();
    let raid = RaidWar {
        target: 1,
        declared: game.turn,
        value: RAID_WAR_MIN_VALUE,
        settlers: 0,
        builders: 0,
        pillage_tiles: 6,
    };
    ai.raid_war = Some(raid.clone());
    ai.major_war_since = Some(game.turn);
    (ai, raid)
}

#[cfg(any())]
fn a_declaration_the_host_dropped_costs_no_stand_down() {
    let mut game = pillage_raid_board();
    let (mut ai, raid) = declared_raid(&game);
    let plan = ai.assess(&game, 0);

    // The turn it was sent the request may still be on its way.
    ai.opportunistic_war_diplomacy(&mut game, 0, &plan);
    assert_eq!(ai.raid_war, Some(raid), "the order is given its turn");

    game.turn += 1;
    ai.opportunistic_war_diplomacy(&mut game, 0, &plan);
    assert!(ai.raid_war.is_none(), "a war that never began is let go");
    assert!(ai.peace_until <= game.turn, "and nothing was signed");
    assert!(
        ai.raid_opportunity(&game, 0).is_some(),
        "the same prizes can be asked for again"
    );
}

#[cfg(any())]
fn a_raid_that_ended_in_peace_still_stands_down() {
    let mut game = pillage_raid_board();
    let (mut ai, _) = declared_raid(&game);
    let plan = ai.assess(&game, 0);
    game.turn += game.standard_duration(super::RAID_PEACE_EARLIEST);
    ai.opportunistic_war_diplomacy(&mut game, 0, &plan);
    assert!(ai.raid_war.is_none());
    assert_eq!(
        ai.peace_until,
        game.turn + game.standard_duration(super::RAID_REPEAT_COOLDOWN),
        "a real peace keeps its stand-down"
    );
    assert!(ai.raid_opportunity(&game, 0).is_none());
}

/// A raid on an observed host whose Warrior stands on one of the enemy mines
/// with `moves` movement left.
fn raider_on_its_prize(moves: f64) -> (Game, AdvancedAi, u32, Pos) {
    let mut game = pillage_raid_board();
    let away = game.player_unit_ids(0)[0];
    game.remove_unit(away);
    let enemy_city = game.player_city_ids(1)[0];
    let mine = game.cities[&enemy_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            game.map.tiles[position].improvement == Some(crate::name!("mine"))
                && game.units_at(*position).is_empty()
        })
        .expect("the fixture has a free mine");
    game.at_war.insert((0, 1));
    game.host_observed = Arc::new(game.map.tiles.keys().copied().collect());
    let warrior = game.spawn_test_unit("warrior", 0, mine);
    game.units.get_mut(&warrior).unwrap().moves_left = moves;
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();
    ai.raid_war = Some(RaidWar {
        target: 1,
        declared: game.turn,
        value: RAID_WAR_MIN_VALUE,
        settlers: 0,
        builders: 0,
        pillage_tiles: 6,
    });
    (game, ai, warrior, mine)
}

#[cfg(any())]
fn a_raider_too_tired_to_pillage_waits_on_its_prize() {
    let (mut game, mut ai, warrior, mine) = raider_on_its_prize(1.0);
    let plan = ai.assess(&game, 0);
    assert_eq!(
        ai.raid_prize_step(&mut game, 0, warrior, &plan, false),
        Some(false),
        "the raid keeps the soldier instead of handing it back to the unit loop"
    );
    assert_eq!(game.units[&warrior].pos, mine);
    assert!(!game.map.tiles[&mine].pillaged);

    // The next turn's full movement pays for the tile.
    let full = game.unit_max_moves(warrior);
    let unit = game.units.get_mut(&warrior).unwrap();
    unit.moves_left = full;
    unit.acted = false;
    assert_eq!(
        ai.raid_prize_step(&mut game, 0, warrior, &plan, false),
        Some(true)
    );
    assert!(game.map.tiles[&mine].pillaged);
}

#[cfg(any())]
fn a_raider_does_not_wait_on_a_prize_that_would_kill_it() {
    let (mut game, mut ai, warrior, mine) = raider_on_its_prize(1.0);
    for position in game.nbrs(mine) {
        if game.units_at(position).is_empty()
            && game.city_at(position).is_none()
            && game.rules.is_passable(&game.map.tiles[&position])
            && !game.rules.is_water(&game.map.tiles[&position])
        {
            game.spawn_test_unit("musketman", 1, position);
        }
    }
    game.units.get_mut(&warrior).unwrap().hp = 20;
    let plan = ai.assess(&game, 0);
    assert!(
        super::super::battle_planner::danger(&game, 0, mine, warrior) >= 20.0,
        "the fixture must be lethal before testing the wait"
    );
    assert_eq!(
        ai.raid_prize_step(&mut game, 0, warrior, &plan, false),
        None
    );
}
