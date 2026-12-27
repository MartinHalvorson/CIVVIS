use super::super::{AdvancedAi, GrandStrategy, StrategicPlan};
use super::*;
use crate::game::{Action, Game};

/// Open land at exactly `distance` from `anchor`, for seating a city.
fn open_ground_at(game: &Game, anchor: crate::Pos, distance: i32) -> crate::Pos {
    game.map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            game.wdist(*position, anchor) == distance
                && game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
                && game.map.tiles[position].owner_city.is_none()
                && game.city_at(*position).is_none()
        })
        .min()
        .expect("open ground at the distance")
}

/// Three majors with a capital each and two city-states. Major 1 is the
/// target; major 2 is seated as its neighbour (a second city six tiles
/// from the target's capital); the first city-state four tiles from the
/// target's capital, the second as far from it as the map allows.
fn coalition_board() -> (Game, StrategicPlan, usize, usize) {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 2, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    for player in game.players.iter_mut().filter(|p| !p.is_minor) {
        player.civics.insert(crate::name!("civil_service"));
        player.civics.insert(crate::name!("foreign_trade"));
    }
    let target_capital = game.cities[&game.player_city_ids(1)[0]].pos;
    let border = open_ground_at(&game, target_capital, 6);
    game.found_city_for(2, border, None);
    let minors: Vec<usize> = game
        .players
        .iter()
        .filter(|p| p.is_city_state())
        .map(|p| p.id)
        .collect();
    assert_eq!(minors.len(), 2);
    for minor in &minors {
        for cid in game.player_city_ids(*minor) {
            game.cities.remove(&cid);
        }
        for unit in game.player_unit_ids(*minor) {
            game.remove_unit(unit);
        }
    }
    let near_seat = open_ground_at(&game, target_capital, 4);
    game.found_city_for(minors[0], near_seat, None);
    let farthest = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
                && game.map.tiles[position].owner_city.is_none()
                && game.city_at(*position).is_none()
        })
        .max_by_key(|position| (game.wdist(*position, target_capital), *position))
        .expect("land somewhere far");
    assert!(game.wdist(farthest, target_capital) > COALITION_CITY_STATE_RADIUS);
    game.found_city_for(minors[1], farthest, None);
    for pid in 0..3 {
        game.players[pid].met.insert(minors[0]);
        game.players[pid].met.insert(minors[1]);
        game.players[minors[0]].met.insert(pid);
        game.players[minors[1]].met.insert(pid);
    }
    game.turn = 60;
    game.current = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(game.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    (game, plan, minors[0], minors[1])
}

fn coalition_ai() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_coalition_before_war_2();
    ai
}

fn coalition_v2_ai() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_coalition_before_war_2();
    ai
}

/// The window opens on a peaceful Conquest target, stays shut with the
/// gene off, and closes the turn the war starts.
#[cfg(any())]
fn the_window_opens_on_a_peaceful_target_and_closes_at_war() {
    let (mut game, plan, _, _) = coalition_board();
    let mut stock = AdvancedAi::new();
    assert_eq!(stock.coalition_target(&game, 0, &plan), None);
    stock.coalition_observe(&mut game, 0, &plan);
    assert!(stock.coalition.is_none());

    let mut ai = coalition_ai();
    assert_eq!(ai.coalition_target(&game, 0, &plan), Some(1));
    ai.coalition_observe(&mut game, 0, &plan);
    let opened = ai.coalition.clone().expect("the window is open");
    assert_eq!((opened.target, opened.opened), (1, 60));
    assert_eq!(game.players[0].counters.get("coalition:opened"), Some(&1));
    assert_eq!(ai.coalition_neighbours(&game, 0, 1), vec![2]);

    // A second observation of the same target keeps the window.
    game.turn = 61;
    ai.coalition_observe(&mut game, 0, &plan);
    assert_eq!(ai.coalition.as_ref().map(|c| c.opened), Some(60));

    // A plan that is not a war has no window; the war's start closes it.
    let peaceful = StrategicPlan {
        strategy: GrandStrategy::Science,
        ..plan.clone()
    };
    assert_eq!(ai.coalition_target(&game, 0, &peaceful), None);
    game.at_war.insert((0, 1));
    assert_eq!(ai.coalition_target(&game, 0, &plan), None);
    ai.coalition_observe(&mut game, 0, &plan);
    assert!(ai.coalition.is_none());
}

/// Version two refuses speculative setup, then asks a credible partner
/// only for the military alliance and values only a target-held client.
/// At the strike it invites once and declares next turn after a refusal.
#[cfg(any())]
fn v2_limits_setup_and_invites_one_credible_partner_once() {
    let (mut game, plan, near, _) = coalition_board();
    let mut ai = coalition_v2_ai();
    ai.coalition_observe(&mut game, 0, &plan);

    // A merely legal neighbour gets no speculative alliance, and an open
    // city-state gets no proximity-only Envoy premium.
    ai.coalition_alliance_step(&mut game, 0);
    assert!(game.pending_deals.is_empty());
    assert_eq!(ai.coalition_city_state_bonus(&game, 0, near, 1), 0);
    assert!(!ai.coalition_credible_partner(&game, 0, 2, 1));

    // Unseating the target from its own nearby client is direct value.
    game.players[1].envoys_free = 3;
    for _ in 0..3 {
        game.current = 1;
        game.apply(1, &Action::SendEnvoy { player: near })
            .expect("the target places an envoy");
    }
    game.current = 0;
    assert_eq!(game.suzerain_of(near), Some(1));
    assert!(ai.coalition_city_state_bonus(&game, 0, near, 1) > 0);

    // A resentful neighbour with enough combined power is credible. V2
    // asks it only for the military alliance, never a fallback kind.
    game.players[2].grievances.insert(1, 40.0);
    let home = game.cities[&game.player_city_ids(2)[0]].pos;
    for _ in 0..6 {
        game.spawn_test_unit("warrior", 2, home);
    }
    assert!(ai.coalition_credible_partner(&game, 0, 2, 1));
    ai.coalition_alliance_step(&mut game, 0);
    let alliance = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0 && deal.to == 2)
        .expect("the credible neighbour gets an alliance proposal");
    assert_eq!(alliance.alliance.as_deref(), Some("military"));
    let alliance_id = alliance.id;
    game.current = 2;
    game.apply(2, &Action::RejectDeal { deal: alliance_id })
        .expect("the alliance can be refused");
    game.current = 0;

    assert!(ai.coalition_invites_before_declaring(&mut game, 0, 1));
    let invitations: Vec<_> = game
        .pending_deals
        .iter()
        .filter(|deal| deal.from == 0 && deal.joint_war_target == Some(1))
        .collect();
    assert_eq!(invitations.len(), 1);
    let id = invitations[0].id;

    game.current = 2;
    game.apply(2, &Action::RejectDeal { deal: id })
        .expect("the invitation can be refused");
    game.current = 0;
    game.turn += 1;
    assert!(!ai.coalition_invites_before_declaring(&mut game, 0, 1));
    assert!(game.pending_deals.iter().all(|deal| deal.from != 0));
}

/// An accepted invitation starts the war for both of us at once.
#[cfg(any())]
fn an_accepted_invitation_opens_the_war_on_two_fronts() {
    let (mut game, plan, _, _) = coalition_board();
    // A neighbour who resents the target and, with us, outweighs it.
    game.players[2].grievances.insert(1, 40.0);
    let home = game.cities[&game.player_city_ids(2)[0]].pos;
    for _ in 0..3 {
        game.spawn_test_unit("warrior", 2, home);
    }
    let mut ai = coalition_ai();
    ai.coalition_observe(&mut game, 0, &plan);
    assert!(ai.coalition_invites_before_declaring(&mut game, 0, 1));
    let id = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0)
        .unwrap()
        .id;
    game.current = 2;
    game.apply(2, &Action::AcceptDeal { deal: id })
        .expect("the neighbour accepts the joint war");
    game.current = 0;
    assert!(game.is_at_war(0, 1));
    assert!(game.is_at_war(2, 1));
    assert!(!game.is_at_war(0, 2));
    // The window closes with the war on.
    ai.coalition_observe(&mut game, 0, &plan);
    assert!(ai.coalition.is_none());
    assert!(!ai.coalition_invites_before_declaring(&mut game, 0, 1));
}

#[cfg(any())]
fn a_live_invitation_has_to_serve_the_receivers_own_plan() {
    let (mut game, plan, minor, _) = coalition_board();
    let mut ai = coalition_v2_ai();
    assert!(!ai.welcomes_joint_war(&game, 0, 2, 1));
    ai.plan = Some(plan);
    assert!(ai.welcomes_joint_war(&game, 0, 2, 1));
    for (from, target) in [(1, 2), (2, 2), (2, 0), (0, 1), (minor, 1), (2, 99)] {
        assert!(!ai.welcomes_joint_war(&game, 0, from, target));
    }
    game.players[0].met.remove(&1);
    game.players[1].met.remove(&0);
    assert!(!ai.welcomes_joint_war(&game, 0, 2, 1));
}
