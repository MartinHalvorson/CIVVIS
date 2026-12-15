//! `attack-goes-once-a-turn` (opt-in, live bridge only): a melee ATTACK the
//! seat sent in one frame of a host turn is not sent again, for the same unit
//! at the same plot, in a later frame of the same turn. The rule and its
//! evidence live with the order channel,
//! `src/bin/civvis_orders/attack_once_a_turn.rs`; this is the switch it
//! reads. A native board has no frames and nothing here changes it.

use super::*;

impl AdvancedAi {
    /// Whether `attack-goes-once-a-turn` is on, for the live bridge.
    pub fn attack_goes_once_a_turn_enabled(&self) -> bool {
        self.attack_goes_once_a_turn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn the_gene_is_registered_opt_in_and_ships_off() {
        crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
            "attack-goes-once-a-turn",
            |ai| ai.attack_goes_once_a_turn,
        );
        let mut ai = AdvancedAi::new();
        assert!(!ai.attack_goes_once_a_turn_enabled());
        ai.enable_attack_goes_once_a_turn();
        assert!(ai.attack_goes_once_a_turn_enabled());
        ai.disable_attack_goes_once_a_turn();
        assert!(!ai.attack_goes_once_a_turn_enabled());
    }
}
