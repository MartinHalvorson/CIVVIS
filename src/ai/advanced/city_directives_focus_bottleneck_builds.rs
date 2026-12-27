//! `city-directives-focus-bottleneck-builds`:
//!
//! Focuses citizen tile allocation (`Player::city_directives`) on Production
//! (`CityRole::Forge` / `CityRole::Bastion`) for bottleneck cities across all
//! victory lanes and eras, even after `production-first` clears
//! `city_directives` at turn 120 or stands aside for Diplomacy seats:
//!
//! 1. **Under-fire / threatened cities** (`last_attacked <= 4` turns ago or
//!    `plan.threatened_city == Some(cid)`): stamped `CityRole::Bastion`
//!    (`weights.production += 0.90`).
//! 2. **Spaceport & Space Race Project cities** (head is a Spaceport district
//!    or any project whose `district == Some("spaceport")`): stamped
//!    `CityRole::Forge` (`weights.production += 0.70`) with at least `0.40`
//!    Production emphasis so space launches complete turns sooner.
//! 3. **World Wonder cities** (head is `Item::Wonder`): stamped
//!    `CityRole::Forge` with at least `0.40` Production emphasis to win
//!    contested Wonder races across all eras and lanes.
//! 4. **Wartime Wall builds** (at war with a living major and head is a Wall
//!    building): stamped `CityRole::Forge` so defenses finish before breach.
//! 5. **Housing-capped cities (`housing - pop <= 1.0`, `pop >= 3`) not
//!    training a Settler**: stamped `CityRole::Forge` so citizens stop pouring
//!    surplus Food into the 0.25x-0.50x Housing throttle and instead accelerate
//!    Housing breakouts, districts, and buildings. (The hard nutrition floor in
//!    `citizens.rs` prevents starvation.)
//!
//! Opt-in; off by default.

use super::*;

/// Production emphasis floor for Spaceport/Space-Project and Wonder races.
const BOTTLENECK_PRODUCTION_EMPHASIS: f64 = 0.40;
/// Housing headroom at or below which growth is throttled and Production focus
/// converts throttled Food into hammers.
const HOUSING_CAP_HEADROOM: f64 = 1.0;
/// Minimum city population before a Housing-capped city shifts to Forge.
const HOUSING_CAP_MIN_POP: i32 = 3;
/// Turns after an attack during which a city holds Bastion production focus.
const UNDER_FIRE_MEMORY_TURNS: u32 = 4;

impl AdvancedAi {
    fn is_spaceport_bottleneck_item(g: &Game, item: &Item) -> bool {
        match item {
            Item::District { district, .. } => {
                g.district_family(*district) == crate::name!("spaceport")
            }
            Item::Project { project } => g
                .rules
                .projects
                .get(*project)
                .is_some_and(|spec| spec.district == Some(crate::name!("spaceport"))),
            _ => false,
        }
    }

    /// Hook in `src/ai/advanced/empire_turn.rs` (`close_the_turn`, after all
    /// queues have settled and before `Action::EndTurn`): upgrade bottleneck
    /// cities' `CityDirective` while preserving any `production_first` baseline
    /// emphasis on non-bottleneck cities.
    pub(super) fn focus_bottleneck_city_directives(&self, g: &mut Game, pid: usize) {
        if !self.city_directives_focus_bottleneck_builds
            || !self.plays_planning_rules()
            || g.is_arena()
            || self.base.minor
            || self.base.barb
        {
            return;
        }
        let cids = g.player_city_ids(pid);
        if cids.is_empty() {
            return;
        }
        let threatened_city = self.plan.as_ref().and_then(|plan| plan.threatened_city);
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        let base_lean = if self.production_first_open(g) {
            let mut lean = crate::game::CityDirective::default();
            lean.emphasis.production = 0.4;
            Some(lean)
        } else {
            None
        };

        let mut want: BTreeMap<u32, crate::game::CityDirective> = BTreeMap::new();
        for cid in cids {
            let city = &g.cities[&cid];
            let mut directive = base_lean.unwrap_or_default();
            let head = city.queue.first();
            let under_fire = threatened_city == Some(cid)
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= UNDER_FIRE_MEMORY_TURNS);
            let space_build = head.is_some_and(|item| Self::is_spaceport_bottleneck_item(g, item));
            let wonder_build = matches!(head, Some(Item::Wonder { .. }));
            let wartime_walls = at_major_war
                && matches!(head, Some(Item::Building { building }) if g.rules.is_wall(*building));
            let training_settler =
                matches!(head, Some(Item::Unit { unit }) if *unit == crate::name!("settler"));
            let housing_capped = city.pop >= HOUSING_CAP_MIN_POP
                && !training_settler
                && g.city_housing(city) - (city.pop as f64) <= HOUSING_CAP_HEADROOM;

            if under_fire {
                directive.role = crate::game::CityRole::Bastion;
            } else if space_build || wonder_build {
                directive.role = crate::game::CityRole::Forge;
                directive.emphasis.production = directive
                    .emphasis
                    .production
                    .max(BOTTLENECK_PRODUCTION_EMPHASIS);
            } else if wartime_walls || housing_capped {
                directive.role = crate::game::CityRole::Forge;
            }

            if directive != crate::game::CityDirective::default() {
                want.insert(cid, directive);
            }
        }
        if g.players[pid].city_directives != want {
            g.players[pid].city_directives = want;
            g.board_written();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directive_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_001, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(12, 8), None);
        g.turn = 140;
        g.board_written();
        (g, c1, c2)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, c1, _) = directive_fixture();
        g.cities.get_mut(&c1).unwrap().queue.push(Item::Project {
            project: crate::name!("launch_earth_satellite"),
        });
        g.board_written();

        let ai = AdvancedAi::new();
        assert!(!ai.city_directives_focus_bottleneck_builds);
        assert!(!AdvancedAi::legacy().city_directives_focus_bottleneck_builds);
        ai.focus_bottleneck_city_directives(&mut g, 0);
        assert!(g.players[0].city_directives.is_empty());
    }

    #[test]
    fn space_project_and_wonder_receive_forge_focus_after_opening() {
        let (mut g, c1, c2) = directive_fixture();
        g.cities.get_mut(&c1).unwrap().queue.push(Item::Project {
            project: crate::name!("launch_moon_landing"),
        });
        g.cities.get_mut(&c2).unwrap().queue.push(Item::Wonder {
            wonder: crate::name!("statue_of_liberty"),
            pos: crate::hex::offset_to_axial(13, 8),
        });
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_city_directives_focus_bottleneck_builds();
        ai.focus_bottleneck_city_directives(&mut g, 0);

        let d1 = g.players[0].city_directives.get(&c1).copied().unwrap();
        let d2 = g.players[0].city_directives.get(&c2).copied().unwrap();
        assert_eq!(d1.role, crate::game::CityRole::Forge);
        assert!(d1.emphasis.production >= BOTTLENECK_PRODUCTION_EMPHASIS);
        assert_eq!(d2.role, crate::game::CityRole::Forge);
        assert!(d2.emphasis.production >= BOTTLENECK_PRODUCTION_EMPHASIS);
    }

    #[test]
    fn housing_capped_and_under_fire_cities_focus_production_and_release_when_clear() {
        let (mut g, c1, c2) = directive_fixture();
        {
            let cap = g.cities.get_mut(&c1).unwrap();
            cap.pop = 6;
            cap.queue.push(Item::Building {
                building: crate::name!("granary"),
            });
        }
        {
            let front = g.cities.get_mut(&c2).unwrap();
            front.last_attacked = 139;
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_city_directives_focus_bottleneck_builds();
        ai.focus_bottleneck_city_directives(&mut g, 0);

        assert_eq!(
            g.players[0].city_directives[&c1].role,
            crate::game::CityRole::Forge
        );
        assert_eq!(
            g.players[0].city_directives[&c2].role,
            crate::game::CityRole::Bastion
        );

        // Once the attack fades and c1 grows room / trains a Settler, directives clear.
        g.turn = 150;
        g.cities.get_mut(&c1).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("settler"),
        }];
        g.board_written();
        ai.focus_bottleneck_city_directives(&mut g, 0);
        assert!(g.players[0].city_directives.is_empty());
    }
}
