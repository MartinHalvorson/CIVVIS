use super::*;
use crate::ai::commercial_hub::tests::emperor_empire;
use crate::game::install_test_district;

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 70,
    }
}

/// The live pin's base (`commercial-hub-in-the-strategic-queue`, which arms
/// `commercial-hub-and-traders`) on a Domination seat, with this gene on or
/// off.
fn controller(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;
    ai.base.w.city_target = 6.0;
    ai.enable_commercial_hub_in_the_strategic_queue();
    if gene {
        ai.enable_commercial_hub_claims_a_peace_queue();
    }
    ai
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

/// The six-city Emperor shape at turn 70 Online, at peace, every queue
/// holding `head` with nothing invested.
fn empire(tag: &str, head: &Item) -> (Game, Vec<u32>) {
    let (mut game, ranked) = emperor_empire(tag, 95_201);
    for cid in &ranked {
        game.cities.get_mut(cid).unwrap().queue = vec![head.clone()];
    }
    (game, ranked)
}

fn heads(game: &Game, ranked: &[u32]) -> Vec<Option<Item>> {
    ranked
        .iter()
        .map(|cid| game.cities[cid].queue.first().cloned())
        .collect()
}

fn is_hub(game: &Game, item: &Option<Item>) -> bool {
    matches!(item, Some(Item::District { district, .. })
        if game.district_family(*district) == "commercial_hub")
}

#[test]
fn commercial_hub_claims_a_peace_queue_is_an_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "commercial-hub-claims-a-peace-queue",
        |ai| ai.commercial_hub_claims_a_peace_queue,
    );
}

/// Decision 2: with no Hub in the empire, one of the Hub step's best
/// producers starts its Hub ahead of a soldier in training, once; every
/// other city keeps its soldier, and a second turn opens no second Hub.
#[test]
fn the_first_hub_goes_ahead_of_a_soldier_at_peace_once() {
    let catapult = unit("catapult");
    let (mut game, ranked) = empire("PEACEHUBFIRST", &catapult);
    let mut ai = controller(true);
    ai.claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    ai.claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    let hubs: Vec<usize> = (0..ranked.len())
        .filter(|rank| is_hub(&game, &after[*rank]))
        .collect();
    assert_eq!(hubs.len(), 1, "one Hub by claim: {after:?}");
    assert!(hubs[0] < 3, "one of the step's best producers: {after:?}");
    for (rank, head) in after.iter().enumerate() {
        if rank != hubs[0] {
            assert_eq!(
                head.as_ref(),
                Some(&catapult),
                "rank {rank} keeps its soldier"
            );
        }
    }
}

/// Decision 1: a standing Hub without its Market starts the Market ahead of
/// a soldier, and with that Hub standing no further Hub is claimed.
#[test]
fn a_standing_hub_takes_its_market_and_no_second_hub_is_claimed() {
    let catapult = unit("catapult");
    let (mut game, ranked) = empire("PEACEHUBMARKET", &catapult);
    install_test_district(&mut game, ranked[4], "commercial_hub");
    let mut ai = controller(true);
    ai.claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    ai.claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    assert!(
        matches!(&after[4], Some(Item::Building { building }) if *building == "market"),
        "the Hub city builds its Market: {after:?}"
    );
    for rank in [0, 1, 2, 3, 5] {
        assert_eq!(
            after[rank].as_ref(),
            Some(&catapult),
            "rank {rank} keeps its soldier"
        );
    }
}

/// The kept queues and the gates: a Settler is never displaced; with the
/// gene off, without `commercial-hub-in-the-strategic-queue`, or on another
/// victory target nothing moves.
#[test]
fn settlers_and_the_gates_keep_every_queue() {
    let settler = unit("settler");
    let (mut game, ranked) = empire("PEACEHUBKEEP", &settler);
    let before = heads(&game, &ranked);
    controller(true).claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    assert_eq!(heads(&game, &ranked), before, "a Settler keeps its queue");

    let catapult = unit("catapult");
    let (game, ranked) = empire("PEACEHUBGATES", &catapult);
    let before = heads(&game, &ranked);
    let mut off = controller(false);
    let mut riderless = AdvancedAi::targeting(VictoryTarget::Domination);
    riderless.enable_commercial_hub_and_traders();
    riderless.enable_commercial_hub_claims_a_peace_queue();
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_commercial_hub_in_the_strategic_queue();
    science.enable_commercial_hub_claims_a_peace_queue();
    for ai in [&mut off, &mut riderless, &mut science] {
        let mut board = game.clone();
        ai.claim_peace_queue_for_the_commercial_hub(&mut board, 0, &plan());
        assert_eq!(heads(&board, &ranked), before);
    }
}

/// `conquest_or_score_seat`: a Score seat at peace claims its first Hub as a
/// Domination seat does; a Culture, Science or Religion seat claims nothing.
#[test]
fn a_score_seat_claims_its_first_hub_and_other_targets_do_not() {
    let catapult = unit("catapult");
    let (game, ranked) = empire("PEACEHUBSCORE", &catapult);
    let before = heads(&game, &ranked);
    for (target, claims) in [
        (VictoryTarget::Domination, true),
        (VictoryTarget::Score, true),
        (VictoryTarget::Culture, false),
        (VictoryTarget::Science, false),
        (VictoryTarget::Religion, false),
    ] {
        let mut ai = controller(true);
        ai.victory_target = Some(target);
        let mut board = game.clone();
        ai.claim_peace_queue_for_the_commercial_hub(&mut board, 0, &plan());
        let after = heads(&board, &ranked);
        let hubs = after.iter().filter(|head| is_hub(&board, head)).count();
        assert_eq!(hubs, usize::from(claims), "{target:?}: {after:?}");
        if !claims {
            assert_eq!(after, before, "{target:?}");
        }
    }
}

#[test]
fn thin_wartime_gold_claims_hub_in_safe_rear_city_but_healthy_gold_holds() {
    let catapult = unit("catapult");
    let (mut game, ranked) = empire("WARHUBGOLD", &catapult);
    let found = game
        .players
        .iter()
        .find(|p| p.id != 0 && p.alive && p.is_major())
        .map(|p| p.id);
    let rival = match found {
        Some(id) => id,
        None => {
            game.players[1].alive = true;
            game.players[1].is_minor = false;
            // The board has no rival, so its Free Cities seat becomes one.
            assert!(game.players[1].is_free_city);
            game.players[1].is_barbarian = false;
            game.players[1].is_free_city = false;
            1
        }
    };
    game.at_war.insert((0, rival));
    game.at_war.insert((rival, 0));

    // Healthy wartime income (>= 10 GPT) keeps military queues intact.
    game.players[0].gold_per_turn = 25.0;
    let before = heads(&game, &ranked);
    controller(true).claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    assert_eq!(heads(&game, &ranked), before);

    // Thin wartime income (< 10 GPT) allows a safe rear city to claim the first Hub.
    game.players[0].gold_per_turn = 2.0;
    controller(true).claim_peace_queue_for_the_commercial_hub(&mut game, 0, &plan());
    let after = heads(&game, &ranked);
    let hubs = after.iter().filter(|head| is_hub(&game, head)).count();
    assert_eq!(
        hubs, 1,
        "thin wartime income must claim a Hub in a safe rear city: {after:?}"
    );
}

#[test]
fn balloon_and_drone_siege_support_build_and_escort_siege_guns() {
    let mut g = Game::new_full(2, 24, 16, 42_771, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.current = pid;
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
    }
    g.current = 0;
    let home = g.player_city_ids(0)[0];
    let enemy_city = g.player_city_ids(1)[0];
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.cities.get_mut(&enemy_city).unwrap().wall_hp = 300;
    g.cities
        .get_mut(&enemy_city)
        .unwrap()
        .buildings
        .push(Name::new("renaissance_walls"));
    g.players[0].techs.insert(Name::new("steel"));
    g.players[0].techs.insert(Name::new("flight"));
    let home_pos = g.cities[&home].pos;
    let art_pos = g.nbrs(home_pos)[0];
    g.spawn_unit("artillery", 0, art_pos);
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(
        ai.base.siege_support_unit(&g, 0, home).as_deref(),
        Some("observation_balloon")
    );
    g.players[0].techs.insert(Name::new("computers"));
    assert_eq!(
        ai.base.siege_support_unit(&g, 0, home).as_deref(),
        Some("drone")
    );
    // Escort step moves a spawned Balloon toward the Artillery rather than stalling.
    let balloon_pos = g
        .nbrs(home_pos)
        .into_iter()
        .find(|p| {
            *p != art_pos
                && g.rules.is_passable(&g.map.tiles[p])
                && !g.rules.is_water(&g.map.tiles[p])
        })
        .unwrap();
    let balloon = g.spawn_unit("observation_balloon", 0, balloon_pos);
    assert!(ai.base.siege_support_step(&mut g, 0, balloon));
}

#[test]
fn peace_hub_and_market_serve_every_lane_is_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "peace-hub-and-market-serve-every-lane",
        |ai| ai.peace_hub_and_market_serve_every_lane,
    );
}

#[test]
fn peace_hub_and_market_serve_every_lane_claims_for_culture_and_spares_amphitheater() {
    let catapult = unit("catapult");
    let (mut game_off, ranked_off) = empire("PEACEHUBCULT_OFF", &catapult);
    let mut cult_off = controller(true);
    cult_off.retarget(VictoryTarget::Culture);
    cult_off.claim_peace_queue_for_the_commercial_hub(&mut game_off, 0, &plan());
    assert!(
        heads(&game_off, &ranked_off)
            .iter()
            .all(|h| !is_hub(&game_off, h)),
        "off: Culture seat does not claim a peace Hub"
    );

    let (mut game_on, ranked_on) = empire("PEACEHUBCULT_ON", &catapult);
    let mut cult_on = controller(true);
    cult_on.retarget(VictoryTarget::Culture);
    cult_on.enable_peace_hub_and_market_serve_every_lane();
    cult_on.claim_peace_queue_for_the_commercial_hub(&mut game_on, 0, &plan());
    let hubs = heads(&game_on, &ranked_on)
        .iter()
        .filter(|h| is_hub(&game_on, h))
        .count();
    assert_eq!(hubs, 1, "on: Culture seat claims its first Hub at peace");

    // Lane-core Theater Square building (Amphitheater) is spared even when
    // the city has a standing Commercial Hub ready for a Market.
    let amp = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let (mut game_amp, ranked_amp) = empire("PEACEHUBAMP", &amp);
    install_test_district(&mut game_amp, ranked_amp[0], "commercial_hub");
    install_test_district(&mut game_amp, ranked_amp[0], "theater_square");
    game_amp.board_written();
    cult_on.claim_peace_queue_for_the_commercial_hub(&mut game_amp, 0, &plan());
    assert_eq!(
        game_amp.cities[&ranked_amp[0]].queue.first(),
        Some(&amp),
        "Amphitheater keeps its queue ahead of the Market claim"
    );
}
