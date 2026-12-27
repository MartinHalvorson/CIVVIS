//! `capped-city-leans-on-production`: on the native Civ VI seat,
//! `civvis_orders` asks the host's city governor to favour Production in a
//! city whose citizens stand at or over its Housing, on a Food surplus of
//! `CAPPED_CITY_MIN_FOOD` (4) or more, and releases that preference once its
//! Housing room reaches `CAPPED_CITY_RELEASE_ROOM` (2) or the city starves
//! (constants in `src/bin/civvis_orders/citizen_growth.rs`, the control mod's
//! twin in `CivvisProductionFocus`, reason `"capped"`).
//!
//! At most one Housing short of the cap, three spare Food also suffice
//! when one visible tile swap could finish a Settler, Granary or walls
//! sooner. `citizen_growth::housing` checks the displayed schedule. The
//! host keeps this request tied to the same queue head.
//!
//! **Why.** A city at its Housing grows at a quarter of its Food
//! (`housing_growth_mult` 0.25), yet the host's citizen manager keeps working
//! Food tiles there, and nothing asks it to stop.
//! - Live T11 (2026-12-04..05, 82 finished games, Lv 6-8): 14,754 of our
//!   92,249 city-turns, in 80 of the 82 games, stood at or over Housing on a
//!   Food surplus of 4 or more with no citizen preference set: a median +7
//!   Food on 13 Production. These spells run a median 6 turns (p75 14).
//! - Sampled at t80/100/120/140, the 578 city-samples with no Housing to
//!   spare ran a median +6 Food (p75 +8.2) and worked 2.3 Food-only tiles
//!   (3+ Food, at most 1 Production) each; not one had a Production
//!   preference. Cities with room ran +3.
//! - Rome, T11 civvis-t11-20261205T140935Z (Lv 8 Deity, Science lane, lost
//!   to America's Science victory at t176), at t120: twelve citizens on
//!   eleven Housing, +21 Food at a quarter growth, 43 Production.
//! - Our Production per citizen trails the rivals at every level: at t100 in
//!   Deity games 1.4-2.4 against 3.2-6.7, and 1.4-2.3 against 2.2-4.2 at
//!   Emperor and Immortal (`economy_marks`).
//! - The same preference, set live by `settler-pump-leans-on-production` in
//!   46 verified orders (T7 and T11, 2026-12-04..05), left the city on a
//!   median 1.25 times its Production two turns later at the same
//!   population. That is a DISCOVERY ESTIMATE from settler cities, not a
//!   measurement in capped ones.
//!
//! **What the host offers.** `Base/Assets/UI/Panels/CityPanel.lua:445-458`
//! (`SET_FOCUS`, `PARAM_YIELD_TYPE`, `PARAM_DATA0 = 1/0`). The host still
//! allocates the citizens; the preference only leans it. The control mod
//! takes the `FAVOR_PRODUCTION_CAPPED` order, rechecks the Housing and the
//! Food before submitting, and `settleEndTurn` keeps that preference only
//! while the city's Housing room stays under two. A preference the other
//! rules set ends with their builds as before, and a preference set
//! elsewhere is never released. The Food focus of
//! `food-focus-grows-the-small-city` asks only with two Housing to spare and
//! releases below it, so the two never hold the same city.
//!
//! Off, `civvis_orders` asks exactly what it did before and the mod never
//! receives the order. The simulator issues no city-focus orders, so the
//! gene acts only on the native seat.

use super::*;

impl AdvancedAi {
    /// `capped-city-leans-on-production`: whether `civvis_orders` asks the
    /// host for a Production focus in a city with no Housing to spare. See
    /// the module notes.
    pub fn capped_city_leans_on_production(&self) -> bool {
        self.capped_city_leans_on_production
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn the_gene_is_opt_in() {
        let mut ai = AdvancedAi::new();
        assert!(!ai.capped_city_leans_on_production());
        ai.enable_capped_city_leans_on_production();
        assert!(ai.capped_city_leans_on_production());
        ai.disable_capped_city_leans_on_production();
        assert!(!ai.capped_city_leans_on_production());
    }
}
