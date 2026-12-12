//! `overdue-settler-widens-its-reach`: an overdue Settler with no legal site
//! within four tiles takes the best legal site within ten, held as the
//! four-tile site is, instead of going back to the far search.
//!
//! ## The live mistake (2026-12-11)
//!
//! Twelve live Deity games (Online speed, 12-05 to 12-12) were read Settler
//! by Settler from `events.jsonl`: 81 Settlers built after the first, 70
//! founded. Every one out of a city for under twenty turns founded (69 of
//! 69 not lost). Of the twelve that walked twenty turns or more, **four
//! founded**: five were captured and three were still walking when the game
//! ended, 59 to 119 turns after they left. They did not stand still. They
//! walked back and forth between two tiles:
//!
//! - `civvis-t11-20261211T232732Z` (Rome): Settler 3014686, t93 to the end at
//!   t184. (29,3)/(25,2) in four-turn cycles from t142 to t158, then
//!   (44,15)/(44,16) from t174 to t183. No Settler was ordered and no city
//!   founded in those 91 turns.
//! - `civvis-t11-20261212T002226Z` (China): Settler 1966095, t77 to t196.
//!   The host refused its site three times (t89-t91), and it was on land
//!   and overdue from t101 to t133 without founding.
//! - `civvis-t11-20261208T043815Z`: Settler 3866629, t125 to t184;
//!   (51,22)/(51,23) t129-t135 and (24,35)/(25,34) t161-t165, the host
//!   answering `move_no_path`.
//!
//! All three games ran `overdue-settler-founds-what-it-reaches` and
//! `overdue-clock-counts-the-held-turns`. Past its clock the overdue step
//! takes the best legal site within [`OVERDUE_SETTLER_RADIUS`] (four) tiles
//! and holds it, but when none lies that close it returns `None`, and the
//! ordinary search takes the Settler back. That search ranks the far sites
//! afresh every turn, sets one aside for step risk, names another, and the
//! Settler walks between them.
//!
//! ## What the gene does
//!
//! When the four-tile search finds nothing, the overdue Settler looks
//! [`OVERDUE_SETTLER_WIDE_RADIUS`] tiles out. It uses the same legality and
//! Loyalty guards (`settler_legal_sites_within`), the same charge per tile
//! of walk and no value floor, and takes the best site. That site is held
//! by the overdue step exactly as a four-tile one is: stepped toward safely,
//! founded on arrival, released at the hold limit and set aside. A wide
//! search that finds nothing is not asked again from the same tile for
//! [`OVERDUE_WIDE_RECHECK_TURNS`] turns. A site within four tiles is always
//! preferred, and an embarked Settler is left as before. Off, every path is
//! byte-identical.
//!
//! [`OVERDUE_SETTLER_RADIUS`]: super::settler_walk_deadline::overdue::OVERDUE_SETTLER_RADIUS

use super::settler_walk_deadline::SETTLER_WALK_DEADLINE_STEP_MARGIN;
use super::AdvancedAi;
use crate::game::Game;
use crate::Pos;

/// How far the overdue Settler looks when nothing lies within four tiles:
/// five turns of a Settler's walk on open ground, half the overdue hold.
pub(super) const OVERDUE_SETTLER_WIDE_RADIUS: i32 = 10;

/// Turns before a wide search that found nothing is asked again from the
/// same tile. A Settler that moves is asked at once.
pub(super) const OVERDUE_WIDE_RECHECK_TURNS: u32 = 5;

impl AdvancedAi {
    /// The best legal site within [`OVERDUE_SETTLER_WIDE_RADIUS`] tiles and
    /// its worth net of the walk, asked only when the four-tile search came
    /// back empty. `None` with the gene off, when nothing legal lies that
    /// close, or when the same tile found nothing within the recheck.
    pub(super) fn overdue_settler_wide_site(
        &mut self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, f64)> {
        if !self.overdue_settler_widens_its_reach {
            return None;
        }
        let here = g.units[&uid].pos;
        self.overdue_wide_empty
            .retain(|other, _| g.units.contains_key(other));
        if let Some((pos, turn)) = self.overdue_wide_empty.get(&uid) {
            if *pos == here && g.turn < turn + OVERDUE_WIDE_RECHECK_TURNS {
                return None;
            }
        }
        let best = self
            .settler_legal_sites_within(g, pid, uid, OVERDUE_SETTLER_WIDE_RADIUS)
            .into_iter()
            .filter(|pos| *pos != here || g.can_found_city(uid))
            .map(|pos| {
                let walk = f64::from(g.wdist(here, pos));
                (
                    pos,
                    self.settle_value(g, pid, pos) - SETTLER_WALK_DEADLINE_STEP_MARGIN * walk,
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        if best.is_none() {
            self.overdue_wide_empty.insert(uid, (here, g.turn));
        } else {
            self.overdue_wide_empty.remove(&uid);
        }
        best
    }
}

#[cfg(test)]
mod tests;
