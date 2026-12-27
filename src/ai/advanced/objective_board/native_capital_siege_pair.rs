//! A native duel's original capital must screen a visible siege pair even
//! before it has lost any health. Uruk t152 had 200 health and 100 walls,
//! a Tank adjacent and Artillery at range. The board gave damaged Lagash
//! eight defenders and Uruk none. The next enemy turn stripped Uruk's walls
//! and more than a quarter of its health; the capital then fell.

use super::super::battle_planner::DangerField;
use super::*;
use crate::setup::MapScript;

const CONTACT: i32 = 1;
#[allow(non_snake_case)]
#[inline(always)]
fn SHOT_RADIUS() -> i32 { crate::ai::knobs::i(1599, 3) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_HP() -> i32 { crate::ai::knobs::i(1029, 60) }
#[allow(non_snake_case)]
#[inline(always)]
fn CAPTURE_STRENGTH_EDGE() -> f64 { crate::ai::knobs::f(271, 15.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn SIEGE_STRENGTH_EDGE() -> f64 { crate::ai::knobs::f(1611, 12.0) }

impl AdvancedAi {
    /// A healthy, stronger melee unit and a stronger siege gun are visible
    /// and already in reach of the one capital whose fall ends a native
    /// Deity duel. Do not price hypothetical attackers through the fog.
    pub(super) fn native_capital_siege_pair(
        &self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
    ) -> Option<u32> {
        if !self.capital_defense_holds
            || g.difficulty != "deity"
            || g.map_script != MapScript::Pangaea
            || !DangerField::native_duel_city_trade(g, pid)
        {
            return None;
        }
        let capital = g
            .player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].is_capital && g.cities[cid].original_owner == pid)?;
        let city = &g.cities[&capital];
        let defense = *g.observed_city_strength.get(&capital)?;
        if !defense.is_finite() || defense <= 0.0 {
            return None;
        }
        let mut taker_owner = None;
        let mut gun_owner = None;
        for pos in g.wdisk(city.pos, SHOT_RADIUS()) {
            if pos == city.pos
                || !g.host_observed.contains(&pos)
                || !g.map.get(pos).is_some_and(|tile| {
                    !g.rules.is_unknown(tile)
                        && !g.rules.is_water(tile)
                        && g.rules.is_passable(tile)
                })
            {
                continue;
            }
            let distance = g.wdist(city.pos, pos);
            for &uid in g.unit_ids_at(pos) {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let owner = &g.players[unit.owner];
                if unit.owner == pid
                    || !owner.alive
                    || !owner.is_major()
                    || !g.is_at_war(pid, unit.owner)
                    || unit.hp < MIN_HP()
                    || spec.class != "military"
                    || !matches!(spec.domain.as_deref(), None | Some("land"))
                    || g.is_embarked(unit)
                    || !g.unit_visible_to(uid, pid)
                    || !self.observed(g, pid, visible, unit)
                {
                    continue;
                }
                let Some((melee, ranged)) = g.city_pair_bases(uid, capital) else {
                    continue;
                };
                if distance == CONTACT && spec.is_melee_capable() {
                    let river = g.battle_crosses_river(pos, city.pos)
                        && g.promotion_effect(unit, crate::name!("amphibious")) <= 0.0;
                    let edge = CAPTURE_STRENGTH_EDGE() + if river { 5.0 } else { 0.0 };
                    if effective_strength(melee, unit.hp) >= defense + edge {
                        taker_owner = Some(unit.owner);
                    }
                } else if spec.promotion_class == "siege"
                    && spec.bombard_strength > 0.0
                    && distance <= g.unit_attack_range(uid)
                    && g.unit_has_line_of_sight(uid, city.pos)
                    && effective_strength(ranged, unit.hp) >= defense + SIEGE_STRENGTH_EDGE()
                {
                    gun_owner = Some(unit.owner);
                }
                if taker_owner.is_some() && taker_owner == gun_owner {
                    return Some(capital);
                }
            }
        }
        None
    }

    /// Do not let the general order of defenses move this city's screen
    /// after another city. Keep all the other rows in their ranked order.
    pub(super) fn native_siege_pair_screen_first(
        &self,
        capital: Option<u32>,
        rows: &mut Vec<Objective>,
    ) {
        let Some(capital) = capital else { return };
        let Some(index) = rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Defend(capital))
        else {
            return;
        };
        if index == 0 {
            return;
        }
        let row = rows.remove(index);
        think!(self.journal(), Military, Decision,
            "{} screens the original capital against a siege pair", row.label;
            "a visible stronger siege gun and adjacent land captor can both reach the original capital; losing it ends the duel");
        rows.insert(0, row);
    }
}

#[cfg(test)]
#[path = "native_capital_siege_pair_tests.rs"]
mod tests;
