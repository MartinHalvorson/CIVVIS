use super::*;

/// A one-city empire on open grassland, its capital at population 4 with an
/// empty queue and `banked` Settler production saved.
fn idle_capital_with_banked_settler(banked: f64) -> (Game, AdvancedAi, u32, StrategicPlan) {
    let mut game = Game::new(2, 24, 16, 52_011, 250, 0);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.improvement = None;
    }
    let capital = crate::hex::offset_to_axial(5, 8);
    game.found_city_for(0, capital, None);
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.current = 0;
    game.turn = 30;
    let cid = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue.clear();
    if banked > 0.0 {
        city.production_progress
            .insert("unit:settler".to_string(), banked);
    }
    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    (game, ai, cid, plan)
}

fn head(g: &Game, cid: u32) -> Option<Item> {
    g.cities[&cid].queue.first().cloned()
}

fn settler() -> Item {
    AdvancedAi::early_settler_item()
}

#[cfg(any())]
fn an_idle_city_takes_its_banked_settler_back() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(10.0);
    assert!(
        ai.settlement_target(&plan) > 1,
        "the empire still wants cities"
    );
    ai.enable_banked_settler_resumes();
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(settler()));
}

#[cfg(any())]
fn with_the_gene_off_the_queue_stays_idle() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(10.0);
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), None);
}

#[cfg(any())]
fn no_banked_work_no_claim() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(0.0);
    ai.enable_banked_settler_resumes();
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(
        head(&game, cid),
        None,
        "the claim is about banked work, not a new Settler"
    );
}

#[cfg(any())]
fn the_host_saved_work_counts_as_banked() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(0.0);
    let mut saved = BTreeMap::new();
    saved.insert(cid, BTreeMap::from([("unit:settler".to_string(), 26.0)]));
    game.replace_host_saved_work(saved);
    assert_eq!(AdvancedAi::banked_settler_work(&game, cid), 26.0);
    ai.enable_banked_settler_resumes();
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(settler()));
}

#[cfg(any())]
fn a_build_in_progress_is_never_displaced() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(10.0);
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    game.cities
        .get_mut(&cid)
        .unwrap()
        .queue
        .push(monument.clone());
    ai.enable_banked_settler_resumes();
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(monument));
}

#[cfg(any())]
fn the_threatened_city_and_a_full_empire_keep_their_queues() {
    let (mut game, mut ai, cid, mut plan) = idle_capital_with_banked_settler(10.0);
    ai.enable_banked_settler_resumes();
    plan.threatened_city = Some(cid);
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(
        head(&game, cid),
        None,
        "a threatened city answers its threat first"
    );
    plan.threatened_city = None;
    plan.desired_cities = 1;
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(
        head(&game, cid),
        None,
        "at the settlement target the work stays banked"
    );
}

fn quote(game: &mut Game, cid: u32, item: Item, turns: f64) {
    Arc::make_mut(&mut game.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn guard() -> Item {
    Item::Unit {
        unit: crate::name!("warrior"),
    }
}

fn exposed_city() -> (Game, AdvancedAi, u32, StrategicPlan, u32) {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(27.0);
    assert_ne!(plan.threatened_city, Some(cid));
    game.record_contact(0, 1);
    game.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let soldier = game.spawn_unit("warrior", 1, crate::hex::offset_to_axial(7, 8));
    ai.enable_banked_settler_resumes();
    (game, ai, cid, plan, soldier)
}

#[cfg(any())]
fn a_front_line_city_keeps_its_settler_work_until_the_enemy_leaves() {
    let (mut game, mut ai, cid, plan, soldier) = exposed_city();
    quote(&mut game, cid, settler(), 7.0);
    quote(&mut game, cid, guard(), 2.0);
    let mut without_limit = game.clone();
    ai.claim_banked_settler(&mut without_limit, 0, &plan);
    assert_eq!(head(&without_limit, cid), Some(settler()));

    ai.enable_no_city_limit();
    ai.run_idle_queue_claims(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(guard()));
    assert_eq!(AdvancedAi::banked_settler_work(&game, cid), 27.0);

    game.remove_unit(soldier);
    game.cities.get_mut(&cid).unwrap().queue.clear();
    assert!(game.is_at_war(0, 1));
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(settler()));
}

#[cfg(any())]
fn a_walled_city_resumes_unless_a_second_attacker_closes() {
    let (mut game, mut ai, cid, plan, _) = exposed_city();
    ai.enable_no_city_limit();
    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    quote(&mut game, cid, settler(), 4.0);
    quote(&mut game, cid, guard(), 2.0);
    let mut lone = game.clone();
    ai.claim_banked_settler(&mut lone, 0, &plan);
    assert_eq!(head(&lone, cid), Some(settler()));
    game.spawn_unit("warrior", 1, crate::hex::offset_to_axial(6, 8));
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(guard()));
}

#[cfg(any())]
fn retain_the_restart_without_a_known_shorter_defense() {
    let (game, mut ai, cid, plan, _) = exposed_city();
    ai.enable_no_city_limit();
    for (work, defense) in [
        (None, None),
        (Some(7.0), None),
        (Some(7.0), Some(0.0)),
        (Some(f64::INFINITY), Some(1.0)),
        (Some(7.0), Some(3.0)),
        (Some(2.0), Some(2.0)),
        (Some(1.0), Some(2.0)),
    ] {
        let mut control = game.clone();
        if let Some(t) = work {
            quote(&mut control, cid, settler(), t);
        }
        if let Some(t) = defense {
            quote(&mut control, cid, guard(), t);
        }
        ai.claim_banked_settler(&mut control, 0, &plan);
        assert_eq!(
            head(&control, cid),
            Some(settler()),
            "{work:?}, {defense:?}"
        );
    }
}

#[cfg(any())]
fn matching_two_turn_walls_use_the_existing_defense_choice() {
    let (mut game, mut ai, cid, plan, _) = exposed_city();
    ai.enable_no_city_limit();
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    game.players[0].techs.insert(crate::name!("masonry"));
    quote(&mut game, cid, settler(), 4.0);
    quote(&mut game, cid, guard(), 2.0);
    quote(&mut game, cid, walls.clone(), 2.0);
    ai.claim_banked_settler(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(walls));
}

#[cfg(any())]
fn in_the_claim_chain_the_banked_settler_goes_first() {
    let (mut game, mut ai, cid, plan) = idle_capital_with_banked_settler(10.0);
    ai.base.book_pos = 4;
    ai.enable_banked_settler_resumes();
    ai.run_idle_queue_claims(&mut game, 0, &plan);
    assert_eq!(
        head(&game, cid),
        Some(settler()),
        "the banked Settler is claimed before the growth claims behind it"
    );
}
