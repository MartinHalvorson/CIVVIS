//! Two rules for a faster opening in simulated games, both opt-in.
//!
//! **Why.** The rules that took caution out of civilian moves are among the
//! strongest the tournament has found: `builders-work-through-raiders` is worth
//! 2.2 points of wins, `settler-founds-close-to-home` 1.2 and
//! `settler-turns-home-at-once` 1.4 with 0.19 more cities at turn 75
//! (2026-12-27). `near-home-walk-keeps-out-of-reach`, which put some caution
//! back, saved half a Settler a game and won nothing. These go one step on:
//!
//! - `settlers-walk-through-raiders`: neither a site nor a step of the way to it
//!   is priced for the Barbarians near it.
//! - `civilians-ignore-raiders`: no civilian reads a raider's reach, so none
//!   flees, shelters or waits for a guard on its account.
//!
//! Both hold only while no major is at war with the seat: an army that comes for
//! a Settler is worth a detour. Neither plays on a live Civilization VI board,
//! whose Barbarians take far more Settlers.
//!
//! **Not a third rule: one Settler more under way.** Twelve games (2026-12-27)
//! show the pipeline full in 4 to 10% of the seat-turns from turn 30 to 70, with
//! four cities held of the ten wanted. The cities start something else: 5 to 12%
//! of their builds are Settlers, and a rule that made it more (+0.6 cities at
//! turn 60) won no more games. A Settler is worth about its price, so what pays
//! is one that founds sooner.

use super::AdvancedAi;
use crate::game::Game;

impl AdvancedAi {
    /// `settlers-walk-through-raiders`: the seat's Settlers price no danger.
    pub(super) fn settlers_take_the_risk(&self, g: &Game, pid: usize) -> bool {
        self.settlers_walk_through_raiders && self.only_barbarians_threaten(g, pid)
    }

    /// `civilians-ignore-raiders`: the seat's civilians read no raider's reach.
    pub(super) fn civilians_take_the_risk(&self, g: &Game, pid: usize) -> bool {
        self.civilians_ignore_raiders && self.only_barbarians_threaten(g, pid)
    }

    fn only_barbarians_threaten(&self, g: &Game, pid: usize) -> bool {
        !self.plays_as_a_live_seat(g, pid) && !g.at_war_with_a_major(pid)
    }
}

#[cfg(test)]
mod tests;
