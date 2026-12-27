//! `congress-prices-sovereignty-espionage-and-migration`: price the two
//! unpriced World Congress resolutions (`sovereignty` and `espionage_pact`)
//! and fix `migration_treaty` so loyal non-Expansion empires vote for +20%
//! Citizen Growth instead of self-inflicting -20% Growth.
//!
//! In `src/ai/advanced/diplomacy.rs::congress_choice`:
//! - `sovereignty` (Outcome B disables all unique Suzerain bonuses of the
//!   chosen City-State type; Outcome A preserves them) currently falls into
//!   `_ => 0.0`, so every seat votes arbitrarily.
//! - `espionage_pact` (Outcome A grants +2 Spy levels on the chosen mission;
//!   Outcome B bans the mission outright) also falls into `_ => 0.0`.
//! - `migration_treaty` scores `("B", Some(pid)) => 140.0` while
//!   `("A", Some(pid))` is only valued in `GrandStrategy::Expansion`, causing
//!   Science, Culture, Diplomacy, Religion, and Conquest seats with healthy
//!   Loyalty to vote -20% Citizen Growth onto themselves.
//!
//! Opt-in gene `congress-prices-sovereignty-espionage-and-migration`, off by
//! default (`AdvancedAi::congress_prices_sovereignty_espionage_and_migration`).
//! Uses only public / met board state and standard Civ VI World Congress rules.

use super::*;

impl AdvancedAi {
    /// Whether `congress-prices-sovereignty-espionage-and-migration` is active
    /// for this controller.
    #[inline]
    pub(crate) fn congress_prices_sovereignty_espionage_and_migration_active(&self) -> bool {
        self.congress_prices_sovereignty_espionage_and_migration
    }

    /// Score override for `sovereignty`, `espionage_pact`, and
    /// `migration_treaty` inside [`Self::congress_choice`]. Returns `None` when
    /// the gene is off or the resolution is handled by stock logic.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn congress_sovereignty_espionage_migration_score(
        &self,
        g: &Game,
        pid: usize,
        resolution_id: &str,
        outcome: &str,
        target: &str,
        target_player: Option<usize>,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
    ) -> Option<f64> {
        if !self.congress_prices_sovereignty_espionage_and_migration || !self.plays_planning_rules()
        {
            return None;
        }
        match resolution_id {
            "sovereignty" => Some(self.score_sovereignty_choice(
                g,
                pid,
                outcome,
                target,
                strategy,
                counter_target,
            )),
            "espionage_pact" => Some(self.score_espionage_pact_choice(
                g,
                pid,
                outcome,
                target,
                strategy,
                counter_target,
            )),
            "migration_treaty" => Some(self.score_migration_treaty_choice(
                g,
                pid,
                outcome,
                target_player,
                strategy,
                counter_target,
            )),
            _ => None,
        }
    }

    fn score_sovereignty_choice(
        &self,
        g: &Game,
        pid: usize,
        outcome: &str,
        kind: &str,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
    ) -> f64 {
        let mut own_suz = 0.0_f64;
        let mut rival_suz = 0.0_f64;
        let mut counter_suz = 0.0_f64;
        for minor in &g.players {
            if !minor.is_city_state() || !minor.alive || !g.has_met(pid, minor.id) {
                continue;
            }
            if g.cs_type(&minor.civ) != kind {
                continue;
            }
            match g.suzerain_of(minor.id) {
                Some(owner) if owner == pid => own_suz += 1.0,
                Some(owner) if g.same_team(pid, owner) => own_suz += 0.5,
                Some(owner) if Some(owner) == counter_target => {
                    rival_suz += 1.0;
                    counter_suz += 1.0;
                }
                Some(_) => rival_suz += 1.0,
                None => {}
            }
        }
        let type_weight = match (strategy, kind) {
            (GrandStrategy::Science, "scientific")
            | (GrandStrategy::Culture, "cultural")
            | (GrandStrategy::Religion, "religious")
            | (GrandStrategy::Conquest | GrandStrategy::Recovery, "militaristic")
            | (GrandStrategy::Diplomacy | GrandStrategy::Expansion, "trade") => 1.35,
            (_, "industrial" | "scientific" | "trade") => 1.15,
            _ => 1.0,
        };
        match outcome {
            // Outcome A avoids disabling our unique Suzerain bonuses and aligns
            // with our strongest Suzerain category.
            "A" => (60.0 + 135.0 * own_suz - 25.0 * rival_suz) * type_weight,
            // Outcome B strips all unique Suzerain bonuses of `kind`. Strong
            // denial against rival Suzerains (especially the leading rival)
            // when we hold none of that type ourselves.
            "B" => (115.0 * rival_suz + 95.0 * counter_suz - 190.0 * own_suz) * type_weight,
            _ => 0.0,
        }
    }

    fn score_espionage_pact_choice(
        &self,
        g: &Game,
        pid: usize,
        outcome: &str,
        mission: &str,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
    ) -> f64 {
        let count_family = |owner: usize, family: &str| -> f64 {
            g.player_city_ids(owner)
                .into_iter()
                .filter(|cid| {
                    g.cities[cid]
                        .districts
                        .keys()
                        .any(|d| g.district_family(*d).as_str() == family)
                })
                .count() as f64
        };
        let rival_family = |family: &str| -> f64 {
            g.players
                .iter()
                .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
                .map(|p| {
                    let w = if Some(p.id) == counter_target {
                        1.5
                    } else {
                        1.0
                    };
                    w * count_family(p.id, family)
                })
                .sum()
        };
        let own_spies = g
            .spies
            .values()
            .filter(|s| s.owner == pid && s.captured_by.is_none())
            .count() as f64;
        let running_this_mission = g
            .spies
            .values()
            .filter(|s| {
                s.owner == pid
                    && s.captured_by.is_none()
                    && s.mission.as_ref().is_some_and(|m| m.kind == mission)
            })
            .count() as f64;

        let (defensive_exposure, offensive_payoff) = match mission {
            "disrupt_rocketry" => {
                let own_pads = count_family(pid, "spaceport");
                let rival_pads = rival_family("spaceport");
                let def = own_pads * 170.0
                    + if strategy == GrandStrategy::Science {
                        140.0
                    } else {
                        0.0
                    };
                let off = if own_pads == 0.0 && own_spies > 0.0 {
                    rival_pads * 140.0
                } else {
                    0.0
                };
                (def, off)
            }
            "great_work_heist" => {
                let own_works = g.players[pid].great_work_pieces.len() as f64;
                let rival_works: f64 = g
                    .players
                    .iter()
                    .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
                    .map(|p| p.great_work_pieces.len() as f64)
                    .sum();
                let def = own_works * 32.0
                    + if strategy == GrandStrategy::Culture {
                        120.0
                    } else {
                        0.0
                    };
                let off = if own_spies > 0.0 && own_works < 3.0 {
                    (rival_works * 14.0).min(190.0)
                } else {
                    0.0
                };
                (def, off)
            }
            "siphon_funds" => {
                let own_hubs = count_family(pid, "commercial_hub");
                let rival_hubs = rival_family("commercial_hub");
                let def = own_hubs * 34.0;
                let off = if own_spies > 0.0 {
                    (rival_hubs * 24.0).min(180.0)
                } else {
                    0.0
                };
                (def, off)
            }
            "steal_tech_boost" => {
                let own_techs = g.players[pid].techs.len() as f64;
                let best_rival_techs = g
                    .players
                    .iter()
                    .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
                    .map(|p| p.techs.len() as f64)
                    .fold(0.0_f64, f64::max);
                let lead = (own_techs - best_rival_techs).max(0.0);
                let lag = (best_rival_techs - own_techs).max(0.0);
                let def = count_family(pid, "campus") * 24.0 + lead * 22.0;
                let off = if own_spies > 0.0 {
                    (lag * 32.0 + 40.0).min(210.0)
                } else {
                    0.0
                };
                (def, off)
            }
            "sabotage_production" => {
                let own_iz = count_family(pid, "industrial_zone");
                let rival_iz = rival_family("industrial_zone");
                let def = own_iz * 42.0
                    + if strategy == GrandStrategy::Science {
                        50.0
                    } else {
                        0.0
                    };
                let off = if own_spies > 0.0 && own_iz <= 1.0 {
                    (rival_iz * 20.0).min(160.0)
                } else {
                    0.0
                };
                (def, off)
            }
            "fabricate_scandal" => {
                let own_suz = g
                    .players
                    .iter()
                    .filter(|m| m.is_city_state() && m.alive && g.suzerain_of(m.id) == Some(pid))
                    .count() as f64;
                let rival_suz = g
                    .players
                    .iter()
                    .filter(|m| {
                        m.is_city_state()
                            && m.alive
                            && g.suzerain_of(m.id)
                                .is_some_and(|owner| owner != pid && !g.same_team(pid, owner))
                    })
                    .count() as f64;
                let def = own_suz * 55.0
                    + if strategy == GrandStrategy::Diplomacy {
                        70.0
                    } else {
                        0.0
                    };
                let off = if own_spies > 0.0 && rival_suz > own_suz {
                    (rival_suz * 24.0).min(150.0)
                } else {
                    0.0
                };
                (def, off)
            }
            "recruit_partisans" => (count_family(pid, "neighborhood") * 65.0, 0.0),
            "breach_dam" => (count_family(pid, "dam") * 55.0, 0.0),
            "neutralize_governor" => {
                let established = g.players[pid]
                    .governor_roster
                    .values()
                    .filter(|state| state.city.is_some())
                    .count() as f64;
                (established * 30.0, 0.0)
            }
            "foment_unrest" => {
                let vulnerable = g
                    .player_city_ids(pid)
                    .into_iter()
                    .filter(|cid| g.cities[cid].loyalty < 85.0)
                    .count() as f64;
                (vulnerable * 70.0, 0.0)
            }
            _ => (0.0, 0.0),
        };

        let active_boost = running_this_mission * 130.0;
        match outcome {
            // Outcome A gives +2 Spy levels on `mission`.
            "A" => offensive_payoff + active_boost - defensive_exposure * 0.55,
            // Outcome B bans `mission` globally.
            "B" => defensive_exposure - offensive_payoff * 0.50 - active_boost,
            _ => 0.0,
        }
    }

    fn score_migration_treaty_choice(
        &self,
        g: &Game,
        pid: usize,
        outcome: &str,
        target_player: Option<usize>,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
    ) -> f64 {
        let Some(target) = target_player else {
            return 0.0;
        };
        let own_loyalty_stressed = g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.loyalty < 75.0 || g.city_loyalty_per_turn(city) < 4.5
        });
        let growth_bonus = if matches!(
            strategy,
            GrandStrategy::Expansion | GrandStrategy::Science | GrandStrategy::Culture
        ) {
            270.0
        } else {
            245.0
        };
        match (outcome, target == pid) {
            // Healthy loyal cities gain +20% Citizen Growth empire-wide from A.
            ("A", true) if !own_loyalty_stressed => growth_bonus,
            ("A", true) => -190.0,
            // Only trade -20% Growth for +5 Loyalty when cities actually need it.
            ("B", true) if own_loyalty_stressed => 230.0,
            ("B", true) => -160.0,
            // Slow the leading rival's population growth with B.
            ("B", false) if Some(target) == counter_target => 295.0,
            ("B", false) if !g.same_team(pid, target) => 95.0,
            // Never gift a healthy rival +20% Growth unless their border is
            // already bleeding Loyalty where -5 Loyalty can flip a city.
            ("A", false) if !g.same_team(pid, target) => {
                let target_bleeding = g
                    .player_city_ids(target)
                    .into_iter()
                    .any(|cid| g.cities[&cid].loyalty < 65.0);
                if target_bleeding {
                    110.0
                } else {
                    -75.0
                }
            }
            ("A", false) => 40.0,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
