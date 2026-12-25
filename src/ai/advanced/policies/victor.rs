//! A title for an extra city shot, only when the host offers Embrasure.
//!
//! Sarpsborg, turn 94 of civvis-t12-20261222T192525Z, took Defense
//! Logistics while its walls were firing. It fired every turn through
//! turn 108. The old export recorded promotions held, never those offered.
//! Ask the game before bringing Embrasure forward. Keep the siege protection
//! first if the city needs healing or the attackers are closing the ring.

use super::*;
use crate::mirror::StateSnapshot;

impl AdvancedAi {
    /// Replace the offer on every frame, including a replan after a title.
    pub fn observe_native_embrasure(&mut self, state: &StateSnapshot) {
        self.native_embrasure = (|| {
            let owner = state.seat.local_player;
            let spent = state.governor_points_spent?;
            if owner < 0 || spent < 0 || state.governor_points?.checked_sub(spent)? != 1 {
                return None;
            }
            let victor = state.governors.as_ref()?.iter().find(|gov| {
                gov.kind == "GOVERNOR_THE_DEFENDER"
                    && gov.can_earn_embrasure == Some(true)
                    && gov.established
                    && gov.neutralized_turns == 0
                    && gov.city_player == owner
                    && gov.city >= 0
            })?;
            let city = state
                .cities
                .iter()
                .find(|c| c.id == victor.city && c.x == victor.x && c.y == victor.y)?;
            if city.damage != 0.0
                || city.max_damage <= 0.0
                || city.wall_damage >= city.max_wall_damage
            {
                return None;
            }
            Some((state.turn, crate::hex::offset_to_axial(city.x, city.y)))
        })();
    }

    /// Apply the live offer only after the usual priorities have chosen
    /// Defense Logistics. All other governor decisions stand as planned.
    pub(super) fn governor_promotion_for_board(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
    ) -> Option<String> {
        let preferred = self.preferred_governor_promotion(g, pid, strategy, governor);
        if governor == "victor"
            && preferred.as_deref() == Some("defense_logistics")
            && self.native_embrasure.is_some()
            && g.available_governor_promotions(pid, governor)
                .iter()
                .any(|p| p == "embrasure")
            && self.victor_has_a_shot(g, pid)
        {
            think!(self.journal(), Government, Decision, "Victor takes Embrasure before Defense Logistics";
                   "his walls have a shot at an invading army and the city can still heal");
            return Some("embrasure".to_owned());
        }
        preferred
    }

    fn victor_has_a_shot(&self, g: &Game, pid: usize) -> bool {
        let Some((turn, pos)) = self.native_embrasure else {
            return false;
        };
        if pid != crate::game::MIRRORED_SEAT || g.turn != turn || !g.host_observed.contains(&pos) {
            return false;
        }
        let Some(cid) = g.city_at(pos) else {
            return false;
        };
        let city = &g.cities[&cid];
        if city.owner != pid
            || !g.city_can_strike(city)
            || g.governor_effect(pid, cid, "city_unit_defense") <= 0.0
        {
            return false;
        }
        let (sealed, sides) = super::super::siege_train::ring_state(g, cid);
        if sides.saturating_sub(sealed) < 2 {
            return false;
        }
        // Use the command phase's checks for sight, range and peaceful stacks.
        g.legal_actions_within(pid, ActionFamilies::STRIKES)
            .into_iter()
            .any(|a| match a {
                Action::CityStrike { city, target } if city == cid => {
                    g.unit_ids_at(target).iter().any(|id| {
                        let u = &g.units[id];
                        g.players[u.owner].is_major()
                            && g.is_at_war(pid, u.owner)
                            && g.rules.units[u.kind].class == "military"
                    })
                }
                _ => false,
            })
    }
}

#[cfg(test)]
mod tests;
