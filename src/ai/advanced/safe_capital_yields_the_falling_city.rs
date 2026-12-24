//! `safe-capital-yields-the-falling-city` (opt-in): when our capital cannot
//! fall within two enemy turns, the Defend row of another city of ours that
//! can is served first.
//!
//! **Why (live Prince to Deity runs of 2026-12-12..13).** The objective board
//! serves its rows in rank order, and `capital-keeps-its-defender`, in the
//! default genome, moves the capital's Defend row to the top of every board
//! that has one, "so a secondary city under fire ranks behind the capital".
//! Of the 130 non-capital cities we lost, 36 fell while that rule had ranked
//! the capital ahead of them in their last five turns and the defend hold
//! read the capital as safe ("no fall within two enemy turns"); 20 of those
//! cities' rows were left with no force at all. Losses were the cities lost:
//! 14 of 20 Emperor-and-above standard losses lost a city, against 4 of 14
//! wins.
//! - `civvis-t12-20261213T161154Z` (Immortal, Science): Georgia declared at
//!   t87. At t93 the board read "Defend Majapahit (need 314, force of 10,
//!   deadline 27) · Defend Tuban (need 401, force of 1, deadline 2) · Defend
//!   Makassar (need 326, no force)", and the hold read Majapahit "no fall
//!   within two enemy turns" while Tuban and Makassar "can fall within two
//!   enemy turns". Makassar fell at t98 and Tuban at t100, from 6 cities to
//!   4. The seat lost a Science race to Georgia, 12 cities to 4.
//!
//! **What it does.** After the board's own ranking and the capital's
//! promotion, when our capital's Defend row is on the board and the visible
//! capturers cannot take the capital within two enemy turns
//! ([`AdvancedAi::city_capture_soon`], the defend hold's own reading), every
//! Defend row of another city of ours ranked behind the capital whose city
//! they can take within two enemy turns moves ahead of the capital, urgent,
//! in its existing order. The capital's row keeps its urgency and comes
//! next, and its Relieve still follows it. The native screens that run
//! later (a duel robot, a siege pair, the duel capital's guard) still put a
//! capital they see threatened first.
//!
//! The reading is the hold's: the visible enemy soldiers at war within its
//! radius, each one's reach, and the city's health and walls. Nothing a
//! human in the seat could not see. With the gene off nothing is read.

use super::objective_board::{Objective, ObjectiveKey};
use super::*;

impl AdvancedAi {
    /// `safe-capital-yields-the-falling-city`: see the module docs.
    pub(super) fn safe_capital_yields_the_falling_city(
        &mut self,
        g: &Game,
        pid: usize,
        rows: &mut Vec<Objective>,
    ) {
        if !self.safe_capital_yields_the_falling_city {
            return;
        }
        let ours = |cid: u32, capital: bool| {
            g.cities
                .get(&cid)
                .is_some_and(|city| city.owner == pid && city.is_capital == capital)
        };
        let Some((index, capital)) =
            rows.iter()
                .enumerate()
                .find_map(|(index, row)| match row.key {
                    ObjectiveKey::Defend(cid) if ours(cid, true) => Some((index, cid)),
                    _ => None,
                })
        else {
            return;
        };
        if self.city_capture_soon(g, pid, capital) {
            return;
        }
        let falling: Vec<usize> = rows
            .iter()
            .enumerate()
            .skip(index + 1)
            .filter_map(|(at, row)| match row.key {
                ObjectiveKey::Defend(cid)
                    if ours(cid, false) && self.city_capture_soon(g, pid, cid) =>
                {
                    Some(at)
                }
                _ => None,
            })
            .collect();
        if falling.is_empty() {
            return;
        }
        let mut moved: Vec<Objective> = falling.iter().rev().map(|at| rows.remove(*at)).collect();
        moved.reverse();
        let names: Vec<String> = moved.iter().map(|row| row.label.clone()).collect();
        let capital_name = rows[index].label.clone();
        for (offset, mut row) in moved.into_iter().enumerate() {
            row.urgent = true;
            rows.insert(index + offset, row);
        }
        think!(self.journal(), Military, Decision,
            "{} can fall within two enemy turns: its defense ranks ahead of {}'s", names.join(", "), capital_name;
            "safe-capital-yields-the-falling-city: no visible capturer takes {} within two enemy turns", capital_name);
    }
}

#[cfg(test)]
mod tests;
