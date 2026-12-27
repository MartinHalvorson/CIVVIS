//! `architect-governors-buy-districts`: use Moksha's `divine_architect` (Faith)
//! and Reyna's `contractor` (Gold) to instant-buy Spaceports and core specialty
//! districts above treasury/upkeep reserves across every planning lane.
//!
//! **Why.** `Game::legal_purchase_actions` already exposes `Action::BuyDistrict`
//! for both Moksha (`faith_purchase_districts`) and Reyna
//! (`gold_purchase_districts`), and the live Civ VI bridge translates
//! `BuyDistrict` cleanly. Yet the general Gold purchase pass skips
//! `currency != "gold"` (so Moksha's Faith district purchases are ignored
//! outside `score-sprints-to-the-tally`), and Reyna's Gold purchases compete
//! without dedicated Spaceport / high-leverage district priority. Instant-buying
//! a Spaceport or core district with idle late-game Faith or surplus Gold saves
//! 10-16 turns of Production immediately.
//!
//! **What the gene does.** When enabled on a planning controller outside
//! `GrandStrategy::Recovery` and without a threatened city:
//! 1. Fast-paths out in O(cities) when no city hosts an established governor
//!    with `faith_purchase_districts` or `gold_purchase_districts`.
//! 2. Scans legal `Action::BuyDistrict` offers in safe, recently unattacked
//!    cities, respecting Culture Rock Band Faith reserves (`culture_band_bank`),
//!    Religion Faith buffer, and Gold upkeep/defense floors
//!    (`purchase_upkeep_floor`).
//! 3. Ranks affordable offers by `production_value` plus tier priority
//!    (`spaceport` > `government_plaza`/`diplomatic_quarter` > core specialty
//!    districts, preferring Faith over Gold when both are available) and buys
//!    at most one district per turn.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Gold buffer kept above the upkeep/defense floor before Gold-buying a district.
const ARCHITECT_GOLD_BUFFER: f64 = 200.0;

/// Faith buffer kept for a Religious seat before Faith-buying a non-Holy-Site district.
const ARCHITECT_RELIGION_FAITH_BUFFER: f64 = 150.0;

fn district_tier_bonus(family: &str) -> f64 {
    match family {
        "spaceport" => 2_500.0,
        "government_plaza" | "diplomatic_quarter" => 900.0,
        "campus" | "industrial_zone" | "theater_square" | "holy_site" | "commercial_hub"
        | "harbor" | "encampment" => 400.0,
        _ => 0.0,
    }
}

impl AdvancedAi {
    /// Buy up to one Spaceport or core specialty district with Faith (Moksha
    /// `divine_architect`) or surplus Gold (Reyna `contractor`) above safety
    /// reserves. Exact no-op while the gene is off.
    pub(super) fn buy_architect_districts(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.architect_governors_buy_districts
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let has_architect = city_ids.iter().any(|&cid| {
            g.governor_effect(pid, cid, crate::name!("faith_purchase_districts")) > 0.0
                || g.governor_effect(pid, cid, crate::name!("gold_purchase_districts")) > 0.0
        });
        if !has_architect {
            return;
        }

        let best: Option<(f64, u32, Name, Pos, String, f64, Action)> = {
            let _memo = g.query_memo();
            let counts = self.counts(g, pid);
            let culture_bank = self.culture_band_bank(g, pid);
            let gold_reserve = self.purchase_upkeep_floor(
                g,
                pid,
                self.base
                    .reserve_floor
                    .max(self.threatened_city_gold_floor(g, pid, plan)),
            ) + ARCHITECT_GOLD_BUFFER;
            let science_lane = g.victory_conditions.science
                && (plan.strategy == GrandStrategy::Science
                    || self.active_victory_target(g) == Some(VictoryTarget::Science));
            let religion_lane = plan.strategy == GrandStrategy::Religion
                || self.active_victory_target(g) == Some(VictoryTarget::Religion);
            let faith_bank = g.players[pid].faith;
            let gold_bank = g.players[pid].gold;
            let gold_gpt = g.players[pid].gold_per_turn;

            let mut best_pick: Option<(f64, u32, Name, Pos, String, f64, Action)> = None;
            for action in g.legal_purchase_actions(pid) {
                let Action::BuyDistrict {
                    city,
                    district,
                    pos,
                    ref currency,
                } = action
                else {
                    continue;
                };
                let Some(city_ref) = g.cities.get(&city) else {
                    continue;
                };
                if city_ref.last_attacked > 0 && g.turn.saturating_sub(city_ref.last_attacked) <= 4
                {
                    continue;
                }
                let family = g.district_family(district);
                let tier_bonus = district_tier_bonus(family.as_str());
                if tier_bonus <= 0.0 {
                    continue;
                }
                let Some(price) = g.purchase_quote(pid, &action) else {
                    continue;
                };
                if !price.is_finite() || price <= 0.0 {
                    continue;
                }
                let is_spaceport = family == "spaceport";
                let affordable_above_reserve = match currency.as_str() {
                    "faith" => {
                        let mut reserve = if is_spaceport || family == "theater_square" {
                            0.0
                        } else {
                            culture_bank
                        };
                        if religion_lane && family != "holy_site" {
                            reserve = reserve.max(ARCHITECT_RELIGION_FAITH_BUFFER);
                        }
                        faith_bank - price + f64::EPSILON >= reserve
                    }
                    "gold" => {
                        (gold_gpt >= 0.0 || is_spaceport)
                            && gold_bank - price + f64::EPSILON >= gold_reserve
                    }
                    _ => false,
                };
                if !affordable_above_reserve {
                    continue;
                }
                let item = Item::District { district, pos };
                let base_val = self.production_value(g, pid, city, &item, plan, &counts);
                if base_val <= 0.0 && !(is_spaceport && science_lane) {
                    continue;
                }
                let currency_bonus = if currency == "faith" { 250.0 } else { 0.0 };
                let score = base_val.max(0.0) + tier_bonus + currency_bonus;
                let replace = match &best_pick {
                    None => true,
                    Some((b_score, b_city, b_dist, b_pos, b_cur, ..)) => score
                        .total_cmp(b_score)
                        .then_with(|| b_city.cmp(&city))
                        .then_with(|| b_dist.cmp(&district))
                        .then_with(|| b_pos.cmp(&pos))
                        .then_with(|| b_cur.cmp(currency))
                        .is_gt(),
                };
                if replace {
                    best_pick = Some((score, city, district, pos, currency.clone(), price, action));
                }
            }
            best_pick
        };

        if let Some((score, city, district, _pos, currency, price, action)) = best {
            let city_name = g.cities[&city].name.clone();
            if g.apply(pid, &action).is_ok() {
                think!(
                    self.journal(),
                    Economy,
                    Decision,
                    "Buying {} in {} via Architect Governor",
                    plain(district.as_str()),
                    city_name;
                    "architect-governors-buy-districts: {price:.0} {currency} (score {score:.0})"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn architect_fixture(governor: &str, promotion: &str) -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 198_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cid = g.player_city_ids(0)[0];
        g.turn = 20;
        g.cities.get_mut(&cid).unwrap().pop = 7;
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].faith = 4_000.0;
        g.players[0].gold = 4_000.0;
        g.players[0].gold_per_turn = 40.0;
        g.players[0].governor_roster.insert(
            governor.to_string(),
            crate::game::GovernorState {
                city: Some(cid),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::from([promotion.to_string()]),
            },
        );
        g.board_written();
        (g, cid)
    }

    fn sci_plan(turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn architect_governors_buy_districts_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().architect_governors_buy_districts);
        assert!(!AdvancedAi::legacy().architect_governors_buy_districts);

        let (mut g, cid) = architect_fixture("moksha", "divine_architect");
        let plan = sci_plan(g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_architect_governors_buy_districts();
        frozen.set_rival_rules_frozen();
        let before = g.cities[&cid].districts.len();
        frozen.buy_architect_districts(&mut g, 0, &plan);
        assert_eq!(g.cities[&cid].districts.len(), before);
    }

    #[test]
    fn moksha_buys_campus_with_faith_and_reyna_buys_with_gold_above_reserves() {
        let (mut g_faith, cid_f) = architect_fixture("moksha", "divine_architect");
        let plan = sci_plan(g_faith.turn);

        // Off stays inert.
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut g_off = g_faith.clone();
        off.buy_architect_districts(&mut g_off, 0, &plan);
        assert!(g_off.cities[&cid_f].districts.is_empty());

        // On buys Campus with Faith under Moksha.
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_architect_governors_buy_districts();
        let faith_before = g_faith.players[0].faith;
        on.buy_architect_districts(&mut g_faith, 0, &plan);
        assert!(
            g_faith.cities[&cid_f]
                .districts
                .iter()
                .any(|(d, _)| g_faith.district_family(*d) == "campus"),
            "Moksha should Faith-buy Campus"
        );
        assert!(g_faith.players[0].faith < faith_before);

        // Recovery posture blocks architect purchases.
        let (mut g_rec, cid_r) = architect_fixture("moksha", "divine_architect");
        let rec_plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            ..sci_plan(g_rec.turn)
        };
        on.buy_architect_districts(&mut g_rec, 0, &rec_plan);
        assert!(g_rec.cities[&cid_r].districts.is_empty());

        // Reyna Contractor Gold-buys Campus above reserve.
        let (mut g_gold, cid_g) = architect_fixture("reyna", "contractor");
        let gold_before = g_gold.players[0].gold;
        on.buy_architect_districts(&mut g_gold, 0, &plan);
        assert!(
            g_gold.cities[&cid_g]
                .districts
                .iter()
                .any(|(d, _)| g_gold.district_family(*d) == "campus"),
            "Reyna should Gold-buy Campus"
        );
        assert!(g_gold.players[0].gold < gold_before);
    }
}
