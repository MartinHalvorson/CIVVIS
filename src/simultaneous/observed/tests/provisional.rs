//! Observe a real callback on each side of a hidden creation. Check both
//! the exact planning copies and the orders that land on the host.
use super::*;
use crate::game::{EmergencyProposal, Item};
use crate::simultaneous::OrderOutcome::{Committed, Dropped};
use std::cell::RefCell;

fn wonder_turn(offset: u32) -> Game {
    let mut g = neighbors();
    let city = g.player_city_ids(1)[0];
    let home = g.cities[&city].pos;
    let open = g.nbrs(home);
    let site = open[0];
    let pos = open[1];
    assert_eq!(g.wdist(site, pos), 1);
    for at in [site, pos] {
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = Some(city);
    }
    let district = crate::name!("holy_site");
    g.map.tiles.get_mut(&site).unwrap().district = Some(district);
    g.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("forest"));
    let c = g.cities.get_mut(&city).unwrap();
    c.districts.insert(district, site);
    c.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    c.pressure.insert("Home".into(), 1000.);
    let p = &mut g.players[1];
    p.techs.insert(crate::name!("astrology"));
    p.civics.insert(crate::name!("theology"));
    p.religion = Some("Home".into());
    g.current = 1;
    g.board_written();
    let item = Item::Wonder {
        wonder: crate::name!("mahabodhi_temple"),
        pos,
    };
    let due = g.item_cost_for_city(1, city, &item);
    g.apply(1, &Action::Produce { city, item }).unwrap();
    g.cities.get_mut(&city).unwrap().production = due - 0.1;
    g.current = 0;
    g.next_id += offset;
    g
}

#[test]
fn the_apostles_of_mahabodhi_have_no_draw_until_their_host_ids_arrive() {
    let mut draws = std::collections::BTreeSet::new();
    for extra in [0, 1, 37] {
        let mut g = wonder_turn(extra);
        let first = g.next_id;
        let apostles = |v: &Game| {
            v.player_unit_ids(1)
                .into_iter()
                .filter(|id| v.units[id].kind == "apostle")
                .collect::<Vec<_>>()
        };
        assert!(apostles(&g).is_empty());
        let result = play(&mut g, |v, pid| {
            if pid != 1 {
                return;
            }
            let granted = apostles(v);
            assert_eq!(granted.len(), 2);
            for id in granted {
                assert_ne!(id, first);
                assert!(v.units[&id].moves_left > 0.);
                assert!(v.promotion_pending(id));
                assert!(v.available_promotions(id).is_empty());
                assert!(v
                    .player_decision_view(1)
                    .available_promotions(id)
                    .is_empty());
                let guess = Action::Promote {
                    unit: id,
                    promotion: crate::name!("debater"),
                };
                assert!(v.apply(1, &guess).is_err());
            }
        });
        assert_eq!((result.applied, result.dropped), (0, 0));
        assert_eq!(apostles(&g), vec![first, first + 1]);
        let result = play(&mut g, |v, pid| {
            if pid == 1 {
                for unit in apostles(v) {
                    let cards = v.available_promotions(unit);
                    assert_eq!(cards.len(), 3);
                    v.apply(
                        1,
                        &Action::Promote {
                            unit,
                            promotion: cards[0],
                        },
                    )
                    .unwrap();
                }
            }
        });
        assert_eq!((result.applied, result.dropped), (2, 0));
        for unit in apostles(&g) {
            let chosen = &g.units[&unit].promotions;
            assert_eq!(chosen.len(), 1);
            draws.insert(*chosen.first().unwrap());
        }
    }
    assert!(draws.len() > 1);
}

#[test]
fn only_a_random_draw_needs_to_wait_for_an_issued_id() {
    use std::sync::Arc;
    let mut g = neighbors();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let _ = Slots::observed(&g).unwrap().orders(&mut g, 0);
    let fighter = g.spawn_unit("warrior", 0, home);
    g.units.get_mut(&fighter).unwrap().xp = 30;
    assert!(!g.available_promotions(fighter).is_empty());
    let band = g.spawn_unit("rock_band", 0, home);
    assert!(g.promotion_pending(band));
    assert!(g.available_promotions(band).is_empty());
    let mut other = g.clone();
    other.duel_trades = None;
    let cards = other.available_promotions(band);
    assert_eq!(cards.len(), 3);
    let mut native = g.clone();
    native.host_observed = Arc::new([home].into());
    assert_eq!(native.available_promotions(band), cards);
    let offered = cards[1];
    Arc::make_mut(&mut g.host_band_promotions).insert(
        band,
        crate::game::HostBandPromotions {
            held: Default::default(),
            offered: [offered].into(),
        },
    );
    assert_eq!(g.available_promotions(band), [offered]);
}

#[test]
fn hidden_pieces_cannot_change_the_allocator_or_a_second_look_at_the_new_city() {
    let start = table(2, 0);
    let origin = start.units[&start.player_unit_ids(1)[0]].pos;
    let at = start
        .nbrs(origin)
        .into_iter()
        .find(|&pos| {
            let tile = start.map.get(pos).unwrap();
            start.units_at(pos).is_empty()
                && !start.player_can_see(0, pos)
                && start.rules.is_passable(tile)
                && !start.rules.is_water(tile)
        })
        .unwrap();
    assert!(!start.has_met(0, 1));
    assert!(!start.player_can_see(0, at));
    let mut evidence = Vec::new();
    for extra in [0, 1, 37] {
        let mut g = start.clone();
        if extra != 0 {
            g.spawn_unit("builder", 1, at);
            g.next_id += extra - 1;
        }
        g.board_written();
        let first = g.next_id;
        let seen = RefCell::new(Vec::new());
        let counts = play(&mut g, |v, pid| {
            if pid == 0 {
                seen.borrow_mut()
                    .push(crate::protocol::save_value(v).unwrap());
                let provisional = settle(v, pid);
                assert_ne!(first, provisional);
                let again = v.player_decision_view(pid);
                assert!(again.cities.contains_key(&provisional));
                seen.borrow_mut()
                    .push(crate::protocol::save_value(&again).unwrap());
                v.apply(
                    pid,
                    &Action::Produce {
                        city: provisional,
                        item: Item::Unit {
                            unit: crate::name!("builder"),
                        },
                    },
                )
                .unwrap();
            }
        });
        assert_eq!((counts.applied, counts.dropped), (2, 0));
        assert_eq!(g.player_city_ids(0), [first]);
        assert_eq!(g.next_id, first + 1);
        assert!(
            matches!(g.cities[&first].queue.first(), Some(Item::Unit { unit }) if unit == "builder")
        );
        assert_eq!(seen.borrow().len(), 2);
        evidence.push(seen.into_inner());
    }
    assert!(evidence.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn a_new_turn_keeps_issued_ids_and_never_reuses_an_earlier_provisional_id() {
    let mut g = table(2, 0);
    let mut slots = std::collections::BTreeSet::new();
    for t in 0..3 {
        let current = RefCell::new(vec![]);
        let cities = [g.player_city_ids(0), g.player_city_ids(1)];
        let mut turn = g.clone();
        play(&mut g, |v, pid| {
            assert_eq!(v.player_city_ids(pid), cities[pid]);
            current.borrow_mut().push(v.next_id);
            if t == 0 {
                let first = v.next_id;
                assert_eq!(first, settle(v, pid));
            }
        });
        let observed = current.into_inner();
        assert_eq!(observed.len(), 2);
        assert!(observed.iter().all(|&id| slots.insert(id)));
        // A fresh controller from a restored start sees exactly the same
        // range. No process-global clock or planner memory is required.
        let bytes = serde_json::to_vec(&turn).unwrap();
        turn = serde_json::from_slice(&bytes).unwrap();
        play(&mut turn, |v, pid| assert_eq!(v.next_id, observed[pid]));
    }
}

#[test]
fn an_upkeep_spy_keeps_the_target_and_binds_to_the_actual_agent() {
    let mut planned = None;
    for extra in [0, 1, 37] {
        let mut g = neighbors();
        let target = g.player_city_ids(0)[0];
        let home = g.player_city_ids(1)[0];
        g.players[1]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.players[1].explored.insert(g.cities[&target].pos);
        g.current = 1;
        let item = Item::Unit {
            unit: crate::name!("spy"),
        };
        let due = g.item_cost_for_city(1, home, &item);
        g.apply(1, &Action::Produce { city: home, item }).unwrap();
        g.cities.get_mut(&home).unwrap().production = due - 0.1;
        g.current = 0;
        g.next_id += extra;
        g.board_written();
        let spy = g.next_id;
        let mut ais = vec![
            Controller(|v: &mut Game, pid| if pid == 1 {
                let local = *v.spies.keys().next().unwrap();
                // A promotion drawn for a speculative level must also wait.
                let mut earned = v.speculative_clone();
                earned.spies.get_mut(&local).unwrap().level = 1;
                assert!(earned.available_spy_promotions(local).is_empty());
                earned.duel_trades = None;
                assert_eq!(earned.available_spy_promotions(local).len(), 3);
                v.apply(
                    1,
                    &Action::AssignSpy {
                        spy: local,
                        city: target,
                    },
                )
                .unwrap();
            });
            g.players.len()
        ];
        let (_, rows) = receipts::compare(&mut g, &mut ais, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].outcome, Committed);
        assert_eq!(rows[0].bound, Some(Action::AssignSpy { spy, city: target }));
        assert_ne!(rows[0].bound.as_ref(), Some(&rows[0].planned));
        assert_eq!(g.spies[&spy].city, Some(target));
        assert_eq!(
            planned.get_or_insert_with(|| rows[0].planned.clone()),
            &rows[0].planned
        );
    }
}

#[test]
fn a_recruited_general_is_bound_before_its_next_order() {
    let mut g = neighbors();
    let cost = g.gp_cost(0, "general");
    g.players[0].gpp.insert("general".into(), cost);
    let general = g.next_id;
    let orders = |v: &mut Game, pid| {
        if pid == 0 {
            v.apply(
                0,
                &Action::RecruitGreatPerson {
                    kind: "general".into(),
                },
            )
            .unwrap();
            let unit = v
                .player_unit_ids(0)
                .into_iter()
                .find(|id| v.units[id].kind == "great_general")
                .unwrap();
            v.apply(0, &Action::DisbandUnit { unit }).unwrap();
        }
    };
    let mut ais = vec![Controller(orders); g.players.len()];
    let (counts, rows) = receipts::compare(&mut g, &mut ais, None);
    assert_eq!((counts.applied, counts.dropped), (2, 0));
    assert_eq!(rows[1].bound, Some(Action::DisbandUnit { unit: general }));
    assert_ne!(rows[1].bound.as_ref(), Some(&rows[1].planned));
    assert!(!g.units.contains_key(&general));
    assert_eq!(g.next_id, general + 1);
}

#[test]
fn a_special_session_uses_only_an_already_issued_request() {
    let mut base = neighbors();
    base.turn = 72;
    base.world_era = 2;
    let request = base.next_id;
    base.next_id += 1;
    base.players[0].diplomatic_favor = 100.;
    base.pending_emergencies.push(EmergencyProposal {
        id: request,
        kind: "send_aid".into(),
        target: 0,
        city: base.player_city_ids(0)[0],
        original_owner: 0,
        eligible: [1].into_iter().collect(),
        requested: base.turn,
        religion: None,
        called_by: None,
        taken_from: None,
    });
    base.board_written();
    for new in [false, true] {
        let mut g = base.clone();
        let orders = |v: &mut Game, pid| {
            if pid == 0 {
                // Simulate a legal call in the planning copy for a proposal
                // which has not been issued on the host.
                if new {
                    v.pending_emergencies[0].id = v.next_id;
                    v.next_id += 1;
                }
                let request = v.requests_open_to(0)[0].id;
                v.apply(0, &Action::CallSpecialSession { request }).unwrap();
            }
        };
        let mut ais = vec![Controller(orders); g.players.len()];
        let (_, rows) = receipts::compare(&mut g, &mut ais, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].outcome, if new { Dropped } else { Committed });
        assert_eq!(
            rows[0].bound,
            (!new).then_some(Action::CallSpecialSession { request })
        );
    }
}

#[test]
fn invalid_ranges_abort_without_a_partial_commit_or_a_host_counter_change() {
    for case in 0..5 {
        let mut g = neighbors();
        match case {
            0 => g.next_id = u32::MAX,
            1 => g.turn = u32::MAX,
            2 => {
                let real = g.next_id;
                g.next_id = 1 << 28;
                g.spawn_unit("builder", 0, g.cities[&g.player_city_ids(0)[0]].pos);
                g.next_id = real;
            }
            _ => {}
        }
        let at = (g.turn, g.current, g.next_id, g.log.len());
        let plan = |v: &mut Game, pid| {
            assert!(case >= 3);
            if pid == 0 {
                let tech = v.available_techs(0)[0];
                v.apply(0, &Action::Research { tech }).unwrap();
            } else if case == 3 {
                v.next_id -= 1;
            } else {
                v.next_id += 4097;
            }
        };
        let mut ais = vec![Controller(plan); g.players.len()];
        let mut c = SimultaneousCensus::default();
        let mut rows = vec![];
        assert!(!step_observed_cycle_with_receipts(
            &mut g, &mut ais, &mut c, None, &mut rows
        ));
        assert!(c.aborted && rows.is_empty());
        assert_eq!(c.applied, 0);
        assert_eq!((g.turn, g.current, g.next_id, g.log.len()), at);
    }
}

#[test]
fn ordinary_simultaneous_other_markets_and_mirrored_boards_keep_their_counter() {
    #[derive(Clone)]
    struct Inspect(u32);
    impl Ai for Inspect {
        fn take_turn(&mut self, g: &mut Game, pid: usize) {
            if pid == 0 {
                assert_eq!(g.next_id, self.0);
            }
        }
    }
    for mode in 0..3 {
        let mut g = table(2, 0);
        match mode {
            0 => g.duel_trades = None,
            1 => g.host_observed = std::sync::Arc::new([(8, 12)].into()),
            _ => {}
        }
        let mut ais = vec![Inspect(g.next_id); g.players.len()];
        let mut census = SimultaneousCensus::default();
        assert!(if mode == 2 {
            crate::simultaneous::step_cycle(&mut g, &mut ais, 1, &mut census)
        } else {
            step_observed_cycle(&mut g, &mut ais, &mut census)
        });
    }
}
