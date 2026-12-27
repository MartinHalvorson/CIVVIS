//! `fast-cities-build-the-builders`: keep newly founded or low-production
//! cities from locking their queue on a 25–41 turn Builder when a faster core
//! city can train it in a few turns.
//!
//! Live Series 3 Game 3 (`rhai5-ffa-20261227T022207Z`, turns 107–120):
//! - Seat p1 (Mali): `Kirina` (pop 1, 2.1 prod/t) started a 41-turn Builder
//!   and `Nioro` (pop 4, 2.1 prod/t) started a 33-turn Builder while `Niani`
//!   made 26 prod/t.
//! - Seat p4 (Gran Colombia): `Quito` (pop 2, 3.0 prod/t) started a 29-turn
//!   Builder while `Bogota` (46 prod/t), `Guayaquil` (33 prod/t), and
//!   `Cartagena` (30 prod/t) could train the same Builder in 2–3 turns.
//!
//! `worked_backlog_builder` (`src/ai/builders.rs`) already caps Builder ETA at
//! 15 standard turns, so it properly refused those baby towns. However, both
//! fallback choosers (`NextBuild::builder` and `AdvancedAi::production_value`)
//! had no turn cap and no faster-sibling check, so the slow city not only
//! stalled its own Monument/Granary/District for an entire era, it also
//! occupied the empire's `builders` quota and prevented core cities from
//! training a 3-turn Builder.

use super::*;

/// Above this ETA (in Standard turns), defer an unstarted Builder to a fast
/// unthreatened sibling city that trains it much sooner.
pub(super) const FAST_BUILDER_DELEGATE_MIN_TURNS: u32 = 18;

/// Maximum ETA (in Standard turns) for a sibling city to take over the Builder.
pub(super) const FAST_BUILDER_SIBLING_MAX_TURNS: u32 = 12;

/// Required speedup ratio for a sibling city (`other_turns <= my_turns * 0.60`).
pub(super) const FAST_BUILDER_SIBLING_RATIO: f64 = 0.60;

/// Above this ETA (in Standard turns), a slow satellite defers an unstarted
/// Builder whenever the empire has a core city with at least double its
/// production rate.
pub(super) const FAST_BUILDER_HARD_MAX_TURNS: u32 = 24;

impl BasicAi {
    /// Estimated turns for `cid` to train a Builder, preferring the live host's
    /// build quote when available.
    fn builder_eta_turns(g: &Game, pid: usize, cid: u32) -> f64 {
        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        g.host_production_turns(cid, &item)
            .unwrap_or_else(|| Self::unit_build_turns(g, pid, cid, "builder"))
    }

    /// Whether `other` is currently locked on a strategic head item that
    /// should not be expected to absorb the Builder slot immediately.
    fn city_holds_strategic_builder_head(g: &Game, other: u32) -> bool {
        match g.cities[&other].queue.first() {
            Some(Item::Wonder { .. }) => true,
            Some(Item::Unit { unit }) if *unit == "settler" => true,
            Some(Item::District { district, .. })
                if g.district_family(*district) == crate::name!("spaceport") =>
            {
                true
            }
            Some(Item::Project { project })
                if matches!(
                    project.as_str(),
                    "launch_earth_satellite"
                        | "launch_moon_landing"
                        | "launch_mars_colony"
                        | "exoplanet_expedition"
                        | "lagrange_laser_station"
                        | "terrestrial_laser_station"
                ) =>
            {
                true
            }
            _ => false,
        }
    }

    /// Whether `fast-cities-build-the-builders` defers an unstarted Builder in
    /// slow city `cid` so a fast core city can train it instead (and `cid` can
    /// build its Monument, Granary, or District).
    pub(crate) fn slow_city_defers_builder(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.fast_cities_build_the_builders || self.minor || self.barb {
            return false;
        }
        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        // Never abandon a Builder that already has production invested.
        if g.item_invested_production(cid, &item) > 0.0 {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 2 {
            return false;
        }
        let my_turns = Self::builder_eta_turns(g, pid, cid);
        let delegate_min = g.standard_duration(FAST_BUILDER_DELEGATE_MIN_TURNS) as f64;
        if my_turns <= delegate_min {
            return false;
        }
        let sibling_max = g.standard_duration(FAST_BUILDER_SIBLING_MAX_TURNS) as f64;
        let my_prod = g.city_yields(cid).production.max(0.5);
        let mut has_double_prod_core = false;
        for other in city_ids {
            if other == cid {
                continue;
            }
            let other_city = &g.cities[&other];
            let threatened = self.plan_threatened_city == Some(other)
                || (other_city.last_attacked > 0
                    && g.turn.saturating_sub(other_city.last_attacked) <= 4);
            if threatened || !g.can_produce(pid, other, &item) {
                continue;
            }
            if g.city_yields(other).production >= my_prod * 2.0 {
                has_double_prod_core = true;
            }
            if Self::city_holds_strategic_builder_head(g, other) {
                continue;
            }
            let other_turns = Self::builder_eta_turns(g, pid, other);
            if other_turns <= sibling_max && other_turns <= my_turns * FAST_BUILDER_SIBLING_RATIO {
                return true;
            }
        }
        let hard_max = g.standard_duration(FAST_BUILDER_HARD_MAX_TURNS) as f64;
        my_turns > hard_max && has_double_prod_core
    }
}

impl super::advanced::AdvancedAi {
    /// Whether `fast-cities-build-the-builders` is enabled on this seat.
    pub fn fast_cities_build_the_builders_on(&self) -> bool {
        self.base.fast_cities_build_the_builders
    }
}
