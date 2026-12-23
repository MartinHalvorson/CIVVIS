//! `bastions-before-the-breach`: Bastions (+6 city defence, +5 city strike)
//! as soon as a stronger major is at war with us, not after the walls break.
//!
//! **Why.** [`AdvancedAi::bastions_window`] waits for a damaged city with
//! attackers within three tiles, and cards change free only on the turns a
//! civic lands. In 82 live games against RHAI at Emperor and above, Bastions
//! was known on about three quarters of the city-turns with two or more enemy
//! soldiers within six tiles, and in use on 13% of them from turn 60 to 80
//! and a third from turn 80 to 125. The next free change came a median three
//! turns after the first threat; a siege lasts about five. Retainers held a
//! slot on 2,189 of the 5,491 city-turns that went without it. Six points of
//! city strength took cities lost from 4.9 to 3.7 a game in paired Emperor
//! games against RHAI-strength rivals.
//!
//! **What it does.** At war with a major fielding at least
//! [`BASTIONS_POWER_RATIO`] times our power, or with [`BASTIONS_SOLDIERS`] of
//! its visible soldiers within [`BASTIONS_TILES`] of a city, the same policy
//! step takes Bastions at the next free change. It may also displace
//! Retainers, a Conscription the income can do without, and the diplomatic or
//! timed cards that sit in a wildcard. Off: unchanged.

use super::bastions::Breach;
use super::*;

/// The rival's power over ours at which the war alone calls for the card.
const BASTIONS_POWER_RATIO: f64 = 1.5;

/// Enemy soldiers in sight near one city that call for it at any power.
const BASTIONS_SOLDIERS: usize = 2;
const BASTIONS_TILES: i32 = 6;

impl AdvancedAi {
    pub(super) fn bastions_before_the_breach(&self, g: &Game, pid: usize) -> Option<Breach> {
        let card = crate::name!("bastions");
        if !self.bastions_before_the_breach
            || (!g.players[pid].policies.contains(&card) && !g.policy_available(pid, card))
            || (!g.host_observed.is_empty() && g.host_policy_change_window(pid) != Some(true))
        {
            return None;
        }
        let enemies: Vec<usize> = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_free_city
                    && !other.is_barbarian
                    && g.is_at_war(pid, other.id)
            })
            .map(|other| other.id)
            .collect();
        if enemies.is_empty() {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let vision = g.player_vision_frame(pid);
        let near = |cid: u32| {
            let at = g.cities[&cid].pos;
            g.units
                .values()
                .filter(|unit| {
                    enemies.contains(&unit.owner)
                        && g.wdist_capped(at, unit.pos, BASTIONS_TILES) <= BASTIONS_TILES
                        && g.rules.units[unit.kind].class == "military"
                        && g.sees(&vision, unit.pos)
                        && g.unit_visible_to(unit.id, pid)
                })
                .count()
        };
        let pressed = cities
            .iter()
            .map(|cid| (near(*cid), *cid))
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))?;
        let ours = g.military_power(pid).max(1.0);
        let outmatched = enemies
            .iter()
            .any(|enemy| g.military_power(*enemy) >= BASTIONS_POWER_RATIO * ours);
        (outmatched || pressed.0 >= BASTIONS_SOLDIERS).then(|| Breach::expected(pressed.1))
    }

    /// Cards beyond the breach rule's own list that Bastions may displace
    /// before the breach.
    pub(super) fn bastions_may_displace_early(g: &Game, pid: usize, card: &Name) -> bool {
        match card.as_str() {
            "retainers" | "charismatic_leader" | "diplomatic_league" | "insulae"
            | "land_surveyors" | "ilkum" | "caravansaries" => true,
            // One Gold a soldier: only from an income that carries it.
            "conscription" => {
                let soldiers = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .filter(|uid| g.rules.units[g.units[uid].kind].maintenance > 0.0)
                    .count();
                g.players[pid].gold_per_turn >= soldiers as f64
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
