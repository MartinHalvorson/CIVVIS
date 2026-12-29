use super::*;
use crate::ai::industrial_zones::tests::producer_empire;

#[cfg(any())]
fn culture_releases_campus_building_claims_after_its_tourism_technologies() {
    let (mut game, ranked) = with_education("CULTURECAMPUS", 94_120, 1);
    all_queue(&mut game, &ranked, &unit("knight"));
    for tech in ["flight", "radio", "computers"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Culture);
    let plan = ai.assess(&game, 0);
    assert!(ai
        .campus_building_claim_item(&game, 0, ranked[0], &plan)
        .is_none());
    ai.claim_campus_building(&mut game, 0, &plan);
    assert!(ranked
        .iter()
        .all(|cid| head(&game, *cid) == Some(unit("knight"))));
    let university = building("university");
    game.cities.get_mut(&ranked[0]).unwrap().queue = vec![university.clone()];
    assert!(!ai.campus_building_claim_holds(&game, 0, ranked[0], &plan, &university));
    assert!(game.can_produce(0, ranked[0], &university));
}

#[cfg(any())]
fn earlier_culture_and_other_targets_keep_their_campus_building_claims() {
    let (mut game, ranked) = with_education("CULTURECAMPUS", 94_121, 1);
    all_queue(&mut game, &ranked, &unit("knight"));
    for tech in ["flight", "radio", "computers"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    for missing in ["flight", "radio", "computers"] {
        let mut other = game.clone();
        other.players[0].techs.remove(&Name::new(missing));
        let mut ai = armed();
        ai.victory_target = Some(VictoryTarget::Culture);
        let plan = ai.assess(&other, 0);
        ai.claim_campus_building(&mut other, 0, &plan);
        assert_eq!(
            head(&other, ranked[0]),
            Some(building("university")),
            "missing {missing}"
        );
    }
    for target in VictoryTarget::ALL {
        if target == VictoryTarget::Culture {
            continue;
        }
        let mut other = game.clone();
        let mut ai = armed();
        ai.victory_target = Some(target);
        let plan = ai.assess(&other, 0);
        ai.claim_campus_building(&mut other, 0, &plan);
        assert_eq!(
            head(&other, ranked[0]),
            Some(building("university")),
            "{target:?}"
        );
    }
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_campus_building_claims_the_queue();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

/// Every city's queue set to `item`.
fn all_queue(game: &mut Game, cities: &[u32], item: &Item) {
    for cid in cities {
        game.cities.get_mut(cid).unwrap().queue = vec![item.clone()];
    }
}

/// The six-city Emperor shape (production 40 down to 10, a Campus and Library
/// each) with Education in hand: every city can build its University.
fn with_education(tag: &str, seed: u64, players: usize) -> (Game, Vec<u32>) {
    let (mut game, ranked) = producer_empire(tag, seed, players);
    for tech in ["education", "mathematics"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    for cid in &ranked {
        assert_eq!(
            BasicAi::campus_building_item(&game, 0, *cid),
            Some(building("university")),
            "fixture: the University is buildable"
        );
    }
    (game, ranked)
}

/// The blocked case: every city training a routine Knight, the quickest city
/// puts its University first, one claim a turn, and the claim holds against
/// the rescoring; off, nothing moves and nothing holds.
#[cfg(any())]
fn the_quickest_city_claims_its_university_over_a_routine_unit() {
    let (game, ranked) = with_education("CAMPUSCLAIM", 94_101, 1);
    let mut busy = game.clone();
    all_queue(&mut busy, &ranked, &unit("knight"));

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_campus_building(&mut off, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&off, *cid) == Some(unit("knight"))),
        "off: no claim"
    );

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_campus_building(&mut on, 0, &plan);
    let claimed: Vec<u32> = ranked
        .iter()
        .copied()
        .filter(|cid| head(&on, *cid) == Some(building("university")))
        .collect();
    assert_eq!(
        claimed,
        vec![ranked[0]],
        "the most productive (quickest) city, one claim a turn"
    );
    let university = building("university");
    assert!(
        ai.campus_building_claim_holds(&on, 0, ranked[0], &plan, &university),
        "the claimed University holds"
    );
    assert!(
        !stock.campus_building_claim_holds(&on, 0, ranked[0], &plan, &university),
        "off: no hold"
    );
}

/// A Campus without its Library claims the Library first, ahead of a quicker
/// city's University.
#[cfg(any())]
fn a_missing_library_comes_before_a_university() {
    let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_102, 1);
    let slowest = *ranked.last().unwrap();
    game.cities
        .get_mut(&slowest)
        .unwrap()
        .buildings
        .retain(|held| *held != "library");
    all_queue(&mut game, &ranked, &unit("knight"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_campus_building(&mut game, 0, &plan);
    assert_eq!(head(&game, slowest), Some(building("library")));
    assert!(
        ranked
            .iter()
            .filter(|cid| **cid != slowest)
            .all(|cid| head(&game, *cid) == Some(unit("knight"))),
        "one claim a turn, the Library first"
    );
}

/// A Settler and Walls at the head keep their queue: they are never deferred.
#[cfg(any())]
fn a_settler_and_walls_keep_their_queue() {
    for item in [unit("settler"), building("walls")] {
        let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_103, 1);
        all_queue(&mut game, &ranked, &item);
        let ai = armed();
        let plan = ai.assess(&game, 0);
        ai.claim_campus_building(&mut game, 0, &plan);
        assert!(
            ranked
                .iter()
                .all(|cid| head(&game, *cid) == Some(item.clone())),
            "{item:?} is never displaced"
        );
    }
}

/// At war with a major the military unit keeps its queue.
#[cfg(any())]
fn at_war_a_unit_keeps_its_queue() {
    let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_104, 2);
    game.at_war.insert((0, 1));
    all_queue(&mut game, &ranked, &unit("knight"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_campus_building(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("knight"))),
        "a war unit stays"
    );
}

/// Without Education and with every Library standing, no Campus building is
/// due, so nothing moves.
#[cfg(any())]
fn no_claim_without_a_due_campus_building() {
    let (mut game, ranked) = producer_empire("CAMPUSCLAIM", 94_105, 1);
    all_queue(&mut game, &ranked, &unit("knight"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_campus_building(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("knight"))),
        "nothing due"
    );
}

/// A wall breaker the siege reservation queued keeps its queue: a reserved
/// Trebuchet at the head is never deferred, though a routine Knight in the
/// same city is (see the first test).
#[cfg(any())]
fn a_reserved_trebuchet_keeps_its_queue() {
    let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_106, 1);
    all_queue(&mut game, &ranked, &unit("trebuchet"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_campus_building(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("trebuchet"))),
        "the reserved Trebuchet is never displaced"
    );
}

#[cfg(any())]
fn assigned_science_drive_claims_labs_over_uninvested_filler_but_keeps_settlers() {
    let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_107, 1);
    game.players[0].techs.insert(crate::name!("chemistry"));
    for cid in &ranked {
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("university"));
    }
    all_queue(&mut game, &ranked, &building("arena"));
    game.cities.get_mut(&ranked[1]).unwrap().queue = vec![unit("settler")];
    game.cities.get_mut(&ranked[2]).unwrap().queue = vec![building("walls")];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&game, 0);
    let plan = ai.assess(&game, 0);
    ai.claim_campus_building(&mut game, 0, &plan);

    assert_eq!(
        head(&game, ranked[0]),
        Some(building("research_lab")),
        "uninvested Arena yields to Research Lab on an assigned Science seat"
    );
    assert_eq!(
        head(&game, ranked[1]),
        Some(unit("settler")),
        "Settlers always keep their queue"
    );
    assert_eq!(
        head(&game, ranked[2]),
        Some(building("walls")),
        "Walls always keep their queue"
    );
}

#[cfg(any())]
fn campus_building_claim_skips_near_done_head_and_keeps_frozen_parity() {
    let (mut game, ranked) = with_education("CAMPUSCLAIM", 94_199, 1);
    game.players[0].techs.insert(crate::name!("archery"));
    let archer = unit("archer");
    all_queue(&mut game, &ranked, &archer);
    let first = ranked[0];
    let second = ranked[1];
    assert!(game.can_produce(0, first, &archer));
    let cost = game.item_cost_for_city(0, first, &archer);
    let target_prod = (cost / 2.5).max(12.0);
    // Keep `first` strictly fastest for frozen parity while ensuring 1.5 turns
    // remain on its Archer (> 1 turn deferrable, <= 2 turns near-done).
    {
        let base_first = game.city_yields(first).production;
        let base_others: Vec<(u32, f64)> = ranked[1..]
            .iter()
            .map(|&cid| (cid, game.city_yields(cid).production))
            .collect();
        let adjustments = std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments);
        let prev_first = adjustments
            .get(&first)
            .map_or(0.0, |yields| yields.production);
        adjustments.insert(
            first,
            crate::rules::Yields {
                production: prev_first + target_prod - base_first,
                ..Default::default()
            },
        );
        for (idx, (cid, base)) in base_others.into_iter().enumerate() {
            let prev = adjustments
                .get(&cid)
                .map_or(0.0, |yields| yields.production);
            let want = if idx == 0 {
                (target_prod * 0.7).max(9.0)
            } else {
                (target_prod * 0.5).max(7.0)
            };
            adjustments.insert(
                cid,
                crate::rules::Yields {
                    production: prev + want - base,
                    ..Default::default()
                },
            );
        }
    }
    game.board_written();
    let prod = game.city_yields(first).production;
    game.cities.get_mut(&first).unwrap().production = (cost - 1.5 * prod).max(1.0);

    let mut ai = armed();
    ai.enable_near_done_work_finishes();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.near_done_head_holds(&game, 0, first, &plan, &archer),
        "fixture: first city's near-done Archer is held by near-done-work-finishes"
    );

    let mut live = game.clone();
    ai.claim_campus_building(&mut live, 0, &plan);
    assert_eq!(
        head(&live, first),
        Some(archer),
        "first city keeps its near-done Archer instead of wasting the 1/turn University claim"
    );
    assert_eq!(
        head(&live, second),
        Some(building("university")),
        "second Campus city receives the 1/turn University claim instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_campus_building(&mut frozen_g, 0, &plan);
    assert_eq!(
        head(&frozen_g, first),
        Some(building("university")),
        "frozen rival chair preserves pre-fix University selection"
    );
}

#[cfg(any())]
fn campus_building_claim_skips_trade_building_reclaim_and_keeps_frozen_parity() {
    let (mut game, ranked) = with_education("CAMPUSMARKET", 94_205, 1);
    game.players[0].civ = "Gran Colombia".into();
    game.players[0]
        .techs
        .insert(crate::name!("military_tactics"));
    let pikeman = unit("pikeman");
    all_queue(&mut game, &ranked, &pikeman);
    let first = ranked[0];
    let second = ranked[1];
    crate::game::install_test_district(&mut game, first, "commercial_hub");
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_campus_building_claims_the_queue();
    ai.enable_trade_district_follows_the_campus();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.trade_claim_item(&game, 0, first, &plan)
            .is_some_and(|(item, kind, _)| {
                item == building("market")
                    && kind == super::super::trade_district_follows_the_campus::TradeClaim::Building
            }),
        "fixture: fastest Campus city is ready for its Market claim"
    );
    assert!(
        ai.trade_claim_may_pass(
            &game,
            0,
            first,
            &plan,
            &building("university"),
            super::super::trade_district_follows_the_campus::TradeClaim::Building,
        ),
        "fixture: Market claim would immediately overwrite the University on the same frame"
    );

    let mut live = game.clone();
    ai.claim_campus_building(&mut live, 0, &plan);
    assert_eq!(
        head(&live, first),
        Some(pikeman),
        "city about to be reclaimed by a Market keeps its queue instead of wasting the 1/turn University claim"
    );
    assert_eq!(
        head(&live, second),
        Some(building("university")),
        "second Campus city receives the 1/turn University claim instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_campus_building(&mut frozen_g, 0, &plan);
    assert_eq!(
        head(&frozen_g, first),
        Some(building("university")),
        "frozen rival chair preserves pre-fix University selection"
    );
}

#[cfg(any())]
fn campus_building_claim_spares_held_diplo_wonder_and_keeps_frozen_parity() {
    let (mut game, ranked) = with_education("CAMPUSDIPLO", 94_206, 1);
    game.victory_conditions.diplomatic = true;
    game.players[0].techs.insert(crate::name!("astronomy"));
    let first = ranked[0];
    let second = ranked[1];
    let center = game.cities[&first].pos;
    // Pick two adjacent owned free tiles of `first` for a Potala Palace site
    // (hill adjacent to a mountain) so `diplo_wonder_holds` is true.
    let owned: Vec<Pos> = game.cities[&first].owned_tiles.clone();
    let (hill_pos, mtn_pos) = owned
        .iter()
        .copied()
        .find_map(|p| {
            if p == center
                || game.map.tiles[&p].district.is_some()
                || game.map.tiles[&p].wonder.is_some()
            {
                return None;
            }
            let nb = game.nbrs(p).into_iter().find(|&q| {
                q != center
                    && game.map.tiles[&q].district.is_none()
                    && game.map.tiles[&q].wonder.is_none()
            })?;
            Some((p, nb))
        })
        .expect("fixture: two adjacent clear tiles for Potala Palace");
    {
        let hill = game.map.tiles.get_mut(&hill_pos).unwrap();
        hill.terrain = crate::name!("grassland");
        hill.hills = true;
        hill.feature = None;
        hill.resource = None;
        hill.improvement = None;
        let mtn = game.map.tiles.get_mut(&mtn_pos).unwrap();
        mtn.terrain = crate::name!("mountain");
        mtn.hills = false;
        mtn.feature = None;
        mtn.resource = None;
        mtn.improvement = None;
    }
    game.board_written();
    let potala = Item::Wonder {
        wonder: crate::name!("potala_palace"),
        pos: hill_pos,
    };
    assert!(
        game.can_produce(0, first, &potala),
        "fixture: Potala Palace is legal on hill beside mountain"
    );

    all_queue(&mut game, &ranked, &unit("knight"));
    game.cities.get_mut(&first).unwrap().queue = vec![potala.clone()];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_campus_building_claims_the_queue();
    ai.enable_science_campus_and_library_pass_the_claims();
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_science_seat_builds_the_statue();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.diplo_wonder_holds(&game, 0, first, &plan, &potala),
        "fixture: Diplomatic-point wonder is held by diplo-seat-wonder-claim"
    );

    let mut live = game.clone();
    ai.claim_campus_building(&mut live, 0, &plan);
    assert_eq!(
        head(&live, first),
        Some(potala),
        "held Diplomatic-point wonder keeps its queue instead of thrashing same-frame with University"
    );
    assert_eq!(
        head(&live, second),
        Some(building("university")),
        "second Campus city receives the 1/turn University claim instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_campus_building(&mut frozen_g, 0, &plan);
    assert_eq!(
        head(&frozen_g, first),
        Some(building("university")),
        "frozen rival chair preserves pre-fix University selection"
    );
}

#[cfg(any())]
fn culture_campus_building_claim_avoids_ping_pong_with_theater_building_claim() {
    let (mut game, ranked) = with_education("CULTUREPINGPONG", 94_555, 2);
    let first = ranked[0];
    let second = ranked[1];
    game.players[0].civics.insert(crate::name!("humanism"));
    let first_pos = game.cities[&first].pos;
    let first_city = game.cities.get_mut(&first).unwrap();
    first_city
        .districts
        .insert(crate::name!("theater_square"), first_pos);
    first_city.buildings.push(crate::name!("amphitheater"));
    let art_museum = building("art_museum");
    all_queue(&mut game, &ranked, &unit("knight"));
    game.cities.get_mut(&first).unwrap().queue = vec![art_museum.clone()];
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_campus_building_claims_the_queue();
    ai.enable_culture_theater_buildings_pass_the_claims();
    let plan = ai.assess(&game, 0);

    let mut live = game.clone();
    ai.claim_campus_building(&mut live, 0, &plan);
    assert_eq!(
        head(&live, first),
        Some(art_museum),
        "planning Culture seat skips claiming University in a city whose Art Museum would reclaim it same-frame"
    );
    assert_eq!(
        head(&live, second),
        Some(building("university")),
        "the second Campus city gets the University claim instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_campus_building(&mut frozen_g, 0, &plan);
    assert_eq!(
        head(&frozen_g, first),
        Some(building("university")),
        "frozen rival preserves legacy Campus building claim order"
    );
}
