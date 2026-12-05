//! Screen the original native duel capital before a revealed robot column hits it.

use super::*;

const APPROACH: i32 = 4;
const CONTACT: i32 = 2;

impl AdvancedAi {
    /// Qaraqorum had one robot adjacent and a second four tiles away at
    /// t205, then two adjacent at t207. Its intact 400 defenses still gave
    /// other cities the field army. Four robots finally hit at t212 and
    /// took the only city which could end the duel on the following turn.
    pub(super) fn native_duel_robot_pressure(
        &self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
    ) -> Option<u32> {
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.map_script != crate::setup::MapScript::Pangaea
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
        {
            return None;
        }
        let capital = g
            .player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].is_capital && g.cities[cid].original_owner == pid)?;
        let city = &g.cities[&capital];
        let strength = *g.observed_city_strength.get(&capital)?;
        if !strength.is_finite() || strength <= 0.0 {
            return None;
        }
        let mut near = false;
        let mut count = 0;
        for unit in g.units.values().filter(|unit| {
            unit.kind == "giant_death_robot"
                && unit.owner != pid
                && g.players[unit.owner].alive
                && !g.players[unit.owner].is_minor
                && !g.players[unit.owner].is_barbarian
                && !g.players[unit.owner].is_free_city
                && g.is_at_war(pid, unit.owner)
        }) {
            let distance = g.wdist_capped(unit.pos, city.pos, APPROACH);
            if distance > APPROACH
                || unit.hp < 60
                || g.is_embarked(unit)
                || g.unit_strength(unit, false) + 5.0 < strength
                || !g.host_observed.contains(&unit.pos)
                || !g.unit_visible_to(unit.id, pid)
                || !self.observed(g, pid, visible, unit)
                || !g
                    .dry_road_steps(unit.id, city.pos, 1, APPROACH as usize)
                    .contains_key(&unit.pos)
            {
                continue;
            }
            count += 1;
            near |= distance <= CONTACT;
            if count >= 2 && near {
                return Some(capital);
            }
        }
        None
    }

    pub(super) fn native_duel_robot_screen_first(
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
        crate::think!(self.journal(), Military, Decision,
            "{} screens the original capital before the robot column strikes", row.label;
            "two visible robots can reach the city over land, including one already within {CONTACT} tiles; losing this city ends the duel");
        rows.insert(0, row);
    }
}

#[cfg(test)]
#[path = "native_duel_robot_pressure_tests.rs"]
mod tests;
