//! Checks at the controller boundary and again after real simultaneous commitment.
use super::*;
use crate::game::{Action, DuelTrades, GameOptions, TurnStats};
use crate::setup::{BaseRuleset, GameSpeed, TurnStructure};

mod limit;
mod menus;
mod provisional;
mod receipts;

fn table(majors: usize, minors: usize) -> Game {
    let (width, height) = if majors == 10 { (96, 60) } else { (42, 28) };
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_owned(),
        disaster_intensity: 0,
        barbarians: false,
        seat_cheat_levels: (0..majors).map(|i| (i, 0)).collect(),
        ..GameOptions::new(majors, width, height, 33021, 250, minors)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    g.set_fog_memory(true);
    g.set_war_ledger(false);
    g
}

#[derive(Clone)]
struct Controller<F>(F);
impl<F: Fn(&mut Game, usize)> Ai for Controller<F> {
    fn take_turn(&mut self, view: &mut Game, pid: usize) {
        if view.players[pid].is_major() {
            assert!(view.log.is_empty());
            assert!(view.log.creations().is_empty());
            assert!(view.chronicle.turn_stats.is_empty());
            assert_eq!(view.duel_trades, Some(DuelTrades::CplFfa));
            (self.0)(view, pid);
        }
    }
}

fn play(g: &mut Game, controller: impl Fn(&mut Game, usize) + Clone) -> SimultaneousCensus {
    let mut ais = vec![Controller(controller); g.players.len()];
    let mut counts = SimultaneousCensus::default();
    assert!(step_observed_cycle(g, &mut ais, &mut counts));
    assert!(!counts.aborted);
    counts
}

#[test]
fn competing_third_envoys_cannot_reveal_a_minor_army_before_commit() {
    let mut base = table(2, 1);
    let minor = base.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for seat in 0..2 {
        base.players[seat].met.extend([minor, 1 - seat]);
        base.players[minor].met.insert(seat);
        base.players[seat].envoys = vec![(minor, 2)];
        base.players[seat].envoys_free = 1;
    }
    base.board_written();
    let hidden = base
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&p| {
            !base.player_can_see(0, p)
                && !base.player_can_see(1, p)
                && base.city_at(p).is_none()
                && base.units_at(p).is_empty()
        })
        .take(2)
        .collect::<Vec<_>>();
    let marker = hidden[0];
    let public = base.player_decision_view(1);
    let mut decisions = Vec::new();
    for (i, &at) in hidden.iter().enumerate() {
        let mut g = base.clone();
        g.seed += i as u64;
        g.rng = crate::rng::Rng::new(745 + i as u64);
        g.spawn_unit("warrior", minor, at);
        let send = Action::SendEnvoy { player: minor };
        // On an unrestricted copy the third Envoy would expose the army.
        let mut unrestricted = g.clone();
        unrestricted.current = 1;
        unrestricted.apply(1, &send).unwrap();
        assert_eq!(unrestricted.suzerain_of(minor), Some(1));
        assert_eq!(
            !unrestricted
                .player_decision_view(1)
                .units_at(marker)
                .is_empty(),
            at == marker
        );
        let counts = play(&mut g, |v, pid| {
            assert!(v.units_at(marker).is_empty());
            assert_eq!(v.envoys_at(pid, minor), 2);
            if pid == 1 {
                assert_eq!(v.seed, public.seed);
                assert_eq!(v.rng, public.rng);
            }
            v.apply(pid, &send).unwrap();
            assert_eq!(v.suzerain_of(minor), Some(pid));
            if pid == 1 {
                let next = v.player_decision_view(pid);
                let seen = !next.units_at(marker).is_empty();
                let tech = next.available_techs(pid)[usize::from(seen)];
                v.apply(pid, &Action::Research { tech }).unwrap();
            }
        });
        assert_eq!((counts.applied, counts.dropped), (3, 0));
        assert_eq!((g.envoys_at(0, minor), g.envoys_at(1, minor)), (3, 3));
        assert_eq!(g.suzerain_of(minor), None);
        assert!(g.player_decision_view(1).units_at(marker).is_empty());
        decisions.push(
            g.log
                .iter()
                .find(|(pid, a)| *pid == 1 && matches!(a, Action::Research { .. }))
                .unwrap()
                .clone(),
        );
    }
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0], decisions[1]);
}

#[test]
fn a_tied_move_withholds_the_next_ring_until_the_order_really_lands() {
    let mut base = table(2, 0);
    let target = (17, 12);
    let beyond = (19, 12);
    for pos in base.map.disk(target, 4) {
        *base.map.tiles.get_mut(&pos).unwrap() = crate::world::Tile::new(pos);
        base.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    let first = base.spawn_unit("warrior", 0, (17, 11));
    let second = base.spawn_unit("warrior", 1, (16, 12));
    base.map.tiles.get_mut(&beyond).unwrap().resource = Some(crate::name!("deer"));
    base.board_written();
    assert!(!base.player_can_see(1, beyond));
    for blocked in [false, true] {
        let mut g = base.clone();
        let counts = play(&mut g, |v, pid| {
            if pid == 0 && !blocked {
                return;
            }
            let unit = if pid == 0 { first } else { second };
            assert!(v.units.contains_key(&unit));
            if pid == 1 {
                assert_eq!(v.map.get(beyond).unwrap().resource, None);
            }
            v.apply(pid, &Action::Move { unit, to: target }).unwrap();
            if pid == 1 {
                let next = v.player_decision_view(pid);
                assert_eq!(next.map.get(beyond).unwrap().terrain, "unknown");
                assert_eq!(next.map.get(beyond).unwrap().resource, None);
            }
        });
        assert_eq!(counts.dropped, u64::from(blocked));
        assert_eq!(g.units[&second].pos == target, !blocked);
        let seen = g.player_decision_view(1);
        assert_eq!(seen.map.get(beyond).unwrap().resource.is_some(), !blocked);
    }
}

#[test]
fn a_hidden_training_cost_does_not_make_a_combat_conflict() {
    let mut g = table(2, 0);
    let target = (17, 12);
    for pos in g.map.disk(target, 3) {
        *g.map.tiles.get_mut(&pos).unwrap() = crate::world::Tile::new(pos);
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    let unit = g.spawn_unit("archer", 0, (16, 12));
    let defender = g.spawn_unit("warrior", 1, target);
    g.units.get_mut(&defender).unwrap().production_cost = 123.;
    g.board_written();
    let counts = play(&mut g, |v, pid| {
        if pid == 0 {
            assert_eq!(v.units[&defender].production_cost, 0.);
            v.apply(pid, &Action::Ranged { unit, target }).unwrap();
        }
    });
    assert_eq!((counts.applied, counts.unit_conflicts), (1, 0));
    assert!(g.units[&defender].hp < 100);
}

#[test]
fn ten_majors_keep_public_totals_and_no_private_trees_or_history() {
    let mut g = table(10, 15);
    for pid in 0..10 {
        g.current = pid;
        settle(&mut g, pid);
        let peer = (pid + 1) % 10;
        g.players[pid].met.insert(peer);
        g.players[peer].met.insert(pid);
        g.players[pid].techs.insert(crate::name!("mining"));
        g.players[pid].civics.insert(crate::name!("code_of_laws"));
    }
    g.current = 0;
    let tech = g.available_techs(0)[0];
    g.apply(0, &Action::Research { tech }).unwrap();
    g.chronicle.turn_stats_mut().push(TurnStats {
        turn: g.turn,
        player: 2,
        cities: 3,
        science: 5.,
        culture: 6.,
        production: 11.,
        faith: 4.,
        gold: 2.,
        score: Some(40),
    });
    let seed = g.seed;
    let counts = play(&mut g, |v, pid| {
        assert_ne!(v.seed, seed);
        let peer = (pid + 1) % 10;
        assert!(v.has_met(pid, peer));
        let stats = v.observed_public_empire_stats[&peer];
        assert_eq!((stats.techs, stats.civics), (Some(1), Some(1)));
        let again = v.player_decision_view(pid);
        assert_eq!(again.observed_public_empire_stats[&peer], stats);
        assert_eq!(again.military_power(peer), v.military_power(peer));
        assert_eq!(again.score(peer), v.score(peer));
        assert_eq!(again.player_visibility(pid), v.player_visibility(pid));
        assert_eq!(again.empire_reading(pid), v.empire_reading(pid));
        assert_eq!(again.empire_reading(peer), v.empire_reading(peer));
        assert!(again.players[peer].techs.is_empty() && again.players[peer].civics.is_empty());
    });
    assert_eq!(counts.planned, 0);
    assert!(!g.chronicle.turn_stats.is_empty());
}

fn settle(g: &mut Game, pid: usize) -> u32 {
    let unit = g
        .player_unit_ids(pid)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(pid, &Action::FoundCity { unit }).unwrap();
    g.player_city_ids(pid)[0]
}

#[test]
fn upkeep_and_two_orders_keep_their_own_ids_after_an_earlier_seat_founds() {
    use crate::game::Item;
    let mut g = table(2, 0);
    g.current = 1;
    let city = settle(&mut g, 1);
    let item = Item::Unit {
        unit: crate::name!("builder"),
    };
    let due = g.item_cost_for_city(1, city, &item);
    g.apply(1, &Action::Produce { city, item }).unwrap();
    g.cities.get_mut(&city).unwrap().production = due - 0.1;
    g.current = 0;
    for pid in 0..2 {
        g.players[pid].gold = 5000.;
    }
    g.board_written();
    let start = g.log.len();
    let first = g.next_id;
    let mut replay = g.clone();
    let counts = play(&mut g, |v, pid| {
        let home = if pid == 0 {
            settle(v, pid)
        } else {
            // The Builder trained during upkeep gets a provisional id.
            // Seat zero takes the next host id when its city commits.
            let unit = v
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| v.units[id].kind == "builder")
                .unwrap();
            assert_ne!(unit, first);
            v.apply(pid, &Action::DisbandUnit { unit }).unwrap();
            city
        };
        let unit = v.next_id;
        v.apply(
            pid,
            &Action::Buy {
                city: home,
                unit: crate::name!("builder"),
                currency: "gold".into(),
                formation: 0,
            },
        )
        .unwrap();
        v.apply(pid, &Action::DisbandUnit { unit }).unwrap();
    });
    assert_eq!((counts.planned, counts.applied, counts.dropped), (6, 6, 0));
    assert_eq!(g.cities[&first].owner, 0);
    let mut disbanded = std::collections::BTreeSet::new();
    for (pid, a) in g.log.since(start) {
        if let Action::DisbandUnit { unit } = a {
            assert_eq!(replay.units[unit].owner, *pid);
            assert_eq!(replay.units[unit].kind, "builder");
            assert!(disbanded.insert(*unit));
        }
        replay.apply(*pid, a).unwrap();
    }
    assert_eq!(disbanded.len(), 3);
    assert_eq!(g.next_id, replay.next_id);
}

fn neighbors() -> Game {
    let mut g = table(2, 0);
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
        g.current = pid;
        settle(&mut g, pid);
    }
    g.current = 0;
    g.turn = 13;
    g.board_written();
    g
}

#[test]
fn a_trade_turn_keeps_its_quotes_without_showing_the_sellers_lands() {
    let mut g = neighbors();
    for (pid, name) in [(0, "silk"), (1, "wine")] {
        let id = g.player_city_ids(pid)[0];
        let mut copies = 0;
        for pos in g.cities[&id].owned_tiles.clone() {
            let produce = g.city_at(pos).is_none() && copies < 2;
            let t = g.map.tiles.get_mut(&pos).unwrap();
            t.resource = produce.then(|| crate::name::Name::new(name));
            t.improvement = produce.then_some(crate::name!("plantation"));
            t.pillaged = false;
            copies += usize::from(produce);
        }
        assert_eq!(copies, 2);
    }
    g.board_written();
    let quotes = g.quick_deals(1);
    assert_eq!(quotes.len(), 1);
    let counts = play(&mut g, |v, pid| {
        if pid == 0 {
            let tech = v.available_techs(0)[0];
            v.apply(0, &Action::Research { tech }).unwrap();
            return;
        }
        assert!(v.player_city_ids(0).is_empty());
        assert_eq!(v.quick_deals(pid), quotes);
        let mut again = v.player_decision_view(pid);
        let quote = again.quick_deals(pid).remove(0);
        assert_eq!(quote, quotes[0]);
        let action = Action::Trade {
            player: quote.partner,
            offer: Box::new(quote.offer),
            request: Box::new(quote.request),
        };
        again.apply(pid, &action).unwrap();
        v.apply(pid, &action).unwrap();
        assert!(v.quick_deals(pid).is_empty());
    });
    assert_eq!((counts.applied, counts.dropped), (2, 0));
    assert_eq!(g.active_trade_deals.len(), 1);
    for pid in 0..2 {
        assert_eq!(g.resource_access_count(pid, "silk"), 1);
        assert_eq!(g.resource_access_count(pid, "wine"), 1);
    }
}

#[derive(Debug, Clone)]
struct NoPacts;
impl crate::game::ActionGate for NoPacts {
    fn refuses(&mut self, _: &mut Game, _: usize, a: &Action) -> Option<&'static str> {
        matches!(
            a,
            Action::ProposeDeal {
                friendship: true,
                ..
            }
        )
        .then_some("declined")
    }
    fn clone_box(&self) -> Box<dyn crate::game::ActionGate> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

#[test]
fn a_public_refusal_still_applies_and_the_receiver_can_accept_peace() {
    let mut g = neighbors();
    let pact = Action::ProposeDeal {
        player: 1,
        give_gold: 0.,
        give_gpt: 0.,
        request_gold: 0.,
        request_gpt: 0.,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: None,
    };
    g.clone().apply(0, &pact).unwrap();
    g.host_gate = Some(Box::new(NoPacts));
    let counts = play(&mut g, |v, pid| {
        if pid == 0 {
            assert_eq!(v.apply(0, &pact).unwrap_err(), "declined");
            assert_eq!(
                v.player_decision_view(0).apply(0, &pact).unwrap_err(),
                "declined"
            );
        }
    });
    assert_eq!(counts.planned, 0);
    assert!(g.pending_deals.is_empty());
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.turn = g.peace_available_at(0, 1).unwrap();
    g.board_written();
    g.apply(0, &Action::offer_peace(1)).unwrap();
    let accept = Action::AcceptDeal {
        deal: g.pending_deals.last().unwrap().id,
    };
    let counts = play(&mut g, |v, pid| {
        if pid == 1 {
            v.player_decision_view(pid).apply(pid, &accept).unwrap();
            v.apply(pid, &accept).unwrap();
        }
    });
    assert_eq!((counts.applied, counts.dropped), (1, 0));
    assert!(!g.is_at_war(0, 1));
    assert!(g.host_gate.is_some());
}

#[test]
fn rolling_major_observation_matches_cloned_seat_worlds_across_cycles() {
    let mut rolling_board = table(3, 2);
    let mut cloned_board = rolling_board.clone();
    let seats = rolling_board.players.len();
    let mut rolling_ais: Vec<_> = (0..seats).map(|_| crate::ai::AdvancedAi::new()).collect();
    let mut cloned_ais = rolling_ais.clone();

    for _ in 0..3 {
        let mut rolling_census = SimultaneousCensus::default();
        let mut rolling_receipts = Vec::new();
        assert!(step_observed_cycle_with_receipts(
            &mut rolling_board,
            &mut rolling_ais,
            &mut rolling_census,
            None,
            &mut rolling_receipts,
        ));

        let mut cloned_census = SimultaneousCensus::default();
        let mut cloned_receipts = Vec::new();
        let slots = Slots::observed(&cloned_board).unwrap();
        assert!(crate::simultaneous::checked_cycle(
            &mut cloned_board,
            &mut cloned_census,
            Some(&mut cloned_receipts),
            slots,
            |prepared| {
                prepared
                    .into_iter()
                    .map(|(seat, world)| {
                        let ai = &mut cloned_ais[seat];
                        let plan = if world.players[seat].is_major() {
                            record_observed(&world, seat, ai, slots)?
                        } else {
                            PlannedSeat::record(world, seat, ai)
                        };
                        Some((seat, plan))
                    })
                    .collect()
            },
        ));

        assert_eq!(format!("{rolling_census:?}"), format!("{cloned_census:?}"));
        assert_eq!(rolling_receipts, cloned_receipts);
        assert_eq!(rolling_board.turn, cloned_board.turn);
        assert_eq!(rolling_board.next_id, cloned_board.next_id);
        assert_eq!(rolling_board.log.len(), cloned_board.log.len());
        for (a, b) in rolling_board.log.iter().zip(cloned_board.log.iter()) {
            assert_eq!(a, b);
        }
    }
}
