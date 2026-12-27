//! Opt-in gene `military-civics-unlock-flanks-upgrades-and-corps`: prices four
//! foundational combat- and gold-leverage civics inside `civic_value` that
//! currently receive zero strategic credit:
//!
//! 1. **`military_tradition`** (50 Culture, Ancient): unlocks **Flanking**
//!    (`+2 CS` per adjacent friendly military unit when attacking) and
//!    **Support** (`+2 CS` per adjacent friendly military unit when defending)
//!    for the entire game, turning an early defensive line against a stronger
//!    neighbor into a `+4` to `+8` Combat Strength swing.
//! 2. **`mercenaries`** (Medieval): unlocks **`Professional Army`** (`-50%`
//!    Gold upgrade cost — doubling effective military upgrade Gold) and
//!    **`Retinues`** (`-50%` strategic resource upgrade cost) when the empire
//!    holds obsolete upgradable units or fights a major war.
//! 3. **`nationalism`** (Industrial): unlocks **Corps & Fleets** (`+10 CS`)
//!    when fielding an active mid/late-game army under war or threat.
//! 4. **`mobilization`** (Modern): unlocks **Armies & Armadas** (`+17 CS`)
//!    when fielding a mature army under war or threat.
//! 5. **`civil_service`** (Medieval): unlocks **Alliances** and
//!    **`Meritocracy`** (`+1 Culture` per specialty district) once a wide
//!    empire holds 5+ cities and 4+ specialty districts across non-Diplomacy
//!    lanes.
//!
//! Zero overlap with `civics-hit-feudalism-guilds-and-enlightenment` (which
//! prices `feudalism`, `guilds`, `the_enlightenment`, `class_struggle`,
//! `globalization`, and `social_media`). Off by default
//! (`military_civics_unlock_flanks_upgrades_and_corps = false`) and gated on
//! `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

impl AdvancedAi {
    /// Additive civic value bonus for high-leverage combat/upgrade/formation
    /// and wide-empire civics (`0.0` when off or on frozen/legacy seats).
    pub(super) fn military_civic_tempo_bonus(&self, g: &Game, pid: usize, civic: &str) -> f64 {
        if !self.military_civics_unlock_flanks_upgrades_and_corps
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        if !matches!(
            civic,
            "military_tradition" | "mercenaries" | "nationalism" | "mobilization" | "civil_service"
        ) {
            return 0.0;
        }

        let at_major_war = g.at_war_with_a_major(pid);
        let my_power = g.military_power(pid).max(1.0);
        let stronger_rival_met = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.has_met(pid, other.id)
                && !g.same_team(pid, other.id)
                && !g.are_friends(pid, other.id)
                && g.alliance_with(pid, other.id).is_none()
                && g.military_power(other.id) >= 1.15 * my_power
        });
        let front_pressure = at_major_war || stronger_rival_met;

        let mut field_military = 0usize;
        let mut upgradable = 0usize;
        for unit in g.units.values().filter(|u| u.owner == pid) {
            let Some(spec) = g.rules.units.get(unit.kind) else {
                continue;
            };
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            field_military += 1;
            if let Some(next_kind) = spec.upgrade_to {
                let unlocked = g
                    .rules
                    .units
                    .get(next_kind)
                    .and_then(|next_spec| next_spec.tech)
                    .is_none_or(|tech| g.players[pid].techs.contains(&tech));
                if unlocked {
                    upgradable += 1;
                }
            }
        }

        match civic {
            // Unlocks Flanking (+2 CS/adj) & Support (+2 CS/adj) forever.
            "military_tradition" if front_pressure => 95.0,
            "military_tradition" if field_military >= 3 => 55.0,
            // Unlocks Professional Army (-50% Gold upgrades) & Retinues.
            "mercenaries" if upgradable >= 2 => 120.0 + (upgradable.min(6) as f64) * 10.0,
            "mercenaries" if front_pressure && field_military >= 4 => 75.0,
            // Unlocks Corps & Fleets (+10 CS).
            "nationalism" if front_pressure && field_military >= 5 => 135.0,
            "nationalism" if field_military >= 6 => 65.0,
            // Unlocks Armies & Armadas (+17 CS).
            "mobilization" if front_pressure && field_military >= 6 => 150.0,
            "mobilization" if field_military >= 7 => 75.0,
            // Unlocks Alliances & Meritocracy (+1 Culture per specialty district).
            "civil_service" => {
                let city_ids = g.player_city_ids(pid);
                let specialty_districts: usize = city_ids
                    .iter()
                    .map(|cid| {
                        g.cities[cid]
                            .districts
                            .keys()
                            .filter(|d| {
                                !matches!(
                                    g.district_family(**d).as_str(),
                                    "city_center" | "aqueduct" | "neighborhood" | "dam" | "canal"
                                )
                            })
                            .count()
                    })
                    .sum();
                if city_ids.len() >= 5 && specialty_districts >= 4 {
                    70.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
