//! Stage one paced mobile defender near a besieged original native duel capital.

use super::*;
use crate::ai::advanced::{objective_board::ObjectiveKey, ForceDomain, CITY_MAX_HP};

const NATIVE_RELIEF_MIN_HP: i32 = 80;
const NATIVE_RELIEF_MAX_DISTANCE: i32 = 7;

/// The formation can be out of contact while the city it was sent to defend
/// is under attack. At Qaraqorum t148 its ten-unit Defend force was paced by
/// the rear rank, although a visible Tank was beside the damaged capital.
impl AdvancedAi {
    pub(super) fn native_capital_relief_anchor(
        &self,
        g: &Game,
        pid: usize,
        force: u32,
    ) -> Option<Pos> {
        let general = self.plays_planning_rules();
        if !self.objective_board
            || if general {
                pid != crate::game::MIRRORED_SEAT
                    || g.host_observed.is_empty()
                    || !g.at_war_with_a_major(pid)
            } else {
                g.difficulty != "deity"
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !DangerField::native_duel_city_trade(g, pid)
                    || !g.is_at_war(pid, 1)
            }
        {
            return None;
        }
        let task = self
            .objective_board_state
            .forces
            .iter()
            .find(|task| task.id == force && task.domain == ForceDomain::Land)?;
        let ObjectiveKey::Defend(cid) = task.objective_key else {
            return None;
        };
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || city.original_owner != pid
            || !city.is_capital
            || city.hp <= 0
            || (city.hp >= CITY_MAX_HP && city.wall_hp >= g.city_max_wall_hp(city))
        {
            return None;
        }
        Self::capital_watch_seen(g, pid, city.pos, 2)
            .any(|enemy| {
                let hostile = if general {
                    enemy.owner != pid
                        && g.players[enemy.owner].is_major()
                        && g.is_at_war(pid, enemy.owner)
                } else {
                    enemy.owner == 1
                };
                hostile
                    && enemy.hp > 0
                    && g.host_observed.contains(&enemy.pos)
                    && !g.is_embarked(enemy)
                    && g.rules.units[enemy.kind].is_melee_capable()
            })
            .then_some(city.pos)
    }

    /// A single front-line unit may take a legal covered step towards its
    /// own capital, never into a slot already held for another member. Its
    /// ordinary endpoint stays in place if there is no zero-danger, strictly
    /// closer staging tile. Nothing here licenses an attack.
    pub(super) fn native_capital_relief_step(
        g: &Game,
        field: &mut DangerField,
        uid: u32,
        center: Pos,
        ordinary_end: Pos,
        reserved: &BTreeSet<Pos>,
    ) -> Option<Pos> {
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        let distance = g.wdist(unit.pos, center);
        if !(4..=NATIVE_RELIEF_MAX_DISTANCE).contains(&distance)
            || unit.hp < NATIVE_RELIEF_MIN_HP
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || g.is_embarked(unit)
            || spec.class != "military"
            || spec.siege
            || !spec.is_melee_capable()
            || !matches!(spec.domain.as_deref(), None | Some("land"))
            || g.unit_max_moves(uid) < 3.0
        {
            return None;
        }
        let ordinary_distance = g.wdist(ordinary_end, center);
        g.reachable(uid)
            .into_iter()
            .filter(|tile| g.host_observed.contains(tile) && !reserved.contains(tile))
            .filter_map(|tile| {
                let to_center = g.wdist(tile, center);
                ((2..=3).contains(&to_center)
                    && to_center < ordinary_distance
                    && field.danger(tile, uid) <= NO_DANGER)
                    .then_some((to_center, g.wdist(unit.pos, tile), tile))
            })
            .min()
            .map(|(_, _, tile)| tile)
    }
}

#[cfg(test)]
mod tests;
