//! `duel-capital-keeps-the-guard`: in a two-player game our original capital
//! keeps a standing guard while the rival is at war with us or fields at least
//! our military power.
//!
//! In a duel the rival's Domination needs exactly one city, our original
//! capital, so the turn it falls is the turn we lose. The board only opens a
//! Defend row for a city under visible pressure, so at peace the capital has no
//! row and the army stands wherever its last campaign, escort or reserve left
//! it. A Deity rival's surprise war then reaches the capital before a relief
//! column can.
//!
//! **Why (live T11, 2026-12-04/05).**
//! - Deity duels went 1 for 42 on 2026-12-05; 33 of the losses were the
//!   rival's Conquest, most within 2 to 10 turns of its declaration (war at
//!   t120 and the capital lost at t122, 80 to 85, 92 to 96, 114 to 120).
//! - On the turn the rival declared, in 17 of 33 of those games one soldier
//!   of ours or none stood within two tiles of the capital, while most of the
//!   army stood more than six away: `20261205T224033Z` 17 soldiers, none near
//!   and all 17 far; `201943Z` 13 with none near and 11 far; `134848Z` 13
//!   with none near. In 9 of them the capital was the first city we lost.
//! - `civvis-t11-20261205T134848Z`: at t120 the board held Defend Győr,
//!   Destroy 2 of artillery (7 units, far east) and Defend Tatabánya, and no
//!   row for Buda. Buda's row opened at t121; the 10 units it drew were 20%
//!   ready, and the capital fell at t122.
//!
//! **What the gene does.** With the gene on, in a two-player game whose rules
//! leave only Domination and Score (`DangerField::native_duel_city_trade`),
//! while we hold our original capital and the one rival major is at war with
//! us or fields at least our military power (`Game::military_power`):
//! - the capital's Defend row is on the board every turn, past the pressure
//!   gate;
//! - it asks for a third of the board's land pool, at least
//!   [`GUARD_MIN_BODIES`] and at most [`GUARD_MAX_BODIES`] bodies, a melee
//!   unit and a ranged one, on top of whatever strength the visible threat
//!   already asks for;
//! - it draws those bodies from anywhere: an ordinary Defend row that is not
//!   urgent takes only units already within `THREAT_RELIEF_RADIUS`, which is
//!   exactly the army this gene must call home;
//! - it ranks first ([`AdvancedAi::duel_capital_guard_first`]); at war it is
//!   also urgent, so it may draw from lower rows;
//! - at peace its members walk to within [`GUARD_POST_RADIUS`] of the capital
//!   and hold there ([`AdvancedAi::duel_capital_guard_post`]). The unit pass
//!   reads the board's forces only at war: in peacetime every soldier takes
//!   the staging, errand and wander steps, so without this step the row's
//!   force is drawn but never moves.
//!
//! Off, nothing changes. Grep the journal for `duel-capital-keeps-the-guard:`.

#[allow(unused_imports)]
use crate::ai::knobs::KClamp as _;
use super::*;

/// How near the capital a guard member stands at peace.
#[allow(non_snake_case)]
#[inline(always)]
fn GUARD_POST_RADIUS() -> i32 { crate::ai::knobs::i(777, 2) }

/// The fewest bodies the guard asks for.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn GUARD_MIN_BODIES() -> usize { crate::ai::knobs::z(775, 2) }
/// The most bodies the guard asks for.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn GUARD_MAX_BODIES() -> usize { crate::ai::knobs::z(774, 4) }
/// The share of the board's pool the guard asks for, as a divisor.
#[allow(non_snake_case)]
#[inline(always)]
fn GUARD_POOL_DIVISOR() -> usize { crate::ai::knobs::z(776, 3) }

impl AdvancedAi {
    /// Our original capital, when the duel guard holds it: the gene is on,
    /// the game is a native two-player Domination and Score duel, and the one
    /// living rival major is at war with us or fields at least our military
    /// power. `None` otherwise.
    pub(super) fn duel_capital_guard(&self, g: &Game, pid: usize) -> Option<u32> {
        if !self.duel_capital_keeps_the_guard
            || !super::super::battle_planner::DangerField::native_duel_city_trade(g, pid)
        {
            return None;
        }
        let mut rivals = g
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major());
        let rival = match (rivals.next(), rivals.next()) {
            (Some(rival), None) => rival.id,
            _ => return None,
        };
        if !g.is_at_war(pid, rival) && g.military_power(rival) < g.military_power(pid) {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].is_capital && g.cities[cid].original_owner == pid)
    }

    /// The bodies the guard asks for out of a board pool of `pool` units.
    pub(super) fn duel_capital_guard_bodies(pool: usize) -> usize {
        (pool / GUARD_POOL_DIVISOR()).kclamp(GUARD_MIN_BODIES(), GUARD_MAX_BODIES())
    }

    /// At peace, a member of the guard's force walks to within
    /// [`GUARD_POST_RADIUS`] of the capital and holds there. `None` for every
    /// other unit, with the gene off, and at war (the force's own orders
    /// apply then).
    pub(in crate::ai::advanced) fn duel_capital_guard_post(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.objective_board {
            return None;
        }
        let capital = self.duel_capital_guard(g, pid)?;
        let key = ObjectiveKey::Defend(capital);
        if !self
            .objective_board_state
            .forces
            .iter()
            .any(|force| force.objective_key == key && force.units.contains(&uid))
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.linked_to.is_some() || g.is_embarked(unit) {
            return None;
        }
        let center = g.cities.get(&capital)?.pos;
        let distance = g.wdist(unit.pos, center);
        let next = (distance > GUARD_POST_RADIUS())
            .then(|| g.route_step(uid, center, GUARD_POST_RADIUS()))
            .flatten()
            .filter(|&next| g.can_move(uid, next));
        // A guard that cannot advance this frame still holds, rather than
        // letting a lower step send it away on the errand the row prevents.
        let acted = match next {
            Some(next) => self.base.path_move(g, pid, uid, next),
            None => self.base.fortify_or_stop(g, pid, uid),
        };
        if acted {
            crate::think!(self.journal(), Military, Detail,
                "A guard keeps to the original capital";
                "duel-capital-keeps-the-guard: {} tile(s) out; in a two-player game the capital's fall ends the game",
                distance;
                center);
        }
        Some(acted)
    }

    /// The guard's row first. Run after every other reordering of the
    /// board, since in a duel this city is the game.
    pub(super) fn duel_capital_guard_first(
        &self,
        g: &Game,
        pid: usize,
        capital: Option<u32>,
        rows: &mut Vec<Objective>,
    ) {
        let Some(capital) = capital else { return };
        let Some(index) = rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Defend(capital))
        else {
            return;
        };
        let at_war = g
            .players
            .iter()
            .any(|other| other.id != pid && !other.is_minor && g.is_at_war(pid, other.id));
        rows[index].urgent |= at_war;
        if index == 0 {
            return;
        }
        let passed: Vec<String> = rows[..index]
            .iter()
            .map(|row| format!("{} {}", row.kind.as_str(), row.label))
            .collect();
        let row = rows.remove(index);
        crate::think!(self.journal(), Military, Decision,
            "{} keeps its guard: the original capital ranks first", row.label;
            "duel-capital-keeps-the-guard: in a two-player game this city's fall ends the game; {}; ahead of {}",
            if at_war { "at war" } else { "the rival fields at least our power" },
            passed.join(", "));
        rows.insert(0, row);
    }
}

#[cfg(test)]
#[path = "duel_capital_keeps_the_guard_tests.rs"]
mod tests;
