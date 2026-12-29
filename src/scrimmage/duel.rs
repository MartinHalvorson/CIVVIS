//! Detect duplicate duel opponents before play and report treaty turns and combat losses.
//! Only the referee sees these reports.

use super::*;

/// Find the first roster name for each policy in this lobby. The two
/// supported duel formats differ in one available objective. A seat assigned
/// Religion in the second format opens adaptively (release_disabled_target).
/// Industry-first remains distinct even when its active genes match Jack's.
fn identity(one: &PlayerStrategy, religion: bool) -> Result<&'static str, String> {
    use strategies::Chassis;
    if matches!(one.chassis, Chassis::Basic | Chassis::Legacy) {
        return Ok(one.id);
    }
    let target = |row: &PlayerStrategy| {
        row.target
            .filter(|t| religion || *t != civvis::ai::VictoryTarget::Religion)
    };
    let genes = |row: &PlayerStrategy| {
        strategies::genes_on(row.id).map(|(_, on)| on.into_iter().collect::<BTreeSet<_>>())
    };
    let active = genes(one)?;
    for row in strategies::ROSTER {
        if row.chassis == one.chassis
            && row.industry_first == one.industry_first
            && target(row) == target(one)
            && genes(row)? == active
        {
            return Ok(row.id);
        }
    }
    Err(format!("no policy for {}", one.id))
}

pub(super) fn distinct(sides: &[Roster; 2], religion: bool) -> Result<[&'static str; 2], String> {
    let ([a], [b]) = (sides[0].as_slice(), sides[1].as_slice()) else {
        return Err("--require-distinct-duel requires one agent per side".into());
    };
    let pair = [identity(a, religion)?, identity(b, religion)?];
    if pair[0] == pair[1] {
        return Err(format!(
            "{} and {} both play as {} under these victory conditions",
            a.id, b.id, pair[0]
        ));
    }
    Ok(pair)
}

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

/// Use the final ledger, including losses on the winning action or
/// during a turn a seat never had the chance to play.
pub(super) fn combat(game: &Game) -> Value {
    let losses = [game.combat_ledger(0), game.combat_ledger(1)];
    json!({
        "by_seat": losses.map(|loss| json!({
            "units_lost_to_majors": loss.units_lost_to_majors,
            "cities_lost_to_majors": loss.cities.cities_lost.iter().sum::<u32>(),
        })),
        "units_lost_to_majors": losses.iter().map(|loss| loss.units_lost_to_majors).sum::<u32>(),
    })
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

    #[cfg(any())]
    fn duel_trades_are_explicit_and_leave_the_map_unchanged() {
        for line in [
            "--side-a siege,jack,holy,moonshot --side-b foundry,tourist,swing,forward --duel-trades ppl",
            "--side-a siege --side-b jack --duel-trades all",
            "--side-a siege --side-b jack --duel-trades ppl --duel-trades royal-rumble",
            "--side-a siege --side-b jack --duel-trades",
        ] {
            assert!(parse(line).is_err(),"{line}");
        }
        let inspect = format!("{DUEL} --inspect-starts");
        let plain = parse(&inspect).unwrap().pair(33).unwrap();
        assert!(plain["lobby"].get("duel_trades").is_none());
        for name in ["royal-rumble", "ppl"] {
            let mut selected = parse(&format!("{inspect} --duel-trades {name}"))
                .unwrap()
                .pair(33)
                .unwrap();
            assert_eq!(
                selected["lobby"]
                    .as_object_mut()
                    .unwrap()
                    .remove("duel_trades"),
                Some(json!(name))
            );
            assert_eq!(selected, plain);
        }
    }

    #[cfg(any())]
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

    #[cfg(any())]
    fn distinguish_deployed_policies_with_the_actual_victory_switches() {
        let distinct = |a: &str, b: &str, opts: &str| {
            parse(&format!(
                "--require-distinct-duel --side-a {a} --side-b {b} {opts}"
            ))
        };
        let short = "--duel-no-religious-victory 137 --duel-pacts off";
        for (a, b) in [
            ("forward", "jack"),
            ("jack", "JackOfAllTrades"),
            ("advanced", "stock"),
            ("holy", "forward"),
            ("holy", "jack"),
            ("wheels", "basic"),
        ] {
            assert!(distinct(a, b, short).is_err(), "{a}, {b}");
        }
        assert!(distinct("jack", "jack", "").is_err());
        assert!(distinct("holy", "forward", "").is_ok());
        assert!(distinct("jack", "foundry", short).is_ok());
        assert!(distinct("stock", "wheels", short).is_ok());
        assert!(distinct(
            "jack,siege,holy,forward",
            "tourist,swing,moonshot,foundry",
            ""
        )
        .is_err());
        let inspect = format!("{short} --inspect-starts");
        for name in ["jack", "forward", "holy"] {
            let pair = distinct("tourist", name, &inspect)
                .unwrap()
                .pair(33)
                .unwrap();
            assert_eq!(pair["lobby"]["duel_agents"], json!(["tourist", "jack"]));
        }
        // Intentional mirror games and the original output remain possible.
        let control = parse(&format!("--side-a jack --side-b holy {inspect}"))
            .unwrap()
            .pair(33)
            .unwrap();
        assert!(control["lobby"].get("duel_agents").is_none());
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

    #[cfg(any())]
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

    #[cfg(any())]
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
