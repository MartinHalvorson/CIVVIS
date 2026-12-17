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
    /// Restore the board's own refusals after the pass.
    pub(crate) fn surge_release_field_slot(g: &mut Game, held: Option<HeldRefusals>) {
        if let Some((production, districts)) = held {
            g.blocked_districts = districts;
            g.replace_blocked_production((*production).clone());
        }
    }
}
