//! Keep the live plan's Trader searches for its private production forecasts.
use super::*;

impl Game {
    /// Each city about to finish its queue gets a private production preview.
    /// Pricing a rival's yields can otherwise trace every one of its routes on
    /// each copy. Keep the searches only on a direct clone, never on a freshly
    /// reconstructed host board whose city ids can have changed meaning.
    ///
    /// At the fork the tile order, topology, rules, tunnel network and city
    /// positions are identical. The copy gets its own write cursor, and searches of
    /// its own as soon as its ground is another. As on the parent, every use goes
    /// through read_trade_ground for intervening changes and trade_ways for the
    /// current Trading Posts and research range.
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

    /// A finishing city can be the first one to ask where a new Trader
    /// could go. Pass its searches on to the next queue preview of this
    /// same plan. Never take the child's writes, even at the same tile.
    pub(crate) fn keep_forecast_routes(&self, preview: &mut Self) {
        let routes = preview.query_memo.trade_reaches.get_mut();
        if routes.state != 0
            && routes.state == self.map.tiles.state_id()
            && routes.state == preview.map.tiles.state_id()
            && !routes.kept.is_empty()
        {
            *self.query_memo.trade_reaches.borrow_mut() = std::mem::take(routes);
        }
    }
}

#[cfg(test)]
mod tests;
