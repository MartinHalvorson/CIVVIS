//! A native duel's original capital must screen a visible siege pair even
//! before it has lost any health. Uruk t152 had 200 health and 100 walls,
//! a Tank adjacent and Artillery at range. The board gave damaged Lagash
//! eight defenders and Uruk none. The next enemy turn stripped Uruk's walls
//! and more than a quarter of its health; the capital then fell.

use super::super::battle_planner::DangerField;
use super::*;
use crate::setup::MapScript;

const CONTACT: i32 = 1;
const SHOT_RADIUS: i32 = 3;
const MIN_HP: i32 = 60;
const CAPTURE_STRENGTH_EDGE: f64 = 15.0;
const SIEGE_STRENGTH_EDGE: f64 = 12.0;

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
        let duel_profile = g.difficulty == "deity"
            && g.map_script == MapScript::Pangaea
            && DangerField::native_duel_city_trade(g, pid);
        if !self.capital_defense_holds
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!self.plays_planning_rules() && !duel_profile)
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
        let mut by_owner: std::collections::BTreeMap<usize, (bool, bool)> =
            std::collections::BTreeMap::new();
        for pos in g.wdisk(city.pos, SHOT_RADIUS) {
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
                    || unit.hp < MIN_HP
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
                let entry = by_owner.entry(unit.owner).or_insert((false, false));
                if distance == CONTACT && spec.is_melee_capable() {
                    let river = g.battle_crosses_river(pos, city.pos)
                        && g.promotion_effect(unit, crate::name!("amphibious")) <= 0.0;
                    let edge = CAPTURE_STRENGTH_EDGE + if river { 5.0 } else { 0.0 };
                    if effective_strength(melee, unit.hp) >= defense + edge {
                        entry.0 = true;
                    }
                } else if spec.promotion_class == "siege"
                    && spec.bombard_strength > 0.0
                    && distance <= g.unit_attack_range(uid)
                    && g.unit_has_line_of_sight(uid, city.pos)
                    && effective_strength(ranged, unit.hp) >= defense + SIEGE_STRENGTH_EDGE
                {
                    entry.1 = true;
                }
                if entry.0 && entry.1 {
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
