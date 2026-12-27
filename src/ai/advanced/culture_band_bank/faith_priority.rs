//! Culture Faith priority and reserve protection for Naturalists & Rock Bands.
//!
//! Live forensics (`rhai5-ffa-20261227T022207Z`, seat 4 Culture): while earning
//! +100..+149 Faith/turn across T135–T220 with Conservation, Ideology, and Cold
//! War unlocked, the seat spent 8,600+ Faith on 28 Missionaries, 7 Apostles, 6
//! Inquisitors, 3 Gurus, and 3 Cathedrals — and bought 0 Naturalists and only 1
//! Rock Band in the entire game. Two structural causes drove that collapse:
//!
//! 1. `empire_turn.rs` ran `religious_spending_with_reserve` and
//!    `faith_building_spending` hundreds of lines before `culture_spending`, so
//!    cheap religious units drained Faith below Rock Band / Naturalist prices
//!    every turn once Cold War released `culture_band_bank`.
//! 2. `religion_lane.rs` zeroed `ordinary_reserve` whenever `home_under_pressure`
//!    was true — even when no rival religion was near a Religious victory —
//!    allowing routine Missionary skirmishes to drain the entire Culture Faith
//!    bank.
//!
//! Under `plays_planning_rules()`, this module protects a Culture seat's Faith
//! bank from Nationalism onward (and through Conservation / Cold War), runs
//! `culture_spending` before routine religious spending when no rival is at
//! Religious match point, and holds non-match-point counterweight Missionaries.

use super::*;

/// Standard-speed pre-Cold-War Faith bank for planning Culture seats (covers
/// the first 3–4 Rock Bands / Naturalists on unlock).
const PLANNING_CULTURE_BANK_STANDARD: f64 = 2_400.0;
const PLANNING_CULTURE_UNDER_FIRE_TURNS: u32 = 4;

impl AdvancedAi {
    /// Whether any living rival religion founder stands at Religious match
    /// point (requiring genuine veto defense over Culture tourism spending).
    pub(super) fn any_rival_religion_at_match_point(&self, g: &Game, pid: usize) -> bool {
        g.victory_conditions.religious
            && g.players.iter().any(|player| {
                player.id != pid
                    && player.alive
                    && player.is_major()
                    && player.religion.is_some()
                    && self.faith_at_match_point(g, player.id)
            })
    }

    fn planning_culture_target_active(&self, g: &Game, strategy: Option<GrandStrategy>) -> bool {
        self.plays_planning_rules()
            && !self.lane_lost
            && (self.active_victory_target(g) == Some(VictoryTarget::Culture)
                || strategy == Some(GrandStrategy::Culture))
    }

    /// Estimated Faith cost of the next Rock Band (falls back to scaled base
    /// cost if no city quotes a purchase price yet).
    fn next_rock_band_faith_cost(&self, g: &Game, pid: usize) -> f64 {
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.unit_purchase_cost(pid, cid, "rock_band", "faith"))
            .reduce(f64::min)
            .unwrap_or_else(|| g.game_speed.scale(600.0))
    }

    /// Faith floor that routine religious/building passes must leave untouched
    /// for a planning Culture seat's Naturalists and Rock Bands.
    pub(in crate::ai::advanced) fn planning_culture_faith_reserve(
        &self,
        g: &Game,
        pid: usize,
        strategy: Option<GrandStrategy>,
    ) -> f64 {
        if !self.planning_culture_target_active(g, strategy) {
            return 0.0;
        }
        let player = &g.players[pid];
        let has_cold_war = player.civics.contains(&crate::name!("cold_war"));
        let has_conservation = player.civics.contains(&crate::name!("conservation"));
        let has_nationalism = player.civics.contains(&crate::name!("nationalism"));
        let park_ready = has_conservation && !g.national_park_sites(pid).is_empty();

        if has_cold_war {
            let band_floor = self.next_rock_band_faith_cost(g, pid);
            return if park_ready {
                band_floor.max(g.naturalist_purchase_cost(pid))
            } else {
                band_floor
            };
        }

        let under_fire = g.player_city_ids(pid).iter().any(|cid| {
            let city = &g.cities[cid];
            city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PLANNING_CULTURE_UNDER_FIRE_TURNS
        });
        if under_fire {
            return 0.0;
        }

        let mut reserve = 0.0_f64;
        if park_ready {
            reserve = reserve.max(g.naturalist_purchase_cost(pid));
        }
        if has_nationalism
            || player.civics.contains(&crate::name!("ideology"))
            || matches!(player.civic.as_deref(), Some("ideology" | "cold_war"))
        {
            reserve = reserve.max(g.game_speed.scale(PLANNING_CULTURE_BANK_STANDARD));
        }
        reserve
    }

    /// Whether `culture_spending` (Naturalists & Rock Bands) should run BEFORE
    /// routine religious and Faith-building passes on this turn.
    pub(in crate::ai::advanced) fn planning_culture_prioritizes_tourism_faith(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.planning_culture_target_active(g, Some(plan.strategy)) {
            return false;
        }
        if self.any_rival_religion_at_match_point(g, pid) {
            return false;
        }
        let player = &g.players[pid];
        player.civics.contains(&crate::name!("cold_war"))
            || (player.civics.contains(&crate::name!("conservation"))
                && !g.national_park_sites(pid).is_empty())
    }

    /// Whether a planning Culture seat from Nationalism onward should hold
    /// counterweight Missionaries in `religious_defense` unless `threat`'s
    /// founder is actually at Religious match point.
    pub(in crate::ai::advanced) fn planning_culture_holds_counterweight(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        threat: &str,
    ) -> bool {
        if !self.planning_culture_target_active(g, Some(plan.strategy))
            || !g.players[pid].civics.contains(&crate::name!("nationalism"))
        {
            return false;
        }
        let at_match_point = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && player.religion.as_deref() == Some(threat)
                && self.faith_at_match_point(g, player.id)
        });
        !at_match_point
    }
}
