use super::*;

/// Two founded empires at peace, met, our army of two Warriors at home, idle
/// queues, the rival's capital unwalled, turn 60, the Domination lane with
/// the gene `on`.
fn case(on: bool) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(2, 40, 26, 79_302, 500, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let home = g.player_city_ids(0)[0];
    let target = g.player_city_ids(1)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for cid in [home, target] {
        g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let pos = g.cities[&home].pos;
    for kind in ["warrior", "warrior"] {
        g.spawn_unit(kind, 0, pos);
    }
    g.players[0]
        .techs
        .extend(["masonry", "bronze_working"].map(crate::name::Name::new));
    g.players[1].techs.insert(crate::name::Name::new("masonry"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 10.0;
    g.turn = 60;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    if on {
        ai.enable_domination_target_gets_its_breaker();
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, ai, plan, home, target)
}

fn head(g: &Game, cid: u32) -> Option<&str> {
    match g.cities[&cid].queue.first() {
        Some(Item::Unit { unit }) => Some(unit.as_str()),
        _ => None,
    }
}

#[cfg(any())]
fn the_nearest_land_capital_is_the_target_before_any_war() {
    let (g, ai, plan, _, target) = case(true);
    assert!(BasicAi::capital_landmass(&g, 0).contains(&g.cities[&target].pos));
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(target));
    // Off, on another lane, too early, or an unmet rival: no target.
    let (g, ai, plan, _, _) = case(false);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    let (g, mut ai, plan, _, _) = case(true);
    ai.victory_target = Some(VictoryTarget::Science);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    let (mut g, ai, plan, _, _) = case(true);
    g.turn = 20;
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    let (mut g, ai, plan, _, _) = case(true);
    g.players[0].met.clear();
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
}

#[cfg(any())]
fn a_conquest_or_war_target_is_the_target_at_any_turn() {
    let (mut g, ai, mut plan, _, target) = case(true);
    g.turn = 20;
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    // An Expansion plan's target is not yet a war.
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    plan.strategy = GrandStrategy::Conquest;
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(target));
    plan.strategy = GrandStrategy::Expansion;
    g.at_war.insert((0, 1));
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(target));
}

#[cfg(any())]
fn an_alliance_closes_both_routes_until_it_expires() {
    let (mut g, ai, mut plan, home, target) = case(true);
    let pact = crate::game::AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: g.turn + 15,
    };
    g.players[0].alliances.insert(1, pact.clone());
    g.players[1].alliances.insert(0, pact);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    assert!(ai.claim_domination_breaker(&mut g, 0, &plan).is_none());
    assert!(g.cities[&home].queue.is_empty());

    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    g.turn += 15;
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(target));
}

#[cfg(any())]
fn a_friendly_capital_does_not_hide_the_next_eligible_rival() {
    let (_, ai, plan, _, _) = case(true);
    let mut g = Game::new_full(3, 44, 26, 113_150, 650, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.turn = 60;
    g.found_city_for(0, (5, 12), None);
    let near = g.found_city_for(1, (11, 12), None);
    let far = g.found_city_for(2, (17, 12), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(near));
    g.players[0].friends_until.insert(1, g.turn + 5);
    g.players[1].friends_until.insert(0, g.turn + 5);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(far));
    std::sync::Arc::make_mut(&mut g.observed_fellow_seats).insert(2);
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    // A loaded position with contradictory relationships still needs
    // support for a war that is actually under way.
    g.at_war.insert((0, 1));
    assert_eq!(ai.domination_breach_target(&g, 0, &plan), Some(near));
}

#[cfg(any())]
fn ancient_walls_take_a_ram_before_the_war() {
    for on in [false, true] {
        let (mut g, ai, plan, home, _) = case(on);
        let claim = ai.claim_domination_breaker(&mut g, 0, &plan);
        assert_eq!(claim.is_some(), on, "gene {on}");
        assert_eq!(
            head(&g, home),
            on.then_some("battering_ram"),
            "gene {on}: the home queue"
        );
    }
}

#[cfg(any())]
fn a_held_or_queued_breaker_closes_the_claim() {
    let (mut g, ai, plan, home, _) = case(true);
    g.spawn_unit("battering_ram", 0, g.cities[&home].pos);
    assert!(ai.claim_domination_breaker(&mut g, 0, &plan).is_none());
    let (mut g, ai, plan, _, _) = case(true);
    assert!(ai.claim_domination_breaker(&mut g, 0, &plan).is_some());
    assert!(
        ai.claim_domination_breaker(&mut g, 0, &plan).is_none(),
        "the queued ram closes it"
    );
}

#[cfg(any())]
fn medieval_walls_take_a_tower_and_higher_walls_a_gun() {
    let (mut g, ai, plan, home, target) = case(true);
    g.players[0]
        .techs
        .extend(["machinery", "engineering"].map(crate::name::Name::new));
    let city = g.cities.get_mut(&target).unwrap();
    city.buildings.push(crate::name!("walls"));
    city.buildings.push(crate::name!("medieval_walls"));
    city.wall_hp = 200;
    assert!(!AdvancedAi::domination_breaker_fits(
        &g,
        "battering_ram",
        target
    ));
    assert!(AdvancedAi::domination_breaker_fits(
        &g,
        "siege_tower",
        target
    ));
    // A ram already held does not open these walls.
    g.spawn_unit("battering_ram", 0, g.cities[&home].pos);
    assert!(ai.claim_domination_breaker(&mut g, 0, &plan).is_some());
    assert_eq!(head(&g, home), Some("siege_tower"));

    let (mut g, ai, plan, home, target) = case(true);
    g.players[0]
        .techs
        .extend(["machinery", "engineering"].map(crate::name::Name::new));
    let city = g.cities.get_mut(&target).unwrap();
    for building in ["walls", "medieval_walls", "renaissance_walls"] {
        city.buildings.push(crate::name::Name::new(building));
    }
    city.wall_hp = 300;
    assert!(!AdvancedAi::domination_breaker_fits(
        &g,
        "siege_tower",
        target
    ));
    let claim = ai.claim_domination_breaker(&mut g, 0, &plan);
    if AdvancedAi::domination_breaker_fits(&g, "catapult", target) {
        assert!(claim.is_some());
        assert_eq!(head(&g, home), Some("catapult"));
    } else {
        assert!(claim.is_none(), "no gun of ours dents these walls");
    }
}

#[cfg(any())]
fn the_held_declaration_buys_the_breaker_once() {
    let (mut g, mut ai, mut plan, home, target) = case(true);
    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    let objective = g.cities[&target].pos;
    g.cities.get_mut(&target).unwrap().wall_hp = 100;
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    // Nothing waits on the breaker yet: no purchase.
    assert!(!ai.buy_domination_breaker(&mut g, 0, &plan));
    ai.declaration_breaker_hold = Some((objective, g.turn));
    ai.declaration_hold_seen = g.turn;
    let warrior = g
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "warrior")
        .map(|unit| unit.id)
        .unwrap();
    g.units.get_mut(&warrior).unwrap().pos = objective;
    let gold = g.players[0].gold;
    g.players[0].friends_until.insert(1, g.turn + 1);
    assert!(!ai.buy_domination_breaker(&mut g, 0, &plan));
    assert_eq!(g.players[0].gold, gold);
    g.players[0].friends_until.clear();
    let near = g.wdist(g.cities[&home].pos, objective) <= BREAKER_BUY_REACH;
    assert_eq!(ai.buy_domination_breaker(&mut g, 0, &plan), near);
    if near {
        assert!(g.players[0].gold < gold);
        assert!(g
            .units
            .values()
            .any(|unit| unit.owner == 0 && unit.kind == "battering_ram"));
        assert!(
            !ai.buy_domination_breaker(&mut g, 0, &plan),
            "one is alive now"
        );
    }
    // Gene off: nothing.
    let (mut g, mut ai, mut plan, _, target) = case(false);
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    g.cities.get_mut(&target).unwrap().wall_hp = 100;
    ai.declaration_breaker_hold = Some((objective, g.turn));
    ai.declaration_hold_seen = g.turn;
    assert!(!ai.buy_domination_breaker(&mut g, 0, &plan));
}

/// Angkor Thom on turn 55 (`rhai5-ffa-20261227T182221Z`): two enemy soldiers
/// at our capital's door, and our own Warriors within reach of the target.
#[cfg(any())]
fn a_besieged_capital_buys_no_breaker() {
    let mut g = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let capital = g.player_city_ids(0)[0];
    let home = g.cities[&capital].pos;
    let land = |g: &Game, from: Pos, gap: std::ops::RangeInclusive<i32>| {
        let mut tiles: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| gap.contains(&g.wdist(**pos, from)) && !g.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        tiles.sort();
        tiles
    };
    let site = land(&g, home, 9..=12)[0];
    g.place_city(1, site, None);
    let target = g.player_city_ids(1)[0];
    let city = g.cities.get_mut(&target).unwrap();
    city.wall_hp = 100;
    city.buildings.push(crate::name!("walls"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 10.0;
    g.at_war.insert((0, 1));
    g.turn = 60;
    g.host_observed = Arc::new(g.wdisk(home, 9).into_iter().collect());
    let front = land(&g, site, 2..=2)[0];
    g.spawn_unit("warrior", 0, front);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_domination_target_gets_its_breaker();
    ai.enable_besieged_capital_holds_the_chest();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    let mut besieged = g.clone();
    for at in land(&g, home, 2..=2).into_iter().take(2) {
        besieged.spawn_unit("warrior", 1, at);
    }
    assert!(!ai.buy_domination_breaker(&mut besieged, 0, &plan));
    assert_eq!(besieged.players[0].gold, 500.0);

    // It is the hold on the chest that stops it, not the soldiers themselves.
    let mut unheld = AdvancedAi::targeting(VictoryTarget::Domination);
    unheld.enable_domination_target_gets_its_breaker();
    assert!(unheld.buy_domination_breaker(&mut besieged, 0, &plan));

    // The same war with nobody at the door still buys the Ram.
    assert!(ai.buy_domination_breaker(&mut g, 0, &plan));
    assert!(g.players[0].gold < 500.0);
    assert!(g
        .units
        .values()
        .any(|unit| unit.owner == 0 && unit.kind == "battering_ram"));
}

#[cfg(any())]
fn a_ram_walks_to_the_army_before_the_war() {
    let (mut g, ai, plan, home, target) = case(true);
    let objective = g.cities[&target].pos;
    let ram = g.spawn_unit("battering_ram", 0, g.cities[&home].pos);
    // No melee of ours near the walls yet: the ram stays to the ladder.
    assert_eq!(ai.domination_breaker_step(&mut g, 0, ram, &plan), None);
    let warrior = g
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "warrior")
        .map(|unit| unit.id)
        .unwrap();
    let ring = g
        .wdisk(objective, 3)
        .into_iter()
        .filter(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .min_by_key(|pos| (g.wdist(*pos, g.cities[&home].pos), *pos))
        .unwrap();
    g.units.get_mut(&warrior).unwrap().pos = ring;
    let before = g.wdist(g.units[&ram].pos, ring);
    g.players[0].friends_until.insert(1, g.turn + 1);
    assert_eq!(ai.domination_breaker_step(&mut g, 0, ram, &plan), None);
    assert_eq!(g.wdist(g.units[&ram].pos, ring), before);
    g.players[0].friends_until.clear();
    assert_eq!(
        ai.domination_breaker_step(&mut g, 0, ram, &plan),
        Some(true)
    );
    assert!(g.wdist(g.units[&ram].pos, ring) < before);
    // At war the siege's own movers take it.
    g.at_war.insert((0, 1));
    assert_eq!(ai.domination_breaker_step(&mut g, 0, ram, &plan), None);
}

#[cfg(any())]
fn prewar_ram_survives_same_turn_advanced_production_and_restore() {
    let (mut g, mut ai, plan, home, target) = case(true);
    g.cities.get_mut(&home).unwrap().pop = 3;
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&target).unwrap().wall_hp = 100;

    let claim = ai
        .claim_domination_breaker(&mut g, 0, &plan)
        .expect("pre-war Ram should be claimed");
    assert_eq!(head(&g, home), Some("battering_ram"));
    assert!(ai.domination_breaker_claim_holds(&g, 0, home, &plan, &claim.1));

    // Same-turn `advanced_production` must keep the pre-war Ram instead of
    // evicting it at -10,000 (`support_unit_value` before war opens).
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(
        head(&g, home),
        Some("battering_ram"),
        "advanced_production must not displace a valid pre-war domination breaker"
    );

    // If an intermediate writer displaces the pre-war Ram before war opens,
    // `restore_wall_breaker_queues` restores it when safe.
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: Item::Unit {
                unit: crate::name!("scout"),
            },
        },
    )
    .unwrap();
    assert_eq!(head(&g, home), Some("scout"));
    ai.restore_wall_breaker_queues(&mut g, 0, &plan, &[claim], None);
    assert_eq!(
        head(&g, home),
        Some("battering_ram"),
        "restore_wall_breaker_queues should restore a displaced pre-war domination breaker"
    );
}

#[cfg(any())]
fn domination_breaker_claim_releases_when_invalid_or_off() {
    let (mut g, ai, mut plan, home, target) = case(true);
    let ram = Item::Unit {
        unit: crate::name!("battering_ram"),
    };
    g.cities.get_mut(&home).unwrap().queue.push(ram.clone());
    assert!(ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));

    // Threat releases the queue immediately.
    plan.threatened_city = Some(home);
    assert!(!ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));
    plan.threatened_city = None;

    // Recent attack releases the queue.
    g.cities.get_mut(&home).unwrap().last_attacked = g.turn - 2;
    assert!(!ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));
    g.cities.get_mut(&home).unwrap().last_attacked = 0;

    // Friendship/alliance closes the target and releases the queue.
    g.players[0].friends_until.insert(1, g.turn + 5);
    assert!(!ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));
    g.players[0].friends_until.clear();

    // Upgrading walls past Ancient makes a Ram obsolete and releases it.
    let tc = g.cities.get_mut(&target).unwrap();
    tc.buildings.push(crate::name!("walls"));
    tc.buildings.push(crate::name!("medieval_walls"));
    tc.wall_hp = 200;
    assert!(!ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));
    let tc = g.cities.get_mut(&target).unwrap();
    tc.buildings.pop();
    tc.wall_hp = 100;

    // Holding a live Ram releases the queue.
    let uid = g.spawn_unit("battering_ram", 0, g.cities[&home].pos);
    assert!(!ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));
    g.remove_unit(uid);
    assert!(ai.domination_breaker_claim_holds(&g, 0, home, &plan, &ram));

    // Off or legacy/frozen rival: always false.
    let (g_off, ai_off, plan_off, home_off, _) = case(false);
    assert!(!ai_off.domination_breaker_claim_holds(&g_off, 0, home_off, &plan_off, &ram));
}

/// Series 3 Game 6 p2 SiegeTheDay t65 Angkor Thom: under `GrandStrategy::Recovery`
/// at peace, `domination_breach_target` fell through to the pre-war capital
/// fallback and queued a `battering_ram` that `advanced_production` immediately
/// vetoed at `-10000` and replaced with a `settler` on the same frame. Skip the
/// pre-war fallback during Recovery for planning seats while keeping active war
/// targets, non-Recovery plans, and frozen/legacy parity intact.
#[cfg(any())]
fn recovery_at_peace_skips_prewar_breaker_fallback_with_frozen_parity() {
    let (mut g, ai, mut plan, home, target) = case(true);
    plan.strategy = GrandStrategy::Recovery;

    assert_eq!(ai.domination_breach_target(&g, 0, &plan), None);
    assert!(ai.claim_domination_breaker(&mut g, 0, &plan).is_none());
    assert_eq!(head(&g, home), None);

    // An active war target still resolves under Recovery.
    let mut war_plan = plan.clone();
    war_plan.target_player = Some(1);
    war_plan.target_city = Some(target);
    g.at_war.insert((0, 1));
    assert_eq!(ai.domination_breach_target(&g, 0, &war_plan), Some(target));
    g.at_war.clear();

    // Frozen rival chair preserves pre-fix fallback selection.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.domination_breach_target(&g, 0, &plan), Some(target));

    // Legacy controller preserves pre-fix fallback selection.
    let mut legacy = AdvancedAi::legacy();
    legacy.victory_target = Some(VictoryTarget::Domination);
    legacy.enable_domination_target_gets_its_breaker();
    assert_eq!(legacy.domination_breach_target(&g, 0, &plan), Some(target));
}
