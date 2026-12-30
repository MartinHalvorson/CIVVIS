use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::{HostPolicyWindow, Spy, SpyMission};

fn race() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
    }
    g.current = 0;
    g.turn = 120;
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.players[1].science_projects.extend([
        "launch_earth_satellite".to_owned(),
        "launch_moon_landing".to_owned(),
    ]);
    let p = &mut g.players[0];
    p.government = Some("classical_republic".into());
    p.civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("political_philosophy"),
        crate::name!("diplomatic_service"),
    ]);
    let mut ai = AdvancedAi::new();
    ai.enable_spies_take_machiavellianism();
    let ours = g.player_city_ids(0)[0];
    let theirs = g.player_city_ids(1)[0];
    g.cities.get_mut(&ours).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("spy"),
    }];
    (g, ai, ours, theirs)
}

#[test]
fn a_free_review_can_speed_an_active_spy_build() {
    opt_in_off_in_both_controllers("spies-take-machiavellianism", |ai| {
        ai.spies_take_machiavellianism
    });
    let (mut g, ai, cid, _) = race();
    let card = crate::name!("machiavellianism");
    let before = g.item_prod_mult(0, cid, g.cities[&cid].queue.first());
    let gold = g.players[0].gold;
    for open in [false, true] {
        let turn = g.turn;
        Arc::make_mut(&mut g.host)
            .host_policy_windows
            .insert(0, HostPolicyWindow { turn, open });
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        assert_eq!(g.players[0].policies.contains(&card), open);
        assert_eq!(g.players[0].gold, gold);
    }
    assert_eq!(
        g.item_prod_mult(0, cid, g.cities[&cid].queue.first()),
        before + 0.5
    );
    assert_eq!(g.spy_modifiers(0).1, 0.75);
}

#[test]
fn neither_an_unseen_race_nor_an_unavailable_card_can_claim_a_slot() {
    let (g, ai, cid, _) = race();
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    assert_eq!(ai.spy_time_card(&g, &now), Some("machiavellianism"));
    assert_eq!(AdvancedAi::new().spy_time_card(&g, &now), None);
    for change in 0..7 {
        let mut board = g.clone();
        let mut outlook = ai.policy_outlook(&board, 0, GrandStrategy::Science);
        match change {
            0 => board.victory_conditions.science = false,
            1 => board.players[1].alive = false,
            2 => {
                board.players[0].met.remove(&1);
                board.players[1].met.remove(&0);
            }
            3 => {
                Arc::make_mut(&mut board.host)
                    .host_policy_choices
                    .insert(0, Default::default());
            }
            4 => board.players[1].science_projects.clear(),
            5 => board.cities.get_mut(&cid).unwrap().queue.insert(
                0,
                Item::Unit {
                    unit: crate::name!("builder"),
                },
            ),
            _ => outlook.objective = GrandStrategy::Recovery,
        }
        assert_eq!(ai.spy_time_card(&board, &outlook), None, "case {change}");
    }
}

#[test]
fn a_free_slot_cannot_hasten_a_spy_already_due_next_turn() {
    let (mut g, ai, cid, _) = race();
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let key = Game::production_block_key(&g.cities[&cid].queue[0]);
    for turns in [1.0, 2.0] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                key.clone(),
                crate::game::HostMenuEntry {
                    cost: Some(150.0),
                    turns: Some(turns),
                },
            );
        assert_eq!(ai.spy_time_card(&g, &now).is_some(), turns > 1.0);
    }
}

#[test]
fn a_spy_must_be_ready_for_a_new_mission_at_the_racer() {
    let (mut g, ai, ours, theirs) = race();
    g.cities.get_mut(&ours).unwrap().queue.clear();
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Culture);
    let spy = Spy {
        id: 1000,
        owner: 0,
        level: 0,
        promotions: Default::default(),
        city: Some(theirs),
        ready_turn: g.turn,
        mission: None,
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    };
    g.spies.insert(spy.id, spy.clone());
    assert_eq!(ai.spy_time_card(&g, &now), None, "travel alone");
    let center = g.cities[&theirs].pos;
    let pad = g
        .wdisk(center, 1)
        .into_iter()
        .find(|&pos| {
            pos != center
                && g.map
                    .get(pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("free land beside the city");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(theirs);
    tile.district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&theirs)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    for change in 0..7 {
        let mut agent = spy.clone();
        match change {
            0 => agent.owner = 2,
            1 => agent.ready_turn += 1,
            2 => agent.captured_by = Some(1),
            3 => agent.city = Some(g.player_city_ids(2)[0]),
            4 => {
                agent.mission = Some(SpyMission {
                    kind: "disrupt_rocketry".into(),
                    city: theirs,
                    target: g.cities[&theirs].pos,
                    started: g.turn,
                    ends: g.turn + 4,
                })
            }
            5 => agent.level = 1, // Promotion first, no operation this turn.
            _ => {}
        }
        g.spies.insert(agent.id, agent);
        assert_eq!(
            ai.spy_time_card(&g, &now).is_some(),
            change == 6,
            "case {change}"
        );
    }
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy.id,
        crate::game::HostUnitFacts {
            spy_missions: Some(["gain_sources".to_owned()].into()),
            ..Default::default()
        },
    );
    assert_eq!(
        ai.spy_time_card(&g, &now),
        None,
        "host withholds disruption"
    );
}

#[test]
fn large_nobarb_auto_arms_machiavellianism_for_denial_spies_with_parity() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 79_219, 250, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .unwrap();
            g.found_city_for(pid, g.units[&settler].pos, None);
        }
        g.current = 0;
        g.turn = 120;
        g.record_contact(0, 1);
        g.players[1].science_projects.extend([
            "launch_earth_satellite".to_owned(),
            "launch_moon_landing".to_owned(),
        ]);
        g.players[0].government = Some("classical_republic".into());
        g.players[0].civics.extend([
            crate::name!("code_of_laws"),
            crate::name!("political_philosophy"),
            crate::name!("diplomatic_service"),
        ]);
        let ours = g.player_city_ids(0)[0];
        g.cities.get_mut(&ours).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("spy"),
        }];
        g
    };
    let g = make_board(false);
    let with_barbs = make_board(true);
    let ai = AdvancedAi::new();
    assert!(!ai.spies_take_machiavellianism);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    assert_eq!(
        ai.spy_time_card(&g, &now),
        Some("machiavellianism"),
        "large No-Barbarians planning seat auto-arms Machiavellianism for denial Spies"
    );

    let barb_now = ai.policy_outlook(&with_barbs, 0, GrandStrategy::Science);
    assert_eq!(
        ai.spy_time_card(&with_barbs, &barb_now),
        None,
        "Barbarian board preserves Machiavellianism parity"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.spy_time_card(&g, &now),
        None,
        "frozen rival preserves Machiavellianism parity"
    );
}
