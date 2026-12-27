//! `religion-founder-heads-for-the-ocean`: a coastal Religion founder with a
//! rival still to meet researches Cartography ahead of its other peacetime goals.
//!
//! **Why.** A Religious victory needs a majority of the cities of every living
//! rival, and on Continents two of five rivals stand across water that no ship
//! crosses before Cartography. `religion-seat-charts-the-rivals` makes each step
//! toward it worth more and, with two charged spreaders waiting, a named goal.
//! That comes late: the Religion seats of the filmed Hot Seat games of
//! 2026-12-24 and 25 learned it between turns 94 and 100, ten to nineteen turns
//! after Buttress, and the seat of `rhai5-ffa-20261225T042810Z` had met nobody
//! by turn 100.
//!
//! **What it does.** From the founding until Cartography is known, Cartography
//! is the research goal behind a siege breaker, an Aqueduct's Engineering and
//! the air surge, and ahead of the standing army's upgrades and the economy. It stands
//! aside in a war with a major, in Recovery, with a city under threat, while a
//! raider is about to strike, on dry land, and once every rival is met. The
//! rolling era window does not hold it: with one Ancient technology missing the
//! window ends short of Cartography, and the seat would clear six unrelated
//! technologies between Buttress and the crossing.
//!
//! **Measured** on the Prince Hot Seat table (three of our seats against three
//! of RHAI v5's, Continents, Online), 400 paired tables on fresh maps
//! (2026-12-25, seeds 8200000, an earlier form, and 8400000): 343 tables won with it and 343
//! without, and in the 325 won both ways our win comes 3.1 turns sooner
//! (z 2.9; 116 sooner, 81 later). The Religion seat itself wins by Religion as
//! often as before (69 against 71), so what it buys is time, not wins.

use super::*;

impl AdvancedAi {
    /// Whether this seat's research goes to Cartography now. See the module.
    pub(super) fn religion_founder_needs_the_ocean(&self, g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        // SCRATCH HX_OCEAN: 1 the gene, 2 also for a rival met without a city on
        // our map and through a war.
        let how = hx_ocean();
        let missing = BasicAi::contact_fleet_missing_majors(g, pid);
        (self.religion_founder_heads_for_the_ocean || how > 0)
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && player.religion.is_some()
            && !player.techs.contains(&crate::name!("cartography"))
            && (how > 1 || !g.at_war_with_a_major(pid))
            && missing.0 + if how > 1 { missing.1 } else { 0 } > 0
            && BasicAi::empire_is_coastal(g, pid)
    }
}

fn hx_ocean() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("HX_OCEAN").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
}

#[cfg(test)]
mod tests;
