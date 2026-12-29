//! `space-city-leans-on-production`: on the native Civ VI seat,
//! `civvis_orders` asks the host's city governor to favour Production in a
//! city building a Spaceport or a launch project.
//!
//! **The finding (T11 Lv 8, 2026-12-04/05).** Six games the reviewer flagged
//! as `spaceport-late-while-trailing-science`, every one played after
//! `rocketry-before-the-landing` was armed and with it firing from turn 92
//! to 132 (`Researching ... | rocketry-before-the-landing` in each why.log).
//! The research path was already steered; the delay was the build itself.
//! - The first Spaceport stood 10-24 turns after it was ordered: Chichen Itza
//!   (234201Z) 900 Production at 50-70 a turn, t129-t144; Seoul (001938Z)
//!   t149-t167; Lisbon (032806Z) t136-t152 at 47-57; Cairo (024137Z) t133 to
//!   past t157 at 43-52.
//! - In every Spaceport or launch city-turn of five of those games
//!   (188 city-turns) the host exported `production_favored: false`, while
//!   the city ran a median Food surplus of +5, +2.6, +20, +15 and +8 (Cairo
//!   +16 to +21, Lisbon +14 to +16, Chichen Itza +15 at 15 citizens). Those
//!   cities were growing citizens the race would end before they paid, and
//!   the launches came 0-3 of 4 against a rival's 2-4 of 4.
//! - The only Production focus the agent asks for is
//!   `settler-pump-leans-on-production`'s, for a Settler at 5 Production or
//!   less; the host mod refused it for anything else.
//!
//! **The rule.** A city whose host queue head is the Spaceport district, any
//! `PROJECT_LAUNCH_*` project or a Gathering Storm laser station, with a
//! finite Food surplus of at least 2 (`SPACE_CITY_MIN_FOOD` in
//! `src/bin/civvis_orders/citizen_growth.rs`), no damage, no Food preference
//! and no Production preference, is asked to favour Production, whatever its
//! Production. The host mod rechecks the head and the Food before it submits.
//! While the export says the preference is ours it stays until the head is no
//! longer a launch build (nor a pumping Settler) or the city's Food surplus
//! goes negative, and is then released, by the planner and by the mod's end
//! of turn guard. A preference set elsewhere is never released. The host still
//! allocates the citizens; the request only favours the yield.
//!
//! Off, `civvis_orders` asks exactly what it did before, and the settler pump
//! keeps its own rule unchanged. The simulator issues no city-focus orders, so
//! the gene acts only on the native seat.

use super::*;

impl AdvancedAi {
    /// `space-city-leans-on-production`: whether `civvis_orders` asks the
    /// host for a Production focus in a city building a Spaceport or a launch.
    /// See the module notes.
    pub fn space_city_leans_on_production(&self) -> bool {
        self.space_city_leans_on_production
    }

    /// Board-aware `space-city-leans-on-production`: automatically active on
    /// large No-Barbarians planning boards so every live seat building a
    /// Spaceport or launch project (including Adaptive and pivoting lanes)
    /// switches its launch city to Production focus, while preserving small,
    /// Barbarian-active, and frozen rival parity.
    pub fn space_city_leans_on_production_for(&self, g: &Game) -> bool {
        self.space_city_leans_on_production || self.large_no_barbarians_planning_game(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_no_barbarians_board_arms_space_city_production_focus_with_parity() {
        let mut g = Game::new_full(6, 74, 46, 91_210, 250, 0, false);
        g.barb_pid = None;

        let adaptive = AdvancedAi {
            victory_planning: true,
            ..Default::default()
        };
        assert!(!adaptive.space_city_leans_on_production());
        assert!(adaptive.space_city_leans_on_production_for(&g));

        let mut frozen = adaptive.clone();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.space_city_leans_on_production_for(&g));

        let mut with_barbs = g.clone();
        with_barbs.barb_pid = Some(5);
        assert!(!adaptive.space_city_leans_on_production_for(&with_barbs));

        let small = Game::new_full(2, 24, 16, 91_210, 250, 0, false);
        assert!(!adaptive.space_city_leans_on_production_for(&small));
    }
}
