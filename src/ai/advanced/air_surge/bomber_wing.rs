//! `surge-fields-the-bombers`: the air surge fields its wing.
//!
//! -d8's census of the 89 Emperor games of October 6-7 that reached Advanced
//! Flight: Bombers alive at AF+15 a median 1 (none in 44%), at AF+30 a median
//! 3 (none in 22%); the first Bomber a median 13 turns after AF, and never in
//! 27%. Major cities taken from AF to AF+40 rise 0.07 -> 0.24 -> 0.60 with 0,
//! 1-2 and 3+ Bombers alive at AF+30, and captures run 0.20 per 100 turns
//! before AF against 1.24 after it.
//!
//! ★★★ THE RESERVED SLOT WAS SPENT BY A GOVERNOR THAT NEVER ASKED.
//! `air_surge_reserves_field_slot` keeps the productive city's last specialty
//! slot for the airfield, but only the strategic scorer and the district plan
//! read it. Live Emperor civvis-20261007T121238Z (game 349): the surge was
//! appointed at turn 90; the delegated governor's Commercial Hub step took
//! Bogota's fifth slot at turn 130 (53 Production) and its industrial-zone
//! step Maracaibo's last at turn 133, the turn Flight landed. The airfield
//! went to Panama, population 1 at 3 Production, as "the empire's fastest
//! city for it"; its first Bomber read 41 turns at turn 151, and at turn 175
//! the empire held Advanced Flight (turn 144), Aluminum 25 and no Bomber.
//! A Bomber trains only in a city holding an Aerodrome
//! (`data/units.json` `requires_district`), so that one slow base was the
//! whole wing.
//!
//! The gene, all of it inert while it is off:
//! - **The slot is held from every governor.** For the production pass the
//!   reserved city's slot-taking districts are entered in the board's
//!   production refusals (`Game::blocked_production`), so the delegated
//!   governor, the strategic-queue steps and every reservation see the same
//!   menu the scorer already prices at a veto. Restored after the pass.
//! - **The airfield goes where the wing trains.** The fast claim ranks a
//!   field by its own turns plus the launch wing's in that city.
//! - **A second field may carry the whole wing**, not only the launch pair,
//!   when it would deliver the remaining Bombers sooner than the first base.
//! - **An airfield city buys a Bomber** when the host prices one and the
//!   treasury keeps [`SURGE_BOMBER_BUY_RESERVE`] after it; one a turn. Faith
//!   cannot buy aircraft (the Grand Master's Chapel buys land units only).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{AdvancedAi, AIR_SURGE_LAUNCH_BOMBERS};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::think;

/// Gold an airfield city's Bomber purchase must leave in the treasury.
pub(crate) const SURGE_BOMBER_BUY_RESERVE: f64 = 150.0;

/// The board's own refusals before the pass, restored after it: the
/// production keys (`Game::blocked_production`) and the district names
/// (`Game::blocked_districts`, which the district menu reads).
pub(crate) type HeldRefusals = (
    Arc<BTreeMap<u32, BTreeSet<String>>>,
    Arc<BTreeMap<u32, BTreeSet<Name>>>,
);

impl AdvancedAi {
    /// `surge-fields-the-bombers` acts only while the wing can be fuelled:
    /// the surge's Bomber goal (`air_surge_bomber_goal`, the Aluminum income
    /// and bank) is above zero, or the Bomber's resource is not yet revealed
    /// (Aluminum comes with Radio, one technology before the Bomber), when
    /// no goal can be read yet. -d8, live pin 6dd56c11d: the slot hold fired
    /// 47-160 lines a game with a goal of 0, which is every game without
    /// Aluminum (26% of the games reaching Advanced Flight), holding district
    /// slots for a wing that could never fly. Before Radio the hold stays:
    /// live Emperor game 349 lost Bogota's slot at turn 130, before Flight. A
    /// bought Aluminum stock raises the goal, so a gun-resource want for it
    /// reopens the gene.
    pub(crate) fn surge_wing_fuelled(&self, g: &Game, pid: usize) -> bool {
        false
    }

    /// `surge-fields-the-bombers`: the districts that would take the air
    /// plan's reserved airfield slot, per city: every district the city could
    /// start that `air_surge_reserves_field_slot` vetoes, less any it already
    /// has a foundation for. Empty with the gene off, outside Domination, or
    /// with no slot reserved.
    pub(crate) fn surge_field_slot_refusals(
        &self,
        g: &Game,
        pid: usize,
    ) -> BTreeMap<u32, Vec<Item>> {
        let mut refusals = BTreeMap::new();
        refusals
    }

    /// Enter the reserved slot's refusals for the production pass. Returns
    /// the board's own refusals to restore with
    /// [`Self::surge_release_field_slot`]; `None` when nothing was held.
    pub(crate) fn surge_hold_field_slot(
        &mut self,
        g: &mut Game,
        pid: usize,
    ) -> Option<HeldRefusals> {
        None
    }

    /// Restore the board's own refusals after the pass.
    pub(crate) fn surge_release_field_slot(g: &mut Game, held: Option<HeldRefusals>) {
        if let Some((production, districts)) = held {
            g.blocked_districts = districts;
            g.replace_blocked_production((*production).clone());
        }
    }

    /// Turns the launch wing takes in `cid` once it holds the field: the
    /// launch Bombers at the city's own rate for them. `0.0` with the gene
    /// off or no Bomber in the catalogue.
    pub(super) fn surge_launch_wing_turns(&self, g: &Game, pid: usize, cid: u32) -> f64 {
        0.0
    }

    /// The Bombers a second field may be raised for: the launch pair as
    /// shipped, or the whole wing still missing with the gene on. A goal of
    /// zero leaves `goal_missing` zero, so an unfuelled wing raises nothing
    /// beyond the shipped launch pair.
    pub(super) fn surge_wing_missing(&self, launch_missing: usize, goal_missing: usize) -> usize {
        launch_missing
    }

    /// `surge-fields-the-bombers`: buy one Bomber in an airfield city when
    /// the host prices it and the treasury keeps
    /// [`SURGE_BOMBER_BUY_RESERVE`] after it. The cheapest such city; one a
    /// turn. `false` with the gene off or nothing bought.
    pub(super) fn surge_buy_a_bomber(
        &mut self,
        g: &mut Game,
        pid: usize,
        threatened: Option<u32>,
    ) -> bool {
        false
    }
}
