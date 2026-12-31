//! `retainers-leads-an-amenity-crisis` (opt-in): while Retainers would
//! repair [`RETAINERS_REPAIR_CITIES`] or more of our cities, the card leads
//! the policy portfolio, as Liberalism does in its own repair.
//!
//! Retainers (`garrison_amenity`) is +1 Amenity in every city that holds a
//! soldier. No victory portfolio in `strategic_policies` names it. The
//! board's review prices it (`retainers-prices-the-coming-garrisons`), but
//! the portfolio then trades it away: a card the plan does not want is the
//! first a wanted card displaces.
//!
//! **Why (live, this host, T11/T12 runs of 12-11 and 12-12).** Snapshots
//! every ten turns from turn 100, in which half or more of our cities stood
//! short of Amenities:
//!
//! | Lane, turns | Snapshots | Retainers slotted |
//! | --- | ---: | ---: |
//! | Duel, 100-149 | 47 | 13 |
//! | Duel, 150-199 | 55 | 2 |
//! | Duel, 200+ | 48 | 0 |
//! | Six-player, 100-149 | 95 | 46 |
//! | Six-player, 150-199 | 90 | 16 |
//! | Six-player, 200+ | 19 | 1 |
//!
//! Without the card a duel snapshot held 9.7 short cities, 3.2 of them
//! already garrisoned; a six-player one held 9.0, 1.7 garrisoned. The
//! journal names the swap: Emperor duel `civvis-t12-20261212T145918Z`,
//! "Slotted rationalism over retainers ... retainers was the oldest card the
//! plan does not want" (t151), then "Slotted total war over retainers"
//! (t155), while the review priced the card at 26.5 with 8 short cities in a
//! soldier's reach (t163). By t200 all 12 of its cities stood short, 3.8
//! Amenities each on average. Across all the T11/T12 games of the two days,
//! the Amenity penalty took 6% of every yield at t150 and 9% at t200
//! (`yield_sources` "from Amenities"), and growth fell by 15 to 100% in the
//! short cities.
//!
//! **The gene.** A city counts for the repair when it holds a soldier and
//! stands short of Amenities, read as it would stand without the card (with
//! Retainers slotted, a city at 0 counts, so the card does not leave the
//! turn after its repair). At peace with every major, a short city that a
//! soldier would walk into (`coming_retainers_garrisons`, the walk
//! `retainers-garrison-the-short-cities` makes once the card is in) counts
//! as well. At [`RETAINERS_REPAIR_CITIES`] or more, Retainers goes to the
//! front of the portfolio, behind only the loyalty cards (Limitanei,
//! Praetorium) and the upkeep emergency's Levée en Masse and Conscription.
//! Off, nothing reads it.
//!
//! Journal: "retainers-leads-an-amenity-crisis:".

use super::AdvancedAi;
use crate::ai::BasicAi;
use crate::game::Game;

/// The cities Retainers must repair before it leads the portfolio. A duel
/// crisis held 3.2 garrisoned short cities on average without the card.
pub(crate) const RETAINERS_REPAIR_CITIES: usize = 3;

impl AdvancedAi {
    /// The cities Retainers would repair now: garrisoned cities short of
    /// Amenities without the card, and, at peace with every major, the short
    /// cities a soldier would walk into. 0 with the gene off.
    pub(super) fn retainers_repairs(&self, g: &Game, pid: usize, at_major_war: bool) -> usize {
        if !self.retainers_leads_an_amenity_crisis {
            return 0;
        }
        let _memo = g.query_memo();
        // With the card slotted a garrisoned city at 0 is short without it.
        let bar = i64::from(g.players[pid].policies.contains(&crate::name!("retainers")));
        let held = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                g.city_amenity_surplus(city) < bar && BasicAi::city_holds_a_soldier(g, city)
            })
            .count();
        let coming = if at_major_war {
            0
        } else {
            BasicAi::coming_retainers_garrisons(g, pid).len()
        };
        held + coming
    }

    /// `retainers-leads-an-amenity-crisis`: puts Retainers at the front of
    /// `desired`, behind the loyalty and upkeep-emergency cards, when it
    /// would repair [`RETAINERS_REPAIR_CITIES`] or more cities. No change
    /// with the gene off.
    pub(super) fn retainers_lead_the_crisis(
        &self,
        g: &Game,
        pid: usize,
        at_major_war: bool,
        desired: &mut Vec<&str>,
    ) {
        let mut repairs = self.retainers_repairs(g, pid, at_major_war);
        // EXPERIMENT: the card leads by coin. See `game/exp_gifts.rs`.
        if g.players[pid].counters.contains_key("exp_retain") {
            repairs = repairs.max(RETAINERS_REPAIR_CITIES);
        }
        if repairs < RETAINERS_REPAIR_CITIES {
            return;
        }
        desired.retain(|card| *card != "retainers");
        // Limitanei, Praetorium and the upkeep emergency's pair are only ever
        // inserted at the front, so the card goes right after the last of them.
        let after = |card: &str| {
            desired
                .iter()
                .position(|wanted| *wanted == card)
                .map_or(0, |index| index + 1)
        };
        let at = after("limitanei")
            .max(after("praetorium"))
            .max(after("conscription"));
        desired.insert(at, "retainers");
        crate::think!(self.journal(), Policies, Detail,
            "Retainers leads the portfolio";
            "retainers-leads-an-amenity-crisis: {repairs} cities short of Amenities hold or \
             would draw a garrison; the card is +1 Amenity in each");
    }
}

#[cfg(test)]
mod tests;
