use super::*;
use crate::game::GovernorState;
use crate::setup::GameSpeed;

fn board(governor: &str, promotions: &[&str]) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new(3, 32, 22, 71, 250, 0);
    g.game_speed = GameSpeed::Online;
    // The rule under test is the governor's. Where this seed's Barbarians
    // happen to land must not decide whether either city counts as safe.
    let barbarians: Vec<u32> = g
        .units
        .iter()
        .filter(|(_, unit)| g.players[unit.owner].is_barbarian)
        .map(|(id, _)| *id)
        .collect();
    for id in barbarians {
        g.remove_unit(id);
    }
    g.barb_pid = None;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let old = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    let new = g.found_city_for(0, (10, 10), None);
    g.cities.get_mut(&old).unwrap().pop = 2;
    g.cities.get_mut(&new).unwrap().pop = 20;
    for cid in [old, new] {
        g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    g.players[0].governor_roster.insert(
        governor.to_string(),
        GovernorState {
            city: Some(old),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: promotions.iter().map(|p| p.to_string()).collect(),
        },
    );
    g.players[0].governors = vec![old];
    g.turn = g.standard_duration(16) * 8;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
    };
    (g, AdvancedAi::new(), plan, old, new)
}

#[test]
fn moves_respect_residency_clock_threats_loyalty_and_other_governors() {
    let (mut g, mut ai, mut plan, old, new) = board("pingala", &["researcher", "connoisseur"]);
    ai.enable_pingala_follows_research();
    assert_eq!(
        ai.governor_dividend_destination(&g, 0, "pingala", &plan),
        Some(new)
    );
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .assigned_turn = g.turn - 1;
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .assigned_turn = 0;
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .disabled_until = g.turn + 10;
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .disabled_until = 0;
    g.cities.get_mut(&old).unwrap().loyalty = 89.0;
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
    g.cities.get_mut(&old).unwrap().loyalty = 100.0;
    plan.threatened_city = Some(new);
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
    plan.threatened_city = None;
    let mut victor = g.players[0].governor_roster["pingala"].clone();
    victor.city = Some(new);
    g.players[0].governor_roster.insert("victor".into(), victor);
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
    g.players[0].governor_roster.remove("victor");
    plan.strategy = GrandStrategy::Recovery;
    ai.relocate_governors_for_dividends(&mut g, 0, &plan);
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(old));
    plan.strategy = GrandStrategy::Science;
    g.turn = 249;
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_none());
}

#[test]
fn counterfactuals_leave_the_real_governor_and_yields_unchanged() {
    let (g, ai, plan, old, _) = board("pingala", &["researcher", "connoisseur"]);
    let roster = g.players[0].governor_roster.clone();
    let reading = AdvancedAi::governor_dividend_reading(&g, 0);
    // Also test inside a caller-owned memo, the shape of the real turn.
    let _memo = g.query_memo();
    assert!(ai
        .governor_dividend_destination(&g, 0, "pingala", &plan)
        .is_some());
    assert!(g.players[0].governor_roster == roster);
    assert_eq!(g.players[0].governors, vec![old]);
    assert_eq!(AdvancedAi::governor_dividend_reading(&g, 0), reading);
}

fn clipped_native_post(template: &Game, turn: u32, governor: &str) -> Game {
    let mut g = template.clone();
    g.turn = turn;
    let establish = g.governor_establishment_turns(g.rules.governors[governor].establish_turns);
    g.players[0]
        .governor_roster
        .get_mut(governor)
        .unwrap()
        .assigned_turn = turn.saturating_sub(establish);
    g
}

#[test]
fn native_fresh_boards_eventually_relocate_despite_clipped_establishment_age() {
    let (template, mut ai, plan, old, new) = board("pingala", &["researcher", "connoisseur"]);
    ai.enable_pingala_follows_research();
    ai.live_governor_assignment_adapter = true;
    let review = template.standard_duration(16).max(1);
    let mut moved = None;
    for turn in template.turn..=template.turn + review * 2 {
        let mut fresh = clipped_native_post(&template, turn, "pingala");
        let establish =
            fresh.governor_establishment_turns(fresh.rules.governors["pingala"].establish_turns);
        assert!(
            turn - fresh.players[0].governor_roster["pingala"].assigned_turn
                < fresh.standard_duration(20)
        );
        ai.plan_governors(&mut fresh, 0, &plan);
        if fresh.players[0].governor_roster["pingala"].city == Some(new) {
            assert!(turn - (template.turn - establish) >= fresh.standard_duration(20));
            moved = Some(turn);
            break;
        }
        assert_eq!(fresh.players[0].governor_roster["pingala"].city, Some(old));
    }
    let turn = moved.expect("observing the same post lets its cooldown expire");
    // The host may still show the old post on another frame while assignment
    // is in flight. One request per turn, even though the old residence is mature.
    let mut lagged = clipped_native_post(&template, turn, "pingala");
    ai.plan_governors(&mut lagged, 0, &plan);
    assert_eq!(lagged.players[0].governor_roster["pingala"].city, Some(old));
}

#[test]
fn a_promotion_leaves_the_deferred_assignment_for_the_next_frame() {
    let (mut host, mut ai, plan, old, new) = board("pingala", &["researcher"]);
    ai.enable_pingala_follows_research();
    ai.live_governor_assignment_adapter = true;
    let mut first = host.clone();
    first.players[0]
        .counters
        .insert("district_governor_titles".into(), 1);
    let start = first.log.len();
    ai.plan_governors(&mut first, 0, &plan);
    let mut orders = first.log.since(start);
    assert!(matches!(
        orders.next(),
        Some((_, Action::PromoteGovernor { .. }))
    ));
    assert!(matches!(
        orders.next(),
        Some((_, Action::ReassignGovernor { .. }))
    ));

    // The host has only received the promotion. Replan in the same turn.
    let pingala = host.players[0].governor_roster.get_mut("pingala").unwrap();
    pingala.promotions = first.players[0].governor_roster["pingala"]
        .promotions
        .clone();
    let mut next = host.clone();
    ai.plan_governors(&mut next, 0, &plan);
    assert_eq!(next.players[0].governor_roster["pingala"].city, Some(new));
    ai.plan_governors(&mut host, 0, &plan);
    assert_eq!(host.players[0].governor_roster["pingala"].city, Some(old));
}

#[test]
fn native_replan_frames_do_not_count_as_residence_turns() {
    let (template, mut ai, plan, old, _) = board("pingala", &["researcher"]);
    ai.enable_pingala_follows_research();
    ai.live_governor_assignment_adapter = true;
    let establish =
        template.governor_establishment_turns(template.rules.governors["pingala"].establish_turns);
    for _ in 0..30 {
        let mut fresh = clipped_native_post(&template, template.turn, "pingala");
        ai.plan_governors(&mut fresh, 0, &plan);
        assert_eq!(fresh.players[0].governor_roster["pingala"].city, Some(old));
        assert_eq!(ai.governor_residence_age(&fresh, 0, "pingala"), establish);
    }
}

#[test]
fn native_post_clock_survives_city_id_remapping_but_not_a_different_post() {
    let (template, mut ai, _, old, new) = board("pingala", &["researcher"]);
    ai.live_governor_assignment_adapter = true;
    let first = clipped_native_post(&template, template.turn, "pingala");
    ai.observe_governor_posts(&first, 0);
    let establish =
        first.governor_establishment_turns(first.rules.governors["pingala"].establish_turns);
    let mut remapped = clipped_native_post(&template, template.turn + 1, "pingala");
    let mut city = remapped.cities.remove(&old).unwrap();
    let replacement_id = old + 10000;
    city.id = replacement_id;
    remapped.cities.insert(replacement_id, city);
    remapped.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .city = Some(replacement_id);
    remapped.players[0].governors = vec![replacement_id];
    ai.observe_governor_posts(&remapped, 0);
    assert_eq!(
        ai.governor_residence_age(&remapped, 0, "pingala"),
        establish + 1
    );
    remapped.turn += 1;
    remapped.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .city = Some(new);
    remapped.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .assigned_turn = remapped.turn - establish;
    ai.observe_governor_posts(&remapped, 0);
    assert_eq!(
        ai.governor_residence_age(&remapped, 0, "pingala"),
        establish
    );
}

#[test]
fn native_post_clock_resets_for_neutralization_missing_posts_and_clock_rollback() {
    let (template, mut ai, _, old, _) = board("pingala", &["researcher"]);
    ai.live_governor_assignment_adapter = true;
    let mut g = clipped_native_post(&template, template.turn, "pingala");
    ai.observe_governor_posts(&g, 0);
    g = clipped_native_post(&template, template.turn + 20, "pingala");
    ai.observe_governor_posts(&g, 0);
    assert!(ai.governor_residence_age(&g, 0, "pingala") > g.standard_duration(20));
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .disabled_until = g.turn + 2;
    ai.observe_governor_posts(&g, 0);
    assert!(!ai.remembered_governor_posts.contains_key("pingala"));
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .disabled_until = 0;
    ai.observe_governor_posts(&g, 0);
    let establish = g.governor_establishment_turns(g.rules.governors["pingala"].establish_turns);
    assert_eq!(ai.governor_residence_age(&g, 0, "pingala"), establish);
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .city = None;
    ai.observe_governor_posts(&g, 0);
    assert!(!ai.remembered_governor_posts.contains_key("pingala"));
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .city = Some(old);
    ai.observe_governor_posts(&g, 0);
    g = clipped_native_post(&template, template.turn - 1, "pingala");
    ai.observe_governor_posts(&g, 0);
    assert_eq!(ai.governor_residence_age(&g, 0, "pingala"), establish);
}

#[test]
fn native_post_clock_resets_when_establishment_restarts_in_the_same_city() {
    let (template, mut ai, _, _, _) = board("pingala", &["researcher"]);
    ai.live_governor_assignment_adapter = true;
    let g = clipped_native_post(&template, template.turn, "pingala");
    ai.observe_governor_posts(&g, 0);
    let mut g = clipped_native_post(&template, template.turn + 20, "pingala");
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .assigned_turn = g.turn;
    ai.observe_governor_posts(&g, 0);
    assert_eq!(ai.governor_residence_age(&g, 0, "pingala"), 0);
}

#[test]
fn ordinary_governor_cooldowns_ignore_native_observation_memory() {
    let (template, mut ai, plan, old, _) = board("pingala", &["researcher"]);
    ai.enable_pingala_follows_research();
    ai.live_governor_assignment_adapter = true;
    let g = clipped_native_post(&template, template.turn, "pingala");
    ai.observe_governor_posts(&g, 0);
    ai.live_governor_assignment_adapter = false;
    let mut g = clipped_native_post(
        &template,
        template.turn + template.standard_duration(16),
        "pingala",
    );
    ai.plan_governors(&mut g, 0, &plan);
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(old));
    assert!(ai.remembered_governor_posts.is_empty());
}

#[test]
fn pingala_version_two_retains_the_ordinary_research_relocation() {
    let (mut g, mut ai, plan, old, new) = board("pingala", &["researcher", "connoisseur"]);
    ai.enable_pingala_follows_research();
    ai.relocate_governors_for_dividends(&mut g, 0, &plan);
    assert_ne!(old, new);
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(new));
}

#[test]
fn magnus_vertical_integration_seeks_industrial_cluster_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "magnus-vertical-integration-seeks-cluster",
        |ai| ai.magnus_vertical_integration_seeks_cluster,
    );

    let (mut g, mut ai, plan, old, new) = board(
        "magnus",
        &["surplus_logistics", "industrialist", "vertical_integration"],
    );
    // Place two neighbor cities on opposite sides of `new` (10, 10) so ONLY
    // `new` sits within 6 tiles of BOTH Industrial Zones (distance 5 each),
    // while `iz_a` and `iz_b` are 10 tiles apart and `old` is far away.
    for pos in [(10, 10), (16, 10), (15, 10), (4, 10), (5, 10), (1, 1)] {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    let iz_a = g.found_city_for(0, (16, 10), None);
    let iz_b = g.found_city_for(0, (4, 10), None);
    for (cid, site) in [(iz_a, (15, 10)), (iz_b, (5, 10))] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.districts.insert(crate::name!("industrial_zone"), site);
        city.buildings.push(crate::name!("workshop"));
        city.buildings.push(crate::name!("factory"));
        if !city.owned_tiles.contains(&site) {
            city.owned_tiles.push(site);
        }
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.district = Some(crate::name!("industrial_zone"));
        tile.owner_city = Some(cid);
        tile.pillaged = false;
    }
    // Keep `old` well outside 6 tiles of the cluster so Magnus's Vertical
    // Integration pays zero in `old` and full cluster yield in `new`.
    let old_pos = g.cities[&old].pos;
    if g.wdist(old_pos, (15, 10)) <= 6 || g.wdist(old_pos, (5, 10)) <= 6 {
        g.cities.get_mut(&old).unwrap().pos = (1, 1);
    }
    g.board_written();

    ai.enable_magnus_follows_settlers();
    assert_eq!(
        ai.governor_dividend_destination(&g, 0, "magnus", &plan),
        None,
        "off: magnus-follows-settlers never relocates vertical_integration Magnus"
    );

    ai.enable_magnus_vertical_integration_seeks_cluster();
    assert_eq!(
        ai.governor_dividend_destination(&g, 0, "magnus", &plan),
        Some(new),
        "on: vertical_integration Magnus moves into the multi-Factory cluster"
    );
}
