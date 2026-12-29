//! Exercise separation on only the active player's visible copy.
use super::*;
use civvis::ai::Ai;
use civvis::game::{DuelTrades, GameOptions};
use civvis::setup::{BaseRuleset, TurnStructure};

fn front() -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        seat_cheat_levels: (0..3).map(|pid| (pid, 0)).collect(),
        ..GameOptions::new(3, 42, 28, 33021, 250, 0)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    for t in g.map.tiles.values_mut() {
        *t = civvis::world::Tile::new(t.pos);
        t.terrain = civvis::name!("grassland");
    }
    for (pid, pos) in [(0, (4, 10)), (1, (15, 10)), (2, (32, 18))] {
        g.place_city(pid, pos, None);
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.current = 0;
    g.at_war.insert((0, 1));
    g.spawn_unit("horseman", 1, (6, 10));
    g
}

#[test]
fn separate_two_groups_before_any_ordinary_order_and_check_the_real_log() {
    struct Ask;
    impl Ai for Ask {
        fn take_turn(&mut self, g: &mut Game, pid: usize) {
            assert!(crowded(g, pid).is_empty());
            g.log.push(pid, Action::EndTurn);
        }
    }
    let mut g = front();
    for pos in [(4, 10), (4, 11)] {
        g.spawn_unit("infantry", 0, pos);
        g.spawn_unit("archer", 0, pos);
    }
    let mut view = g.player_decision_view(0);
    let (reports, rx) = std::sync::mpsc::channel();
    let mut player = First {
        inner: Box::new(Ask),
        reports,
    };
    let at = view.log.len();
    player.take_turn(&mut view, 0);
    let receipt = rx.try_recv().unwrap();
    assert_eq!(receipt.orders.len(), 2);
    assert!(receipt
        .orders
        .iter()
        .all(|a| matches!(a, Action::Move { .. } | Action::MoveTo { .. })));
    let receipts = view
        .log
        .since(at)
        .take(2)
        .enumerate()
        .map(|(index, (who, a))| OrderReceipt {
            turn: view.turn,
            seat: *who,
            index,
            planned: a.clone(),
            bound: Some(a.clone()),
            outcome: OrderOutcome::Committed,
        })
        .collect::<Vec<_>>();
    assert_eq!(receipt.confirm(&receipts, None)["review"], false);
    assert_eq!(
        receipt.confirm(&receipts[..1], std::num::NonZeroUsize::new(1))["review"],
        true
    );
    assert_eq!(receipt.confirm(&[], None)["review"], true);
    assert_eq!(g.units_at((4, 10)).len(), 2);
}

#[test]
fn no_foe_in_view_and_no_mixed_layers_trigger_the_rule() {
    let mut g = front();
    let city = (4, 10);
    for kind in ["warrior", "galley", "builder", "missionary"] {
        g.spawn_unit(kind, 0, city);
    }
    assert_eq!(separate(&mut g.player_decision_view(0), 0), None);
    g.spawn_unit("archer", 0, city);
    g.at_war.clear();
    assert_eq!(separate(&mut g.player_decision_view(0), 0), None);
    g.at_war.insert((0, 2));
    let far = g.spawn_unit("warrior", 2, (32, 18));
    assert!(!g.player_can_see(0, g.units[&far].pos));
    assert!(!g.player_decision_view(0).units.contains_key(&far));
    assert_eq!(separate(&mut g.player_decision_view(0), 0), None);
}

#[test]
fn move_a_blocker_first_when_it_opens_an_exit_without_attacking() {
    let mut g = front();
    let city = (4, 10);
    let first = g.spawn_unit("infantry", 0, city);
    let other = g.spawn_unit("warrior", 0, city);
    let exits = g
        .map
        .disk(city, 1)
        .into_iter()
        .filter(|&pos| pos != city)
        .collect::<Vec<_>>();
    for pos in exits {
        g.spawn_unit("warrior", 0, pos);
    }
    for id in [first, other] {
        g.units.get_mut(&id).unwrap().moves_left = 1.;
    }
    let mut view = g.player_decision_view(0);
    let start = view.log.len();
    assert_eq!(separate(&mut view, 0), Some(true));
    let orders = view.log.since(start).map(|(_, a)| a).collect::<Vec<_>>();
    assert_eq!(orders.len(), 2);
    assert!(orders
        .iter()
        .all(|a| matches!(a, Action::Move { .. } | Action::MoveTo { .. })));
    assert_eq!(view.units_at(city), vec![first]);
}

#[test]
fn only_disband_an_eligible_extra_unit_when_no_move_is_possible() {
    let mut g = front();
    let city = (4, 10);
    let one = g.spawn_unit("infantry", 0, city);
    let two = g.spawn_unit("warrior", 0, city);
    for id in [one, two] {
        let u = g.units.get_mut(&id).unwrap();
        u.hp = 70;
        u.moves_left = 0.;
    }
    let mut blocked = g.player_decision_view(0);
    struct Never;
    impl Ai for Never {
        fn take_turn(&mut self, _: &mut Game, _: usize) {
            panic!("blocked unit cannot precede ordinary play")
        }
    }
    let (reports, rx) = std::sync::mpsc::channel();
    First {
        inner: Box::new(Never),
        reports,
    }
    .take_turn(&mut blocked, 0);
    let problem = rx.try_recv().unwrap();
    assert_eq!(problem.confirm(&[], None)["review"], true);
    assert_eq!(blocked.units_at(city).len(), 2);
    g.units.get_mut(&two).unwrap().hp = 100;
    let mut view = g.player_decision_view(0);
    assert_eq!(separate(&mut view, 0), Some(true));
    assert_eq!(view.units_at(city), vec![one]);
    assert!(!view.units.contains_key(&two));
}

#[test]
fn a_visible_attack_on_the_encampment_also_counts_away_from_the_centre() {
    let mut g = front();
    let city = g.city_at((4, 10)).unwrap();
    let camp = (7, 10);
    let horse = g.units_at((6, 10))[0];
    g.at_war.remove(&(0, 1));
    g.at_war.insert((0, 2));
    let other = g.spawn_unit("warrior", 2, (8, 10));
    g.spawn_unit("archer", 0, camp);
    g.spawn_unit("archer", 0, camp);
    let visible = g.player_decision_view(0);
    assert!(visible.units.contains_key(&other) && visible.units.contains_key(&horse));
    assert!(crowded(&visible, 0).is_empty());
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(civvis::name!("encampment"), camp);
    assert_eq!(crowded(&g.player_decision_view(0), 0).len(), 1);
}

#[test]
fn naval_support_and_faith_units_have_independent_slots() {
    let mut g = front();
    let home = (4, 10);
    for kind in [
        "warrior",
        "galley",
        "missionary",
        "battering_ram",
        "trader",
        "builder",
    ] {
        g.spawn_unit(kind, 0, home);
    }
    assert!(crowded(&g.player_decision_view(0), 0).is_empty());
    for kind in ["trader", "builder", "missionary", "galley", "battering_ram"] {
        g.spawn_unit(kind, 0, home);
    }
    let view = g.player_decision_view(0);
    let groups = crowded(&view, 0);
    assert_eq!(groups.len(), 3);
    let mut kinds = groups
        .iter()
        .map(|ids| view.units[&ids[0]].kind.to_string())
        .collect::<Vec<_>>();
    kinds.sort();
    assert_eq!(kinds, ["battering_ram", "galley", "missionary"]);
}

#[test]
fn the_simultaneous_host_withholds_a_second_move_at_one_input() {
    use civvis::simultaneous::{step_observed_cycle_with_receipts, SimultaneousCensus};
    struct Wait;
    impl Ai for Wait {
        fn take_turn(&mut self, _: &mut Game, _: usize) {}
    }
    let mut opening = front();
    for pos in [(4, 10), (4, 11)] {
        opening.spawn_unit("infantry", 0, pos);
        opening.spawn_unit("archer", 0, pos);
    }
    for budget in [None, std::num::NonZeroUsize::new(1)] {
        let mut g = opening.clone();
        let (reports, rx) = std::sync::mpsc::channel();
        let mut players = (0..g.players.len())
            .map(|_| First {
                inner: Box::new(Wait),
                reports: reports.clone(),
            })
            .collect::<Vec<_>>();
        let mut counts = SimultaneousCensus::default();
        let mut receipts = Vec::new();
        let ran = step_observed_cycle_with_receipts(
            &mut g,
            &mut players,
            &mut counts,
            budget,
            &mut receipts,
        );
        assert!(ran && !counts.aborted);
        let receipt = rx.try_recv().expect("two stacked garrisons");
        assert_eq!(receipt.seat, 0);
        let detail = receipt.confirm(&receipts, budget);
        assert_eq!(detail["matched_prefix"], true, "{detail}");
        assert_eq!(detail["review"], budget.is_some());
        assert_eq!(
            crowded(&g.player_decision_view(0), 0).len(),
            usize::from(budget.is_some())
        );
    }
}

#[test]
fn opening_separation_follows_the_bound_id_and_cannot_borrow_a_later_move() {
    let plan = Action::Move {
        unit: 19,
        to: (4, 5),
    };
    let mut row = OrderReceipt {
        turn: 18,
        seat: 3,
        index: 0,
        planned: plan.clone(),
        bound: Some(Action::Move {
            unit: 27,
            to: (4, 5),
        }),
        outcome: OrderOutcome::Committed,
    };
    let opening = Receipt {
        turn: 18,
        seat: 3,
        clear: true,
        orders: vec![plan],
    };
    assert_eq!(
        opening.confirm(std::slice::from_ref(&row), None)["review"],
        false
    );
    let mut later = row.clone();
    later.index = 1;
    row.outcome = OrderOutcome::Dropped;
    assert_eq!(opening.confirm(&[row, later], None)["review"], true);
}
