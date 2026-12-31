//! `religious-veto-defence-2`: active home Inquisitor interception, universal
//! last-source protection, and cross-lane counterweight defense.
//!
//! Version 1 (`religious-veto-defence`, shipped in `DEPLOYMENT_GENOME` at
//! +0.93 pp pooled Diff) directed Inquisitors to cities with `>= 0.3` heresy
//! and scaled defensive spreaders by rival religious-victory stakes, but three
//! gaps left empires exposed to Apostle/Missionary waves:
//! 1. **Frozen idle Inquisitors**: `inquisitor_veto_step` returned
//!    `Some(false)` both when guarding a threatened sole purchase source AND
//!    when no city currently held `>= 0.3` heresy; `units.rs` treated every
//!    `Some(false)` as `inquisitor_holding = true` and returned early, leaving
//!    idle Inquisitors (+35 Home Territory CS = 110 Theological CS) standing
//!    still while enemy Missionaries converted neighboring cities.
//! 2. **Domination/Adaptive-only source guard**: `inquisitor_purchase_source_guard`
//!    and `rally_the_last_source_missionary` skipped Science, Culture, and
//!    Diplomacy lanes, letting their last Holy Site flip and cutting off all
//!    replacement Inquisitors.
//! 3. **Domination/Diplomacy-only counterweight**: `counterweight_lane` and
//!    `counterweight_faithless` excluded Science, Culture, and Adaptive seats
//!    whose cities had no faith of their own, leaving banked Faith unspent as
//!    a rival faith took their veto majority.
//!
//! Under version 2 (a strict superset of version 1):
//! 1. **Active home Inquisitor patrol & interception**: an idle healthy
//!    Inquisitor not guarding a threatened sole purchase source walks to
//!    intercept enemy Missionaries/Apostles inside or within five tiles of our
//!    cities (engaging enemy Apostles only when fighting on friendly ground or
//!    when wounded) and launches a winnable theological attack upon reaching
//!    adjacency — removing spreaders for zero charges and blasting -250 enemy
//!    pressure in radius 10.
//! 2. **Universal last-source protection**: opens
//!    `inquisitor_purchase_source_guard` and `rally_the_last_source_missionary`
//!    to every victory lane.
//! 3. **Cross-lane counterweight defense**: opens `counterweight_lane` and
//!    `counterweight_faithless` to Science, Culture, Diplomacy, and Adaptive
//!    seats once a rival faith engages our veto (`stake >= 0.5`).
//!
//! Off: exact no-op.

use super::*;

/// Maximum distance from any of our cities within which an idle Inquisitor
/// actively intercepts approaching rival spreaders.
const INQUISITOR_INTERCEPT_RADIUS: i32 = 5;

/// Minimum HP for an idle Inquisitor to leave its tile and hunt intruders.
const INQUISITOR_INTERCEPT_MIN_HP: i32 = 50;

impl AdvancedAi {
    /// Whether either version of `religious-veto-defence` is active.
    #[inline]
    pub(crate) fn religious_veto_defence_on(&self) -> bool {
        self.religious_veto_defence || self.religious_veto_defence_2
    }

    /// The same lanes use the veto for purchases and for each later charge.
    pub(super) fn veto_counterweight_enabled(&self, g: &Game) -> bool {
        self.religious_veto_defence_2
            && g.victory_conditions.religious
            && self.active_victory_target(g) != Some(VictoryTarget::Religion)
    }

    pub(super) fn religious_veto_v2_counterweight_lane(&self, g: &Game, pid: usize) -> bool {
        self.veto_counterweight_enabled(g) && self.religious_veto_engaged(g, pid).is_some()
    }

    /// World Rankings counts unnamed converts too. The veto scores the
    /// defending seat separately and the founder need not convert itself.
    /// Remove each from the numerator only if it follows this faith.
    pub(super) fn public_conversions_elsewhere(
        &self,
        g: &Game,
        pid: usize,
        founder: usize,
        faith: &str,
    ) -> Option<(usize, usize)> {
        if !self.religious_veto_defence_2 || !g.victory_conditions.religious || founder == pid {
            return None;
        }
        let (converted, living) = g.religious_conversion_from_host(founder)?;
        let others = living.checked_sub(2)?;
        let excluded = usize::from(g.civ_follows_religion(pid, faith))
            + usize::from(g.civ_follows_religion(founder, faith));
        Some((converted.saturating_sub(excluded).min(others), others))
    }

    /// Active home patrol and interception for an idle Inquisitor under
    /// `religious-veto-defence-2`. Returns `true` when the Inquisitor moved or
    /// struck a hostile spreader. Exact no-op while the gene is off.
    pub(super) fn inquisitor_home_intercept_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> bool {
        if !self.religious_veto_defence_2 || !g.victory_conditions.religious {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.kind != "inquisitor"
            || unit.hp < INQUISITOR_INTERCEPT_MIN_HP
            || unit.moves_left <= 0.0
        {
            return false;
        }
        let Some(religion) = unit
            .religion
            .clone()
            .or_else(|| g.players[pid].religion.clone())
        else {
            return false;
        };
        // Never pull the assigned guard off a threatened sole purchase source.
        if self
            .inquisitor_purchase_source_guard(g, pid, uid, &religion)
            .is_some()
        {
            return false;
        }
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if homes.is_empty() {
            return false;
        }
        let here = unit.pos;
        let in_our_territory = |pos: Pos| -> bool {
            g.map.get(pos).is_some_and(|tile| {
                tile.owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
            })
        };
        let target = g
            .units
            .values()
            .filter(|other| {
                if other.owner == pid
                    || g.rules.units[other.kind].class != "religious"
                    || other.religion.as_deref() == Some(religion.as_str())
                {
                    return false;
                }
                let inside = in_our_territory(other.pos);
                let near_city = homes
                    .iter()
                    .any(|home| g.wdist(*home, other.pos) <= INQUISITOR_INTERCEPT_RADIUS);
                if !inside && !near_city {
                    return false;
                }
                // Against Apostles (110 base CS), only engage when our
                // Inquisitor can fight from friendly territory (+35 home CS =
                // 110 CS) or when the Apostle is already wounded.
                if other.kind == "apostle" && other.hp > 60 {
                    let friendly_adj = inside
                        || g.nbrs(other.pos).into_iter().any(|n| {
                            in_our_territory(n)
                                && g.map
                                    .get(n)
                                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                        });
                    if !friendly_adj {
                        return false;
                    }
                }
                true
            })
            .min_by_key(|other| {
                (
                    !in_our_territory(other.pos),
                    g.wdist(here, other.pos),
                    other.hp,
                    other.id,
                )
            })
            .map(|other| other.pos);
        let Some(target_pos) = target else {
            return false;
        };
        let moved = self.religious_step_toward_range(g, pid, uid, target_pos, 1);
        // If we stepped adjacent with moves left, immediately resolve a
        // winnable theological strike so the spreader cannot slip away or
        // spread on its turn.
        let now_adjacent = g
            .units
            .get(&uid)
            .is_some_and(|u| u.moves_left > 0.0 && g.wdist(u.pos, target_pos) == 1);
        if now_adjacent {
            let tf_on = self.theology_fights_only_to_win || self.plays_planning_rules();
            let can_win = !tf_on || self.theology_fight_is_winnable(g, uid, target_pos);
            if can_win
                && g.apply(
                    pid,
                    &Action::TheologicalAttack {
                        unit: uid,
                        target: target_pos,
                    },
                )
                .is_ok()
            {
                return true;
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests;
