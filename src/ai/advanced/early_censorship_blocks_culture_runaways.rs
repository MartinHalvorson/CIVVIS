//! `early-censorship-blocks-culture-runaways`: route `cold_war` -> `space_race`
//! across all non-Culture planning lanes when a rival Culture threat rises in
//! the Modern+ era, and proactively slot `music_censorship` from `world_era >= 5`
//! once `space_race` is adopted.
//!
//! **Why.** On Emperor Quick, Culture-focused rivals unlock `cold_war` (Rock
//! Bands) and close out Culture victories around median turn 210 while
//! `world_era` is still 5 (Modern). Currently:
//!
//! 1. `science_space_race_civic_goal` (`research.rs`) only routes `cold_war` ->
//!    `space_race` on Science seats, leaving Diplomatic, Religious, Domination,
//!    and Score seats without `music_censorship` while Rock Bands strike.
//! 2. `culture_defense_cards` (`culture_strategy.rs`) gates proactive
//!    `music_censorship` behind `world_era >= 6` and `>= 60%` pressure.
//!
//! **What the gene does.** When enabled on a planning controller with Culture
//! Victory enabled:
//! - Extends the `cold_war` -> `space_race` civic goal to all non-Culture
//!   planning lanes at `world_era >= 5` once a Tier-2+ government (`>= 6`
//!   slots, or `world_era >= 6`) is reached and a met rival qualifies as a
//!   `culture_open_borders_threat` (`>= 35%` pressure and `>= 25` foreign
//!   tourists).
//! - Unlocks proactive `music_censorship` from `world_era >= 5` once
//!   `space_race` is adopted at `>= 50%` rival Culture pressure unconditionally,
//!   or `>= 45%` (`>= 25` foreign tourists) when fewer than two cities lack
//!   Amenities and `international_space_agency` is not evicted.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Moderate rival Culture pressure (percent) at which Modern+ seats without
/// `international_space_agency` and with healthy Amenities slot `music_censorship`.
const EARLY_CENSORSHIP_MID_PRESSURE: i32 = 45;

impl AdvancedAi {
    /// Whether proactive `music_censorship` is allowed starting in the Modern
    /// world era (`world_era >= 5`). `false` when the gene is off.
    pub(super) fn early_censorship_allows_modern(&self, g: &Game) -> bool {
        self.early_censorship_blocks_culture_runaways
            && self.plays_planning_rules()
            && g.world_era >= 5
    }

    /// Unconditional proactive `music_censorship` pressure threshold. Unchanged
    /// (`CULTURE_ATOMIC_CENSORSHIP_PRESSURE = 60`) while off.
    pub(super) fn early_censorship_high_bar(&self) -> i32 {
        if self.early_censorship_blocks_culture_runaways && self.plays_planning_rules() {
            culture_strategy::CULTURE_THREAT_PRESSURE
        } else {
            culture_strategy::CULTURE_ATOMIC_CENSORSHIP_PRESSURE
        }
    }

    /// Whether a Modern+ seat holding `space_race` should slot `music_censorship`
    /// even while rival Culture pressure sits between 45% and 49%.
    pub(super) fn early_censorship_cards_when_below_half(
        &self,
        g: &Game,
        pid: usize,
        pressures: &BTreeMap<usize, i32>,
    ) -> bool {
        if !self.early_censorship_blocks_culture_runaways
            || !self.plays_planning_rules()
            || !g.victory_conditions.culture
            || g.world_era < 5
        {
            return false;
        }
        let player = &g.players[pid];
        if !player.civics.contains(&crate::name!("space_race"))
            || player
                .policies
                .contains(&crate::name!("international_space_agency"))
        {
            return false;
        }
        let has_threat = pressures.iter().any(|(&rival, &pressure)| {
            rival != pid
                && !g.same_team(pid, rival)
                && g.has_met(pid, rival)
                && pressure >= EARLY_CENSORSHIP_MID_PRESSURE
                && g.foreign_tourists(rival) >= culture_strategy::CULTURE_THREAT_MIN_TOURISTS
        });
        if !has_threat {
            return false;
        }
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) < 0)
            .count()
            < 2
    }

    /// Route `cold_war` -> `space_race` on any non-Culture planning seat facing
    /// a Modern+ rival Culture threat so `music_censorship` unlocks in time.
    /// Exact no-op while off.
    pub(super) fn early_censorship_civic_goal(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        plan: &StrategicPlan,
    ) -> Option<&'static str> {
        if !self.early_censorship_blocks_culture_runaways
            || !self.plays_planning_rules()
            || !g.victory_conditions.culture
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || objective == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || g.world_era < 5
        {
            return None;
        }
        let player = &g.players[pid];
        if player.civics.contains(&crate::name!("space_race"))
            || !g.rules.civics.contains_key("space_race")
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        let slot_count = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if slot_count < 6 && g.world_era < 6 {
            return None;
        }
        if self.culture_open_borders_threats(g, pid).is_empty() {
            return None;
        }
        if !player.civics.contains(&crate::name!("cold_war")) {
            Some("cold_war")
        } else {
            Some("space_race")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn modern_culture_threat_board(foreign_tourists: usize) -> Game {
        let mut g = Game::new_full(3, 30, 20, 196_001, 250, 0, false);
        for pid in 0..3 {
            g.current = pid;
            let unit = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .unwrap();
            g.apply(pid, &Action::FoundCity { unit }).unwrap();
        }
        g.current = 0;
        g.turn = 140;
        g.world_era = 5;
        g.at_war.clear();
        g.record_contact(0, 1);
        g.record_contact(0, 2);
        g.players[0].government = Some("monarchy".to_string());
        for (pid, domestic, foreign) in [(0, 100, 0), (1, 60, foreign_tourists), (2, 80, 0)] {
            let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
                .entry(pid)
                .or_default();
            stats.domestic_tourists = Some(domestic);
            stats.foreign_tourists = Some(foreign);
        }
        g.board_written();
        g
    }

    fn diplo_plan(turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn early_censorship_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().early_censorship_blocks_culture_runaways);
        assert!(!AdvancedAi::legacy().early_censorship_blocks_culture_runaways);

        let g = modern_culture_threat_board(52);
        let plan = diplo_plan(g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_early_censorship_blocks_culture_runaways();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.early_censorship_civic_goal(&g, 0, GrandStrategy::Diplomacy, &plan),
            None
        );
    }

    #[test]
    fn routes_space_race_and_slots_music_censorship_in_modern_era() {
        let mut g = modern_culture_threat_board(52);
        let plan = diplo_plan(g.turn);

        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_early_censorship_blocks_culture_runaways();

        // Off stays inert; On routes cold_war -> space_race for Diplomatic seats.
        assert_eq!(
            off.early_censorship_civic_goal(&g, 0, GrandStrategy::Diplomacy, &plan),
            None
        );
        assert_eq!(
            on.early_censorship_civic_goal(&g, 0, GrandStrategy::Diplomacy, &plan),
            Some("cold_war")
        );
        g.players[0].civics.insert(crate::name!("cold_war"));
        assert_eq!(
            on.early_censorship_civic_goal(&g, 0, GrandStrategy::Diplomacy, &plan),
            Some("space_race")
        );

        // Once space_race is unlocked, Modern era (world_era == 5) proactively
        // slots music_censorship at 52% even without seeing enemy cold_war.
        g.players[0].civics.insert(crate::name!("space_race"));
        assert!(
            !off.culture_defense_cards(&g, 0)
                .contains(&"music_censorship"),
            "stock rule waits for world_era >= 6 when rival cold_war is hidden"
        );
        assert!(on
            .culture_defense_cards(&g, 0)
            .contains(&"music_censorship"));

        // At 46% pressure with healthy amenities and no ISA, still slots censorship.
        let mut g46 = modern_culture_threat_board(46);
        g46.players[0].civics.insert(crate::name!("space_race"));
        assert!(!off
            .culture_defense_cards(&g46, 0)
            .contains(&"music_censorship"));
        assert!(on
            .culture_defense_cards(&g46, 0)
            .contains(&"music_censorship"));
    }
}
