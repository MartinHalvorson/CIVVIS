//! `golden-age-closer`: when the world era countdown is closing and the empire
//! already meets the Normal Age threshold but sits within four Era Score of a
//! Golden Age, spend surplus Gold or Faith (above defense and upgrade floors)
//! on the cheapest Great Person patronage or legal city purchase whose exact
//! engine simulation reaches `golden_age_threshold`.
//!
//! **Why (Series 3 Games 1 & 2 live evidence, plus `age_closer.rs`).**
//! - Across 24 Era transitions in Series 3 Games 1 and 2, CIVVIS achieved only
//!   3 Golden Ages (12.5%); `SiegeTheDay` missed a Golden Age at t163 by a
//!   single Era Score (`121 / 122`) while holding 491 Gold.
//! - `age-closer-2` (`advanced/age_closer.rs`) exits immediately once
//!   `era_score >= normal_age_threshold`, so it never closes a Golden Age even
//!   when 1-4 points away.
//! - Turning a Normal Age into a Golden Age grants +100% Loyalty pressure per
//!   citizen and unlocks Monumentality (-30% Settler/Builder/Trader cost,
//!   Faith civilian purchases, +2 Builder movement), Free Inquiry, Heartbeat
//!   of Steam, Reform the Coinage, Wish You Were Here, and To Arms!.
//!
//! **What the gene does.**
//! 1. Inside `AGE_CLOSER_STANDARD_TURNS` (5 Standard turns) of
//!    `world_era_countdown_end`, while `era_score >= normal_age_threshold`,
//!    `era_score < golden_age_threshold`, and the shortfall is at most
//!    [`GOLDEN_AGE_MAX_SHORTFALL`] (4 points):
//! 2. Lets `advanced_great_people` relax its closeness limit for any
//!    affordable Great Person patronage (keeping the normal Gold and Faith
//!    reserves) whose `speculative_clone().apply(pid, &action)` reaches
//!    `golden_age_threshold`.
//! 3. In the purchase phase (`empire_turn.rs`, after defense purchases and
//!    `advanced_great_people`, while no city is threatened), if still short of
//!    `golden_age_threshold`, scans legal affordable city unit/building
//!    purchases above `science_library_gold_floor` (and above Faith reserves)
//!    and buys the cheapest one whose `speculative_clone().apply(pid, &action)`
//!    reaches `golden_age_threshold` (e.g., first Unique Unit +4, first naval
//!    or strategic-resource unit +1/+2, Unique Building +4).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum Era Score shortfall from `golden_age_threshold` where the gene
/// spends surplus treasury/Faith to close a Golden Age.
pub(super) const GOLDEN_AGE_MAX_SHORTFALL: i64 = 4;

/// Turns before the world era closes (in Standard turns) during which
/// `golden-age-closer` may act. Matches `age_closer_2`.
const GOLDEN_AGE_CLOSER_STANDARD_TURNS: u32 = 5;

impl AdvancedAi {
    /// Deadline turn of the closing era when `golden-age-closer` wants to
    /// bridge a small shortfall (`1..=GOLDEN_AGE_MAX_SHORTFALL`) from a Normal
    /// Age into a Golden Age. `None` with the gene off, already in Golden Age
    /// range, still below Normal Age (handled by `age_closer_2`), or outside
    /// the closing window.
    pub(super) fn golden_age_closing_deadline(&self, g: &Game, pid: usize) -> Option<u32> {
        if !self.golden_age_closer || self.base.minor || self.base.barb {
            return None;
        }
        let player = &g.players[pid];
        if player.era_score < player.normal_age_threshold
            || player.era_score >= player.golden_age_threshold
        {
            return None;
        }
        let shortfall = player.golden_age_threshold - player.era_score;
        if shortfall > GOLDEN_AGE_MAX_SHORTFALL {
            return None;
        }
        let end = g.world_era_countdown_end?;
        let remaining = end.checked_sub(g.turn)?;
        (end < g.max_turns && remaining <= g.standard_duration(GOLDEN_AGE_CLOSER_STANDARD_TURNS))
            .then_some(end)
    }

    /// Whether executing `action` moves `pid`'s Era Score to at least
    /// `golden_age_threshold` under the engine's exact Historic Moment rules.
    pub(super) fn purchase_reaches_golden_age(g: &Game, pid: usize, action: &Action) -> bool {
        let threshold = g.players[pid].golden_age_threshold;
        if g.players[pid].era_score >= threshold {
            return false;
        }
        let mut after = g.speculative_clone();
        after.apply(pid, action).is_ok() && after.players[pid].era_score >= threshold
    }

    /// Look for the cheapest affordable city unit or building purchase (Gold
    /// above `science_library_gold_floor`, or surplus Faith above active
    /// reserves) that pushes Era Score to `golden_age_threshold` inside the
    /// era-closing window. Runs once per turn; exact no-op with the gene off.
    pub(in crate::ai::advanced) fn golden_age_moment_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some(end) = self.golden_age_closing_deadline(g, pid) else {
            return false;
        };
        if plan.threatened_city.is_some() {
            return false;
        }
        let gold_floor = self.science_library_gold_floor(g, pid, plan);
        let gold_budget = (g.players[pid].gold - gold_floor).max(0.0);
        let faith_floor = 100.0
            + self.culture_band_bank(g, pid)
            + self.religion_seat_apostle_reserve(g, pid)
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid);
        let faith_budget = (g.players[pid].faith - faith_floor).max(0.0);
        if gold_budget <= 0.0 && faith_budget <= 0.0 {
            return false;
        }

        // Candidate: (currency_rank (0=faith, 1=gold), price_cents, city, action)
        let mut best: Option<(u8, i64, u32, f64, Action)> = None;
        let legal = g.legal_purchase_actions(pid);
        for action in legal {
            let (cid, currency, price) = match &action {
                Action::Buy {
                    city,
                    unit,
                    formation: 0,
                    currency,
                } => {
                    let Some(price) =
                        g.unit_purchase_cost(pid, *city, unit.as_str(), currency.as_str())
                    else {
                        continue;
                    };
                    (*city, currency.as_str(), price)
                }
                Action::BuyBuilding {
                    city,
                    building,
                    currency,
                } => {
                    let p = match currency.as_str() {
                        "gold" => g.building_gold_purchase_cost(pid, *city, building.as_str()),
                        "faith" => g.building_faith_purchase_cost(pid, *city, building.as_str()),
                        _ => None,
                    };
                    let Some(price) = p else { continue };
                    (*city, currency.as_str(), price)
                }
                _ => continue,
            };
            if !price.is_finite() || price <= 0.0 {
                continue;
            }
            let (curr_rank, budget) = match currency {
                "faith" => (0u8, faith_budget),
                "gold" => (1u8, gold_budget),
                _ => continue,
            };
            if price > budget + 1e-9 {
                continue;
            }
            if !Self::purchase_reaches_golden_age(g, pid, &action) {
                continue;
            }
            let key = (curr_rank, (price * 100.0).round() as i64, cid);
            if best.as_ref().is_none_or(|(r, p, c, ..)| key < (*r, *p, *c)) {
                best = Some((curr_rank, key.1, cid, price, action));
            }
        }
        let Some((_, _, cid, price, action)) = best else {
            return false;
        };
        let before = g.players[pid].era_score;
        let threshold = g.players[pid].golden_age_threshold;
        if g.apply(pid, &action).is_err() {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "Closing Golden Age via purchase in {} before turn {}",
            g.cities[&cid].name, end;
            "golden-age-closer: Era Score {before} -> {} of {threshold} for {price:.0}",
            g.players[pid].era_score);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closing_era_board(era_score: i64, normal: i64, golden: i64, turns_left: u32) -> Game {
        let mut g = Game::new_full(2, 32, 20, 71_409, 250, 0, false);
        g.turn = 40;
        g.world_era_countdown_end = Some(40 + turns_left);
        g.players[0].era_score = era_score;
        g.players[0].normal_age_threshold = normal;
        g.players[0].golden_age_threshold = golden;
        g.players[0].gold = 1500.0;
        g.players[0].gold_per_turn = 30.0;
        if g.player_city_ids(0).is_empty() {
            g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        }
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().golden_age_closer);
        assert!(!AdvancedAi::legacy().golden_age_closer);
        let mut ai = AdvancedAi::new();
        ai.enable_golden_age_closer();
        assert!(ai.golden_age_closer);
        ai.disable_golden_age_closer();
        assert!(!ai.golden_age_closer);
    }

    #[test]
    fn deadline_fires_only_when_normal_and_within_four_of_golden_and_era_closing() {
        let mut ai = AdvancedAi::new();
        ai.enable_golden_age_closer();

        // 2 points short of Golden Age, 2 turns left: fires.
        let near = closing_era_board(22, 12, 24, 2);
        assert_eq!(ai.golden_age_closing_deadline(&near, 0), Some(42));
        assert_eq!(
            AdvancedAi::new().golden_age_closing_deadline(&near, 0),
            None
        );

        // Already Golden: does not fire.
        let already = closing_era_board(24, 12, 24, 2);
        assert_eq!(ai.golden_age_closing_deadline(&already, 0), None);

        // Still below Normal Age (owned by age_closer_2): does not fire.
        let dark = closing_era_board(10, 12, 24, 2);
        assert_eq!(ai.golden_age_closing_deadline(&dark, 0), None);

        // Too far from Golden (> 4 points short): does not waste Gold.
        let far = closing_era_board(18, 12, 24, 2);
        assert_eq!(ai.golden_age_closing_deadline(&far, 0), None);

        // Era not closing yet: waits.
        let early = closing_era_board(22, 12, 24, 12);
        assert_eq!(ai.golden_age_closing_deadline(&early, 0), None);
    }

    #[test]
    fn buys_first_strategic_unit_to_close_golden_age() {
        let mut g = closing_era_board(23, 12, 24, 2);
        let cid = g.player_city_ids(0)[0];
        // Unlock Horseback Riding + give Horses so buying a Horseman triggers
        // `first_unit_using_resource:horses` (+1/+2 Era Score) and closes the
        // Golden Age!
        g.players[0].techs.insert(crate::name!("animal_husbandry"));
        g.players[0].techs.insert(crate::name!("horseback_riding"));
        *g.players[0]
            .strategic_resources
            .entry(crate::name!("horses"))
            .or_insert(0.0) += 40.0;
        // Ensure city center tile is clear for unit purchase.
        let pos = g.cities[&cid].pos;
        for uid in g.player_unit_ids(0) {
            if g.units[&uid].pos == pos {
                g.remove_unit(uid);
            }
        }
        g.board_written();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(!off.golden_age_moment_purchase(&mut g, 0, &plan));
        assert!(g.players[0].era_score < g.players[0].golden_age_threshold);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_golden_age_closer();
        assert!(
            on.golden_age_moment_purchase(&mut g, 0, &plan),
            "should buy strategic-resource unit to trigger Moment and reach Golden Age"
        );
        assert!(
            g.players[0].era_score >= g.players[0].golden_age_threshold,
            "era_score={} threshold={}",
            g.players[0].era_score,
            g.players[0].golden_age_threshold
        );
    }
}
