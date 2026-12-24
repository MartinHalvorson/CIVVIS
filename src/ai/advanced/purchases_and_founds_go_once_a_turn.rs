//! `purchases-and-founds-go-once-a-turn` (opt-in, live bridge only): a later
//! frame of a host turn sends no Gold purchase while its board still shows the
//! Gold from before an earlier frame's purchase, and no FOUND_CITY an earlier
//! frame sent for the same Settler on the same site. The rule and its evidence
//! live with the order channel,
//! `src/bin/civvis_orders/purchases_and_founds_once_a_turn.rs`; this is the
//! switch it reads. A native board has no frames and nothing here changes it.

use super::*;

impl AdvancedAi {
    /// Whether `purchases-and-founds-go-once-a-turn` is on, for the live
    /// bridge.
    pub fn purchases_and_founds_go_once_a_turn_enabled(&self) -> bool {
        self.purchases_and_founds_go_once_a_turn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn the_gene_is_registered_opt_in_and_ships_off() {
        crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
            "purchases-and-founds-go-once-a-turn",
            |ai| ai.purchases_and_founds_go_once_a_turn,
        );
        let mut ai = AdvancedAi::new();
        assert!(!ai.purchases_and_founds_go_once_a_turn_enabled());
        ai.enable_purchases_and_founds_go_once_a_turn();
        assert!(ai.purchases_and_founds_go_once_a_turn_enabled());
        ai.disable_purchases_and_founds_go_once_a_turn();
        assert!(!ai.purchases_and_founds_go_once_a_turn_enabled());
    }
}
