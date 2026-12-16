//! A refusal changes the seat's next projection, never the rules on the board.
use super::*;
use crate::game::{DealItems, PlanningRole};

fn board() -> Game {
    let mut g = Game::new_full(3, 28, 18, 41, 30, 0, false);
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        g.record_contact(a, b);
    }
    for player in 0..3 {
        g.players[player].gold = 100.0;
    }
    g
}

fn offer(player: usize, gold: f64, proposal: bool) -> Action {
    if proposal {
        Action::ProposeDeal {
            player,
            give_gold: gold,
            request_gold: 0.0,
            open_borders: false,
            friendship: false,
            peace: false,
            alliance: None,
        }
    } else {
        Action::Trade {
            player,
            offer: Box::new(DealItems {
                gold,
                ..Default::default()
            }),
            request: Box::default(),
        }
    }
}

fn issue(g: &mut Game, action: &Action, refused: &mut TurnRefusals) -> Option<bool> {
    execute_observed_action_recorded(g, 0, action, &mut Vec::new(), refused, &mut BTreeSet::new())
}

#[test]
fn only_the_refused_quote_is_blocked_on_the_next_pass() {
    for proposal in [false, true] {
        let mut g = board();
        let terms = offer(1, 37.0, proposal);
        let mut refused = TurnRefusals::default();
        g.players[0].gold = 20.0;
        for _ in 0..2 {
            assert_eq!(issue(&mut g, &terms, &mut refused), Some(true));
        }
        assert_eq!(refused.offers, [terms.clone()]);
        assert!(refused.production.is_empty());
        // Make the terms affordable so it is only memory, not validation,
        // that prevents this private plan from relying on them.
        g.players[0].gold = 100.0;
        let mut view = g.player_decision_view(0);
        view.set_planning_role(PlanningRole::Seat);
        assert!(view.clone().apply(0, &terms).is_ok());
        refused.inform(&mut view, 0);
        let balance = view.players[0].gold;
        let deals = view.pending_deals.len();
        assert_eq!(
            view.apply(0, &terms),
            Err("already declined this turn".into())
        );
        assert_eq!(view.players[0].gold, balance);
        assert_eq!(view.pending_deals.len(), deals);
        assert!(view.clone().apply(0, &terms).is_err());
        for changed in [
            offer(1, 36.0, proposal),
            offer(2, 37.0, proposal),
            offer(1, 37.0, !proposal),
        ] {
            view.clone().apply(0, &changed).unwrap();
        }
        assert!(view.apply(0, &offer(1, 250.0, proposal)).is_err());
        assert!(issue(&mut g, &terms, &mut refused).is_some());
        assert_eq!(g.players[0].counters["player:refused"], 2);
        assert_eq!(refused.offers.len(), 1);
    }
}

#[test]
fn terms_do_not_follow_a_different_seat_turn_or_saved_board() {
    let mut g = board();
    let terms = offer(1, 37.0, false);
    let mut refused = TurnRefusals::default();
    assert!(issue(&mut g.clone(), &terms, &mut refused).is_some());
    assert!(refused.offers.is_empty(), "success creates no block");
    g.set_planning_role(PlanningRole::Seat);
    let saved = serde_json::to_vec(&g).unwrap();
    g.remember_declined_offers(0, std::slice::from_ref(&terms));
    assert_eq!(serde_json::to_vec(&g).unwrap(), saved);
    assert!(g.clone().apply(0, &terms).is_err());
    let mut other = g.clone();
    other.current = 2;
    other.apply(2, &terms).unwrap();
    let mut later = g.clone();
    later.turn += 1;
    later.apply(0, &terms).unwrap();
    g.set_planning_role(PlanningRole::Off);
    g.apply(0, &terms).unwrap();
    g.set_planning_role(PlanningRole::Seat);
    g.apply(0, &terms).unwrap();
}

#[test]
fn refused_access_still_stops_the_stale_plan() {
    let mut g = board();
    let mut terms = offer(1, 600.0, false);
    if let Action::Trade { offer, .. } = &mut terms {
        offer.open_borders = true;
    }
    let mut refused = TurnRefusals::default();
    let following = offer(2, 50.0, false);
    assert!(execute_frame_recorded(
        &mut g,
        0,
        &Default::default(),
        [(0, terms.clone()), (0, following)].iter(),
        &mut Vec::new(),
        &mut refused,
        &mut BTreeSet::new(),
    ));
    assert_eq!(refused.offers, [terms]);
    assert_eq!(g.players[0].gold, 100.0);
    assert_eq!(g.players[2].gold, 100.0);
}
