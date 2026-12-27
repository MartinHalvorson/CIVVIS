//! `non-religious-preserves-faith-bank`: stop non-Religious victory seats from
//! burning thousands of Faith on routine Missionaries and Inquisitors when no
//! rival threatens a Religious Victory, preserving Faith for Monumentality
//! Settlers/Builders, Great Person patronage, Grand Master's Chapel armies,
//! Naturalists, and Rock Bands.
//!
//! **Why (Series 3 Game 2 live telemetry + `religion_lane.rs`).**
//! - In Series 3 Game 2, `SiegeTheDay` (`Domination -> Science`) spent ~2,500+
//!   Faith buying 15 Missionaries and 6 Inquisitors, and `SwingVote`
//!   (`Diplomatic`) bought 6 Missionaries, despite neither seat pursuing
//!   Religious Victory and facing no rival Religious Victory threat.
//! - Two paths in `religion_lane.rs` cause this drain:
//!   1. `religious_offensive_posture` turns `offensive = true` on any founder
//!      once `faith >= 2000` (scaled) or a stray charged Missionary exists,
//!      spending saved Faith on offensive spreaders instead of Monumentality,
//!      Great Scientists/Engineers, Chapel armies, or Rock Bands.
//!   2. `religious_spending_with_reserve` sets `reserve = 0.0` whenever *any*
//!      city has `city_needs_religious_support` (`defensive_targets > 0`) and
//!      runs `prepare_defensive_inquisition` even when `!match_point_defense`
//!      and `veto.is_none()`.
//!
//! **What the gene does (100% general Civ VI resource allocation).**
//! - Activates ONLY on planning seats that are NOT pursuing Religious Victory
//!   (`VictoryTarget::Religion` and `GrandStrategy::Religion` are completely
//!   untouched).
//! - Blocks non-Religious seats from flipping `religious_offensive_posture`
//!   back to `true` via the 2,000-Faith surplus heuristic.
//! - When `!offensive` and NO rival threatens Religious Victory
//!   (`!match_point_defense && veto.is_none()`):
//!   - Skips launching a peacetime defensive Inquisition (saving the Apostle
//!     + Inquisitor chain).
//!   - Caps routine home Missionary maintenance at `1` (and `0` unless the
//!     Holy City itself or a Holy Site city backed by a yield-bearing follower
//!     belief such as Work Ethic, Choral Music, Feed the World, Jesuit
//!     Education, or Zen Meditation is losing its majority).
//!   - Keeps an empire Faith reserve (`max(ordinary_reserve, speed-scaled 450)`)
//!     so routine Missionary maintenance never empties the Faith bank ahead of
//!     Monumentality, Great Person patronage, Chapel units, or Culture bands.
//! - Whenever a rival actually threatens a Religious Victory
//!   (`match_point_defense || veto.is_some()`), stands down 100% so full
//!   anti-Religious-Victory defense spends every point of Faith needed.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::Game;

const NON_RELIGIOUS_FAITH_FLOOR_STANDARD: f64 = 450.0;

impl AdvancedAi {
    /// Whether this seat is a non-Religious planning seat covered by
    /// `non-religious-preserves-faith-bank`.
    pub(super) fn non_religious_faith_preservation_active(
        &self,
        g: &Game,
        strategy: Option<GrandStrategy>,
    ) -> bool {
        self.non_religious_preserves_faith_bank
            && self.plays_planning_rules()
            && !self.base.minor
            && !self.base.barb
            && self.active_victory_target(g) != Some(VictoryTarget::Religion)
            && strategy != Some(GrandStrategy::Religion)
    }

    /// Whether the seat's founded religion carries a follower belief whose
    /// city-local yields justify maintaining a single home Missionary.
    fn religion_has_yield_follower_belief(g: &Game, pid: usize) -> bool {
        g.players[pid].religion_beliefs.iter().any(|belief| {
            g.rules.beliefs.follower.get(*belief).is_some_and(|spec| {
                spec.effects
                    .get("holy_site_production_from_adjacency")
                    .copied()
                    .unwrap_or(0.0)
                    > 0.0
                    || spec
                        .effects
                        .get("holy_building_culture")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
                    || spec.effects.get("shrine_food").copied().unwrap_or(0.0) > 0.0
                    || spec
                        .effects
                        .get("faith_purchase_science_culture_buildings")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
                    || spec
                        .effects
                        .get("amenity_two_specialty")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
            })
        })
    }

    /// Number of high-value own cities (Holy City, or Holy Site cities when
    /// holding a yield-bearing follower belief) that currently need support.
    pub(super) fn non_religious_important_conversion_targets(
        &self,
        g: &Game,
        pid: usize,
        religion: &str,
    ) -> usize {
        let yield_belief = Self::religion_has_yield_follower_belief(g, pid);
        let holy_city = g.players[pid].holy_city;
        g.player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                let city = &g.cities[&cid];
                let important = Some(cid) == holy_city
                    || (yield_belief
                        && city
                            .districts
                            .keys()
                            .any(|d| g.district_family(*d) == "holy_site"));
                important && Self::city_needs_religious_support(g, pid, city, religion)
            })
            .count()
    }

    /// Faith floor preserved by routine non-Religious religious maintenance
    /// when no rival threatens a Religious Victory.
    pub(super) fn non_religious_faith_bank_floor(&self, g: &Game, pid: usize) -> f64 {
        let base = g.game_speed.scale(NON_RELIGIOUS_FAITH_FLOOR_STANDARD);
        let culture_floor = self.culture_band_bank(g, pid)
            + if self.active_victory_target(g) == Some(VictoryTarget::Culture)
                && !g.national_park_sites(pid).is_empty()
            {
                g.naturalist_purchase_cost(pid)
            } else {
                0.0
            };
        base.max(culture_floor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn non_religious_founder_board() -> (Game, u32) {
        let mut g = Game::new_full(3, 36, 22, 93_401, 250, 0, false);
        g.units.clear();
        let cap = g.found_city_for(0, crate::hex::offset_to_axial(8, 10), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(14, 10), None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        g.found_city_for(2, crate::hex::offset_to_axial(28, 6), None);
        crate::game::install_test_district(&mut g, cap, "holy_site");
        g.cities.get_mut(&cap).unwrap().buildings =
            vec![crate::name!("shrine"), crate::name!("temple")];
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].civics.insert(crate::name!("theology"));
        g.players[0].religion = Some("TestFaith".to_string());
        g.players[0].holy_city = Some(cap);
        g.players[0].counters.insert("inquisition".to_string(), 1);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .pressure
            .insert("TestFaith".to_string(), 1_000.0);
        // Second city has no Holy Site and is unconverted, while no rival
        // threatens a Religious Victory.
        g.cities
            .get_mut(&c2)
            .unwrap()
            .pressure
            .insert("RivalFaith".to_string(), 200.0);
        g.players[0].faith = 2_500.0;
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().non_religious_preserves_faith_bank);
        assert!(!AdvancedAi::legacy().non_religious_preserves_faith_bank);
        let mut ai = AdvancedAi::new();
        ai.enable_non_religious_preserves_faith_bank();
        assert!(ai.non_religious_preserves_faith_bank);
        ai.disable_non_religious_preserves_faith_bank();
        assert!(!ai.non_religious_preserves_faith_bank);
    }

    #[test]
    fn science_founder_keeps_faith_bank_instead_of_buying_routine_missionaries() {
        let (mut g_off, _cap) = non_religious_founder_board();
        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        let off_offensive = off.religious_offensive_posture(&g_off, 0, GrandStrategy::Science);
        assert!(
            off_offensive,
            "off: 2500 Faith flips Science founder into offensive religious posture"
        );
        off.religious_spending(&mut g_off, 0, off_offensive);
        let off_bought = g_off
            .units
            .values()
            .filter(|u| {
                u.owner == 0 && matches!(u.kind.as_str(), "missionary" | "apostle" | "inquisitor")
            })
            .count();
        assert!(
            off_bought > 0 && g_off.players[0].faith < 2_500.0,
            "off: spends Faith bank on religious units for non-Holy-Site city"
        );

        let (mut g_on, _) = non_religious_founder_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_non_religious_preserves_faith_bank();
        let on_offensive = on.religious_offensive_posture(&g_on, 0, GrandStrategy::Science);
        assert!(
            !on_offensive,
            "on: Science founder never flips into offensive religious spread on saved Faith"
        );
        on.religious_spending(&mut g_on, 0, on_offensive);
        let on_bought = g_on
            .units
            .values()
            .filter(|u| {
                u.owner == 0 && matches!(u.kind.as_str(), "missionary" | "apostle" | "inquisitor")
            })
            .count();
        assert_eq!(
            on_bought, 0,
            "on: preserves Faith bank when Holy City is safe and no rival threatens Religious Victory"
        );
        assert_eq!(g_on.players[0].faith, 2_500.0);
    }
}
