//! Keep the live plan's Trader searches for its private production forecasts.
use super::*;

impl Game {
    /// Each city about to finish its queue gets a private production preview.
    /// Pricing a rival's yields can otherwise trace every one of its routes on
    /// each copy. Keep the searches only on a direct clone, never on a freshly
    /// reconstructed host board whose city ids can have changed meaning.
    ///
    /// At the fork the tile order, topology, rules, tunnel network and city
    /// positions are identical. The copy gets its own write cursor and cache.
    /// As on the parent, every use goes through read_trade_ground for intervening
    /// changes and trade_ways for the current Trading Posts and research range.
    pub fn clone_for_live_orders(&self) -> Self {
        let mut board = self.clone();
        let previous = self.query_memo.trade_reaches.borrow();
        if !previous.kept.is_empty()
            && self
                .map
                .tiles
                .single_writes_since_state(previous.state)
                .is_some()
        {
            *board.query_memo.trade_reaches.get_mut() = previous.clone();
        }
        board
    }
}

#[cfg(test)]
mod tests;
