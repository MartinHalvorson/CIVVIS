//! `sim-seat-reads-the-settler-lens`: the simulated seat reads the board's
//! settler lens, as the live seat reads Civilization VI's.
//!
//! Every founding guard asks a Loyalty forecast of the site
//! (`settle_site_forecast_revolt`): it founds the city on a clone of the
//! seat's decision view and reads its Loyalty rate. On the live bridge that
//! forecast takes the nearby-city pressure from Civilization VI's own settler
//! lens (`Map.GetContinentPlotsLoyalty()`, exported while the seat holds a
//! Settler; see `Game::native_settlement_pressure`), which knows every city.
//! A simulated seat had no such reading: its view holds only the rival cities
//! it has seen, at the population they had when last seen.
//!
//! **Why (2026-12-13, Deity proxy).** With the live force-on extras the seat
//! lost +0.58 cities a game to Loyalty revolts (78 paired seeds, z+4.2). In 29
//! replays with a founding log, 5 of the 6 revolting cities whose founding was
//! logged stood on a site the board read at -1.7 to -23 Loyalty a turn while
//! the view read +5.7 to +17: the view held one of the eight rival cities
//! within nine tiles of one site, two of six of another (a 17-pop city among
//! the missing). 12 of 62 foundings were fooled so. They revolted 7 to 66
//! turns later and joined the rival.
//!
//! **What the gene does.** While the seat holds a Settler, each frame's view
//! gets `observed_settlement_loyalty`: for every revealed land plot, the
//! nearby-city pressure a one-Citizen city founded there would feel, from
//! every city on the board (`Game::board_settler_lens`, the same rule the
//! engine applies to a city). Every forecast then reads it, as on the live
//! path. Only `ai::player::take_turn` (the simulated seat) sets it; the live
//! bridge keeps Civilization VI's reading.
//!
//! Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether `sim-seat-reads-the-settler-lens` is on, for the simulated
    /// seat's frame (`ai/player.rs`).
    pub(crate) fn sim_seat_reads_the_settler_lens_on(&self) -> bool {
        self.sim_seat_reads_the_settler_lens
    }
}
