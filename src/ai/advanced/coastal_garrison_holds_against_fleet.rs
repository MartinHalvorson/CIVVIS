//! `coastal-garrison-holds-against-fleet`: hold a city's melee land garrison
//! inside the city center whenever visible hostile warships or heavy siege
//! forces threaten to break walls and capture it, generalized across all map
//! scripts, speeds, player counts, victory modes, and cities.
//!
//! **Why (Series 3 Game 2 live evidence + `coastal_capital_garrison.rs`).**
//! - In Series 3 films, 11 of 39 lost cities fell with enemy warships within
//!   3 tiles (in Game 2 t161-170, Sweden's Frigates and Ironclads broke Rome,
//!   Antium, and Cumae), and 13 had no healthy defender inside/beside the city.
//! - In Civ VI, a melee garrison inside a city raises the city's Combat
//!   Strength to match the garrison (often +10 to +20 CS), cutting naval
//!   bombardment damage dramatically. When that garrison steps out of the city
//!   center on our turn, city defense collapses immediately.
//! - The existing `hold_native_capital_battery_garrison` (`coastal_capital_garrison.rs`)
//!   is restricted to 2-player Deity Online Pangaea Domination+Score capitals
//!   only, so it never protects coastal cities or capitals in standard 6-player
//!   or multi-victory games.
//!
//! **What the gene does.**
//! - In `units.rs` (right alongside `hold_native_capital_battery_garrison`),
//!   inspects every city owned by `pid` that holds a melee-capable non-ranged,
//!   non-recon land garrison. (Ranged garrisons such as Crossbowmen or Field
//!   Cannons are never frozen so they remain free to shoot approaching ships.)
//! - Using strictly visible hostile units (`g.unit_visible_to(unit.id, pid)`),
//!   holds the garrison in the city center when:
//!   - Enemy fleet assault: `>= 2` hostile naval ranged warships in range, OR
//!     `>= 2` hostile naval melee capturers within 3 tiles, OR `>= 1` naval
//!     ranged warship in range with a naval/land capturer in strike reach; OR
//!   - Heavy siege / breached walls: `>= 2` hostile land ranged/siege units
//!     with an adjacent/2-tile capturer, OR `wall_hp == 0` with any visible
//!     capturer within strike reach.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Unit IDs of melee land garrisons held inside threatened coastal or
    /// besieged cities for this turn's unit pass. Empty when the gene is off.
    pub(super) fn coastal_fleet_garrisons(&self, g: &Game, pid: usize) -> Vec<u32> {
        if !self.coastal_garrison_holds_against_fleet || self.base.minor || self.base.barb {
            return Vec::new();
        }
        let mut held = Vec::new();
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid {
                continue;
            }
            let Some(guard) = g.units.values().find(|unit| {
                if unit.owner != pid
                    || unit.pos != city.pos
                    || unit.hp <= 0
                    || !Self::step_out_soldier(g, pid, unit.id)
                {
                    return false;
                }
                let spec = &g.rules.units[unit.kind];
                spec.is_melee_capable()
                    && !spec.has_ranged_attack()
                    && spec.promotion_class != "recon"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && !g.is_embarked(unit)
            }) else {
                continue;
            };

            let mut naval_batteries = 0usize;
            let mut naval_takers = 0usize;
            let mut land_batteries = 0usize;
            let mut land_takers = 0usize;
            for unit in g.units.values() {
                if unit.owner == pid
                    || unit.hp <= 0
                    || !g.is_at_war(pid, unit.owner)
                    || !g.unit_visible_to(unit.id, pid)
                {
                    continue;
                }
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military" {
                    continue;
                }
                let max_check = 3.max(spec.range);
                let dist = g.wdist_capped(unit.pos, city.pos, max_check);
                if dist > max_check {
                    continue;
                }
                match spec.domain.as_deref() {
                    Some("sea") => {
                        if spec.has_ranged_attack() && dist <= spec.range.max(3) {
                            naval_batteries += 1;
                        } else if spec.is_melee_capable() && dist <= 3 {
                            naval_takers += 1;
                        }
                    }
                    Some("air") => {}
                    _ => {
                        if (spec.promotion_class == "siege" || spec.has_ranged_attack())
                            && dist <= spec.range.max(2)
                        {
                            land_batteries += 1;
                        }
                        if spec.is_melee_capable()
                            && spec.promotion_class != "recon"
                            && !g.is_embarked(unit)
                            && dist <= 2
                        {
                            land_takers += 1;
                        }
                    }
                }
            }

            let naval_blitz = naval_batteries >= 2
                || naval_takers >= 2
                || (naval_batteries >= 1 && (naval_takers >= 1 || land_takers >= 1));
            let heavy_siege = (land_batteries >= 2 && land_takers >= 1)
                || (city.wall_hp == 0 && (naval_takers >= 1 || land_takers >= 1));
            if naval_blitz || heavy_siege {
                held.push(guard.id);
            }
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn six_player_coastal_assault() -> (Game, u32, u32) {
        let mut g = Game::new_full(6, 44, 28, 74_209, 330, 0, false);
        g.units.clear();
        g.game_speed = crate::setup::GameSpeed::Quick;
        g.map_script = crate::setup::MapScript::SmallContinents;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let capital_pos = crate::hex::offset_to_axial(20, 12);
        let antium_pos = crate::hex::offset_to_axial(12, 12);
        let sea_a = crate::hex::offset_to_axial(10, 12);
        let sea_b = crate::hex::offset_to_axial(11, 12);
        let sea_c = crate::hex::offset_to_axial(11, 13);
        for sea in [sea_a, sea_b, sea_c] {
            g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        }
        g.found_city_for(0, capital_pos, None);
        let antium = g.found_city_for(0, antium_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(34, 16), None);
        g.players[0].met.insert(1);
        g.at_war.insert((0, 1));
        g.cities.get_mut(&antium).unwrap().wall_hp = 100;
        let guard = g.spawn_test_unit("knight", 0, antium_pos);
        g.spawn_test_unit("frigate", 1, sea_a);
        g.spawn_test_unit("frigate", 1, sea_c);
        g.spawn_test_unit("ironclad", 1, sea_b);
        g.board_written();
        (g, antium, guard)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().coastal_garrison_holds_against_fleet);
        assert!(!AdvancedAi::legacy().coastal_garrison_holds_against_fleet);
        let mut ai = AdvancedAi::new();
        ai.enable_coastal_garrison_holds_against_fleet();
        assert!(ai.coastal_garrison_holds_against_fleet);
        ai.disable_coastal_garrison_holds_against_fleet();
        assert!(!ai.coastal_garrison_holds_against_fleet);
    }

    #[test]
    fn holds_melee_garrison_in_coastal_city_against_fleet_in_six_player_quick() {
        let (g, _antium, guard) = six_player_coastal_assault();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off.hold_native_capital_battery_garrison(&g, 0).is_none());
        assert!(off.coastal_fleet_garrisons(&g, 0).is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_coastal_garrison_holds_against_fleet();
        assert_eq!(
            on.coastal_fleet_garrisons(&g, 0),
            vec![guard],
            "on: holds Knight garrison in non-capital coastal city against Frigates + Ironclad"
        );
    }

    #[test]
    fn leaves_ranged_garrison_free_to_fire_at_ships() {
        let (mut g, antium, guard) = six_player_coastal_assault();
        let pos = g.cities[&antium].pos;
        g.remove_unit(guard);
        g.spawn_test_unit("crossbowman", 0, pos);
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_coastal_garrison_holds_against_fleet();
        assert!(
            on.coastal_fleet_garrisons(&g, 0).is_empty(),
            "ranged garrison stays free to shoot approaching warships"
        );
    }
}
