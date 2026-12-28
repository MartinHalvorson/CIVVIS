//! Optional measurements for a duel whose lobby explicitly permits or bars
//! friendship. The referee reads the world between turns. Neither planner
//! receives these counts or learns anything extra about the other seat.

use super::*;

pub(super) fn configure(game: &mut Game, allow: bool) -> Result<(), String> {
    if game.players.iter().filter(|p| p.is_major()).count() != 2
        || !game.seats_without_pacts.is_empty()
    {
        return Err("expected an unrestricted fresh duel".into());
    }
    // The engine tests both participants. This also prevents a deal
    // bundling a fresh friendship with an alliance in the same proposal.
    if !allow {
        game.seats_without_pacts = [0, 1].into();
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Relations {
    turns: u32,
    contact: u32,
    pact: u32,
    allied: u32,
    war: u32,
    first_war: Option<u32>,
}

fn allied(game: &Game) -> bool {
    game.alliance_with(0, 1).is_some() || game.alliance_with(1, 0).is_some()
}

fn pact(game: &Game) -> bool {
    game.are_friends(0, 1) || game.are_friends(1, 0) || allied(game)
}

impl Relations {
    pub(super) fn observe(&mut self, game: &Game) {
        self.turns += 1;
        self.contact += u32::from(game.has_met(0, 1));
        self.pact += u32::from(pact(game));
        self.allied += u32::from(allied(game));
        if game.is_at_war(0, 1) {
            self.war += 1;
            self.first_war.get_or_insert(game.turn);
        }
    }

    pub(super) fn report(self, game: &Game, allow: bool) -> Result<Value, String> {
        let expected = if allow {
            BTreeSet::new()
        } else {
            [0, 1].into()
        };
        if self.turns == 0
            || game.seats_without_pacts != expected
            || (!allow && (self.pact > 0 || pact(game)))
        {
            return Err("duel did not keep the requested pact rule".into());
        }
        Ok(json!({
            "observed_turns": self.turns, "contact_turns": self.contact,
            "pact_turns": self.pact, "allied_turns": self.allied,
            "war_turns": self.war, "first_war": self.first_war,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::game::Action;

    fn parse(args: &str) -> Result<Match, String> {
        Match::parse(
            &args
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    const DUEL: &str = "--side-a siege --side-b jack --duel-no-religious-victory 137";

    #[test]
    fn the_pact_rule_is_explicit_and_duel_only() {
        for line in [
            "--side-a siege,jack,holy,moonshot --side-b foundry,tourist,swing,forward --duel-pacts off",
            "--side-a siege --side-b jack --duel-pacts maybe",
            "--side-a siege --side-b jack --duel-pacts off --duel-pacts on",
            "--side-a siege --side-b jack --duel-pacts",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
        let inspect = format!("{DUEL} --inspect-starts");
        let baseline = parse(&inspect).unwrap().pair(33).unwrap();
        assert!(baseline["lobby"].get("duel_pacts").is_none());
        for (flag, enabled) in [("on", true), ("off", false)] {
            let mut result = parse(&format!("{inspect} --duel-pacts {flag}"))
                .unwrap()
                .pair(33)
                .unwrap();
            assert_eq!(
                result["lobby"]
                    .as_object_mut()
                    .unwrap()
                    .remove("duel_pacts"),
                Some(json!(enabled))
            );
            assert_eq!(baseline, result);
        }
    }

    fn offer(other: usize) -> Action {
        Action::ProposeDeal {
            player: other,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        }
    }

    #[test]
    fn the_engine_blocks_the_offer_on_both_legs() {
        let study = parse(DUEL).unwrap();
        let mut game = Game::new_with(study.options(37));
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        for allow in [true, false] {
            let mut arm = game.clone();
            configure(&mut arm, allow).unwrap();
            for seat in [0, 1] {
                let mut world = arm.clone();
                world.current = seat;
                assert_eq!(world.apply(seat, &offer(1 - seat)).is_ok(), allow);
            }
        }
    }

    #[test]
    fn status_is_counted_once_per_turn_and_a_forbidden_pact_withholds_the_pair() {
        let mut game = Game::new_with(parse(DUEL).unwrap().options(28));
        configure(&mut game, false).unwrap();
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        let mut r = Relations::default();
        r.observe(&game);
        game.turn += 1;
        game.at_war.insert((0, 1));
        r.observe(&game);
        let detail = r.report(&game, false).unwrap();
        assert_eq!(detail["observed_turns"], 2);
        assert_eq!(detail["contact_turns"], 2);
        assert_eq!(detail["pact_turns"], 0);
        assert_eq!(detail["war_turns"], 1);
        assert_eq!(detail["first_war"], game.turn);
        let mut r = Relations::default();
        game.at_war.clear();
        game.players[0].friends_until.insert(1, game.turn + 10);
        r.observe(&game);
        game.players[0].friends_until.clear();
        assert!(r.report(&game, false).is_err());
    }
}
