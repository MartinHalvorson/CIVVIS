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
