//! Landmark Great Person patronage for active planning seats.
//!
//! `advanced_great_people` normally prices patronage purely by class and caps
//! Gold/non-idle-Faith buyouts at `close_fraction <= 0.40` (lane class) or
//! `0.15` (non-lane class). That blocks planning seats from buying game-ending
//! Great People even when sitting on large Gold or Faith surpluses above their
//! reserves:
//! - Space Race closers (`space_race_production`, `space_race_production_pct`,
//!   `rocketry_boost` — e.g. Carl Sagan, Sergei Korolev, Wernher von Braun,
//!   Stephanie Kwolek, Robert Goddard), where Engineers previously got a 0.15
//!   closeness cap;
//! - Culture Tourism multipliers (`trade_partner_tourism_pct`,
//!   `artifact_tourism_pct`, `campus_tourism`, `industrial_zone_tourism` — e.g.
//!   Sarah Breedlove, Melitta Bentz, Mary Leakey, Jamsetji Tata, Masaru Ibuka),
//!   whose Merchant/Scientist classes previously got a 0.15 closeness cap;
//! - Permanent empire-wide yield/tech/title multipliers (`free_technologies`,
//!   `libraries_science`, `universities_science`, `research_labs_science`,
//!   `factories_production`, `workshops_culture`, `governor_titles` — e.g.
//!   Grace Hopper, Hypatia, Isaac Newton, Albert Einstein, James Watt,
//!   Leonardo da Vinci, Adam Smith) and Wonder Engineers (`wonder_production`,
//!   `wonder_purchase`) while a Wonder is actively queued.
//!
//! Purely data-driven over `GreatPersonSpec::effects`, respects all existing
//! Gold/Faith reserves, Rock Band/Naturalist Faith banks, and live Science
//! vetoes, and stays a strict no-op on `AdvancedAi::legacy()`, frozen rival
//! chairs, and untargeted `AdvancedAi::new()` fixtures.

use super::*;
use crate::rules::GreatPersonSpec;

#[cfg(test)]
mod tests;

/// Affinity and maximum missing-points fraction for Tier-S victory closers.
const LANDMARK_CLOSER_AFFINITY: f64 = 950.0;
const LANDMARK_CLOSER_LIMIT: f64 = 1.0;

/// Affinity and maximum missing-points fraction for Tier-A permanent empire
/// multipliers and active Wonder Engineers.
const LANDMARK_MULTIPLIER_AFFINITY: f64 = 650.0;
const LANDMARK_MULTIPLIER_LIMIT: f64 = 0.75;

impl AdvancedAi {
    /// Returns `(affinity_floor, close_limit_floor)` when the publicly offered
    /// Great Person for `kind` is a landmark closer or permanent empire
    /// multiplier for this planning seat.
    pub(super) fn landmark_great_person_override(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        kind: &str,
        person: &GreatPersonSpec,
    ) -> Option<(f64, f64)> {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return None;
        }
        let target = self.active_victory_target(g)?;
        let spec = g
            .live_great_person_offer_individual(pid, kind)
            .and_then(|id| g.rules.great_people.get(id))
            .unwrap_or(person);
        let has = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0) > 0.0;

        // Tier-S: Space Race closers on any space-capable Science/driving seat.
        let space_closer = has("space_race_production")
            || has("space_race_production_pct")
            || has("rocketry_boost");
        if space_closer
            && !self.space_race_unavailable(g)
            && (target == VictoryTarget::Science
                || strategy == GrandStrategy::Science
                || self.science_drive.is_some())
        {
            return Some((LANDMARK_CLOSER_AFFINITY, LANDMARK_CLOSER_LIMIT));
        }

        // Tier-S: Culture Tourism multipliers (often Merchants or Scientists
        // whose class affinity alone would cap buyouts at 0.15).
        let tourism_multiplier = has("trade_partner_tourism_pct")
            || has("artifact_tourism_pct")
            || has("campus_tourism")
            || has("industrial_zone_tourism");
        if tourism_multiplier
            && (target == VictoryTarget::Culture || strategy == GrandStrategy::Culture)
        {
            return Some((LANDMARK_CLOSER_AFFINITY, LANDMARK_CLOSER_LIMIT));
        }

        // Tier-A: Free late-game technologies, permanent empire-wide building
        // yield multipliers, and extra Governor Titles.
        let science_building_multiplier =
            has("libraries_science") || has("universities_science") || has("research_labs_science");
        let empire_powerhouse = has("free_technologies")
            || (science_building_multiplier && target != VictoryTarget::Religion)
            || has("factories_production")
            || has("workshops_culture")
            || has("governor_titles");
        if empire_powerhouse {
            return Some((LANDMARK_MULTIPLIER_AFFINITY, LANDMARK_MULTIPLIER_LIMIT));
        }

        // Tier-A: Wonder Engineers while one of our cities is actively
        // constructing a Wonder.
        let wonder_engineer = has("wonder_production") || has("wonder_purchase");
        if wonder_engineer
            && g.player_city_ids(pid)
                .into_iter()
                .any(|cid| matches!(g.cities[&cid].queue.first(), Some(Item::Wonder { .. })))
        {
            return Some((LANDMARK_MULTIPLIER_AFFINITY, LANDMARK_MULTIPLIER_LIMIT));
        }

        None
    }
}
