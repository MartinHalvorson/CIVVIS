//! `killer-blow-defenders-target-capturers-and-rams` (opt-in): sharpens
//! defensive strike targeting (`wall_threat_scale`) against the three city-taking
//! threats that `siege-at-the-walls-dies-first` misses until it is too late:
//!
//! 1. **Enemy Battering Rams & Siege Towers** (`support` class) within 2 hexes
//!    of any walled city of ours — stripping siege support neutralizes melee
//!    wall damage for multiple turns.
//! 2. **Enemy land melee/cavalry/GDR capturers** within 2 hexes of any city of
//!    ours whose walls are already damaged (`wall_hp < max_wall_hp`) or whose
//!    HP is wounded (`hp < CITY_MAX_HP`), rather than waiting until walls fall
//!    completely to 0 HP.
//! 3. **Enemy naval melee capturers** (Caravels, Ironclads, Destroyers) within
//!    2 hexes of any coastal city of ours.
//!
//! Because `wall_threat_scale` feeds City Center strikes, Encampment strikes,
//! `battle_planner` kill planning, and the per-unit combat ladder simultaneously,
//! this single clean scale lift prioritizes killing city-capturers across every
//! defender without any extra combat search cost.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `killer-blow-defenders-target-capturers-and-rams:`.

use super::*;

impl AdvancedAi {
    /// Additional `wall_threat_scale` floor for enemy city-capturers (land or
    /// naval melee) threatening a damaged/coastal city and for Battering Rams /
    /// Siege Towers approaching walled cities. Zero when off or frozen.
    pub(super) fn capturer_and_ram_wall_scale(&self, g: &Game, pid: usize, enemy: u32) -> f64 {
        if !self.killer_blow_defenders_target_capturers_and_rams || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(unit) = g.units.get(&enemy) else {
            return 0.0;
        };
        if unit.owner == pid
            || !g.is_at_war(pid, unit.owner)
            || g.players[unit.owner].is_barbarian
            || g.players[unit.owner].is_free_city
        {
            return 0.0;
        }
        let spec = &g.rules.units[unit.kind];

        // 1. Enemy Battering Ram or Siege Tower approaching our walled cities.
        if matches!(unit.kind.as_str(), "battering_ram" | "siege_tower") {
            let threatens_walls = g.player_city_ids(pid).into_iter().any(|cid| {
                let city = &g.cities[&cid];
                city.wall_hp > 0 && g.wdist(city.pos, unit.pos) <= 2
            });
            return if threatens_walls { 1.35 } else { 0.0 };
        }

        if spec.class != "military" || spec.domain.as_deref() == Some("air") {
            return 0.0;
        }
        if !spec.is_melee_capable() || spec.has_ranged_attack() {
            return 0.0;
        }

        let is_naval_melee = spec.domain.as_deref() == Some("sea");
        if !is_naval_melee && g.is_embarked(unit) {
            return 0.0;
        }

        let mut best_scale = 0.0_f64;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let dist = g.wdist(city.pos, unit.pos);
            if dist > 2 {
                continue;
            }
            if is_naval_melee {
                let coastal = g.map.neighbors(city.pos).into_iter().any(|n| {
                    g.map
                        .get(n)
                        .is_some_and(|t| matches!(t.terrain.as_str(), "coast" | "ocean"))
                });
                if !coastal {
                    continue;
                }
                let max_wall = g.city_max_wall_hp(city);
                let urgent = city.wall_hp <= 0 || city.hp < CITY_MAX_HP || city.wall_hp < max_wall;
                let s = if dist == 1 && urgent {
                    1.6
                } else if dist == 1 || urgent {
                    1.15
                } else {
                    0.75
                };
                best_scale = best_scale.max(s);
            } else {
                let max_wall = g.city_max_wall_hp(city);
                let walls_damaged = max_wall > 0 && city.wall_hp < max_wall;
                let walls_down = city.wall_hp <= 0;
                let city_wounded = city.hp < CITY_MAX_HP;
                if !(walls_down || walls_damaged || city_wounded) {
                    continue;
                }
                let can_close = dist == 1 || g.unit_max_moves(enemy) >= 3.0;
                if !can_close {
                    continue;
                }
                let s = if (walls_down || city.hp <= 140) && dist == 1 {
                    1.8
                } else if walls_down || city_wounded {
                    1.35
                } else {
                    1.05
                };
                best_scale = best_scale.max(s);
            }
        }
        best_scale
    }
}

#[cfg(test)]
mod tests;
