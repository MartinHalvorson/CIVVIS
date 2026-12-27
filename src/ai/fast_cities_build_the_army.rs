//! `fast-cities-build-the-army`: keep low-production satellite towns from
//! locking their queues on 20–60 turn peacetime military builds when a faster
//! core city can train a comparable soldier in a few turns.
//!
//! Live Series 3 Game 3 (`rhai5-ffa-20261227T022207Z`, turn 120):
//! Seat p1 (Mali) had `Nioro` (pop 4, 2.0 prod/turn, at peace) building a
//! ~60-turn `Crossbowman` while `Niani` (26 prod/t), `Walata` (21 prod/t),
//! `Timbuktu` (14 prod/t), and `Tawdenni` (14 prod/t) stood nearby. Because
//! `NextBuild::army` runs before Monuments, Granaries, and Districts with no
//! turn check at peace, baby towns routinely stall their entire development
//! for an era to train one unit a core city could finish in 5–8 turns.
//!
//! Strictly never fires during an emergency, in a threatened or recently
//! attacked city, when a visible hostile unit is within `HOME_THREAT_RADIUS`,
//! or when production is already invested in the unit.

use super::*;

/// Above this ETA (in Standard turns), defer an unstarted peacetime military
/// unit to a faster core city.
pub(super) const FAST_ARMY_DELEGATE_MIN_TURNS: u32 = 16;

/// Maximum ETA (in Standard turns) for a sibling core city to take over the
/// military build.
pub(super) const FAST_ARMY_SIBLING_MAX_TURNS: u32 = 10;

/// Required speedup ratio for a sibling city (`other_turns <= my_turns * 0.55`).
pub(super) const FAST_ARMY_SIBLING_RATIO: f64 = 0.55;

impl BasicAi {
    fn military_eta_turns(g: &Game, pid: usize, cid: u32, unit: Name) -> f64 {
        let item = Item::Unit { unit };
        g.host_production_turns(cid, &item)
            .unwrap_or_else(|| Self::unit_build_turns(g, pid, cid, unit.as_str()))
    }

    fn city_has_visible_hostile_nearby(g: &Game, pid: usize, pos: Pos) -> bool {
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|unit| {
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.rules.units[unit.kind].class == "military"
                && g.sees(&visible, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && g.wdist(unit.pos, pos) <= HOME_THREAT_RADIUS
        })
    }

    fn city_holds_strategic_army_head(g: &Game, other: u32) -> bool {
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

    /// Whether slow city `cid` should defer starting land military unit `unit`
    /// so a much faster core city can train it while `cid` builds economy.
    pub(crate) fn slow_city_defers_army_unit(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        unit: Name,
        emergency: bool,
    ) -> bool {
        if !self.fast_cities_build_the_army || self.minor || self.barb || emergency {
            return false;
        }
        let Some(spec) = g.rules.units.get(unit) else {
            return false;
        };
        if spec.class != "military" || matches!(spec.domain.as_deref(), Some("sea" | "air")) {
            return false;
        }
        let item = Item::Unit { unit };
        if g.item_invested_production(cid, &item) > 0.0 {
            return false;
        }
        let city = &g.cities[&cid];
        if self.plan_threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || Self::city_has_visible_hostile_nearby(g, pid, city.pos)
        {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < 2 {
            return false;
        }
        let my_turns = Self::military_eta_turns(g, pid, cid, unit);
        let delegate_min = g.standard_duration(FAST_ARMY_DELEGATE_MIN_TURNS) as f64;
        if my_turns <= delegate_min {
            return false;
        }
        let sibling_max = g.standard_duration(FAST_ARMY_SIBLING_MAX_TURNS) as f64;
        for other in city_ids {
            if other == cid || Self::city_holds_strategic_army_head(g, other) {
                continue;
            }
            let other_city = &g.cities[&other];
            let threatened = self.plan_threatened_city == Some(other)
                || (other_city.last_attacked > 0
                    && g.turn.saturating_sub(other_city.last_attacked) <= 4);
            if threatened || !g.can_produce(pid, other, &item) {
                continue;
            }
            let other_turns = Self::military_eta_turns(g, pid, other, unit);
            if other_turns <= sibling_max && other_turns <= my_turns * FAST_ARMY_SIBLING_RATIO {
                return true;
            }
        }
        false
    }
}
