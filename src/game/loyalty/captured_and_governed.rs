//! What a civilization's own trait does for the cities it governs and takes:
//! rows of the shipped database about Loyalty, conquest and Governors that
//! belong to one civilization.
//!
//! - **Toqui** (Mapuche), `TOQUI_DOMESTIC_LOYALTY` and `TOQUI_FOREIGN_LOYALTY`,
//!   4 each, `OncePerCity`: "All cities within 9 tiles of a city with your
//!   Governor gain +4 Loyalty per turn towards your civilization." The tenth
//!   tile counts too, see [`GOVERNOR_REACH`]. The city
//!   with the Governor is one of them, and it starts when the Governor is
//!   assigned, not when they are established.
//!   `TOQUI_GOVERNOR_UNIT_EXPERIENCE` 10 and `_NOT_FOUNDED` 30: units trained in
//!   a city with an established Governor earn that much more experience, the
//!   second in a city another player founded.
//! - **Great Turkish Bombard** (Ottomans), `TRAIT_CAPTURED_LOYALTY` 4: a city
//!   they did not found gains 4 Loyalty a turn.
//!   `TRAIT_CAPTURED_NO_POPULATION_LOSS` 100: a conquered city keeps its
//!   people.
//! - **Radio Oranje** (Wilhelmina), `TRAIT_IDENTITY_FROM_DOMESTIC_TRADE_ROUTES` 2:
//!   a city gains 2 Loyalty a turn for each route it sends to another of hers.
//! - **Suleiman**, `SULEIMAN_GOVERNOR_POINTS` 1: a Governor title with
//!   Gunpowder. Not for the Suleiman of the second persona.
//!
//! `docs/FIDELITY.md`, "Governed and captured cities", has what the logged
//! games showed.

use super::*;

const TOQUI_LOYALTY: f64 = 4.0;
const OTTOMAN_CAPTURED_LOYALTY: f64 = 4.0;
const RADIO_ORANJE_LOYALTY: f64 = 2.0;

/// The cities with a Mapuche player's Governor, and what being near one of them is
/// worth to the city asked about: more for its own, less for another's.
pub(in crate::game) struct ToquiReach {
    pub(super) owner: usize,
    governed: Vec<Pos>,
    loyalty: f64,
}

impl Game {
    /// Every Mapuche player's reach, as it bears on the cities of `pid`. Empty
    /// in a game without them, for one comparison a player.
    pub(in crate::game) fn toqui_reaches(&self, pid: usize) -> Vec<ToquiReach> {
        let mut reaches = Vec::new();
        for (owner, player) in self.players.iter().enumerate() {
            if player.governor_roster.is_empty()
                || !self.owns_civ_unique(owner, "Mapuche")
                || (owner != pid && self.shuts_out_pressure(pid, owner))
            {
                continue;
            }
            // A Governor posted to a city-state reaches from there too.
            let governed: Vec<Pos> = player
                .governor_roster
                .values()
                .filter(|state| self.turn >= state.disabled_until)
                .filter_map(|state| Some(self.cities.get(&state.city?)?.pos))
                .collect();
            let loyalty = if owner == pid {
                TOQUI_LOYALTY
            } else {
                -TOQUI_LOYALTY
            };
            reaches.push(ToquiReach {
                owner,
                governed,
                loyalty,
            });
        }
        reaches
    }

    /// Toqui's Loyalty for the city `there` at `at`, or for one planned.
    pub(in crate::game) fn toqui_loyalty(
        &self,
        reaches: &[ToquiReach],
        at: Pos,
        there: Option<&City>,
    ) -> f64 {
        reaches
            .iter()
            .filter(|reach| there.is_none_or(|city| !city.is_immune_to(reach.owner)))
            .filter(|reach| {
                reach
                    .governed
                    .iter()
                    .any(|&city| self.a_governor_reaches(city, at))
            })
            .map(|reach| reach.loyalty)
            .sum()
    }

    /// The percentage more experience a unit of `spec` trained in `city` will
    /// earn for Toqui: `ABILITY_TOQUI_XP_FROM_GOVERNOR` and its twin, whose
    /// classes leave out carriers, robots, monks and the Nihang.
    pub(in crate::game) fn toqui_experience_pct(
        &self,
        city: &City,
        spec: &crate::rules::UnitSpec,
    ) -> f64 {
        let taught = matches!(
            spec.promotion_class.as_str(),
            "recon"
                | "melee"
                | "ranged"
                | "siege"
                | "heavy_cavalry"
                | "light_cavalry"
                | "anti_cavalry"
                | "naval_melee"
                | "naval_ranged"
                | "naval_raider"
                | "air_fighter"
                | "air_bomber"
        );
        if !taught
            || !self.owns_civ_unique(city.owner, "Mapuche")
            || self.city_governor_titles(city) == 0
        {
            0.0
        } else if city.original_owner == city.owner {
            10.0
        } else {
            30.0
        }
    }

    /// `TRAIT_CAPTURED_LOYALTY`.
    pub(super) fn captured_city_loyalty(&self, pid: usize, city: &City) -> f64 {
        if city.original_owner != pid && self.owns_civ_unique(pid, "Ottomans") {
            OTTOMAN_CAPTURED_LOYALTY
        } else {
            0.0
        }
    }

    /// `TRAIT_IDENTITY_FROM_DOMESTIC_TRADE_ROUTES`: what the city `cid` gains
    /// from the routes it sends to `pid`'s other cities.
    pub(in crate::game) fn radio_oranje_loyalty(&self, pid: usize, cid: u32) -> f64 {
        if self.routes.is_empty() || !self.led_by_default(pid, "Netherlands", "LEADER_WILHELMINA") {
            return 0.0;
        }
        let home_routes = self
            .routes
            .iter()
            .filter(|route| route.owner == pid && route.origin == cid)
            .filter(|route| {
                self.cities
                    .get(&route.dest)
                    .is_some_and(|to| to.owner == pid)
            })
            .count();
        RADIO_ORANJE_LOYALTY * home_routes as f64
    }

    /// The Citizens left in a city of `pop` that `conqueror` has just taken.
    /// `CITY_POPULATION_LOSS_TO_CONQUEST_PERCENTAGE` is a quarter, and what is
    /// left rounds down: in the logged games 62 cities of 7 kept 5 and none
    /// kept 6. The Ottomans take none.
    pub(crate) fn population_after_conquest(&self, conqueror: usize, pop: i32) -> i32 {
        if self.owns_civ_unique(conqueror, "Ottomans") {
            pop.max(1)
        } else {
            (pop * 3 / 4).max(1)
        }
    }

    /// `SULEIMAN_GOVERNOR_POINTS`: the titles `technology` brings for the
    /// leader's own trait.
    pub(in crate::game) fn leader_governor_titles(&self, pid: usize, technology: &str) -> i64 {
        i64::from(technology == "gunpowder" && self.suleiman_leads(pid))
    }
}

#[cfg(test)]
mod tests;
