//! A person who says no is not asked the same again the next turn.
//!
//! A rival asks a person for a friendship, a trade or a Delegation, and the turn stops until
//! they answer (`Game::human_seats`). Computer players look for what they gain by from turn
//! to turn, so a refused question came back at once: one game had seventy asks for a
//! friendship in fifty turns. Now that rival waits [`FIRST_WAIT`] turns before it asks for the
//! same thing, and twice as long after each further no, up to [`LONGEST_WAIT`].
//!
//! How long a rival of Civilization VI waits is not known. Computer players answer each
//! other as they always did.

use super::*;

const FIRST_WAIT: i64 = 10;
const LONGEST_WAIT: i64 = 40;

/// What a trade is about, whatever Gold is offered or asked for it: what the person would
/// give or, where that is only Gold or Favor, what they would get.
fn trade_subject(offer: &DealItems, request: &DealItems) -> String {
    let named = |items: &DealItems| {
        let mut names: Vec<String> = Vec::new();
        for goods in [&items.resources, &items.great_works] {
            let traded = goods.iter().filter(|(_, amount)| **amount != 0);
            names.extend(traded.map(|(name, _)| name.clone()));
        }
        names.extend(items.cities.iter().map(|city| format!("city {city}")));
        names.extend(items.captured_spies.iter().map(|spy| format!("spy {spy}")));
        if items.open_borders {
            names.push("open_borders".to_string());
        }
        names.join("+")
    };
    match (named(request), named(offer)) {
        (asked, _) if !asked.is_empty() => format!("wants {asked}"),
        (_, given) if !given.is_empty() => format!("sells {given}"),
        _ => "money".to_string(),
    }
}

fn pact_subject(
    alliance: bool,
    peace: bool,
    friendship: bool,
    open_borders: bool,
) -> Option<&'static str> {
    let asked = [
        (alliance, "alliance"),
        (peace, "peace"),
        (friendship, "friendship"),
        (open_borders, "open_borders"),
    ];
    asked.iter().find(|(is, _)| *is).map(|(_, name)| *name)
}

impl DiplomaticDeal {
    /// What it asks, as far as a second question would be the same one. `None` for a gift,
    /// and for a promise, whose refusal has a rule of its own.
    fn subject(&self) -> Option<String> {
        if self.promise.is_some() {
            return None;
        }
        if let Some(terms) = self.trade.as_deref() {
            return Some(match terms.mission {
                Some(_) => "mission".to_string(),
                None => trade_subject(&terms.offer, &terms.request),
            });
        }
        if let Some(target) = self.joint_war_target {
            return Some(format!("joint war {target}"));
        }
        if self.demand {
            return Some("demand".to_string());
        }
        let allied = self.alliance.is_some();
        pact_subject(allied, self.peace, self.friendship, self.open_borders).map(str::to_string)
    }
}

impl Action {
    /// Whom it puts a question to, and what [`DiplomaticDeal::subject`] will be.
    fn question(&self) -> Option<(usize, String)> {
        Some(match self {
            Self::SendDelegation { player } | Self::SendEmbassy { player } => {
                (*player, "mission".to_string())
            }
            Self::Trade {
                player,
                offer,
                request,
            } => (*player, trade_subject(offer, request)),
            Self::ProposeJointWar { player, target } => (*player, format!("joint war {target}")),
            Self::DemandGold { player, .. } => (*player, "demand".to_string()),
            Self::ProposeDeal {
                player,
                open_borders,
                friendship,
                peace,
                alliance,
                ..
            } => {
                let pact = pact_subject(alliance.is_some(), *peace, *friendship, *open_borders);
                (*player, pact?.to_string())
            }
            _ => return None,
        })
    }
}

fn until_key(from: usize, subject: &str) -> String {
    format!("said_no_until:{from}:{subject}")
}

fn times_key(from: usize, subject: &str) -> String {
    format!("said_no:{from}:{subject}")
}

impl Game {
    /// `deal` was refused. Only a person's no is remembered.
    pub(in crate::game) fn remember_the_no(&mut self, deal: &DiplomaticDeal) {
        let Some(subject) = deal.subject().filter(|_| self.is_human_seat(deal.to)) else {
            return;
        };
        let turn = i64::from(self.turn);
        let counters = &mut self.players[deal.to].counters;
        let times = counters.get(&times_key(deal.from, &subject)).copied();
        let times = times.unwrap_or(0);
        let wait = (FIRST_WAIT << times.min(8)).min(LONGEST_WAIT);
        counters.insert(times_key(deal.from, &subject), times + 1);
        counters.insert(until_key(deal.from, &subject), turn + wait);
    }

    /// `deal` was accepted, so the next question of its kind is a new one.
    pub(in crate::game) fn forget_the_no(&mut self, deal: &DiplomaticDeal) {
        let Some(subject) = deal.subject().filter(|_| self.is_human_seat(deal.to)) else {
            return;
        };
        let counters = &mut self.players[deal.to].counters;
        counters.remove(&times_key(deal.from, &subject));
        counters.remove(&until_key(deal.from, &subject));
    }

    /// Whether `action` asks a person what they refused `pid` lately.
    pub(in crate::game) fn was_told_no(&self, pid: usize, action: &Action) -> bool {
        if self.human_seats.is_empty() {
            return false;
        }
        let Some((person, subject)) = action.question() else {
            return false;
        };
        person != pid
            && self.is_human_seat(person)
            && (self.players.get(person)).is_some_and(|player| {
                let until = player.counters.get(&until_key(pid, &subject)).copied();
                until.is_some_and(|until| i64::from(self.turn) < until)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::trade_deal_tests::trade_game;
    use super::*;

    /// Player 0 is a person, and it is the turn of player 1.
    fn asked_by_a_rival() -> Game {
        let mut game = trade_game();
        game.human_seats.insert(0);
        game.current = 1;
        game
    }

    /// Player 1 asks, player 0 says no, and it is the turn of player 1 again.
    fn ask_and_refuse(game: &mut Game, question: &Action) {
        game.apply(1, question).unwrap();
        let deal = game.pending_deals.last().unwrap().id;
        game.current = 0;
        game.apply(0, &Action::RejectDeal { deal }).unwrap();
        game.current = 1;
        game.board_written();
    }

    fn questions(game: &Game) -> Vec<Action> {
        let menu = game.legal_actions(1).into_iter();
        menu.filter(|act| act.question().is_some()).collect()
    }

    #[test]
    fn a_refused_question_waits_and_waits_longer_each_time() {
        let mut game = asked_by_a_rival();
        let friendship = |act: &Action| {
            matches!(
                act,
                Action::ProposeDeal {
                    friendship: true,
                    alliance: None,
                    ..
                }
            )
        };
        let question = questions(&game).into_iter().find(friendship).unwrap();
        for wait in [10, 20, 40, 40] {
            ask_and_refuse(&mut game, &question);
            let asked = game.turn;
            game.turn = asked + wait - 1;
            game.board_written();
            assert!(game.apply(1, &question).is_err());
            assert!(!questions(&game).contains(&question));
            game.turn = asked + wait;
            game.board_written();
            assert!(questions(&game).contains(&question));
        }
        // Once it is accepted the count starts again.
        game.apply(1, &question).unwrap();
        let deal = game.pending_deals.last().unwrap().clone();
        game.forget_the_no(&deal);
        assert!(!game.was_told_no(1, &question));
        game.remember_the_no(&deal);
        game.turn += 10;
        assert!(!game.was_told_no(1, &question));
    }

    #[test]
    fn every_question_to_a_person_has_a_subject_that_its_deal_has_too() {
        let game = asked_by_a_rival();
        let mut asked = questions(&game);
        for quote in game.quick_deals(1) {
            asked.push(Action::Trade {
                player: quote.partner,
                offer: Box::new(quote.offer),
                request: Box::new(quote.request),
            });
        }
        assert!(asked.iter().any(|act| matches!(act, Action::Trade { .. })));
        assert!(asked.len() > 3, "{asked:?}");
        for question in asked {
            let mut game = game.clone();
            ask_and_refuse(&mut game, &question);
            assert!(game.apply(1, &question).is_err(), "{question:?}");
            assert!(!questions(&game).contains(&question), "{question:?}");
        }
    }

    #[test]
    fn a_trade_is_the_same_one_at_another_price() {
        let goods = |name: &str| DealItems {
            resources: [(name.to_string(), 1)].into_iter().collect(),
            ..DealItems::default()
        };
        let gold = |gold: f64| DealItems {
            gold,
            ..DealItems::default()
        };
        let furs = trade_subject(&gold(17.0), &goods("furs"));
        assert_eq!(furs, trade_subject(&gold(40.0), &goods("furs")));
        assert_eq!(furs, trade_subject(&goods("honey"), &goods("furs")));
        assert_ne!(furs, trade_subject(&gold(17.0), &goods("silk")));
        assert_eq!(trade_subject(&goods("honey"), &gold(133.0)), "sells honey");
    }

    #[test]
    fn a_computer_player_forgets_as_it_always_did() {
        let mut game = trade_game();
        game.current = 1;
        let before = questions(&game);
        let question = before
            .iter()
            .find(|act| {
                matches!(
                    act,
                    Action::ProposeDeal {
                        friendship: true,
                        ..
                    }
                )
            })
            .unwrap();
        ask_and_refuse(&mut game, question);
        assert_eq!(questions(&game), before);
        assert!(game.apply(1, question).is_ok());
    }
}
