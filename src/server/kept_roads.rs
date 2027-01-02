//! The rivals' roads to victory, kept while units walk.
//!
//! Every answer to a person's order says how likely the civilizations they
//! have met are to win, and that is read off every living major's victory
//! clocks: the yields of all their cities, every tourism race, every city
//! still to convert. It was a quarter of the engine's work for an order
//! (docs/VIEWER_SMOOTHNESS.md, "A walk does not read every rival again").
//!
//! A unit's step takes none of that from a rival or gives it. So in a played
//! world the rivals' clocks stand from one answer to the next while units walk
//! and nothing is written in the chronicle. The person's own are read for every
//! answer, since a unit that leaves a city or enters one can change its yields.
//! Any other order, and any other request that could change the world, has all
//! of them read again.

use super::*;
#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;

/// The clocks of the last answer, where the next one may use them.
///
/// Only a host that forgets them before whatever else can change its world may
/// keep them, so they are kept once it has said so ([`Self::keep`]). Of the
/// two hosts the browser's does; the socket server reads them every time.
#[derive(Default)]
pub(super) struct KeptRoads {
    keeps: bool,
    last: RefCell<Option<VictoryClocks>>,
    /// How many answers read every rival's clocks.
    #[cfg(test)]
    whole_readings: Cell<usize>,
}

impl KeptRoads {
    pub(super) fn keep(&mut self) {
        self.keeps = true;
    }

    pub(super) fn forget(&mut self) {
        self.last.take();
    }

    /// Every living major's clocks, for the person in seat 0.
    pub(super) fn read(&self, game: &Game) -> VictoryClocks {
        let clocks = match self.last.take() {
            Some(mut kept) => {
                if let Some(own) = kept.get_mut(&0) {
                    *own = AdvancedAi::victory_clocks(game, 0);
                }
                kept
            }
            None => {
                #[cfg(test)]
                self.whole_readings.set(self.whole_readings.get() + 1);
                victory_clocks(game)
            }
        };
        if self.keeps {
            self.last.replace(Some(clocks.clone()));
        }
        clocks
    }
}

/// Whether a request leaves the kept clocks standing: a read, or an order, which
/// says for itself what it was ([`Session::act`]).
#[cfg(any(test, all(target_arch = "wasm32", not(feature = "embedded-orders"))))]
pub(super) fn stand_through(method: &str, path: &str) -> bool {
    method == "GET"
        || matches!(
            path,
            "/action" | "/travel" | "/route" | "/forecast" | "/shop" | "/intel"
        )
}

/// How far the chronicle has come: it drops its oldest lines once it is long,
/// so its length alone does not tell.
pub(super) fn last_line(game: &Game) -> (usize, Option<(u32, usize, String)>) {
    let events = &game.chronicle.events;
    let last = events.last();
    (
        events.len(),
        last.map(|event| (event.turn, event.player, event.text.clone())),
    )
}

#[cfg(test)]
mod tests;
