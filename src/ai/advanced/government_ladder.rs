//! Government upgrades priced by the civic path that still has to be paid.

use super::{
    AdvancedAi, Game, GrandStrategy, Name, GOVERNMENT_LADDER_BEHIND_WINDOW,
    GOVERNMENT_LADDER_WINDOW,
};
use std::collections::BTreeSet;

/// A late government must leave twenty Standard turns to use its extra slots.
const GOVERNMENT_USE_STANDARD_TURNS: u32 = 20;

impl AdvancedAi {
    pub fn enable_government_ladder_3(&mut self) {
        self.government_ladder_2 = false;
        self.government_ladder_3 = true;
    }

    pub fn disable_government_ladder_3(&mut self) {
        self.government_ladder_3 = false;
    }

    fn government_route_capacity(g: &Game, name: &str) -> i64 {
        g.rules.governments.get(name).map_or(0, |spec| {
            spec.slots.military + spec.slots.economic + spec.slots.diplomatic + spec.slots.wildcard
        })
    }

    fn government_route_cost(g: &Game, pid: usize, goal: Name) -> f64 {
        let player = &g.players[pid];
        let path: BTreeSet<Name> = g
            .rules
            .civic_ancestors
            .get(goal.as_str())
            .into_iter()
            .flatten()
            .map(|node| Name::new(node))
            .chain(std::iter::once(goal))
            .filter(|node| !player.civics.contains(node))
            .collect();
        let cost: f64 = path.iter().map(|&node| g.culture_left(pid, node)).sum();
        // Unassigned Culture is spent on the first selected prerequisite once,
        // not on every node in the path.
        (cost
            - if player.civic.is_none() {
                player.civic_overflow
            } else {
                0.0
            })
        .max(0.0)
    }

    pub(super) fn government_ladder_route(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.government_ladder_3 {
            return None;
        }
        let capacity = |name: &str| Self::government_route_capacity(g, name);
        let player = &g.players[pid];
        let ours = player.government.as_deref().map_or(0, &capacity);
        let behind = g
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .any(|rival| rival.government.as_deref().map_or(0, &capacity) > ours);
        // A Science seat already on a tier-2 government (6 slots) still climbs
        // to tier-3 Communism (`class_struggle`, 8 slots + 10% Science + 0.6
        // Prod/citizen) past the halfway turn even if rivals have not reached
        // 8 slots yet, so it does not stall in Monarchy or detour into
        // Cold War / Capitalism after Ideology lands.
        let science_tier3 = (6..8).contains(&ours)
            && (objective == GrandStrategy::Science
                || self.victory_target == Some(super::VictoryTarget::Science));
        // `every-lane-climbs-to-tier-three`: extend the same post-halfway
        // tier-3 (8-slot) climb to every planning lane whose government ladder
        // carries a tier-3 rung (Fascism for Domination, Democracy for Culture
        // and Diplomacy, Communism for Score/Expansion; Religion's priority
        // list intentionally stops at Theocracy).
        let lane_tier3 = !science_tier3
            && self.every_lane_climbs_to_tier_three
            && self.plays_planning_rules()
            && !self.base.minor
            && !self.base.barb
            && (6..8).contains(&ours);
        let tier3_climb = science_tier3 || lane_tier3;
        // Preserve v2's initiation window. The extra check below asks when the
        // path will finish, rather than treating today's date as completion.
        let window = if behind || tier3_climb {
            GOVERNMENT_LADDER_BEHIND_WINDOW
        } else {
            GOVERNMENT_LADDER_WINDOW
        };
        if g.turn as f64 > g.max_turns.max(1) as f64 * window {
            return None;
        }
        let ladder_objective = if science_tier3 {
            GrandStrategy::Science
        } else if lane_tier3 {
            self.active_victory_target(g)
                .map(super::VictoryTarget::strategy)
                .unwrap_or(objective)
        } else {
            objective
        };
        let priorities = Self::government_priorities(ladder_objective, false);
        let culture_match = Self::culture_government_match(g, pid, ladder_objective);
        let culture: f64 = g
            .player_city_ids(pid)
            .iter()
            .map(|cid| g.city_yields(*cid).culture)
            .sum();
        let research_turns = g
            .max_turns
            .saturating_sub(g.turn)
            .saturating_sub(g.standard_duration(GOVERNMENT_USE_STANDARD_TURNS));
        // Mid-game Culture ramps substantially from t85..t145, so project
        // modest growth on the tier-3 climb rather than dropping off the
        // ladder at t95 and detouring into unrelated civics.
        let budget =
            culture.max(0.0) * f64::from(research_turns) * if tier3_climb { 1.45 } else { 1.0 };
        let has_ideology = player.civics.contains(&crate::name!("ideology"));
        g.rules
            .governments
            .iter()
            .filter(|(name, _)| {
                priorities.contains(&name.as_str())
                    || culture_match.as_deref() == Some(name.as_str())
            })
            .filter_map(|(name, spec)| {
                let extra = capacity(name)
                    .checked_sub(ours)
                    .filter(|extra| *extra > 0)?;
                let goal = spec.civic?;
                if player.civics.contains(&goal) || !g.rules.civics.contains_key(&goal) {
                    return None;
                }
                let cost = Self::government_route_cost(g, pid, goal);
                let post_ideology_tier3 = has_ideology
                    && ((science_tier3 && goal == crate::name!("class_struggle"))
                        || (lane_tier3
                            && capacity(name) == 8
                            && matches!(
                                goal.as_str(),
                                "class_struggle" | "suffrage" | "totalitarianism"
                            )));
                let affordable = cost <= budget
                    || (post_ideology_tier3
                        && cost <= culture.max(1.0) * f64::from(research_turns) * 2.0);
                // When `every-lane-climbs-to-tier-three` is active, break equal-cost
                // ties in favor of the lane's government priority order (e.g. Fascism
                // ahead of Communism for Conquest, matching `culture_government_match`
                // first for Culture) instead of alphabetical civic name.
                let priority_rank = if lane_tier3 {
                    if culture_match.as_deref() == Some(name.as_str()) {
                        0
                    } else {
                        priorities
                            .iter()
                            .position(|&pref| pref == name.as_str())
                            .map_or(usize::MAX, |idx| idx + 1)
                    }
                } else {
                    0
                };
                (research_turns > 0 && affordable).then_some((
                    cost / extra as f64,
                    cost,
                    priority_rank,
                    goal,
                ))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.cmp(&b.2))
                    .then(a.3.cmp(&b.3))
            })
            .map(|(_, _, _, goal)| goal.as_str())
    }
}

#[cfg(test)]
mod tests;
