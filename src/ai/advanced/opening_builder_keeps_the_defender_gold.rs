//! `opening-builder-keeps-the-defender-gold`: the opening Builder purchase
//! (`gold-buys-the-opening-builder`) leaves the watched capital's defender
//! Gold in the bank, as the tile, Trader and backlog Builder buyers already do
//! under `watched-capital-keeps-its-defender-gold`.
//!
//! **Why (live T11, `civvis-t11-20261205T110703Z`, Lv 8 Deity Mali duel).**
//! The reserve read China at 3.4x our power near the unwalled capital with a
//! defender missing and journalled "65 of 111 Gold stays for them, the tile,
//! Trader and Builder buys spend the rest". The same turn (t20)
//! `gold-buys-the-opening-builder` spent 100 Gold of its 111 budget on a
//! Builder: its budget is the bank above the upkeep floor and never read the
//! reserve. The treasury held 11-35 Gold from then on. China's two Warriors
//! and two Archers stood at Niani's door from t24, when the capital's door
//! leg (`capital-walls-before-the-surprise`) buys a defender above the floor,
//! and it had nothing to buy with. War came at t27, Niani fell at t29 and the
//! game was lost by Conquest, the earliest end of the T11 benchmark.
//!
//! **What it does.** With the gene on, the opening Builder's budget is the
//! bank above the upkeep floor less [`AdvancedAi::watched_capital_defender_reserve`].
//! The reserve is zero unless `watched-capital-keeps-its-defender-gold` reads
//! a watched, unwalled capital short of its garrison, so outside that watch
//! nothing changes. The Builder is bought once the bank covers both, or once
//! the watch lapses (Walls, a full garrison, no soldier seen). A purchase the
//! reserve holds back is journalled.
//!
//! Off, nothing changes. Journal: "opening-builder-keeps-the-defender-gold:".

use super::*;

impl AdvancedAi {
    /// The Gold the opening Builder purchase leaves for the watched capital's
    /// defenders. Zero with the gene off.
    pub(super) fn opening_builder_defender_reserve(&self, g: &Game, pid: usize) -> f64 {
        if !self.opening_builder_keeps_the_defender_gold {
            return 0.0;
        }
        self.watched_capital_defender_reserve(g, pid)
    }

    /// Journal a Builder the reserve held back: one priced within the bank
    /// above the floor but not above the reserve too.
    pub(super) fn note_opening_builder_held_for_the_defender(
        &self,
        city: &str,
        price: f64,
        budget: f64,
        reserve: f64,
    ) {
        think!(self.journal(), Economy, Detail,
            "The opening Builder waits for the capital's defender Gold";
            "opening-builder-keeps-the-defender-gold: {city}'s Builder costs {price:.0} Gold; \
             {reserve:.0} of the {budget:.0} above the floor stays for the watched capital's \
             missing defender(s)");
    }
}

#[cfg(test)]
mod tests;
