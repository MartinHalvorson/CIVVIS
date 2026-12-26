//! What a Research Alliance pays its two members.
//!
//! `ALLIANCE_ADD_RESEARCH_AGREEMENT` (30) at the second level shares a Eureka,
//! and `ALLIANCE_SCIENCE_SHARING_FROM_ALLY` (10) at the third raises Science.
//! The rows hold the two numbers and nothing else. The rest is read from the
//! installed `GameCore_XP2.dll`, whose functions are named by address below.

use super::*;

/// `ALLIANCE_ADD_RESEARCH_AGREEMENT`, in turns at Standard speed.
const TURNS_BETWEEN_SHARED_EUREKAS: u32 = 30;
/// `ALLIANCE_SCIENCE_SHARING_FROM_ALLY`, in percent.
const SHARED_STUDY_PERCENT: f64 = 10.0;

/// The technologies an ally can be given a Eureka for, the last first: the
/// order of the `Technologies` rows, and after them the rows marked `Critical`.
/// Future Tech is `Repeatable`, and no ally shares it.
const SHARED_EUREKA_ORDER: [&str; 76] = [
    "pottery",
    "animal_husbandry",
    "mining",
    "sailing",
    "astrology",
    "irrigation",
    "archery",
    "writing",
    "masonry",
    "bronze_working",
    "wheel",
    "celestial_navigation",
    "currency",
    "horseback_riding",
    "iron_working",
    "shipbuilding",
    "mathematics",
    "construction",
    "engineering",
    "military_tactics",
    "apprenticeship",
    "machinery",
    "education",
    "stirrups",
    "military_engineering",
    "castles",
    "cartography",
    "mass_production",
    "banking",
    "gunpowder",
    "printing",
    "square_rigging",
    "astronomy",
    "metal_casting",
    "siege_tactics",
    "industrialization",
    "scientific_theory",
    "ballistics",
    "military_science",
    "steam_power",
    "sanitation",
    "economics",
    "rifling",
    "flight",
    "replaceable_parts",
    "steel",
    "electricity",
    "radio",
    "chemistry",
    "combustion",
    "advanced_flight",
    "advanced_ballistics",
    "combined_arms",
    "plastics",
    "computers",
    "synthetic_materials",
    "telecommunications",
    "satellites",
    "guidance_systems",
    "composites",
    "robotics",
    "nanotechnology",
    "buttress",
    "refining",
    // Critical
    "rocketry",
    "nuclear_fission",
    "lasers",
    "stealth_technology",
    "nuclear_fusion",
    "seasteads",
    "advanced_ai",
    "advanced_power_cells",
    "cybernetics",
    "smart_materials",
    "predictive_systems",
    "offworld_mission",
];

impl Game {
    /// Percent a Research Alliance of the third level adds to `pid`'s own
    /// Science while the two members can help each other.
    ///
    /// `a391dc` puts the 10 (`925898`) among the percentages of the player's
    /// Science, beside those of city-states and Great People. It is a tenth of
    /// one's own Science, not of the ally's.
    pub(in crate::game) fn research_alliance_percent(&self, pid: usize) -> f64 {
        if self.players[pid].alliances.is_empty() {
            return 0.0;
        }
        match self.alliance_partner(pid, "research", 3) {
            Some(partner) if self.allies_share_a_study(pid, partner) => SHARED_STUDY_PERCENT,
            _ => 0.0,
        }
    }

    /// Whether an alliance that ends on `ends` shares a Eureka this turn.
    ///
    /// `58f6c8` counts from the turn the alliance was signed (or renewed), not
    /// from the first turn of the game, and pays when the count is a multiple
    /// of the 30 turns. An alliance runs exactly that long, so it pays once, on
    /// its last turn, if it has reached the second level by then.
    pub(in crate::game) fn shares_a_eureka_now(&self, ends: u32) -> bool {
        let span = self.standard_duration(TURNS_BETWEEN_SHARED_EUREKAS);
        // `agreement_end` is the signing turn, the span and one more.
        (self.turn + span + 1)
            .checked_sub(ends)
            .is_some_and(|age| age > 0 && age.is_multiple_of(span))
    }

    /// The technology `source` gives `recipient` a Eureka for (`a3d0e8`): one
    /// that `source` knows or has a Eureka for and `recipient` has neither of.
    pub(in crate::game) fn research_alliance_boost_candidate(
        &self,
        recipient: usize,
        source: usize,
    ) -> Option<Name> {
        let holds = |player: usize, tech: &Name| {
            let player = &self.players[player];
            player.techs.contains(tech) || player.boosted_techs.contains(tech)
        };
        SHARED_EUREKA_ORDER
            .iter()
            .rev()
            .map(|tech| Name::new(tech))
            .find(|tech| holds(source, tech) && !holds(recipient, tech))
    }

    pub(in crate::game) fn share_research_alliance_boosts(&mut self, first: usize, second: usize) {
        let first_boost = self.research_alliance_boost_candidate(first, second);
        let second_boost = self.research_alliance_boost_candidate(second, first);
        if let Some(technology) = first_boost {
            self.grant_eureka(first, technology);
        }
        if let Some(technology) = second_boost {
            self.grant_eureka(second, technology);
        }
    }
}

#[cfg(test)]
mod tests;
