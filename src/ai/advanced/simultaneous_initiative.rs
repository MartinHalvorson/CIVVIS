//! Urgent first-tick combat and civilian-survival initiative for
//! `TurnStructure::Simultaneous` (`simultaneous-turn-initiative`).
//!
//! In sequential play a seat owns the board until `Action::EndTurn`, so running
//! research, production, treasury, and diplomacy passes before combat costs
//! nothing. Under simultaneous resolution (and CPL-FFA timed clocks), orders
//! compete on arrival order: a stationary `CityStrike` or `Ranged` volley that
//! destroys an enemy capturer outside a 0-HP city, or a one-step retreat that
//! pulls a threatened Settler/Builder out of capture range, must fire at the
//! front of the seat's turn batch before slow empire planning.

use super::*;

/// Maximum urgent defensive/retreat inputs issued at the start of a
/// simultaneous turn.
const DEFENSE_INITIATIVE_BUDGET: usize = 4;

/// Total combined initiative budget (defense + CPL-FFA local frontier assault)
/// at the start of a simultaneous turn.
const TOTAL_INITIATIVE_BUDGET: usize = 8;

impl AdvancedAi {
    pub(super) fn take_simultaneous_turn_initiative(
        &self,
        g: &mut Game,
        pid: usize,
    ) -> (
        crate::ai::ffa_tactics::DefenseReport,
        crate::ai::ffa_tactics::AssaultReport,
    ) {
        let no_defense = crate::ai::ffa_tactics::DefenseReport::default();
        let no_assault = crate::ai::ffa_tactics::AssaultReport::default();
        if !self.simultaneous_turn_initiative
            || g.turn_structure != crate::setup::TurnStructure::Simultaneous
            || self.base.minor
            || self.base.barb
            || !g.at_war_with_a_major(pid)
        {
            return (no_defense, no_assault);
        }
        let defense = crate::ai::ffa_tactics::defend(g, pid, DEFENSE_INITIATIVE_BUDGET);
        if defense.refused > 0 || g.duel_trades != Some(crate::game::DuelTrades::CplFfa) {
            return (defense, no_assault);
        }
        let remaining = TOTAL_INITIATIVE_BUDGET.saturating_sub(defense.attempted);
        if remaining == 0 {
            return (defense, no_assault);
        }
        let assault = crate::ai::ffa_tactics::assault(g, pid, remaining);
        (defense, assault)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameOptions;
    use crate::setup::{BaseRuleset, TurnStructure};

    fn simultaneous_breach_board(turn_structure: TurnStructure) -> (Game, u32, u32) {
        let mut g = Game::new_with(GameOptions {
            base_ruleset: BaseRuleset::CplPractice,
            turn_structure,
            barbarians: false,
            handicap_exempt: (0..3).collect(),
            ..GameOptions::new(3, 36, 20, 42_452, 250, 0)
        });
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            *tile = crate::world::Tile::new(tile.pos);
            tile.terrain = crate::name!("grassland");
        }
        let home = (1, 10);
        let capital = g.place_city(0, home, None);
        g.place_city(1, (13, 10), None);
        g.place_city(2, (25, 10), None);
        g.record_contact(0, 1);
        g.record_contact(0, 2);
        g.at_war.insert((0, 1));
        g.turn = 45;
        g.current = 0;
        g.cities.get_mut(&capital).unwrap().hp = 0;
        g.spawn_test_unit("crossbowman", 0, home);
        let taker = g.spawn_test_unit("warrior", 1, (2, 10));
        g.units.get_mut(&taker).unwrap().hp = 33;
        (g, capital, taker)
    }

    #[test]
    fn gene_is_registered_and_off_by_default() {
        let ai = AdvancedAi::new();
        assert!(!ai.simultaneous_turn_initiative);
        assert!(
            super::super::genes::GENES
                .iter()
                .any(|gene| gene.tag == "simultaneous-turn-initiative"),
            "simultaneous-turn-initiative must be registered in GENES"
        );
    }

    #[test]
    fn sequential_turns_remain_untouched_even_when_armed() {
        let (mut g, _capital, taker) = simultaneous_breach_board(TurnStructure::Sequential);
        let mut ai = AdvancedAi::new();
        ai.enable_simultaneous_turn_initiative();
        let (defense, assault) = ai.take_simultaneous_turn_initiative(&mut g, 0);
        assert_eq!(defense.applied, 0);
        assert_eq!(assault.applied, 0);
        assert!(g.units.contains_key(&taker));
    }

    #[test]
    fn simultaneous_breach_fires_urgent_defense_volley_at_turn_start() {
        let (mut unarmed_game, _capital, unarmed_taker) =
            simultaneous_breach_board(TurnStructure::Simultaneous);
        let unarmed = AdvancedAi::new();
        let (unarmed_def, _) = unarmed.take_simultaneous_turn_initiative(&mut unarmed_game, 0);
        assert_eq!(unarmed_def.applied, 0);
        assert!(unarmed_game.units.contains_key(&unarmed_taker));

        let (mut armed_game, capital, armed_taker) =
            simultaneous_breach_board(TurnStructure::Simultaneous);
        let mut armed = AdvancedAi::new();
        armed.enable_simultaneous_turn_initiative();
        let (armed_def, _) = armed.take_simultaneous_turn_initiative(&mut armed_game, 0);
        assert_eq!(armed_def.applied, 1);
        assert_eq!(armed_def.refused, 0);
        assert!(
            !armed_game.units.contains_key(&armed_taker),
            "urgent crossbowman volley should eliminate the 33-HP city capturer before slow empire passes"
        );
        assert_eq!(armed_game.cities[&capital].owner, 0);
    }
}
