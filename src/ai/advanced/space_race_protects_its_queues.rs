//! `space-race-protects-its-queues`: stop active Space Race empires from
//! wasting high-Production cities on off-lane wonders, evicting Spaceports for
//! routine Diplomatic claims, or blocking Spaceport Trader transfers when
//! `self.lane_lost` is set.
//!
//! **Why (Series 3 Game 2 live telemetry, `SiegeTheDay` / America).** Even
//! while winning a head-to-head Exoplanet race against a 24-city Emperor RHAI
//! Sweden (Science Victory turn 239), three concrete leaks cost ~15–20 turns:
//!
//! 1. **Off-lane wonder leak (`production_arms.rs`).** Because `self.lane_lost`
//!    was true from an earlier lane release, `lane_opens` stayed `true` even
//!    after the seat committed to the Space Race — causing #2 Production city
//!    Los Angeles (`61` Prod/t) to burn 20 turns (t192–t210) building
//!    `Cristo Redentor` (`1,085` Prod) instead of a Spaceport and Laser
//!    Stations.
//! 2. **Spaceport eviction (`diplo_competition_claim.rs`,
//!    `diplo_wonder_claim.rs`, `diplo_statue_harbor.rs`).**
//!    `culture_theater_may_defer` protects `aqueduct`, `holy_site`,
//!    `theater_square`, and `government_plaza`, but omits `spaceport`. On turn
//!    229 — after launching `Exoplanet Expedition` — `racer-seat-claims-the-competition`
//!    evicted Los Angeles's second Spaceport for `train_athletes` (`1` DVP).
//! 3. **Blocked live Spaceport Trader relocation (`science_trade.rs`).**
//!    `native_science_trade_origin` returned `None` whenever `self.lane_lost`
//!    was true, preventing idle Traders from transferring to Washington or Los
//!    Angeles during an active Spaceport/launch build.
//!
//! **The rule.** While armed on a planning seat (`self.plays_planning_rules()`)
//! with Science victory enabled:
//! - Close the `lane_opens` Score/`lane_lost` wonder bypass whenever the seat
//!   is actively driving Science / the Space Race (`continuing_wonder` and
//!   `strategic_opens` wonders such as Oxford, Ruhr Valley, Kilwa, and
//!   Amundsen-Scott remain untouched).
//! - Protect a queued `spaceport` district from preemption by Diplomatic
//!   competition, wonder, and Statue Harbor claims, and keep a competition
//!   racer from pulling a Spaceport city off its queue once
//!   `exoplanet_expedition` is launched (unless `dvp >= 16` puts Diplomatic
//!   Victory within immediate reach).
//! - Keep `native_science_trade_origin` active even when `self.lane_lost` is
//!   true whenever a city is actively building a Spaceport or Space Race
//!   project.
//!
//! 100% general, fog-honest, exact no-op when off, on `AdvancedAi::legacy()`,
//! and on frozen rival chairs.

use super::*;

/// Diplomatic Victory Points at or above which a racer seat may still pull a
/// Spaceport city for a competition after launching Exoplanet Expedition.
const EXOPLANET_DVP_MATCH_POINT: i64 = 16;

impl AdvancedAi {
    /// Whether this seat is actively committed to Science / the Space Race.
    pub(super) fn space_race_active_now(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> bool {
        if !g.victory_conditions.science {
            return false;
        }
        self.victory_target == Some(VictoryTarget::Science)
            || plan.strategy == GrandStrategy::Science
            || self.science_drive_active()
            || self.space_race_lane_opens(g, pid, plan)
            || !g.players[pid].science_projects.is_empty()
            || g.player_city_ids(pid)
                .into_iter()
                .any(|cid| Self::city_building_spaceport_or_launch(g, pid, cid).is_some())
    }

    /// Close the `lane_opens` Score/`lane_lost` off-lane wonder bypass while
    /// actively driving Science / the Space Race.
    pub(super) fn space_race_closes_off_lane_wonders(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.space_race_protects_its_queues
            && self.plays_planning_rules()
            && self.space_race_active_now(g, pid, plan)
    }

    /// Protect a queued `spaceport` district head from being deferred by
    /// Diplomatic competition, wonder, or Statue Harbor claims.
    pub(super) fn space_race_holds_spaceport_head(&self, g: &Game, item: &Item) -> bool {
        self.space_race_protects_its_queues
            && self.plays_planning_rules()
            && g.victory_conditions.science
            && matches!(
                item,
                Item::District { district, .. } if g.district_family(*district) == "spaceport"
            )
    }

    /// Once `exoplanet_expedition` is launched and Diplomatic Victory is not
    /// near match point (`dvp < 16`), a competition racer leaves Spaceport
    /// cities free for Laser Stations and launch Builders.
    pub(super) fn space_race_exoplanet_spares_spaceport_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        self.space_race_protects_its_queues
            && self.plays_planning_rules()
            && g.victory_conditions.science
            && self.competition_claim_races(g) == Some(true)
            && g.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
            && g.players[pid].dvp < EXOPLANET_DVP_MATCH_POINT
            && (Self::city_has_spaceport(g, cid) || Self::city_has_spaceport_foundation(g, cid))
    }

    /// Keep live Spaceport/launch Trader origin relocation active even when
    /// `self.lane_lost` is true if any city is building a Spaceport or Space
    /// Race project.
    pub(super) fn space_race_keeps_launch_trader_relocation(&self, g: &Game, pid: usize) -> bool {
        self.space_race_protects_its_queues
            && self.plays_planning_rules()
            && g.victory_conditions.science
            && g.player_city_ids(pid)
                .into_iter()
                .any(|cid| Self::city_building_spaceport_or_launch(g, pid, cid).is_some())
    }
}

#[cfg(test)]
#[path = "space_race_protects_its_queues/tests.rs"]
mod tests;
