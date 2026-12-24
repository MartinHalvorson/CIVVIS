//! `stalled-capital-keeps-the-food-focus`: on the native Civ VI seat, the
//! capital's Food focus taken by the growth recovery (#4003) at zero surplus
//! is not released by the settler pump in the opening.
//!
//! **The finding (live T11/T12, 2026-12-13/14, 145 games).** Under the live
//! `food-focus-grows-the-small-city`, `civvis_orders` both asked for the
//! capital's Food focus and released it inside one turn 29 times, in the
//! opening (through `CAPITAL_PUMP_UNTIL`, turn 60): the first frame finds
//! the capital at exactly zero surplus and sends `FAVOR_FOOD`; the next
//! frame finds it favoured, now growing because of the focus, and the pump
//! rule (`widened && settler_pump && surplus > 0`) sends `RELEASE_FOOD`. The
//! favour then reads back unchanged, so the retry waits four turns and the
//! turn always ends released. 212 capital-turns of those 145 games stood at
//! exactly zero surplus with no focus by turn 60.
//!
//! Deity Mali `civvis-t12-20261214T025926Z` is the plainest: Niani stood at
//! two citizens from turn 8 to turn 63 on a surplus of zero (growth turns
//! -1), working 1-Food mines while a 4-Food tile went unworked, and flipped
//! nine times (t8, 12, 16, 44, 48, 52, ...). At turn 75 it held two cities
//! against the rivals' 6 and 8, and 11 technologies against 23 and 27.
//!
//! **Why it is safe to keep.** Through turn 60 the capital is the settler
//! pump whatever it trains, so the widened request never reaches it, and
//! the deficit rescue never reaches a pump city. A Food focus the bridge
//! holds on the capital in the opening was therefore taken by #4003 at zero
//! surplus. Version three's own note says such a capital keeps that focus;
//! the release read the focus's own surplus as growth.
//!
//! **What it does.** With the gene on, the pump release passes over the
//! capital through turn 60. The focus is still released as before when
//! Housing room falls under two, at six citizens, from turn 130, or when the
//! city is damaged; a capital that never stalled never gets the focus. Any
//! other city training a Settler is unchanged. The simulator issues no
//! city-focus orders, so the gene acts only on the native seat. Off, nothing
//! changes.

use super::*;

impl AdvancedAi {
    /// `stalled-capital-keeps-the-food-focus`: whether `civvis_orders` keeps
    /// the opening capital's stall focus. See the module notes.
    pub fn stalled_capital_keeps_the_food_focus(&self) -> bool {
        self.stalled_capital_keeps_the_food_focus
    }
}
