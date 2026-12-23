//! An overseas detachment is still needed after it leaves the crowded
//! front. Greece redirected a Missionary toward Te Hokianga on turns 86,
//! 92 and 93. By turn 112 it was farther away with every charge intact.
//! Keep at most two traveling together to any one city. Local conversions,
//! evasion and the normal march planner still decide what we can do.

use super::*;
use crate::ai::advanced::SpreaderCrossing;

impl AdvancedAi {
    pub(super) fn drop_crossing(&self, g: &Game, uid: u32) {
        if let Some(id) = g.host_unit_facts.get(&uid).and_then(|u| u.civ6_id) {
            self.spreader_crossings.borrow_mut().remove(&id);
        }
    }

    pub(super) fn start_crossing(&self, g: &Game, uid: u32, city: &crate::game::City) {
        // Board ids move between observations. Use the host id only.
        let Some(id) = g.host_unit_facts.get(&uid).and_then(|u| u.civ6_id) else {
            return;
        };
        let distance = g.wdist(g.units[&uid].pos, city.pos);
        if distance <= MAX_LOCAL_DISTANCE {
            return;
        }
        let mut trips = self.spreader_crossings.borrow_mut();
        trips.retain(|_, t| g.turn.saturating_sub(t.advanced) <= 2);
        if trips.values().filter(|t| t.site == city.pos).count() < 2 {
            trips.insert(
                id,
                SpreaderCrossing {
                    site: city.pos,
                    owner: city.owner,
                    closest: distance,
                    advanced: g.turn,
                },
            );
        }
    }

    pub(super) fn continue_crossing(
        &self,
        g: &Game,
        uid: u32,
        faith: &str,
        first: Pos,
        rest: impl Iterator<Item = Pos>,
    ) -> Option<usize> {
        // Take first so an invalid or completed route cannot silently resume.
        let id = g.host_unit_facts.get(&uid)?.civ6_id?;
        let mut trip = self.spreader_crossings.borrow_mut().remove(&id)?;
        if g.turn < trip.advanced || g.turn - trip.advanced > 2 {
            return None;
        }
        let unit = &g.units[&uid];
        let distance = g.wdist(unit.pos, trip.site);
        if distance < trip.closest {
            trip.closest = distance;
            trip.advanced = g.turn;
        }
        let index = std::iter::once(first)
            .chain(rest)
            .position(|p| p == trip.site)?;
        let cid = g.city_at(trip.site)?;
        let city = &g.cities[&cid];
        let rival = &g.players[city.owner];
        if city.owner != trip.owner
            || unit.charges < 3
            || g.turn.saturating_sub(trip.advanced) >= 2
            || g.players[unit.owner].team.is_some()
            || !rival.alive
            || rival.is_minor
            || rival.is_barbarian
            || rival.is_free_city
            || g.same_team(unit.owner, trip.owner)
            || g.is_at_war(unit.owner, trip.owner)
            || g.civ_follows_religion(trip.owner, faith)
            || !g.observed_city_religion_markers.contains(&cid)
            || g.city_religion(city) == Some(faith)
            || g.governor_effect(
                trip.owner,
                cid,
                crate::name!("ignore_foreign_religious_pressure"),
            ) > 0.0
            || g.units.values().any(|u| {
                u.owner != unit.owner
                    && matches!(u.kind.as_str(), "apostle" | "inquisitor")
                    && u.religion.as_deref().is_some_and(|r| r != faith)
                    && g.wdist(unit.pos, u.pos) <= 3
            })
        {
            return None;
        }
        if distance > 1 {
            let step = g.route_step(uid, trip.site, 1)?;
            if !g.can_move(uid, step) || g.wdist(step, trip.site) >= distance {
                return None;
            }
            self.spreader_crossings.borrow_mut().insert(id, trip);
        }
        if index != 0 {
            think!(self.journal(), Faith, Decision,
                "Spreader {} holds the course to {}", uid, city.name;
                "a spare unit is making progress and this rival still needs conversion";
                trip.site);
        }
        Some(index)
    }
}

#[cfg(test)]
mod tests;
