//! `idle-envoys-pay-the-confederation`: envoys the dividend scorer saves
//! still earn what they would earn once placed.
//!
//! With `envoy-building-dividends` on, `advanced_envoys` prices each
//! city-state only by a 1/3/6 type-bonus package or a takeover the pool on
//! hand can finish. When none is in reach it logs "Saving envoys for a
//! paying threshold" and stops. Two things that pay go uncounted:
//!
//! 1. Merchant Confederation pays `gold_per_envoy` Gold a turn for every
//!    placed Envoy (`Game::envoy_yields`). With the card slotted, an envoy
//!    left in the pool gives up that Gold every turn it waits.
//! 2. `bank-envoys` keeps a bounded reserve and spends the surplus on the
//!    best city-state. Its check runs after the dividend gate, so with both
//!    genes on the gate's `break` comes first and the bank never caps the pool.
//!
//! Live Lv 8 culture seats (8 of 40 reviewed games, e.g.
//! civvis-t7-20261204T065233Z): "Saving envoys for a paying threshold" was
//! logged 205 times from t45 to t183, with 1-5 envoys sitting idle for 20-30
//! turns at a time while Merchant Confederation was slotted (from t105).
//! civvis-t7-20261129T095619Z ended with 12 envoys unspent, twice the bank's
//! 6-Envoy reserve.
//!
//! With the gene on, every placement the dividend scorer prices also earns
//! the held card's Gold. A city-state with no paying package is worth
//! exactly that Gold, one point less where the seat is already securely
//! Suzerain or an ally shares the prize, so the envoy goes toward the
//! cheapest takeover first. Above the bank's reserve, the city-states with
//! no paying package are ranked by the shipped scorer, below every paying
//! package, and the surplus is placed instead of saved. Off by default, and
//! a no-op without `envoy-building-dividends`.

use super::*;

/// Encodes the shipped score of a city-state with no paying package below
/// every paying package (always positive). Shipped scores are clamped into
/// this band before the shift.
const SURPLUS_ENVOY_BAND: i64 = 100_000;

impl AdvancedAi {
    /// Value of one Gold-a-turn stream per placement from a slotted Merchant
    /// Confederation, on the dividend scorer's scale (`yield_value * 14`).
    /// 0 with the gene off or the card not held.
    pub(super) fn confederation_envoy_value(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
    ) -> i64 {
        if !self.idle_envoys_pay_the_confederation {
            return 0;
        }
        let gold = g.policy_effect(pid, "gold_per_envoy");
        if gold <= 0.0 {
            return 0;
        }
        let yields = Yields {
            gold,
            ..Yields::default()
        };
        // At least 2, so the one-point step for a settled city-state stays
        // positive.
        ((self.yield_value(yields, strategy) * 14.0).round() as i64).max(2)
    }

    /// Whether the pool holds more than `bank-envoys`' reserve. Always false
    /// with this gene or `bank-envoys` off.
    pub(super) fn envoys_above_the_bank_reserve(&self, g: &Game, pid: usize, reserve: i64) -> bool {
        self.idle_envoys_pay_the_confederation
            && self.bank_envoys
            && g.players[pid].envoys_free > reserve
    }

    /// One city-state's dividend score. `dividend` is the best affordable
    /// package (`None` when nothing pays), `shipped` the scorer without
    /// dividends, `settled` a city-state securely ours or shared by an ally.
    /// With `confederation == 0` and `surplus == false` (gene off) this is
    /// `dividend.unwrap_or(0)`.
    pub(super) fn envoy_savings_score(
        dividend: Option<i64>,
        shipped: i64,
        settled: bool,
        confederation: i64,
        surplus: bool,
    ) -> i64 {
        let paid = match dividend {
            Some(value) => value + confederation,
            None if confederation > 0 => (confederation - settled as i64).max(1),
            None => 0,
        };
        if surplus && paid <= 0 {
            shipped.clamp(1 - SURPLUS_ENVOY_BAND, SURPLUS_ENVOY_BAND - 1) - SURPLUS_ENVOY_BAND
        } else {
            paid
        }
    }

    /// The score to print for a placement: the shipped score when the
    /// surplus encoding chose the target.
    pub(super) fn envoy_savings_shown_score(score: i64, surplus: bool) -> i64 {
        if surplus && score < 0 {
            score + SURPLUS_ENVOY_BAND
        } else {
            score
        }
    }
}
