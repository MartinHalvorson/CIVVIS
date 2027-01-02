//! Three rules of the league's table of ten, for a table where the rivals have a bonus.
//!
//! On level terms a Science seat sends its Traders to Pingala's city
//! (`league_hub.rs`, 4.7 more wins of 100), lays its Industrial Zones and Aqueducts out for
//! each other (`production_first/zone_layout.rs`, 4.0) and goes for the Colosseum early
//! (`league_colosseum.rs`, 4.8). Each answers only where it was measured, so none of them
//! acts in a Series 5 game, where the computer players are Emperor and we are Prince. What
//! they use is the same there: the title, the plots and the Wonder pay whoever holds them.
//!
//! Each gene opens one of the three to a seat at such a table that plays for Science, for
//! Domination or for nothing yet. A seat on Religion or Culture keeps its own order.

use super::*;

impl AdvancedAi {
    /// Whether this seat may play the rules the league's Science seats play, whatever bonus
    /// the others have.
    fn plays_the_league_at_any_level(&self, g: &Game, pid: usize) -> bool {
        g.base_ruleset.uses_bbg()
            && g.victory_conditions.science
            && !self.base.minor
            && !self.base.barb
            && self.large_no_barbarians_planning_game(g)
            && Self::many_rivals_without_teams(g, pid)
            && !matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Religion | VictoryTarget::Culture | VictoryTarget::Diplomacy)
            )
    }

    /// See `big-table-routes-meet-at-pingala`.
    pub(super) fn gathers_its_routes_at_any_level(&self, g: &Game, pid: usize) -> bool {
        self.big_table_routes_meet_at_pingala && self.plays_the_league_at_any_level(g, pid)
    }

    /// See `big-table-zones-pay-each-other`.
    pub(super) fn lays_out_its_zones_at_any_level(&self, g: &Game, pid: usize) -> bool {
        self.big_table_zones_pay_each_other && self.plays_the_league_at_any_level(g, pid)
    }

    /// See `big-table-takes-the-colosseum`.
    pub(super) fn wants_the_colosseum_at_any_level(&self, g: &Game, pid: usize) -> bool {
        self.big_table_takes_the_colosseum && self.plays_the_league_at_any_level(g, pid)
    }
}

#[cfg(test)]
mod tests;
