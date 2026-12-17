use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::game::{Action, Game};

/// Four majors, every pair met, Civil Service everywhere, nobody holding the
/// Research kind's technology, seats 1 and 2 our declared friends for the
/// whole test and seat 3 a stranger.
fn board() -> Game {
    let mut game = Game::new_full(4, 32, 20, 7_923, 300, 0, false);
    for pid in 0..4 {
        for other in pid + 1..4 {
            game.record_contact(pid, other);
        }
    }
    for player in game.players.iter_mut().filter(|p| !p.is_minor) {
        player.civics.insert(crate::name!("civil_service"));
    }
    game.turn = 100;
    game.current = 0;
    befriend(&mut game, 1);
    befriend(&mut game, 2);
    game
}

fn befriend(game: &mut Game, other: usize) {
    game.players[0].friends_until.insert(other, 280);
    game.players[other].friends_until.insert(0, 280);
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.victory_target = Some(VictoryTarget::Diplomacy);
    ai
}

fn asks(game: &Game) -> Vec<(usize, Option<String>, bool, bool)> {
    game.pending_deals
        .iter()
        .filter(|deal| deal.from == 0)
        .map(|deal| {
            (
                deal.to,
                deal.alliance.clone(),
                deal.friendship,
                deal.open_borders,
            )
        })
        .collect()
}

fn answer(game: &mut Game, accept: bool) {
    let deal = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0)
        .expect("an ask is pending");
    let (id, to) = (deal.id, deal.to);
    game.current = to;
    let action = if accept {
        Action::AcceptDeal { deal: id }
    } else {
        Action::RejectDeal { deal: id }
    };
    game.apply(to, &action).expect("the partner answers");
    game.current = 0;
}
