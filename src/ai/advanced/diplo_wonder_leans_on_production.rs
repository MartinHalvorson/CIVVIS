//! `diplo-wonder-leans-on-production`: on the native Civ VI seat,
//! `civvis_orders` asks the host's city governor to favour Production in a
//! city building a wonder that pays Diplomatic Victory points (the Statue of
//! Liberty, Mahabodhi Temple or Potala Palace), on a Food surplus of
//! `DIPLO_WONDER_MIN_FOOD` (2) or more, and releases that preference once the
//! wonder leaves the head of the queue or the city starves (list and
//! constants in `src/bin/civvis_orders/citizen_growth.rs`, the control mod's
//! twin in `CivvisProductionFocus.DIPLO_WONDERS`).
//!
//! **Why.** The wonders that pay Diplomatic points spend 20-40 turns at the
//! head of a city that runs a Food surplus, with no citizen preference set.
//! - Over 21 live T7/T11 games of 2026-12-01..05, 368 city-turns built the
//!   Statue of Liberty, Mahabodhi Temple or Potala Palace, at a median Food
//!   surplus of +8 and 19 Production. 333 of them (in 20 games) had a Food
//!   surplus of 2 or more and neither preference set. Every one read
//!   `production_favored: false`.
//! - T11 civvis-t11-20261205T032806Z (Lv 8 Deity Portugal, all victories),
//!   lost to Science at t172 on 18 of the twenty points: Porto built the
//!   Statue from t131 to t155 (25 turns) at 24-27 Production on a Food
//!   surplus of +11 to +15, eleven to twelve citizens against eleven Housing.
//!   Statue builds in the other games ran 14 to 43 turns (Beijing t137-t179
//!   at 9-17 Production in civvis-t7-20261204T145550Z, Jenne t158-t190 at
//!   9-11 in civvis-t11-20261205T003134Z, unfinished, lost on 16 points).
//! - The same Production preference, set live by
//!   `settler-pump-leans-on-production` in 46 verified orders (T7 and T11,
//!   2026-12-04..05), left the city on a median 1.25 times its Production
//!   two turns later at the same population, with no change in the median
//!   Food surplus. On a 25-turn Statue that is about five turns.
//! - It does not reach a starving city: T11 civvis-t11-20261205T060403Z lost
//!   on 19 points with Tonina's Statue at 283 of 620, but Tonina ran a Food
//!   surplus of -4 to +1 throughout, under the rule's floor.
//!
//! **What the host offers.** `Base/Assets/UI/Panels/CityPanel.lua:445-458`
//! (`SET_FOCUS`, `PARAM_YIELD_TYPE`, `PARAM_DATA0 = 1/0`). The host still
//! allocates the citizens; the preference only leans it. The control mod
//! took a Production focus only for a slow Settler; it now also takes the
//! `FAVOR_PRODUCTION_WONDER` order, rechecks the wonder and the Food before
//! submitting, and `settleEndTurn` keeps that preference only while the
//! wonder holds the queue. A preference the settler pump set ends with its
//! Settler as before, and a preference set elsewhere is never released.
//!
//! Off, `civvis_orders` asks exactly what it did before and the mod never
//! receives the order. The simulator issues no city-focus orders, so the gene
//! acts only on the native seat.

use super::*;

impl AdvancedAi {
    /// `diplo-wonder-leans-on-production`: whether `civvis_orders` asks the
    /// host for a Production focus in a city building a Diplomatic wonder.
    /// See the module notes.
    pub fn diplo_wonder_leans_on_production(&self) -> bool {
        self.diplo_wonder_leans_on_production
    }
}
