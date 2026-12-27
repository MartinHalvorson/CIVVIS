use super::*;
use crate::game::{HostMenuEntry, HostPolicyWindow};

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

fn board(kind: &str, offer: &str) -> (Game, u32, AdvancedAi) {
    let mut g = Game::new_full(2, 24, 16, 132_009, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let p = &mut g.players[0];
    p.government = Some("chiefdom".into());
    p.civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "early_empire",
            "foreign_trade",
        ]
        .map(Name::new),
    );
    p.policies = ["maritime_industries", "ilkum"].map(Name::new).into();
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, [Name::new(offer)].into());
    let turn = g.turn;
    g.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 3;
    city.queue = vec![unit(kind)];
    g.board_written();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.queue_production_cards = true;
    (g, cid, ai)
}

#[cfg(any())]
fn uses_the_final_head_and_never_spends_gold() {
    for (kind, card, keep) in [
        ("settler", "colonization", "maritime_industries"),
        ("archer", "agoge", "ilkum"),
    ] {
        let (mut g, cid, ai) = board(kind, card);
        let before = multiplier(&g, 0, cid);
        let gold = g.players[0].gold;
        ai.review_queue_production_cards(&mut g, 0);
        assert!(g.players[0].policies.contains(&Name::new(card)), "{kind}");
        assert!(g.players[0].policies.contains(&Name::new(keep)));
        assert!(multiplier(&g, 0, cid) > before);
        assert_eq!(g.players[0].gold, gold);
        assert_eq!(g.cities[&cid].queue, vec![unit(kind)]);
    }
}

#[cfg(any())]
fn respects_the_flag_window_and_menu() {
    for reason in [
        "off",
        "locked",
        "stale",
        "missing",
        "absent",
        "finishing",
        "pending",
    ] {
        let (mut g, cid, mut ai) = board("settler", "colonization");
        match reason {
            "off" => ai.queue_production_cards = false,
            "locked" => g.host_policy_windows.get_mut(&0).unwrap().open = false,
            "stale" => g.host_policy_windows.get_mut(&0).unwrap().turn += 1,
            "missing" => g.host_policy_windows.clear(),
            "absent" => {
                Arc::make_mut(&mut g.host)
                    .host_policy_choices
                    .insert(0, [Name::new("agoge")].into());
            }
            "finishing" => {
                let key = Game::production_block_key(&unit("settler"));
                Arc::make_mut(&mut g.host_buildable).insert(
                    cid,
                    [(
                        key,
                        HostMenuEntry {
                            cost: Some(50.0),
                            turns: Some(1.0),
                        },
                    )]
                    .into(),
                );
            }
            _ => g.players[0].pending_government = Some("oligarchy".into()),
        }
        g.board_written();
        let held = g.players[0].policies.clone();
        ai.review_queue_production_cards(&mut g, 0);
        assert_eq!(g.players[0].policies, held, "{reason}");
    }
}

#[cfg(any())]
fn keeps_non_production_cards_and_ignores_later_orders() {
    for (kind, offer) in [
        ("archer", "agoge"),
        ("builder", "colonization"),
        ("galley", "maritime_industries"),
    ] {
        let (mut g, cid, ai) = board(kind, offer);
        g.players[0].policies = ["discipline", "ilkum"].map(Name::new).into();
        g.cities.get_mut(&cid).unwrap().queue.push(unit("settler"));
        g.board_written();
        let held = g.players[0].policies.clone();
        ai.review_queue_production_cards(&mut g, 0);
        assert_eq!(g.players[0].policies, held);
    }
}

#[cfg(any())]
fn leaves_a_paid_deck_closed_even_with_plenty_of_gold() {
    let (mut g, _, ai) = board("archer", "agoge");
    Arc::make_mut(&mut g.host).host_policy_choices.clear();
    g.host_policy_windows.clear();
    g.players[0].policies.clear();
    g.turn = 10;
    for name in ["maritime_industries", "ilkum"] {
        g.apply(
            0,
            &Action::SlotPolicy {
                policy: Name::new(name),
            },
        )
        .unwrap();
    }
    g.players[0].gold = 500.0;
    g.turn += 1;
    g.board_written();
    assert!(g.policy_change_cost(0) > 0.0);
    ai.review_queue_production_cards(&mut g, 0);
    assert_eq!(g.players[0].gold, 500.0);
    assert!(g.players[0]
        .policies
        .contains(&Name::new("maritime_industries")));
}

#[cfg(any())]
fn does_not_trade_four_turns_of_urban_planning_for_a_sliver_of_production() {
    let (mut g, cid, ai) = board("settler", "colonization");
    g.players[0].policies = ["discipline", "urban_planning"].map(Name::new).into();
    g.board_written();
    let item = unit("settler");
    let rate = g.city_yields(cid).production * multiplier(&g, 0, cid);
    let key = Game::production_block_key(&item);
    Arc::make_mut(&mut g.host_buildable).insert(
        cid,
        [(
            key,
            HostMenuEntry {
                cost: Some(rate + 0.1),
                turns: Some(2.0),
            },
        )]
        .into(),
    );
    g.board_written();
    ai.review_queue_production_cards(&mut g, 0);
    assert!(g.players[0].policies.contains(&Name::new("urban_planning")));
}

#[cfg(any())]
fn classical_republic_can_move_an_idle_economic_wildcard_to_agoge() {
    let (mut g, cid, ai) = board("archer", "agoge");
    let p = &mut g.players[0];
    p.government = Some("classical_republic".into());
    p.civics.insert(Name::new("political_philosophy"));
    p.policies = [
        "charismatic_leader",
        "god_king",
        "urban_planning",
        "colonization",
    ]
    .map(Name::new)
    .into();
    g.board_written();
    let before = multiplier(&g, 0, cid);
    ai.review_queue_production_cards(&mut g, 0);
    assert!(g.players[0].policies.contains(&Name::new("agoge")));
    assert!(g.players[0].policies.contains(&Name::new("urban_planning")));
    assert!(!g.players[0].policies.contains(&Name::new("colonization")));
    assert!(multiplier(&g, 0, cid) > before);
}
