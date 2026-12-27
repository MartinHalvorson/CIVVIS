//! `naval-hulls-wait-for-a-fast-port`: stop low-production coastal towns from
//! locking their queues into 25–55 turn naval hulls or peacetime empty
//! Aircraft Carriers ahead of city infrastructure.
//!
//! **Why (Series 3 Game 2 live telemetry, `rhai5-ffa-20261226T223532Z`).**
//! `idle-sea-scout-within-reach` already caps idle sea scouts at 15 turns, but
//! the ordinary governor's `navy()` slot (`src/ai/production_choice/next_build.rs`)
//! runs ahead of districts, buildings, builders, and non-due settlers with no
//! build-time limit and no check for a faster shipyard. In Game 2 alone:
//! - Cumae (4.5 Prod/t) started a 36-turn Caravel on t114 while the empire
//!   already held 7 military units for 7 cities.
//! - St. Louis (5.4 Prod/t) declined a 34.6-turn Frigate via
//!   `idle-sea-scout-within-reach` on t164, then immediately started a 35-turn
//!   Privateer via `navy()`, later a 37-turn Ironclad (t193), and a 52-turn
//!   Aircraft Carrier (t235); Trebizond started a 28-turn Aircraft Carrier
//!   (t231).
//! - Meanwhile `best_naval_unit` only penalised `naval_carrier` by `-120.0`
//!   instead of excluding it when the empire has no aircraft or is at peace,
//!   leaving a positive score (`65 * 3 - 120 = +75`) whenever late strategic
//!   resources were scarce.
//!
//! **What it does.** When enabled (`naval-hulls-wait-for-a-fast-port`, opt-in
//! OFF by default; `BasicAi::new()`, `AdvancedAi::legacy()`, and frozen rival
//! chairs are unchanged):
//! 1. In `best_naval_unit`, excludes `naval_carrier` hulls unless the empire
//!    holds aircraft, has zero carriers, and is at war with a major rival.
//! 2. In `next_build::navy`, defers an unstarted (`invested == 0`) naval hull
//!    in `cid` when either:
//!    - `cid` has no visible hostile naval unit within `HOME_THREAT_RADIUS`
//!      and the hull takes more than 16 turns at peace (or 22 turns during a
//!      major war), OR
//!    - the hull takes more than 10 turns in `cid` and another launchable
//!      friendly port (not currently building a Settler, Wonder, Spaceport,
//!      or Space project) can build the same hull in at most 14 turns and at
//!      least 35% faster (`other_turns <= turns * 0.65`).
//!
//! Already-invested hulls finish normally, and locally threatened coastal
//! cities remain free to build ships when no faster port exists.

use super::*;
use crate::game::City;

/// Maximum turns a fresh peacetime naval hull may take in a coastal town.
pub(super) const FAST_PORT_PEACE_MAX_TURNS: f64 = 16.0;

/// Maximum turns a fresh wartime naval hull may take in an unthreatened port.
pub(super) const FAST_PORT_WAR_MAX_TURNS: f64 = 22.0;

/// Above this ETA, defer to another open-water port that builds the hull
/// significantly faster.
pub(super) const FAST_PORT_DELEGATE_MIN_TURNS: f64 = 10.0;

/// Maximum ETA for a faster sibling port to take over the naval slot.
pub(super) const FAST_PORT_SIBLING_MAX_TURNS: f64 = 14.0;

/// Required speedup ratio for a sibling port to take over (`other <= turns * 0.65`).
pub(super) const FAST_PORT_SIBLING_RATIO: f64 = 0.65;

impl BasicAi {
    /// Whether this player is currently at war with any living major rival.
    pub(super) fn naval_at_major_war(g: &Game, pid: usize) -> bool {
        g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
                && g.is_at_war(pid, other.id)
        })
    }

    /// Whether `naval-hulls-wait-for-a-fast-port` filters out `naval_carrier`
    /// from `best_naval_unit` when there is no wartime air-carrier need.
    pub(super) fn fast_port_skips_carrier(
        &self,
        g: &Game,
        pid: usize,
        has_aircraft: bool,
        carriers: usize,
    ) -> bool {
        self.naval_hulls_wait_for_a_fast_port
            && !self.minor
            && !self.barb
            && (!has_aircraft || carriers > 0 || !Self::naval_at_major_war(g, pid))
    }

    /// Estimated turns to produce `unit` in `cid`, using the live host's
    /// build-queue quote when present and `BasicAi::unit_build_turns` otherwise.
    fn naval_hull_turns(g: &Game, pid: usize, cid: u32, unit: Name) -> f64 {
        let item = Item::Unit { unit };
        g.host_production_turns(cid, &item)
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or_else(|| Self::unit_build_turns(g, pid, cid, unit.as_str()))
    }

    /// Whether `city` is currently busy with a strategic head that should not
    /// be counted as a free faster shipyard.
    fn port_busy_with_strategic_head(city: &City) -> bool {
        match city.queue.first() {
            Some(Item::Wonder { .. }) => true,
            Some(Item::Unit { unit }) => unit.as_str() == "settler",
            Some(Item::District { district, .. }) => district.as_str() == "spaceport",
            Some(Item::Project { project }) => matches!(
                project.as_str(),
                "launch_earth_satellite"
                    | "launch_moon_landing"
                    | "launch_mars_colony"
                    | "exoplanet_expedition"
                    | "lagrange_laser_station"
                    | "terrestrial_laser_station"
            ),
            _ => false,
        }
    }

    /// Whether `naval-hulls-wait-for-a-fast-port` defers an unstarted naval
    /// hull in `cid` so the town can build infrastructure first.
    /// Always `false` with the gene off.
    pub(super) fn slow_port_defers_naval_hull(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        unit: Name,
    ) -> bool {
        if !self.naval_hulls_wait_for_a_fast_port || self.minor || self.barb {
            return false;
        }
        let item = Item::Unit { unit };
        if g.item_invested_production(cid, &item) > 0.0 {
            return false;
        }
        let turns = Self::naval_hull_turns(g, pid, cid, unit);
        if !turns.is_finite() {
            return false;
        }
        let city_pos = g.cities[&cid].pos;
        let sight = g.player_vision_frame(pid);
        let local_sea_threat = g.units.values().any(|u| {
            u.owner != pid
                && g.is_at_war(pid, u.owner)
                && g.rules.units[u.kind].domain.as_deref() == Some("sea")
                && g.wdist_capped(u.pos, city_pos, HOME_THREAT_RADIUS) <= HOME_THREAT_RADIUS
                && g.sees(&sight, u.pos)
                && g.unit_visible_to(u.id, pid)
        });
        let limit = if Self::naval_at_major_war(g, pid) {
            FAST_PORT_WAR_MAX_TURNS
        } else {
            FAST_PORT_PEACE_MAX_TURNS
        };
        if !local_sea_threat && turns > limit {
            think!(
                self.journal,
                Economy,
                Detail,
                "Deferring slow {} in {}",
                unit.as_str(),
                g.cities[&cid].name;
                "naval-hulls-wait-for-a-fast-port: {turns:.1} turns exceeds {limit:.0}; \
                 leaving the queue to city infrastructure"
            );
            return true;
        }
        if turns > FAST_PORT_DELEGATE_MIN_TURNS {
            let faster_port = g.player_city_ids(pid).into_iter().find(|&other| {
                if other == cid || !self.naval_city_can_launch(g, other) {
                    return false;
                }
                let other_city = &g.cities[&other];
                if Self::port_busy_with_strategic_head(other_city)
                    || !g.can_produce(pid, other, &item)
                {
                    return false;
                }
                let other_turns = Self::naval_hull_turns(g, pid, other, unit);
                other_turns.is_finite()
                    && other_turns <= FAST_PORT_SIBLING_MAX_TURNS
                    && other_turns <= turns * FAST_PORT_SIBLING_RATIO
            });
            if let Some(other) = faster_port {
                let other_turns = Self::naval_hull_turns(g, pid, other, unit);
                think!(
                    self.journal,
                    Economy,
                    Detail,
                    "Deferring {} in {} to faster port {}",
                    unit.as_str(),
                    g.cities[&cid].name,
                    g.cities[&other].name;
                    "naval-hulls-wait-for-a-fast-port: {turns:.1} turns here vs {other_turns:.1} \
                     turns in {}",
                    g.cities[&other].name
                );
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "naval_hulls_wait_for_a_fast_port_tests.rs"]
mod tests;
