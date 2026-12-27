//! Opt-in gene `air-patrols-guard-spaceports`: prioritize Fighter and Jet
//! Fighter `Action::AirPatrol` coverage over Spaceport cities, Capitals, and
//! Aerodromes when at war with rivals fielding aircraft or threatening an
//! active Space Race.
//!
//! **Why this matters.**
//! `tactics.rs` prices `AirPatrol` city coverage purely by `70 + 4 * pop`
//! (+90 for `threatened_city`), giving zero extra protection to Spaceport
//! cities (whose pillaging delays space victory by 10+ turns) or Aerodromes.
//! Fighters also default to chipping low-value ground targets even when a
//! hostile Bomber is within striking range of our Spaceport.
//!
//! Off by default (`air_patrols_guard_spaceports = false`) and gated on
//! `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

impl AdvancedAi {
    /// Additional `AirPatrol` cover score for a friendly city hosting a
    /// Spaceport (especially while building a Space Race project), Capital, or
    /// Aerodrome. Zero when the gene is off or `!self.plays_planning_rules()`.
    pub(super) fn air_patrol_spaceport_city_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
    ) -> f64 {
        if !self.air_patrols_guard_spaceports || !self.plays_planning_rules() || city.owner != pid {
            return 0.0;
        }
        let mut bonus = 0.0;
        let has_spaceport = city
            .districts
            .iter()
            .any(|(d, _)| g.district_family(*d) == crate::name!("spaceport"));
        if has_spaceport {
            bonus += 180.0;
            if matches!(city.queue.first(), Some(Item::Project { .. })) {
                bonus += 90.0;
            }
        }
        if city.is_capital {
            bonus += 65.0;
        }
        if city
            .districts
            .iter()
            .any(|(d, _)| g.district_family(*d) == crate::name!("aerodrome"))
        {
            bonus += 45.0;
        }
        bonus
    }

    /// Extra `patrol_value` urgency when `legal` includes an `AirPatrol`
    /// covering a friendly Spaceport city while an enemy air unit is active at
    /// war (or while a Space Race project is underway at war). Zero when off.
    pub(super) fn air_patrol_spaceport_threat_bonus(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        legal: &[Action],
    ) -> f64 {
        if !self.air_patrols_guard_spaceports || !self.plays_planning_rules() {
            return 0.0;
        }
        let at_war = g
            .players
            .iter()
            .any(|p| p.id != pid && p.alive && g.is_at_war(pid, p.id));
        if !at_war {
            return 0.0;
        }
        let covers_spaceport = g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            let has_pad = city
                .districts
                .iter()
                .any(|(d, _)| g.district_family(*d) == crate::name!("spaceport"));
            has_pad
                && legal.iter().any(|action| {
                    matches!(action, Action::AirPatrol { unit, to }
                        if *unit == uid && g.wdist(*to, city.pos) <= 1)
                })
        });
        if !covers_spaceport {
            return 0.0;
        }
        let enemy_has_air = g.units.values().any(|other| {
            other.owner != pid
                && g.is_at_war(pid, other.owner)
                && g.rules.units[other.kind].domain.as_deref() == Some("air")
        });
        if enemy_has_air {
            140.0
        } else {
            55.0
        }
    }
}

#[cfg(test)]
mod tests;
