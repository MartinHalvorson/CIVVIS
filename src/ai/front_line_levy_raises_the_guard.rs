//! `front-line-levy-raises-the-guard`: focus wartime City-State military levies
//! on genuinely useful, front-line City-States while letting every victory lane
//! levy nearby Suzerain forces during defensive wars.
//!
//! Shipped `BasicAi::levy_city_state_military` picks whichever affordable
//! Suzerained City-State has the highest `strength / cost` anywhere on the map,
//! with no distance cap and no minimum force check, while `AdvancedAi::diplomacy`
//! only calls it in `Conquest` or `Recovery`. That creates two symmetric leaks:
//! 1. In `Conquest`/`Recovery`, the AI can burn hundreds of Gold levying a
//!    single weak unit or a City-State 35 tiles away across an ocean that
//!    cannot reach the war before the 30-turn levy expires, or levy even when
//!    already holding a 2x military advantage.
//! 2. In Science, Culture, Religion, Diplomacy, or Expansion postures, a seat
//!    attacked by a stronger major never levies a front-line Suzerained
//!    City-State right beside its threatened border or the invader.
//!
//! With this opt-in gene enabled:
//! - Only City-States with at least `FRONT_LINE_LEVY_MIN_UNITS` (2) unlevied
//!   military units and `FRONT_LINE_LEVY_MIN_STRENGTH` (45.0) combined combat
//!   strength are eligible.
//! - The City-State's capital or unlevied military units must lie within
//!   `FRONT_LINE_LEVY_MAX_DIST` (16) hexes of either one of our own cities or
//!   a revealed war-enemy city / visible war-enemy military unit (fog-honest).
//! - Closer front-line City-States (within 8 hexes of a threatened home city
//!   or visible enemy force) earn a proximity priority multiplier over distant
//!   ones.

use super::*;

/// Minimum unlevied military units a City-State must hold to justify a levy.
pub(super) const FRONT_LINE_LEVY_MIN_UNITS: usize = 2;

/// Minimum combined military combat strength a City-State must hold.
pub(super) const FRONT_LINE_LEVY_MIN_STRENGTH: f64 = 45.0;

/// Maximum hex distance from a City-State (or its army) to our empire or a
/// visible war enemy for a levy to reach the front in time.
pub(super) const FRONT_LINE_LEVY_MAX_DIST: i32 = 16;

/// Immediate front-line distance threshold earning the strongest levy priority.
const FRONT_LINE_LEVY_CLOSE_DIST: i32 = 8;

/// Regional support distance threshold earning a moderate levy priority.
const FRONT_LINE_LEVY_MID_DIST: i32 = 12;

impl BasicAi {
    /// Select the highest-value front-line Suzerained City-State affordable
    /// within `spendable` Gold, using strictly fog-honest enemy positions.
    pub(super) fn front_line_levy_target(
        &self,
        g: &Game,
        pid: usize,
        spendable: f64,
    ) -> Option<usize> {
        let own_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .collect();
        if own_cities.is_empty() {
            return None;
        }
        let threatened_pos = self
            .plan_threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|city| city.owner == pid)
            .map(|city| city.pos);

        // Fog-honest war-front anchors: revealed cities and currently visible
        // military units belonging to living majors we are at war with.
        let visible = g.player_vision_frame(pid);
        let explored = &g.players[pid].explored;
        let war_majors: Vec<usize> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            })
            .map(|other| other.id)
            .collect();

        let mut enemy_anchors: Vec<Pos> = Vec::new();
        if !war_majors.is_empty() {
            for city in g.cities.values() {
                if war_majors.contains(&city.owner)
                    && (explored.contains(&city.pos) || g.sees(&visible, city.pos))
                {
                    enemy_anchors.push(city.pos);
                }
            }
            for unit in g.units.values() {
                if war_majors.contains(&unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                {
                    enemy_anchors.push(unit.pos);
                }
            }
        }

        g.players
            .iter()
            .filter(|minor| minor.is_city_state() && minor.alive)
            .filter_map(|minor| {
                let cost = g.levy_cost(pid, minor.id)?;
                if cost > spendable + f64::EPSILON {
                    return None;
                }
                let mut unit_count = 0usize;
                let mut strength = 0.0;
                let mut cs_anchors: Vec<Pos> = g
                    .cities
                    .values()
                    .filter(|city| city.owner == minor.id)
                    .map(|city| city.pos)
                    .collect();
                for unit in g.units.values() {
                    if unit.owner == minor.id
                        && unit.levied_from.is_none()
                        && g.rules.units[unit.kind].class == "military"
                    {
                        unit_count += 1;
                        strength += g.unit_strength(unit, true);
                        cs_anchors.push(unit.pos);
                    }
                }
                if unit_count < FRONT_LINE_LEVY_MIN_UNITS
                    || strength < FRONT_LINE_LEVY_MIN_STRENGTH
                    || cs_anchors.is_empty()
                {
                    return None;
                }
                let dist_to = |targets: &[Pos]| -> i32 {
                    targets
                        .iter()
                        .flat_map(|&target| cs_anchors.iter().map(move |&src| g.wdist(src, target)))
                        .min()
                        .unwrap_or(i32::MAX)
                };
                let own_dist = dist_to(&own_cities);
                let enemy_dist = dist_to(&enemy_anchors);
                let front_dist = own_dist.min(enemy_dist);
                if front_dist > FRONT_LINE_LEVY_MAX_DIST {
                    return None;
                }
                let threat_dist = threatened_pos
                    .map(|pos| dist_to(&[pos]))
                    .unwrap_or(i32::MAX);
                let close_front = enemy_dist.min(threat_dist);
                let proximity_mult = if close_front <= FRONT_LINE_LEVY_CLOSE_DIST {
                    1.6
                } else if front_dist <= FRONT_LINE_LEVY_MID_DIST {
                    1.25
                } else {
                    1.0
                };
                let score = (strength / cost.max(1.0)) * proximity_mult;
                Some((score, strength, std::cmp::Reverse(minor.id), minor.id))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            })
            .map(|(_, _, _, minor)| minor)
    }
}
