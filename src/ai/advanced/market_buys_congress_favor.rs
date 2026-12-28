//! `market-buys-congress-favor`: converts surplus peacetime Gold into
//! Diplomatic Favor through fair market deals (`quick_deals`) once the World
//! Congress is open (`world_era >= 2`), prioritizing purchases from our
//! highest-DVP and highest-Favor major rivals.
//!
//! **Why.** `Game::quick_deals` exposes market-priced 10-Favor purchases from
//! every met major holding at least 20 Favor, yet `diplomacy.rs` filters out
//! `"favor"` buys on quoted boards for non-Culture lanes and never buys Favor
//! inside `clear_surplus_market_deals`. Every 10 Diplomatic Favor bought from
//! a Congress rival produces a **20-Favor swing** (+10 for us, -10 from them)
//! on regular World Congress resolutions and World Leader votes, while keeping
//! a strict Gold reserve so upgrades and emergency purchases stay funded.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). On planning seats
//! with Diplomatic Victory on, outside `GrandStrategy::Recovery`, from the
//! Medieval Era (`world_era >= 2`) onward, when either aiming at Diplomacy,
//! holding `>= 8` DVP, or holding `< 120` Favor:
//! - Closes up to two pure lump-Gold-for-Favor market purchases per turn while
//!   treasury Gold stays above a safe reserve (320 Gold at peace, 650 Gold at
//!   major war) and price per Favor is at most 18 Gold.
//! - Never offers Gold per turn, luxuries, strategics, Great Works, or cities.
//! - Never sends Gold to our active war target or an imminent match-point
//!   non-Diplomatic runaway (`progress >= 85` unless `dvp >= 12`).
//! - Ranks sellers by `(rival_dvp, rival_favor_tier, lowest_price_per_favor)`
//!   so we drain Diplomatic Favor from the biggest Congress rival first.

use super::*;

const FAVOR_BUY_GOLD_RESERVE_PEACE: f64 = 320.0;
const FAVOR_BUY_GOLD_RESERVE_WAR: f64 = 650.0;
const FAVOR_BUY_MAX_PRICE_PER_FAVOR: f64 = 18.0;
const FAVOR_BUY_MAX_DEALS_PER_TURN: usize = 2;
const FAVOR_BUY_DVP_FLOOR: i64 = 8;
const FAVOR_BUY_LOW_BANK: f64 = 120.0;

impl AdvancedAi {
    /// See the module: spend surplus lump Gold above a safety reserve to buy
    /// Diplomatic Favor from major rivals once World Congress is open. Exact
    /// no-op while the gene is off.
    pub(super) fn buy_congress_favor_from_market(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.market_buys_congress_favor
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !g.victory_conditions.diplomatic
            || g.world_era < 2
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let diplo_focus = plan.strategy == GrandStrategy::Diplomacy
            || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        if !diplo_focus
            && g.players[pid].dvp < FAVOR_BUY_DVP_FLOOR
            && g.players[pid].diplomatic_favor >= FAVOR_BUY_LOW_BANK
        {
            return;
        }
        let reserve = if g.at_war_with_a_major(pid) {
            FAVOR_BUY_GOLD_RESERVE_WAR
        } else {
            FAVOR_BUY_GOLD_RESERVE_PEACE
        };
        for _ in 0..FAVOR_BUY_MAX_DEALS_PER_TURN {
            let treasury = g.players[pid].gold;
            if treasury <= reserve {
                break;
            }
            let best = g
                .quick_deals(pid)
                .into_iter()
                .filter(|deal| {
                    deal.category == "favor"
                        && deal.direction == "buy"
                        && deal.request.diplomatic_favor > 0.0
                        && deal.offer.gold > 0.0
                        && deal.offer.gold_per_turn <= 0.0
                        && deal.offer.diplomatic_favor <= 0.0
                        && deal.offer.resources.is_empty()
                        && deal.offer.great_works.is_empty()
                        && deal.offer.captured_spies.is_empty()
                        && deal.offer.cities.is_empty()
                        && !deal.offer.open_borders
                        && deal.offer.gold / deal.request.diplomatic_favor
                            <= FAVOR_BUY_MAX_PRICE_PER_FAVOR
                        && treasury >= reserve + deal.offer.gold
                        && g.players
                            .get(deal.partner)
                            .is_some_and(|other| other.alive && other.is_major())
                        && !g.is_at_war(pid, deal.partner)
                        && Some(deal.partner) != plan.target_player
                        && (self.rival_victory_pressure(g, deal.partner).progress < 85
                            || g.players[deal.partner].dvp >= 12)
                })
                .max_by(|left, right| {
                    let l_dvp = g.players[left.partner].dvp;
                    let r_dvp = g.players[right.partner].dvp;
                    let l_fav = g.players[left.partner].diplomatic_favor;
                    let r_fav = g.players[right.partner].diplomatic_favor;
                    let l_unit = left.offer.gold / left.request.diplomatic_favor;
                    let r_unit = right.offer.gold / right.request.diplomatic_favor;
                    l_dvp
                        .cmp(&r_dvp)
                        .then_with(|| l_fav.total_cmp(&r_fav))
                        .then_with(|| r_unit.total_cmp(&l_unit))
                        .then_with(|| right.partner.cmp(&left.partner))
                });
            let Some(deal) = best else {
                break;
            };
            let partner = deal.partner;
            let got_favor = deal.request.diplomatic_favor;
            let paid_gold = deal.offer.gold;
            if !self.base.close_quick_deal(g, pid, deal) {
                break;
            }
            think!(self.journal(), Diplomacy, Decision,
                "Bought {:.0} Diplomatic Favor from {} for {:.0} Gold",
                got_favor, g.players[partner].civ, paid_gold;
                "market-buys-congress-favor: bank {:.0} Favor, {:.0} Gold left",
                g.players[pid].diplomatic_favor, g.players[pid].gold);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::tests::wonder_plan;
    use super::*;

    fn favor_market_board(gold: f64, world_era: usize) -> Game {
        let mut g = Game::new_full(2, 24, 16, 93_001, 300, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let c0 = g.units[&s0].pos;
        g.found_city_for(0, c0, None);
        let s1 = g
            .player_unit_ids(1)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let p1_pos = g.units[&s1].pos;
        g.found_city_for(1, p1_pos, None);
        g.record_contact(0, 1);
        g.victory_conditions.diplomatic = true;
        g.world_era = world_era;
        g.players[0].gold = gold;
        g.players[0].diplomatic_favor = 20.0;
        g.players[1].diplomatic_favor = 60.0;
        g.players[1].dvp = 8;
        g
    }

    #[test]
    fn market_buys_congress_favor_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("market-buys-congress-favor", |ai| {
            ai.market_buys_congress_favor
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.market_buys_congress_favor);
    }

    #[test]
    fn buys_favor_from_rival_when_treasury_exceeds_reserve_in_medieval_plus() {
        let mut g = favor_market_board(900.0, 2);
        let t = g.turn;
        let plan = wonder_plan(GrandStrategy::Diplomacy, t);

        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        let mut untouched = g.clone();
        off.buy_congress_favor_from_market(&mut untouched, 0, &plan);
        assert!((untouched.players[0].diplomatic_favor - 20.0).abs() < 1e-6);

        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_market_buys_congress_favor();
        on.buy_congress_favor_from_market(&mut g, 0, &plan);

        assert!(
            g.players[0].diplomatic_favor >= 30.0,
            "expected Favor bought from rival, got {}",
            g.players[0].diplomatic_favor
        );
        assert!(g.players[1].diplomatic_favor <= 50.0);
        assert!(g.players[0].gold >= FAVOR_BUY_GOLD_RESERVE_PEACE);
    }

    #[test]
    fn respects_gold_reserve_pre_congress_era_and_recovery() {
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_market_buys_congress_favor();

        // Below Gold reserve
        let mut low_gold = favor_market_board(250.0, 2);
        let t1 = low_gold.turn;
        on.buy_congress_favor_from_market(
            &mut low_gold,
            0,
            &wonder_plan(GrandStrategy::Diplomacy, t1),
        );
        assert!((low_gold.players[0].diplomatic_favor - 20.0).abs() < 1e-6);

        // Before Medieval era (World Congress not yet open)
        let mut early = favor_market_board(900.0, 1);
        let t2 = early.turn;
        on.buy_congress_favor_from_market(
            &mut early,
            0,
            &wonder_plan(GrandStrategy::Diplomacy, t2),
        );
        assert!((early.players[0].diplomatic_favor - 20.0).abs() < 1e-6);

        // Recovery posture
        let mut rec = favor_market_board(900.0, 2);
        let t3 = rec.turn;
        on.buy_congress_favor_from_market(&mut rec, 0, &wonder_plan(GrandStrategy::Recovery, t3));
        assert!((rec.players[0].diplomatic_favor - 20.0).abs() < 1e-6);
    }
}
