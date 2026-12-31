//! The league's Nuclear Program pays 3 Science for every Research Lab of its owner.
//!
//! It needs Ideology alone and stands on no road of ours: the tier-4 governments go by
//! Cold War. A Science seat with a tier-3 government's civic and four Labs takes it before
//! the Space Race civics.
//!
//! EXPERIMENT: by the coin `exp_labs`.
use super::*;

impl AdvancedAi {
    pub(super) fn league_labs_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        const GOAL: &str = "nuclear_program";
        const LABS: usize = 4;
        let player = &g.players[pid];
        let science_seat = objective == GrandStrategy::Science
            || (self.victory_target == Some(VictoryTarget::Science) && !self.lane_lost);
        if !science_seat
            || !player.counters.contains_key("exp_labs")
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || player.civics.contains(&crate::name!("nuclear_program"))
            || !player.civics.contains(&crate::name!("ideology"))
        {
            return None;
        }
        let pays = (g.rules.tree_effects.get("research_lab_science"))
            .is_some_and(|sources| sources.civics.iter().any(|(civic, _)| *civic == GOAL));
        if !pays {
            return None;
        }
        let slots = g.gov_slots(pid);
        let governed = player.civics.contains(&crate::name!("class_struggle"))
            || slots.military + slots.economic + slots.diplomatic + slots.wildcard >= 8;
        let lab = crate::name!("research_lab");
        let labs = (g.player_city_ids(pid).iter())
            .filter(|city| g.cities[city].buildings.contains(&lab))
            .count();
        (governed && labs >= LABS).then_some(GOAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::BaseRuleset;

    #[test]
    fn nuclear_program_follows_a_third_tier_civic_and_four_labs() {
        for base in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
            let mut g = Game::new_full(2, 40, 24, 86_943, 200, 0, false);
            g.base_ruleset = base;
            g.rules = crate::rules::Rules::base(base);
            let cities = [(6, 6), (14, 6), (22, 6), (30, 6)].map(|at| g.place_city(0, at, None));
            let ai = AdvancedAi::targeting(VictoryTarget::Science);
            let plan = StrategicPlan {
                strategy: GrandStrategy::Science,
                target_player: None,
                target_city: None,
                threatened_city: None,
                desired_cities: 6,
                assessed_turn: g.turn,
            };
            let goal = |g: &Game| ai.league_labs_civic_goal(g, 0, GrandStrategy::Science, &plan);
            g.players[0].counters.insert("exp_labs".to_string(), 1);
            for civic in ["ideology", "class_struggle"] {
                g.players[0].civics.insert(Name::new(civic));
            }
            for city in &cities[..3] {
                let labs = crate::name!("research_lab");
                g.cities.get_mut(city).unwrap().buildings.push(labs);
            }
            assert_eq!(goal(&g), None, "three Labs");
            let last = g.cities.get_mut(&cities[3]).unwrap();
            last.buildings.push(crate::name!("research_lab"));
            let expected = base.uses_bbg().then_some("nuclear_program");
            assert_eq!(goal(&g), expected);
            g.players[0].civics.remove(&crate::name!("class_struggle"));
            assert_eq!(goal(&g), None, "no third tier");
            g.players[0].civics.insert(crate::name!("class_struggle"));
            g.players[0].counters.remove("exp_labs");
            assert_eq!(goal(&g), None, "no coin");
        }
    }
}
