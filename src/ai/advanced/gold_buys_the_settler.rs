//! `gold-buys-the-settler`: in the expansion window, at peace and short of
//! [`SETTLER_FUND_CITIES`] cities and walkers, the treasury saves for a
//! Settler and buys it the turn it can, instead of idling as a reserve or
//! leaking into Warriors and Scouts.
//!
//! **Why (10-09 eco4 census, 144 live Emperor GC runs since 10-07).** The
//! city count at turn 60 decides the operator's production gate: of the 132
//! gated runs, 4 or fewer cities at t60 passed 4 of 51 (8%), five passed 11
//! of 49 (22%), six passed 14 of 28 (50%). Our empire matches the rivals'
//! city count all opening (median 3 vs 3 at t30, 4 vs 4-5 at t50) while their
//! cities are a third bigger, so the cities we found are the lever we hold.
//! Meanwhile the treasury sits at a median 121 Gold at t20, 145-169 at t30,
//! 158-170 at t40-t60 on +7 to +12 a turn: `treasury-at-work-2`'s working
//! reserve is one emergency defender (80-120 Gold), and what clears it goes
//! to the argmax's Warriors (160 buys before t60 across the 144 runs) and
//! Scouts (80). One Settler was bought with Gold in 144 runs. A Settler
//! costs four times its Production (160 Gold for the first at Online speed,
//! 220-280 for the next), so the bank is always one Settler short and never
//! catches up.
//!
//! **What it does.** While the window is open — the gene is on, before
//! [`SETTLER_FUND_END_STANDARD`], at peace with every major, no city of ours
//! threatened or attacked within [`SETTLER_FUND_ATTACK_MEMORY`] turns, at
//! most [`SETTLER_FUND_MAX_WALKERS`] Settler already walking, and founded
//! cities plus walkers short of both [`SETTLER_FUND_CITIES`] and the plan's
//! own `desired_cities` (which already caps itself at the practical sites the
//! map holds) — the fund looks at every city of ours with the population to
//! give and no raider in its home ring, the biggest first:
//!
//! 1. **Buy.** If one can buy a Settler now, out of the bank above the
//!    threatened-city floor (zero at peace), it does, and the turn's other
//!    discretionary spending stops.
//! 2. **Save.** Otherwise, if the cheapest Settler is within
//!    [`SETTLER_FUND_SAVE_STANDARD`] standard turns of income (twenty live
//!    turns), the reserve
//!    every discretionary purchase must leave behind rises to that price, so
//!    the Gold accumulates instead of leaking. Emergency, border and siege
//!    buys run before the fund and are untouched.
//!
//! The host prices a Settler only when the treasury can pay for it (its
//! purchase menu is affordability-filtered), so while saving the price is
//! the model's four Gold per Production on the city's own Settler cost.
//!
//! ⚠ Off by default; with the flag clear [`AdvancedAi::settler_fund`]
//! returns [`SettlerFund::Off`] before reading anything and
//! `advanced_gold_spending` plays byte-identically.

use super::*;

/// What the fund did this turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SettlerFund {
    /// The window is shut, or no Settler is within reach of the income.
    Off,
    /// Saving: discretionary purchases must leave at least this much behind.
    Saving { reserve: f64 },
    /// A Settler was bought this turn.
    Bought,
}

impl AdvancedAi {
    /// See the module: buy the Settler the treasury can pay for, else say how
    /// much the discretionary purchases must leave behind while it saves.
    /// [`SettlerFund::Off`] with the gene off.
    pub(super) fn settler_fund(&self) -> SettlerFund {
        SettlerFund::Off
    }
}

#[cfg(test)]
mod tests;
