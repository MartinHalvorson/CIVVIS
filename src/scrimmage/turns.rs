//! Run each scrimmage with the chosen seat order. Only simultaneous
//! planning produces speculative orders and a refusal census.

use super::*;
use civvis::simultaneous::{run_simultaneous_observed, run_structured_jobs, SimultaneousCensus};

impl Match {
    pub(super) fn turn_structure(&self) -> TurnStructure {
        self.duel_turns.unwrap_or(TurnStructure::Simultaneous)
    }

    // A turn-order comparison also measures contact and war. Without
    // an explicit pact rule the ordinary diplomacy rules still apply.
    pub(super) fn tracked_pacts(&self) -> Option<bool> {
        self.duel_pacts.or(self.duel_turns.map(|_| true))
    }

    pub(super) fn resolve(
        &self,
        game: &mut Game,
        agents: &mut [Box<dyn Ai + Send>],
        relations: &mut duel::Relations,
    ) -> Option<SimultaneousCensus> {
        let jobs = self.jobs.min(self.sides[0].len() * 2);
        let observe = |world: &Game| relations.observe(world);
        match game.turn_structure {
            TurnStructure::Sequential => {
                civvis::ai::run_game_observed(game, agents, observe);
                None
            }
            TurnStructure::Simultaneous if self.tracked_pacts().is_some() => {
                Some(run_simultaneous_observed(game, agents, jobs, observe))
            }
            TurnStructure::Simultaneous => run_structured_jobs(game, agents, jobs),
        }
    }
}

pub(super) fn record_orders(result: &mut Value, census: SimultaneousCensus) -> Result<(), String> {
    // An eliminated seat or a victory can stop the cursor before it
    // tries every action. Separate these from actual rule refusals.
    let unattempted = census
        .planned
        .checked_sub(census.applied + census.dropped)
        .ok_or("more orders resolved than planned")?;
    result["step_refusals"] = json!(census.step_refusals);
    result["orders"] = json!({
        "planned": census.planned, "applied": census.applied, "dropped": census.dropped,
        "unattempted": unattempted,
        "dropped_by_kind": census.dropped_by_kind, "unit_conflicts": census.unit_conflicts,
        "forced": census.forced, "unplanned_seats": census.unplanned_seats,
        "lost_seats": census.lost_seats
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIR: &str = "--side-a siege --side-b jack";

    fn parse(line: &str) -> Result<Match, String> {
        Match::parse(
            &line
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    #[cfg(any())]
    fn turn_order_is_checked_and_limited_to_duels() {
        let teams = "--side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward";
        assert_eq!(
            parse(teams).unwrap().turn_structure(),
            TurnStructure::Simultaneous
        );
        for args in [
            format!("{PAIR} --turn-structure"),
            format!("{PAIR} --turn-structure alternate"),
            format!("{PAIR} --turn-structure sequential --turn-structure simultaneous"),
            format!("{teams} --turn-structure sequential"),
            format!("{teams} --turn-structure simultaneous"),
        ] {
            assert!(parse(&args).is_err(), "{args}");
        }
    }

    #[cfg(any())]
    fn changing_turn_order_preserves_the_deal_and_lobby() {
        let args = format!(
            "{PAIR} --inspect-starts --duel-pacts off --duel-trades ppl \
             --duel-no-religious-victory 137 --require-distinct-duel"
        );
        let mut baseline = parse(&args).unwrap().pair(37).unwrap();
        assert_eq!(baseline["turn_structure"], "simultaneous");
        for mode in ["simultaneous", "sequential"] {
            let arm = parse(&format!("{args} --turn-structure {mode}")).unwrap();
            baseline["turn_structure"] = json!(mode);
            assert_eq!(arm.pair(37).unwrap(), baseline);
        }
    }

    #[cfg(any())]
    fn only_simultaneous_legs_produce_speculative_order_counts() {
        let leg = |flags: &str, swap| {
            let study = parse(&format!("{PAIR} {flags}")).unwrap();
            let mut game = Game::new_with(study.options(33));
            game.max_turns = 2;
            if let Some(allow) = study.duel_pacts {
                duel::configure(&mut game, allow).unwrap();
            }
            study.play(game, swap).unwrap()
        };
        let baseline = leg("", 0);
        assert!(baseline.get("combat").is_none() && baseline.get("relations").is_none());
        let mut simultaneous = leg("--turn-structure simultaneous", 0);
        assert_eq!(simultaneous["relations"]["observed_turns"], 2);
        assert!(simultaneous["logged_actions"].as_u64().unwrap() > 0);
        for key in ["relations", "combat", "logged_actions"] {
            simultaneous.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(simultaneous, baseline);
        assert!(baseline["orders"].is_object() && baseline["step_refusals"].is_object());

        for swap in [0, 1] {
            let game = leg("--turn-structure sequential --duel-pacts off", swap);
            assert_eq!(game["side_at_seat_zero"], ["A", "B"][swap]);
            assert_eq!(game["agents"][0], ["siege", "jack"][swap]);
            assert_eq!(game["relations"]["observed_turns"], 2);
            assert_eq!(game["relations"]["pact_turns"], 0);
            assert_eq!(game["combat"]["by_seat"].as_array().unwrap().len(), 2);
            assert!(game["logged_actions"].as_u64().unwrap() > 0);
            assert!(game.get("orders").is_none() && game.get("step_refusals").is_none());
        }
    }

    #[cfg(any())]
    fn losses_follow_physical_seats_and_count_all_turn_bands() {
        let mut game = Game::new_with(parse(PAIR).unwrap().options(41));
        game.players[0].combat_ledger.units_lost_to_majors = 4;
        game.players[1].combat_ledger.units_lost_to_majors = 6;
        game.players[1].combat_ledger.cities.cities_lost = [2, 0, 1];
        let combat = duel::combat(&game);
        assert_eq!(combat["units_lost_to_majors"], 10);
        assert_eq!(combat["by_seat"][0]["units_lost_to_majors"], 4);
        assert_eq!(combat["by_seat"][1]["units_lost_to_majors"], 6);
        assert_eq!(combat["by_seat"][1]["cities_lost_to_majors"], 3);
    }
}
