//! What rivals' cities yield, worked out once for all the forecasts of one frame.
//!
//! The live seat asks for the next build of every city that finishes one this turn, each on a
//! board of its own. The culture floor (`ai/advanced/yield_floors.rs`) weighs the empire
//! against every other major, so each of those boards derived every city in the world again: a
//! third of the yields of a frame of the recorded assault of 2026-12, for the same answer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use super::{Game, Yields};

/// The yields that boards cloned from one unchanged parent have found their rivals' cities to
/// have. The caller holds it for no longer than it borrows the parent.
#[derive(Default)]
pub struct ForecastYields(Mutex<BTreeMap<u32, Yields>>);

impl ForecastYields {
    pub(crate) fn get(&self, cid: u32) -> Option<Yields> {
        self.0.lock().unwrap().get(&cid).copied()
    }

    pub(super) fn keep(&self, cid: u32, yields: Yields) {
        self.0.lock().unwrap().insert(cid, yields);
    }
}

impl Game {
    /// Keep rivals' yields ([`Game::keep_rival_yields`]) and share them with the other forecasts
    /// from the same parent. For a clone nothing but `current` was written on yet.
    ///
    /// The board reads and fills the store until something is dropped from what it keeps of its
    /// rivals or a tile is written. From then on it differs from its parent in more than the
    /// acting seat's own affairs, and derives what it asks for itself.
    pub(crate) fn share_rival_yields(&mut self, others: &Arc<ForecastYields>) {
        self.keep_rival_yields(true);
        // A clone has derived nothing under its tiles yet. Asking would drop what it keeps, once.
        let epoch = self.map.tiles.epoch();
        self.query_memo.kept_answer_for_epoch(epoch);
        self.query_memo.rival_yields.get_mut().whole = true;
        self.query_memo.forecast_yields = Some((self.map.tiles.state_id(), Arc::clone(others)));
    }

    /// Keep the acting seat's yields as well from here on, and go on keeping its rivals'.
    /// [`Game::keep_own_yields`] would drop those too.
    pub(crate) fn keep_yields_for_a_forecast(&mut self) {
        if !self.query_memo.keeps_rival_yields.get() {
            self.keep_rival_yields(true);
        }
        self.query_memo.own_yields.get_mut().clear();
        self.query_memo.keeps_own_yields.set(true);
    }

    /// The store that answers for `cid` on this board as it stands. Ask after
    /// `Game::kept_yields_for`, which drops what a written tile made stale.
    pub(super) fn shared_rival_yields(&self, cid: u32) -> Option<&ForecastYields> {
        let (state, shared) = self.query_memo.forecast_yields.as_ref()?;
        (*state != 0
            && *state == self.map.tiles.state_id()
            && self.query_memo.rival_yields.borrow().whole
            && self.cities.get(&cid)?.owner != self.current)
            .then_some(&**shared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;

    fn neighbours() -> (Game, u32, u32) {
        let mut game = Game::new_full(2, 42, 24, 48551, 250, 0, true);
        let ours = game.found_city_for(0, (8, 10), None);
        let theirs = game.found_city_for(1, (31, 10), None);
        game.current = 0;
        (game, ours, theirs)
    }

    fn forecast(game: &Game, shared: &Arc<ForecastYields>) -> Game {
        let mut board = game.clone_for_live_orders();
        board.share_rival_yields(shared);
        board
    }

    /// A yield no city has, to tell an answer of the store from a derived one.
    fn marked() -> Yields {
        Yields {
            culture: 4321.0,
            ..Yields::default()
        }
    }

    #[test]
    fn a_forecast_reads_what_another_found_of_a_rival_and_never_of_its_own_city() {
        let (game, ours, theirs) = neighbours();
        let shared = Arc::new(ForecastYields::default());
        let first = forecast(&game, &shared);
        assert_eq!(first.city_yields(theirs), game.city_yields(theirs));
        assert_eq!(first.city_yields(ours), game.city_yields(ours));
        assert_eq!(shared.get(theirs), Some(game.city_yields(theirs)));
        assert_eq!(shared.get(ours), None);

        shared.keep(theirs, marked());
        shared.keep(ours, marked());
        let mut second = forecast(&game, &shared);
        second.keep_yields_for_a_forecast();
        assert_eq!(second.city_yields(theirs), marked());
        assert_eq!(second.city_yields(ours), game.city_yields(ours));
        // A clone of a forecast is not one.
        assert_eq!(second.clone().city_yields(theirs), game.city_yields(theirs));
    }

    #[test]
    fn a_forecast_that_changed_more_than_its_own_queues_stops_sharing() {
        let (game, ours, theirs) = neighbours();
        let shared = Arc::new(ForecastYields::default());
        shared.keep(theirs, marked());

        let mut queued = forecast(&game, &shared);
        let item = queued
            .producible_items(0, ours)
            .into_iter()
            .find(|item| matches!(item, crate::game::Item::Unit { .. }))
            .expect("a new city can train a unit");
        queued
            .apply(0, &Action::Produce { city: ours, item })
            .unwrap();
        assert_eq!(queued.city_yields(theirs), marked());

        let mut written = forecast(&game, &shared);
        written.board_written();
        assert_eq!(written.city_yields(theirs), game.city_yields(theirs));

        let mut dug = forecast(&game, &shared);
        let site = dug.cities[&theirs].pos;
        dug.map.tiles.get_mut(&site).unwrap().fallout_until = 0;
        assert_eq!(dug.city_yields(theirs), game.city_yields(theirs));

        let mut met = forecast(&game, &shared);
        met.query_memo.rival_yields.get_mut().forget_city(theirs);
        assert_eq!(met.city_yields(theirs), game.city_yields(theirs));
        // None of them told the others what they found.
        assert_eq!(shared.get(theirs), Some(marked()));
    }
}
