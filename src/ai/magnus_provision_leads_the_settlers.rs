//! `magnus-provision-leads-the-settlers`: route Settler production to the city
//! with an established Magnus `Provision` promotion (`settler_no_population`)
//! so Settlers consume zero population instead of draining smaller satellites.
//!
//! Live Series 3 Game 3 (`rhai5-ffa-20261227T022207Z`, turn 117–120):
//! Seat p1 (Mali) had Magnus with `Provision` established in `Niani` (pop 10,
//! 26 prod/t), yet `Tadmekka` (pop 4, 9 prod/t, no Magnus) started a 24-turn
//! Settler that cost 25% of its population while `Niani` trained an Arena at
//! `+6` Ecstatic amenities.
//!
//! The engine (`src/game.rs`) already implements `settler_no_population`, and
//! Monumentality Faith purchases already prefer the Magnus Provision city, but
//! none of the Settler production choosers (`NextBuild::settler`,
//! `claim_early_settler_floor`, or `AdvancedAi::production_value`) accounted
//! for `settler_no_population`.

use super::*;

/// Maximum Settler ETA (in Standard turns) for a Magnus Provision hub to take
/// over Settler production from a non-Provision city.
pub(super) const MAGNUS_SETTLER_MAX_TURNS: u32 = 14;

/// A Magnus Provision hub may take up to this multiple of a non-Provision
/// city's Settler build time because saving a full citizen outweighs a few
/// extra turns.
pub(super) const MAGNUS_SETTLER_SPEED_TOLERANCE: f64 = 1.40;

impl BasicAi {
    /// Effective-turns multiplier for a Magnus Provision city when ranking
    /// candidates in `claim_early_settler_floor`.
    pub(crate) const MAGNUS_FLOOR_TURN_FACTOR: f64 = 0.65;

    /// Score bonus in `AdvancedAi::production_value` for training a Settler in
    /// the city holding Magnus Provision.
    pub(crate) const MAGNUS_SETTLER_PRODUCTION_BONUS: f64 = 220.0;

    /// Whether `cid` currently holds a governor effect waiving the Settler
    /// population cost (Magnus with Provision).
    pub(crate) fn city_has_magnus_provision(g: &Game, pid: usize, cid: u32) -> bool {
        !g.settler_consumes_population(pid, cid)
    }

    /// Estimated turns for `cid` to train a Settler, accounting for Settler
    /// production multipliers (e.g. Ancestral Hall +50%, Colonization +50%).
    pub(crate) fn effective_settler_turns(g: &Game, pid: usize, cid: u32) -> f64 {
        let item = Item::Unit {
            unit: crate::name!("settler"),
        };
        g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let prod = g.city_yields(cid).production.max(0.5);
            let mult = g.item_prod_mult(pid, cid, Some(&item)).max(0.1);
            g.item_cost_for_city(pid, cid, &item) / (prod * mult)
        })
    }

    /// Whether `other` is currently committed to an item that should not yield
    /// to take over another city's Settler slot.
    fn magnus_hub_is_busy(g: &Game, other: u32) -> bool {
        match g.cities[&other].queue.first() {
            Some(Item::Wonder { .. }) => true,
            Some(Item::Unit { unit }) if *unit == "settler" => true,
            Some(Item::Building { building }) if g.rules.is_wall(*building) => true,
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

    /// Whether a non-Provision city `cid` should defer starting a fresh Settler
    /// so an unthreatened Magnus Provision hub can train it with zero
    /// population loss.
    pub(crate) fn magnus_provision_defers_settler(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.magnus_provision_leads_the_settlers || self.minor || self.barb {
            return false;
        }
        if Self::city_has_magnus_provision(g, pid, cid) {
            return false;
        }
        let item = Item::Unit {
            unit: crate::name!("settler"),
        };
        if g.item_invested_production(cid, &item) > 0.0 {
            return false;
        }
        let my_turns = Self::effective_settler_turns(g, pid, cid);
        let max_turns = g.standard_duration(MAGNUS_SETTLER_MAX_TURNS) as f64;
        for other in g.player_city_ids(pid) {
            if other == cid || !Self::city_has_magnus_provision(g, pid, other) {
                continue;
            }
            let other_city = &g.cities[&other];
            let threatened = self.plan_threatened_city == Some(other)
                || (other_city.last_attacked > 0
                    && g.turn.saturating_sub(other_city.last_attacked) <= 4);
            if threatened
                || other_city.pop < 2
                || !g.can_produce(pid, other, &item)
                || Self::magnus_hub_is_busy(g, other)
            {
                continue;
            }
            let other_turns = Self::effective_settler_turns(g, pid, other);
            if other_turns <= max_turns && other_turns <= my_turns * MAGNUS_SETTLER_SPEED_TOLERANCE
            {
                return true;
            }
        }
        false
    }
}

impl super::advanced::AdvancedAi {
    /// Whether `magnus-provision-leads-the-settlers` is enabled on this seat.
    pub fn magnus_provision_leads_the_settlers_on(&self) -> bool {
        self.base.magnus_provision_leads_the_settlers
    }
}
