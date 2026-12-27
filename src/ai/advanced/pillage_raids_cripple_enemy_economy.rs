//! `pillage-raids-cripple-enemy-economy`: during active major wars, let
//! healthy land military units standing on high-value pillageable enemy
//! districts (Spaceport, Campus, Industrial Zone, Theater Square, Commercial
//! Hub, Holy Site, Aerodrome, Harbor) or strategic/luxury/yield improvements
//! execute `Action::Pillage` ahead of routine movement, prioritizing Light
//! Cavalry with `depredation` (1-move pillage) and enemy Spaceports.
//!
//! Why:
//! - `battle_planner.rs` only executes `Action::Pillage` for `healing_pillage`
//!   (Farms/Pastures when wounded), leaving unpillaged enemy Spaceports,
//!   Campuses, Industrial Zones, and Strategic Mines intact as our units walk
//!   past them.
//! - Pillaging a Spaceport or Campus directly delays rival Science launches
//!   (empirically worth +19 wins / 288 maps per 10-turn delay) while injecting
//!   instant Science, Culture, Gold, and Faith into our own empire.
//!
//! Opt-in (`pillage_raids_cripple_enemy_economy = false`), gated on
//! `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Score how valuable it is to pillage the tile `pos` right now. Returns
    /// `0.0` if the tile is not worth spending movement on.
    pub(super) fn tactical_pillage_tile_value(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        has_depredation: bool,
    ) -> f64 {
        if !g.pillageable_at(pid, pos) {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        let Some(owner_cid) = tile.owner_city else {
            return 0.0;
        };
        let Some(enemy_city) = g.cities.get(&owner_cid) else {
            return 0.0;
        };
        if enemy_city.owner == pid || !g.is_at_war(pid, enemy_city.owner) {
            return 0.0;
        }

        // If the enemy city is nearly dead and unwalled (about to fall to us
        // this turn), spare non-Spaceport infrastructure we're about to inherit.
        let city_about_to_fall = enemy_city.hp <= 75 && enemy_city.wall_hp <= 0;

        if let Some(dist) = tile.district {
            let fam = g.district_family(dist);
            let is_spaceport = fam == "spaceport";
            if city_about_to_fall && !is_spaceport {
                return 0.0;
            }
            return match fam.as_str() {
                // Always cripple rival Spaceports first!
                "spaceport" => 350.0,
                "campus" => 170.0,
                "industrial_zone" => 155.0,
                "theater_square" => 140.0,
                "commercial_hub" | "harbor" => 130.0,
                "holy_site" => 115.0,
                "aerodrome" | "encampment" => 110.0,
                _ => 75.0,
            };
        }

        if city_about_to_fall {
            return 0.0;
        }

        if let Some(imp) = tile.improvement {
            let spec = &g.rules.improvements[imp];
            let strategic_res = tile.resource.is_some_and(|r| {
                g.rules
                    .resources
                    .get(r)
                    .is_some_and(|rs| rs.class == "strategic")
            });
            let luxury_res = tile.resource.is_some_and(|r| {
                g.rules
                    .resources
                    .get(r)
                    .is_some_and(|rs| rs.class == "luxury")
            });
            if strategic_res {
                return 145.0;
            }
            if luxury_res {
                return 115.0;
            }
            match spec.plunder_type.as_deref() {
                Some("science" | "culture") => 135.0,
                Some("gold" | "faith") => {
                    if has_depredation {
                        95.0
                    } else {
                        65.0
                    }
                }
                _ => 0.0,
            }
        } else {
            0.0
        }
    }

    /// Execute high-value land pillages ahead of `advanced_units` so raiders
    /// (especially `depredation` Light Cavalry) harvest instant Science/Culture/
    /// Gold/Faith and cripple rival Spaceports & districts before moving on.
    pub(super) fn pillage_high_value_enemy_tiles(
        &self,
        g: &mut Game,
        pid: usize,
        _plan: &StrategicPlan,
    ) {
        if !self.pillage_raids_cripple_enemy_economy
            || !self.plays_planning_rules()
            || !g.at_war_with_a_major(pid)
        {
            return;
        }

        let depredation = crate::name!("depredation");
        let units = g.player_unit_ids(pid);

        for uid in units {
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            if unit.acted || unit.linked_to.is_some() || unit.hp < 50 {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || matches!(spec.domain.as_deref(), Some("sea" | "air")) {
                continue;
            }
            let has_depredation = unit.promotions.contains(&depredation);
            let min_moves = if has_depredation { 1.0 } else { 3.0 };
            if unit.moves_left < min_moves {
                continue;
            }
            let value = self.tactical_pillage_tile_value(g, pid, unit.pos, has_depredation);
            // Non-depredation units spend 3 movement: require high payoff
            // (Spaceport, district, or strategic/science/culture improvement).
            let threshold = if has_depredation { 65.0 } else { 110.0 };
            if value >= threshold {
                let _ = g.apply(pid, &Action::Pillage { unit: uid });
            }
        }
    }
}

#[cfg(test)]
mod tests;
