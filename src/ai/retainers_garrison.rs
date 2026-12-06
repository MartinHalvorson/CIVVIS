//! `retainers-garrison-the-short-cities`: while Retainers is slotted, an idle
//! land soldier garrisons each of our cities that is short of Amenities.
//!
//! Retainers (`garrison_amenity`) gives +1 Amenity only to a city holding a
//! military unit. Live Immortal 2026-10-31, the seats carrying
//! `deck-prices-growth` that slotted it: on 1,014 short city-turns only 110
//! (11%) held a soldier. The shortfall is shallow: at t140, 106 of 118 short
//! cities stood at -1, the step from Displeased (-15% growth, -5% yields) to
//! Content. At peace the army stood 1.4-1.8 units a city, 7-9% inside one and
//! 72-79% within three tiles, so the garrison costs a walk of a few tiles.
//!
//! An idle unit (`peacetime_step`, before patrol) claims the nearest short
//! city with no soldier on it within [`RETAINERS_GARRISON_RANGE`]. The claim
//! holds while the city stands at or below zero Amenities, so the city the
//! garrison has just made Content keeps it; it drops when the unit is gone,
//! the city is lost, or the city stands above zero.
//!
//! `bleeding-city-garrisons-for-limitanei` shares the walk and the claim map
//! for a second reason: a city bleeding Loyalty. Limitanei (+2) and Martial
//! Law (+4) pay their Loyalty only to a city holding a soldier. Across six
//! Lv 7-8 T11 games of 2026-12-06 (civvis-t11-20261206T023520Z, 033504Z,
//! 035623Z, 073307Z, 084359Z, 092403Z) every city lost to Loyalty bled at
//! -1 to -13 a turn for 6-20 turns, most already under a Governor, while
//! Limitanei stood available and was never slotted and the bleeding city
//! held no soldier: Pest t59-t72 (Magnus seated, -1.2 to -7.7), Sais
//! t111-t126 (Reyna and Praetorium, -4 to -12), Shenyang t148-t160,
//! Nicaea t167-t179 (-0.4 to -2.5), Ratumacos t124-t136 (-0.7 to -3.2).
//! An idle soldier claims the nearest bleeding city with no soldier in
//! [`BLEEDING_CITY_GARRISON_RANGE`]; the claim holds until the city is back
//! at full Loyalty and no longer falling. `AdvancedAi` slots the card (see
//! `policies.rs`).
use super::BasicAi;
use crate::game::{City, Game, Unit};
use crate::think;
use crate::Pos;

/// The farthest an idle soldier walks to garrison a short city.
pub(crate) const RETAINERS_GARRISON_RANGE: i32 = 6;

/// The farthest an idle soldier walks to garrison a city bleeding Loyalty:
/// the stake is the whole city, not one Amenity.
pub(crate) const BLEEDING_CITY_GARRISON_RANGE: i32 = 10;

/// A city flips within this many turns at its measured Loyalty rate counts
/// as bleeding. The six games' losses bled for 6-20 turns before the flip.
pub(crate) const BLEEDING_CITY_RUNWAY_TURNS: f64 = 25.0;

impl BasicAi {
    /// `bleeding-city-garrisons-for-limitanei`: `city` is losing Loyalty and
    /// flips within [`BLEEDING_CITY_RUNWAY_TURNS`] at its measured rate.
    pub(crate) fn city_bleeds_loyalty(g: &Game, city: &City) -> bool {
        let rate = g.city_loyalty_per_turn(city);
        rate.is_finite()
            && rate < -f64::EPSILON
            && city.loyalty.is_finite()
            && city.loyalty / -rate <= BLEEDING_CITY_RUNWAY_TURNS
    }

    /// Our cities [`Self::city_bleeds_loyalty`] reads as bleeding, in id
    /// order. Empty with the gene off.
    pub(crate) fn bleeding_city_ids(&self, g: &Game, pid: usize) -> Vec<u32> {
        if !self.bleeding_city_garrisons_for_limitanei || self.minor || self.barb {
            return Vec::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::city_bleeds_loyalty(g, &g.cities[cid]))
            .collect()
    }

    /// A garrison pays this player Loyalty now (a card or a civ ability), or
    /// a card that would is unlocked for the deck to slot.
    fn garrison_loyalty_reachable(g: &Game, pid: usize) -> bool {
        g.policy_effect(pid, "garrison_loyalty") > 0.0
            || g.civ_effect(pid, crate::name!("garrison_loyalty")) > 0.0
            || {
                let available = g.available_policies(pid);
                available.contains(&crate::name!("limitanei"))
                    || available.contains(&crate::name!("martial_law"))
            }
    }

    /// A loyalty garrison stays while its city is below full Loyalty or
    /// still falling, so the soldier that turned the rate is not walked off.
    fn loyalty_garrison_holds(g: &Game, city: &City) -> bool {
        city.loyalty < 100.0 - f64::EPSILON || g.city_loyalty_per_turn(city) < -f64::EPSILON
    }

    pub(super) fn retainers_garrison_soldier(g: &Game, unit: &Unit) -> bool {
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            && spec.promotion_class != "recon"
            && !g.is_embarked(unit)
    }

    pub(super) fn city_holds_a_soldier(g: &Game, pid: usize, pos: Pos) -> bool {
        g.unit_ids_at(pos).iter().any(|uid| {
            let unit = &g.units[uid];
            unit.owner == pid && g.rules.units[unit.kind].class == "military"
        })
    }

    /// See the module. `Some(acted)` when the step took this unit, `None` to
    /// leave it to the rest of `peacetime_step`.
    pub(super) fn retainers_garrison_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let loyalty = self.bleeding_city_garrisons_for_limitanei;
        if !(self.retainers_garrison_the_short_cities || loyalty) || self.minor || self.barb {
            return None;
        }
        let amenity = self.retainers_garrison_the_short_cities
            && g.policy_effect(pid, "garrison_amenity") > 0.0;
        let loyalty = loyalty && Self::garrison_loyalty_reachable(g, pid);
        if !amenity && !loyalty {
            self.retainers_garrison_claims.clear();
            return None;
        }
        self.retainers_garrison_claims.retain(|cid, claimant| {
            g.cities.get(cid).is_some_and(|city| {
                city.owner == pid
                    && ((amenity && g.city_amenity_surplus(city) <= 0)
                        || (loyalty && Self::loyalty_garrison_holds(g, city)))
            }) && g.units.get(claimant).is_some_and(|unit| unit.owner == pid)
        });
        if !Self::retainers_garrison_soldier(g, &g.units[&uid]) {
            return None;
        }
        let claimed = self
            .retainers_garrison_claims
            .iter()
            .find(|(_, claimant)| **claimant == uid)
            .map(|(cid, _)| *cid);
        let target = match claimed {
            Some(cid) => cid,
            None => {
                let upos = g.units[&uid].pos;
                // A bleeding city outranks an Amenity-short one; the
                // nearest goes first within each.
                let (bleeding, pick) = g
                    .player_city_ids(pid)
                    .into_iter()
                    .filter(|cid| !self.retainers_garrison_claims.contains_key(cid))
                    .filter_map(|cid| {
                        let city = &g.cities[&cid];
                        if Self::city_holds_a_soldier(g, pid, city.pos) {
                            return None;
                        }
                        let dist = g.wdist(upos, city.pos);
                        if loyalty
                            && dist <= BLEEDING_CITY_GARRISON_RANGE
                            && Self::city_bleeds_loyalty(g, city)
                        {
                            return Some((true, cid, dist));
                        }
                        (amenity
                            && dist <= RETAINERS_GARRISON_RANGE
                            && g.city_amenity_surplus(city) < 0)
                            .then_some((false, cid, dist))
                    })
                    .min_by_key(|(bleeding, cid, dist)| (!*bleeding, *dist, *cid))
                    .map(|(bleeding, cid, _)| (bleeding, cid))?;
                self.retainers_garrison_claims.insert(pick, uid);
                let city = &g.cities[&pick];
                if bleeding {
                    think!(self.journal, Military, Detail,
                           "A soldier garrisons {}, which is bleeding Loyalty", city.name;
                           "bleeding-city-garrisons-for-limitanei: {:.0} Loyalty at {:+.1} a turn \
                            and no soldier inside; Limitanei and Martial Law pay their Loyalty \
                            only to a garrisoned city",
                           city.loyalty, g.city_loyalty_per_turn(city));
                } else {
                    think!(self.journal, Military, Detail,
                           "A soldier garrisons {} for Retainers", city.name;
                           "retainers-garrison-the-short-cities: the city is short of Amenities \
                            and holds no soldier; Retainers gives a garrisoned city one");
                }
                pick
            }
        };
        let pos = g.cities[&target].pos;
        if g.units[&uid].pos == pos {
            return Some(self.fortify_or_stop(g, pid, uid));
        }
        if self.step_toward(g, pid, uid, pos) {
            return Some(true);
        }
        // No route this turn: release the city for a nearer unit.
        self.retainers_garrison_claims.remove(&target);
        None
    }
}

#[cfg(test)]
mod tests;
