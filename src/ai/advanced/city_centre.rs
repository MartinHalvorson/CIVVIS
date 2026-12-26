//! A soldier in one of our City Centers: which units can hold one, which
//! centres an enemy threatens, and the best shot from inside. A blow aimed at
//! a City Center lands on the city (`combat_forecast`: "A garrison cannot be
//! targeted"), and the garrison adds its strength to the city's
//! (`Game::city_strength`).

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::game::{effective_strength, expected_damage};
use std::cmp::Reverse;

/// A city is threatened while a visible land soldier of a civilization at war
/// with us stands this close to its centre.
pub(crate) const CENTRE_THREAT_REACH: i32 = 3;

impl AdvancedAi {
    /// A land soldier of ours that can hold a City Center: military, on land
    /// and not embarked, unlinked, able to fight, and not a Scout.
    pub(super) fn centre_soldier(g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        unit.owner == pid
            && unit.hp > 0
            && spec.class == "military"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && spec.promotion_class != "recon"
            && unit.linked_to.is_none()
            && !g.is_embarked(unit)
            && (spec.is_melee_capable() || spec.has_ranged_attack())
    }

    /// Whether a visible land soldier of a civilization at war with `pid`
    /// stands within [`CENTRE_THREAT_REACH`] of `at`.
    pub(super) fn centre_threatened(&self, g: &Game, pid: usize, at: Pos) -> bool {
        g.wdisk(at, CENTRE_THREAT_REACH).into_iter().any(|tile| {
            g.unit_ids_at(tile).iter().any(|id| {
                g.units.get(id).is_some_and(|enemy| {
                    let spec = &g.rules.units[enemy.kind];
                    enemy.owner != pid
                        && enemy.hp > 0
                        && spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        && g.is_at_war(pid, enemy.owner)
                        && self.battlefront_unit_visible(g, pid, enemy.id)
                })
            })
        })
    }

    /// The best ranged shot `uid` has from where it stands, at a soldier: a
    /// kill first, then one beside the City Center it holds, then the most
    /// damage. `None` for a unit with no legal shot.
    pub(super) fn centre_keeper_shot(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if !spec.has_ranged_attack() || unit.attacks_left <= 0 || unit.moves_left <= 0.0 {
            return None;
        }
        let at = unit.pos;
        let frame = g.player_vision_frame(pid);
        let viewers = g.visibility_viewers(pid);
        let reading =
            |enemy: &crate::game::Unit| effective_strength(g.unit_strength(enemy, true), enemy.hp);
        g.wdisk(at, g.unit_attack_range(uid))
            .into_iter()
            .filter(|tile| g.city_at(*tile).is_none())
            .filter(|tile| g.ranged_order_is_legal(pid, uid, *tile, frame.as_ref(), &viewers))
            .filter_map(|tile| {
                let defender = g
                    .unit_ids_at(tile)
                    .iter()
                    .filter_map(|id| g.units.get(id))
                    .filter(|enemy| {
                        let spec = &g.rules.units[enemy.kind];
                        enemy.owner != pid
                            && g.is_at_war(pid, enemy.owner)
                            && spec.class == "military"
                            && spec.domain.as_deref() != Some("air")
                    })
                    .max_by(|a, b| reading(a).chip_cmp(&reading(b)))?;
                let (att, def) = g.ranged_strike_strengths(uid, defender.id, tile)?;
                let damage = expected_damage(att, def);
                let kills = damage >= f64::from(defender.hp);
                let beside = g.wdist(tile, at) <= 1;
                Some((
                    (kills, beside, (damage * 100.0) as i64, Reverse(tile)),
                    tile,
                ))
            })
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, tile)| tile)
    }
}
