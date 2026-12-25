//! The only wildcard in a Classical Republic under siege.

use super::*;
use crate::game::HostPolicyWindow;

fn siege() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new(2, 26, 20, 75, 250, 0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.turn = 56;
    let cid = g.player_city_ids(0)[0];
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = 39;
    city.buildings.push(crate::name!("walls"));
    city.wall_hp = 0;
    let pos = city.pos;
    let adj = g
        .nbrs(pos)
        .into_iter()
        .find(|p| !g.units.values().any(|u| u.pos == *p))
        .unwrap();
    let enemy = g.spawn_test_unit("swordsman", 1, adj);
    g.at_war.insert((0, 1));
    let p = &mut g.players[0];
    p.government = Some("classical_republic".into());
    p.gold = 11.0;
    p.gold_per_turn = 0.7;
    p.civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("political_philosophy"),
        crate::name!("state_workforce"),
        crate::name!("defensive_tactics"),
    ]);
    p.policies.extend([
        crate::name!("agoge"),
        crate::name!("charismatic_leader"),
        crate::name!("urban_planning"),
        crate::name!("god_king"),
    ]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.walls_for_the_war_front = true;
    (g, ai, cid, enemy)
}

#[cfg(any())]
fn no_emergency_slot_without_the_war_front_response() {
    let (mut g, mut ai, _, _) = siege();
    ai.walls_for_the_war_front = false;
    assert!(AdvancedAi::bastions_window(&g, 0).is_some());
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(!g.players[0].policies.contains(&crate::name!("bastions")));
}

#[cfg(any())]
fn a_breach_trades_agoge_for_city_strength_and_keeps_it_during_the_siege() {
    let (mut g, ai, cid, _) = siege();
    assert_eq!(AdvancedAi::bastions_window(&g, 0).unwrap().city, cid);
    for _ in 0..2 {
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        let cards = &g.players[0].policies;
        assert!(cards.contains(&crate::name!("bastions")), "{cards:?}");
        assert!(!cards.contains(&crate::name!("agoge")));
    }
}

#[cfg(any())]
fn old_damage_minor_scratches_and_peace_do_not_take_a_slot() {
    let (mut g, _, cid, enemy) = siege();
    g.at_war.clear();
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
    g.at_war.insert((0, 1));
    let walls = g.city_max_wall_hp(&g.cities[&cid]);
    assert!(walls > 0);
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = walls - 3;
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
    g.cities.get_mut(&cid).unwrap().wall_hp = walls / 2;
    assert!(AdvancedAi::bastions_window(&g, 0).is_some());
    g.remove_unit(enemy);
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
}

#[cfg(any())]
fn a_stronger_column_can_break_lightly_damaged_walls_before_another_window() {
    let (mut g, _, cid, _) = siege();
    let walls = g.city_max_wall_hp(&g.cities[&cid]);
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = walls - 23;
    let pos = city.pos;
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
    let adj = g
        .nbrs(pos)
        .into_iter()
        .find(|p| !g.units.values().any(|u| u.pos == *p))
        .unwrap();
    g.spawn_test_unit("tank", 1, adj);
    let front = AdvancedAi::bastions_window(&g, 0).unwrap();
    assert!(front.can_replace(&g, &crate::name!("chivalry"), false));
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![Item::Unit {
        unit: crate::name!("heavy_chariot"),
    }];
    city.production = 6.0;
    assert!(!front.can_replace(&g, &crate::name!("chivalry"), false));
    g.cities.get_mut(&cid).unwrap().wall_hp = walls;
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
}

#[cfg(any())]
fn a_siege_unit_and_a_weak_taker_can_use_the_spare_diplomatic_slot() {
    let (mut g, mut ai, cid, enemy) = siege();
    let walls = g.city_max_wall_hp(&g.cities[&cid]);
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = walls - 6;
    let pos = city.pos;
    let weak = g.units.get_mut(&enemy).unwrap();
    weak.kind = crate::name!("warrior");
    weak.hp = 32;
    let free = g
        .nbrs(pos)
        .into_iter()
        .find(|p| !g.units.values().any(|u| u.pos == *p))
        .unwrap();
    let engine = g.spawn_test_unit("catapult", 1, free);
    let p = &mut g.players[0];
    p.civics.insert(crate::name!("political_philosophy"));
    p.policies.remove(&crate::name!("agoge"));
    p.policies.insert(crate::name!("diplomatic_league"));
    let front = AdvancedAi::bastions_window(&g, 0).unwrap();
    assert!(front.can_replace(&g, &crate::name!("diplomatic_league"), false));
    assert!(!front.can_replace(&g, &crate::name!("charismatic_leader"), false));
    let mut alone = g.clone();
    alone.players[0]
        .policies
        .remove(&crate::name!("charismatic_leader"));
    assert!(!front.can_replace(&alone, &crate::name!("diplomatic_league"), false));
    let mut unsupported = g.clone();
    unsupported.remove_unit(enemy);
    assert!(AdvancedAi::bastions_window(&unsupported, 0).is_none());
    let mut no_engine = g.clone();
    no_engine.units.get_mut(&engine).unwrap().kind = crate::name!("archer");
    assert!(AdvancedAi::bastions_window(&no_engine, 0).is_none());
    let mut intact = g.clone();
    intact.cities.get_mut(&cid).unwrap().wall_hp = walls;
    assert!(AdvancedAi::bastions_window(&intact, 0).is_none());
    ai.retarget(VictoryTarget::Diplomacy);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Recovery);
    let cards = &g.players[0].policies;
    assert!(cards.contains(&crate::name!("bastions")), "{cards:?}");
    assert!(!cards.contains(&crate::name!("diplomatic_league")));
}

#[cfg(any())]
fn keep_limes_when_the_besieged_city_can_join_multiple_first_wall_starts() {
    let (mut g, _, _, _) = siege();
    let front = AdvancedAi::bastions_window(&g, 0).unwrap();
    let limes = crate::name!("limes");
    g.players[0].techs.insert(crate::name!("masonry"));
    g.found_city_for(0, (5, 5), None);
    assert!(front.can_replace(&g, &limes, false));
    g.found_city_for(0, (15, 5), None);
    assert!(front.can_replace(&g, &limes, false));
    g.cities.get_mut(&front.city).unwrap().buildings.clear();
    assert!(!front.can_replace(&g, &limes, false));
    assert!(front.can_replace(&g, &crate::name!("agoge"), false));
}

#[cfg(any())]
fn the_card_needs_a_free_live_change_and_an_unlock() {
    let (mut g, _, cid, _) = siege();
    let seen = g.wdisk(g.cities[&cid].pos, 2).into_iter().collect();
    Arc::make_mut(&mut g.host).host_observed = Arc::new(seen);
    for open in [false, true] {
        Arc::make_mut(&mut g.host)
            .host_policy_windows
            .insert(0, HostPolicyWindow { turn: 56, open });
        assert_eq!(AdvancedAi::bastions_window(&g, 0).is_some(), open);
    }
    g.players[0]
        .civics
        .remove(&crate::name!("defensive_tactics"));
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
}

#[cfg(any())]
fn preserve_maintenance_loyalty_and_almost_finished_front_line_walls() {
    let (mut g, _, cid, _) = siege();
    let front = AdvancedAi::bastions_window(&g, 0).unwrap();
    assert!(front.can_replace(&g, &crate::name!("limes"), false));
    for card in [
        "conscription",
        "limitanei",
        "professional_army",
        "urban_planning",
    ] {
        assert!(!front.can_replace(&g, &Name::new(card), false));
    }
    let castle = Item::Building {
        building: crate::name!("medieval_walls"),
    };
    let cost = g.item_cost_for_city(0, cid, &castle);
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![castle];
    city.production = cost - 1.0;
    let front = AdvancedAi::bastions_window(&g, 0).unwrap();
    assert!(!front.can_replace(&g, &crate::name!("limes"), false));
    g.players[0].gold_per_turn = -3.3;
    assert!(AdvancedAi::unpaid_army_needs_the_slot(&g, 0));
    g.players[0].policies.insert(crate::name!("conscription"));
    assert!(!AdvancedAi::unpaid_army_needs_the_slot(&g, 0));
}
