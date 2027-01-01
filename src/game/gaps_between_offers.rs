//! How many turns a computer player lets pass between its offers to a person.
//!
//! An offer stops the person's turn until it is answered (`Game::human_seats`). Computer
//! players look every turn for what they gain by, so one that was refused came back at once:
//! one game had seventy offers of friendship in fifty turns. Civilization VI has a gap for
//! each kind (`GlobalParameters.xml`), counted from the last offer of any kind that this
//! player sent that person, whatever the answer was, in plain turns at every speed. See
//! `docs/FIDELITY.md`, "A person answers a rival's trade".

use super::*;

/// Trial only, set once by `clock_export --price`: 1 and 3 keep a computer player from
/// selling a person a Great Work that the person asks for, 2 and 3 its Open Borders, and
/// with 4 it waits for no gap between its offers to a person.
pub static TRIAL_PRICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(in crate::game) fn trial_price() -> u8 {
    TRIAL_PRICE.load(std::sync::atomic::Ordering::Relaxed)
}

/// `AI_TURNS_BETWEEN_FRIENDSHIP_OFFERS`
const BETWEEN_FRIENDSHIP_OFFERS: u32 = 5;
/// `AI_TURNS_BETWEEN_PEACE_OFFERS`
const BETWEEN_PEACE_OFFERS: u32 = 3;
/// A Delegation and an Embassy go by the number for peace, and ask for more than that many.
const BETWEEN_MISSIONS: u32 = 3 + 1;
/// `AI_TURNS_BETWEEN_TRADES`, and the installed game asks for more than that many.
const BETWEEN_TRADES: u32 = 10 + 1;

impl Action {
    /// Whom it makes an offer to, and the turns to let pass since the last one. What the
    /// three parameters do not name waits as long as a friendship does. A promise has a
    /// rule of its own (`Game::promise_request_available`).
    fn offer_and_gap(&self) -> Option<(usize, u32)> {
        match self {
            Self::Trade { player, .. } => Some((*player, BETWEEN_TRADES)),
            Self::ProposeDeal {
                player,
                peace: true,
                ..
            }
            | Self::PeaceTerms { player, .. } => Some((*player, BETWEEN_PEACE_OFFERS)),
            Self::SendDelegation { player } | Self::SendEmbassy { player } => {
                Some((*player, BETWEEN_MISSIONS))
            }
            Self::ProposeDeal { player, .. }
            | Self::ProposeJointWar { player, .. }
            | Self::DemandGold { player, .. } => Some((*player, BETWEEN_FRIENDSHIP_OFFERS)),
            _ => None,
        }
    }
}

impl Game {
    fn offer_to_a_person(&self, pid: usize, action: &Action) -> Option<(String, u32)> {
        if self.human_seats.is_empty() || self.is_human_seat(pid) {
            return None;
        }
        let (person, gap) = action.offer_and_gap()?;
        (self.is_human_seat(person)).then(|| (format!("last_offer_to:{person}"), gap))
    }

    /// Whether `action` is an offer to a person that `pid` makes too soon after its last.
    pub(in crate::game) fn offers_too_soon(&self, pid: usize, action: &Action) -> bool {
        if trial_price() == 4 {
            return false;
        }
        let Some((last_offer, gap)) = self.offer_to_a_person(pid, action) else {
            return false;
        };
        let sent = self.players[pid].counters.get(&last_offer).copied();
        sent.is_some_and(|sent| i64::from(self.turn) < sent + i64::from(gap))
    }

    /// `pid` has just made `action`.
    pub(in crate::game) fn count_from_this_offer(&mut self, pid: usize, action: &Action) {
        if let Some((last_offer, _)) = self.offer_to_a_person(pid, action) {
            let turn = i64::from(self.turn);
            self.players[pid].counters.insert(last_offer, turn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::trade_deal_tests::trade_game;
    use super::*;

    /// It is the turn of player 1, and player 0 is a person or another computer player.
    fn game_with(person: bool) -> Game {
        let mut game = trade_game();
        game.human_seats.extend(person.then_some(0));
        game.current = 1;
        game
    }

    fn offer_and_refuse(game: &mut Game, offer: &Action) {
        game.apply(1, offer).unwrap();
        let deal = game.pending_deals.last().unwrap().id;
        game.current = 0;
        game.apply(0, &Action::RejectDeal { deal }).unwrap();
        game.current = 1;
        game.board_written();
    }

    fn friendship(game: &Game) -> Option<Action> {
        let mut menu = game.legal_actions(1).into_iter();
        let pact = |act: &Action| {
            matches!(
                act,
                Action::ProposeDeal {
                    friendship: true,
                    alliance: None,
                    ..
                }
            )
        };
        menu.find(pact)
    }

    fn trade(game: &Game) -> Action {
        let quote = game.quick_deals(1).into_iter().next().unwrap();
        Action::Trade {
            player: quote.partner,
            offer: Box::new(quote.offer),
            request: Box::new(quote.request),
        }
    }

    /// The first turn after a refused `first` on which `second` may be offered.
    fn turns_until(first: &Action, second: &Action) -> u32 {
        let mut game = game_with(true);
        offer_and_refuse(&mut game, first);
        let sent = game.turn;
        for turn in sent.. {
            game.turn = turn;
            game.board_written();
            if game.clone().apply(1, second).is_ok() {
                return turn - sent;
            }
            assert!(!game.legal_actions(1).contains(second));
        }
        unreachable!()
    }

    #[test]
    fn a_refused_rival_waits_as_long_as_the_game_has_it_wait() {
        let game = game_with(true);
        let (friendship, trade) = (friendship(&game).unwrap(), trade(&game));
        assert_eq!(turns_until(&friendship, &friendship), 5);
        assert_eq!(turns_until(&trade, &trade), 11);
        // One count for all of them.
        assert_eq!(turns_until(&friendship, &trade), 11);
        assert_eq!(turns_until(&trade, &friendship), 5);
        assert_eq!(
            Action::offer_peace(0).offer_and_gap(),
            Some((0, BETWEEN_PEACE_OFFERS))
        );
        // In 738 logged games 111 missions came on the fourth turn after another offer, and
        // none sooner but two after a trade.
        for mission in [
            Action::SendDelegation { player: 0 },
            Action::SendEmbassy { player: 0 },
        ] {
            assert_eq!(mission.offer_and_gap(), Some((0, 4)));
        }
    }

    #[test]
    fn computer_players_and_the_person_offer_as_before() {
        let mut rivals = game_with(false);
        let offer = friendship(&rivals).unwrap();
        offer_and_refuse(&mut rivals, &offer);
        assert_eq!(friendship(&rivals), Some(offer.clone()));
        rivals.apply(1, &offer).unwrap();

        // The person asks a computer player as often as they like.
        let mut game = game_with(true);
        offer_and_refuse(&mut game, &offer);
        game.current = 0;
        game.board_written();
        let to_the_rival =
            |act: &&Action| act.offer_and_gap().is_some_and(|(player, _)| player == 1);
        let menu = game.legal_actions(0);
        let question = menu.iter().find(to_the_rival).unwrap().clone();
        game.apply(0, &question).unwrap();
        assert!(!game.offers_too_soon(0, &question));
    }
}
