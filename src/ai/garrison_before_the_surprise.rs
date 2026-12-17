//! `garrison-before-the-surprise`: when a stronger major's soldiers stand near
//! one of our cities that holds no soldier, the nearest idle soldier walks
//! home and garrisons it, before it explores, patrols or collects villages.
//!
//! ## Why
//!
//! Live Lv 7 on Standard speed, Gran Colombia, 2026-11-04T015124Z: eliminated
//! at turn 18. Vietnam (4.6x our power) declared at turn 17 and took Bogotá
//! at turn 18. The threat was read three turns out; the turn-15 journal says
//! "unlock Ancient Walls for the capital; Vietnam fields 4.6x our power and
//! its soldiers stood within 8 tiles". But the answer was Masonry research,
//! and the empire's only Warrior was exploring ten tiles away. The capital
//! held no garrison (defence 13), and the first Slinger completed on the turn
//! of the declaration. The Standard field's early eliminations all have that
//! shape: 3 of the first 8 Gran Colombia seats died at turns 18, 37 and 132,
//! each to a neighbour that declared while our soldiers stood elsewhere.
//!
//! Movement does not scale with game speed and production does, so at
//! Standard a neighbour's starting army reaches us in half the economy time
//! it takes at Online. A Wall is a twenty-turn answer and a walk home is a
//! three-turn one.
//!
//! ## What the gene does
//!
//! Each turn the seat lists its cities that a met major's land soldier stands
//! within [`GARRISON_CALL_TILES`] of, as the seat sees that soldier this turn,
//! where the major fields at least [`GARRISON_CALL_RATIO`] times our military
//! power. Each such city that holds no soldier of ours is matched, nearest
//! first, to the nearest of our idle land soldiers within
//! [`GARRISON_CALL_RANGE`] tiles. Recon units, embarked units, Settler
//! escorts, and a soldier that is already some city's only garrison are not
//! drafted. A drafted soldier walks to the city ahead of every other
//! peacetime task, and once there it holds while the call stands.
//!
//! A hostile-looking native frontage can also call a garrison without an
//! empire-wide power disadvantage. In the T9 Khmer duel at t102, two advanced
//! infantry stood three tiles from unwalled Popayán while an adjacent Man at
//! Arms walked away. Compare the visible column to the city and its nearest
//! soldiers. This requires the native rival attitude, not inferred intent on
//! an engine board. Off, nothing here runs and the controller is unchanged.
use super::BasicAi;
use crate::game::{Game, Unit};
use std::collections::{BTreeMap, BTreeSet};

const FRONTAGE_CITY_MARGIN: f64 = 7.0;
const FRONTAGE_FRIENDLY_MARGIN: f64 = 5.0;

/// The civilization whose ability is Four Faces of Peace
/// (`four-faces-bars-the-surprise`).
pub(crate) const FOUR_FACES_CIVILIZATION: &str = "Canada";

impl BasicAi {
    /// A land soldier that can fight and is not recon.
    fn garrison_call_soldier(g: &Game, unit: &Unit) -> bool {
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            && spec.promotion_class != "recon"
            && (spec.is_melee_capable() || spec.has_ranged_attack())
            && !g.is_embarked(unit)
    }

    /// `four-faces-bars-the-surprise`: whether `rival` cannot open a war on
    /// `pid` by surprise. The gene is on, both are majors at peace, one of
    /// the two plays Canada (Four Faces of Peace: it declares no Surprise
    /// War and none is declared on it), and neither has an active
    /// denouncement of the other, the state every casus belli needs. See
    /// `advanced/four_faces_bars_the_surprise.rs`.
    pub(crate) fn four_faces_bars_surprise_from(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let four_faces = |seat: usize| {
            g.uses_civ6_content(seat) && g.players[seat].civ == FOUR_FACES_CIVILIZATION
        };
        let major = |seat: usize| {
            g.players.get(seat).is_some_and(|player| {
                player.alive && !player.is_minor && !player.is_barbarian && !player.is_free_city
            })
        };
        let denounces = |from: usize, to: usize| {
            g.players[from]
                .denounced_until
                .get(&to)
                .is_some_and(|until| *until > g.turn)
        };
        self.four_faces_bars_the_surprise
            && pid != rival
            && major(pid)
            && major(rival)
            && (four_faces(pid) || four_faces(rival))
            && !g.is_at_war(pid, rival)
            && !denounces(rival, pid)
            && !denounces(pid, rival)
    }

    /// Same ready-to-fight baseline for both sides, avoiding different
    /// terrain buffs and transient attack previews on opposing tiles.
    fn frontage_strength(g: &Game, u: &Unit) -> f64 {
        let spec = &g.rules.units[u.kind];
        spec.strength.max(spec.ranged_strength)
    }

    fn native_frontage_soldiers<'a>(&self, g: &'a Game, pid: usize) -> Vec<&'a Unit> {
        let suspects: BTreeSet<_> = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && !p.is_minor
                    && !p.is_barbarian
                    && !p.is_free_city
                    && g.has_met(pid, p.id)
                    && !g.is_at_war(pid, p.id)
                    && !g.are_friends(pid, p.id)
                    && g.alliance_with(pid, p.id).is_none()
                    && !self.four_faces_bars_surprise_from(g, pid, p.id)
                    && matches!(
                        p.observed_diplomatic_state.get(&pid).map(String::as_str),
                        Some("UNFRIENDLY" | "DENOUNCED")
                    )
            })
            .map(|p| p.id)
            .collect();
        if suspects.is_empty() {
            return Vec::new();
        }
        let visible = g.player_vision_frame(pid);
        g.units
            .values()
            .filter(|unit| {
                suspects.contains(&unit.owner)
                    && Self::garrison_call_soldier(g, unit)
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
            })
            .collect()
    }

    fn native_frontage_warning(
        g: &Game,
        pid: usize,
        cid: u32,
        soldiers: &[&Unit],
        radius: i32,
    ) -> Option<usize> {
        let city = &g.cities[&cid];
        if soldiers.is_empty() || g.city_max_wall_hp(city) > 0 {
            return None;
        }
        let at = city.pos;
        let defense = g.city_strength(cid);
        let mut columns = BTreeMap::new();
        for u in soldiers {
            let strength = Self::frontage_strength(g, u);
            if g.wdist(u.pos, at) > radius || strength < defense + FRONTAGE_CITY_MARGIN {
                continue;
            }
            let (count, taker, max) = columns.entry(u.owner).or_insert((0, false, 0.0_f64));
            *count += 1;
            *taker |= g.rules.units[u.kind].is_melee_capable();
            *max = max.max(strength);
        }
        if !columns
            .values()
            .any(|(count, taker, _)| *count >= 2 && *taker)
        {
            return None;
        }
        let neighbor_tiles = g.map.neighbors(at);
        let nearest_strength = std::iter::once(at)
            .chain(neighbor_tiles.iter().copied())
            .flat_map(|pos| g.unit_ids_at(pos).iter())
            .filter_map(|uid| g.units.get(uid))
            .filter(|u| u.owner == pid && Self::garrison_call_soldier(g, u))
            .map(|u| Self::frontage_strength(g, u))
            .fold(0.0, f64::max);
        columns
            .into_iter()
            .filter(|(_, (count, taker, max))| {
                *count >= 2 && *taker && *max > nearest_strength + FRONTAGE_FRIENDLY_MARGIN
            })
            .max_by(|(left, (_, _, a)), (right, (_, _, b))| a.total_cmp(b).then(right.cmp(left)))
            .map(|(rival, _)| rival)
    }

    /// The same visible native column used for garrison orders, with the
    /// caller's lead distance for preparing walls rather than walking home.
    pub(crate) fn native_wall_frontage(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        radius: i32,
    ) -> Option<usize> {
        Self::native_frontage_warning(g, pid, cid, &self.native_frontage_soldiers(g, pid), radius)
    }
}

#[cfg(test)]
mod tests;
