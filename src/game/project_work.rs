//! What a city's project pays for the work that goes into it, and the projects
//! that belong to one leader (docs/FIDELITY.md, "What a project turns into
//! yields").

use super::*;
use crate::rules::ProjectSpec;

/// The part of the work a project pays as its yield. The game keeps it in 256ths and drops
/// what is over: 15% is 38 of them and 30% is 76.
pub(super) fn share_of_the_work(percent: f64) -> f64 {
    (percent * 256.0 / 100.0).floor() / 256.0
}

impl Game {
    /// The Production a district project or a Lijia turns into its yield this
    /// turn: what the city makes and what its last build left over, and no more
    /// than the project costs. A bonus to building projects adds none.
    pub(super) fn project_work_this_turn(&self, city: &City, project: Name, rate: f64) -> f64 {
        let cost = self.item_cost_for_city(city.owner, city.id, &Item::Project { project });
        (rate + Self::leftover_production(city)).min(cost)
    }

    /// Whether `pid` has the trait that opens the projects of `leader`. Neither
    /// Yongle nor the Magnificence Catherine leads a civilization by default.
    pub(super) fn runs_the_projects_of(&self, pid: usize, leader: &str) -> bool {
        self.observed_leader_types
            .get(&pid)
            .is_some_and(|observed| observed == leader)
    }

    /// Every copy of a Luxury past the first: copies that came by a deal count,
    /// and copies sent away do not. One the World Congress has banned is none.
    fn spare_luxuries(&self, pid: usize) -> i32 {
        let holdings = self.holdings(pid);
        let luxuries = self.rules.resources.iter();
        luxuries
            .filter(|(name, spec)| {
                spec.class == "luxury" && !self.congress_effect_active("luxury_policy", "B", name)
            })
            .map(|(name, _)| (holdings.copies(*name) - 1).max(0))
            .sum()
    }

    /// Catherine's Court Festival (`PROJECT_COURT_FESTIVAL`) is over: Culture
    /// for each spare Luxury, and as much Tourism toward every other major
    /// civilization.
    pub(super) fn hold_a_court_festival(&mut self, pid: usize, festival: &ProjectSpec) {
        let spare = f64::from(self.spare_luxuries(pid));
        let reward = |effect: &str| {
            let each = festival.effects.get(effect).copied().unwrap_or(0.0);
            self.one_time_yield(each * spare)
        };
        let culture = reward("culture_per_spare_luxury");
        let tourism = reward("tourism_per_spare_luxury");
        self.players[pid].civic_overflow += culture;
        let others: Vec<usize> = self
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major())
            .map(|other| other.id)
            .collect();
        for other in others {
            self.add_targeted_tourism(pid, other, tourism);
        }
    }
}

#[cfg(test)]
mod tests;
