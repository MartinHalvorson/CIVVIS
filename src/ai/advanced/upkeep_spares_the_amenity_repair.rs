//! `upkeep-spares-the-amenity-repair` (opt-in): while a widespread Amenity
//! crisis holds, `upkeep-waits-for-the-income` lets an Amenity building or
//! district through.
//!
//! **The finding (live T11/T12 Emperor to Deity, 2026-12-12/13).**
//! - The Amenity shortfall sits in the Domination seats. In ten-turn
//!   snapshots from turn 110 a Domination seat's city stood short on 89% of
//!   its city-turns and lost 13.8% of its yields to the host's Amenity tiers
//!   (2,110 city-turns, every Domination game lost). A Science seat lost 4 to
//!   5% (1,389 city-turns), and so did every other lane. From turn 130 to 200
//!   a Domination city held 1.9 Amenities from luxuries against 3.1 for a
//!   Science city, needed 4.6, and stood 2.1 short.
//! - Trade cannot close it: on the luxury swap's held turns
//!   (`luxury_swap_hold:no_partner`, 37 a game against 0.6 for Science) the
//!   seat stood at war with 162 of the 291 rival seats that could have been a
//!   partner, and most of the rest had denounced it or had nothing to offer.
//! - The production repair does fire: the widespread-crisis claim
//!   (`reserve_idle_entertainment_path_for_widespread_crisis`) started an
//!   Entertainment Complex stage 229 times in 31 Domination games. But of the
//!   134 (city, stage) claims in cities the seat still held, 44 never stood
//!   built by the end. This gate set aside 37 of those queued stages ("sets
//!   aside zoo until the income carries it") and priced 20 more at -10000 in
//!   `production_value`, so whatever the governor scored next took the queue.
//! - `civvis-t12-20261212T212120Z-cont1` (Emperor, Domination, lost on Score
//!   at t251): Makwa-Sakahikan first started its Zoo at t152 with 14 of 14
//!   cities short, and the Zoo was never built. At t215, with 15 of 15 cities
//!   short and 51 Amenities missing, the gate set it aside: "2 Gold a turn of
//!   upkeep on 34.0 income with 81 more committed in other queues, and 579
//!   Gold banked". The Zoo is +1 Amenity in every city center within six
//!   tiles, and a Displeased city loses 10% of its Gold as well.
//!
//! **The gene.** An item the rules give Amenities (an Arena, Zoo, Stadium,
//! Ferris Wheel, Aquarium or Aquatics Center, a Tlachtli or Thermal Bath, an
//! Entertainment Complex or Water Park district) never waits for the income
//! while the empire stands in a widespread Amenity crisis
//! (`widespread_amenity_crisis`: half or more of our cities short, and at
//! least one Amenity missing per city) and the treasury carries the item's
//! own upkeep for [`UPKEEP_RUNWAY_TURNS`]. The gate still holds every
//! soldier, ship and other building. Off, or outside a crisis, nothing
//! changes.
//!
//! Journal: "upkeep-spares-the-amenity-repair:".

use super::upkeep_waits_for_the_income::UPKEEP_RUNWAY_TURNS;
use super::*;

impl AdvancedAi {
    /// `upkeep-spares-the-amenity-repair`: whether the upkeep gate lets
    /// `item` in `cid` through: the gene is on, the item is an Amenity repair
    /// (`amenity_repair_queue_item`: an Entertainment Complex, or a building
    /// or district the rules give Amenities), a
    /// widespread Amenity crisis holds, and the treasury carries the item's
    /// own upkeep for [`UPKEEP_RUNWAY_TURNS`]. Journals the waiver.
    pub(super) fn upkeep_spares_the_amenity_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !self.upkeep_spares_the_amenity_repair || !Self::amenity_repair_queue_item(g, item) {
            return false;
        }
        let added = Self::item_added_upkeep(g, item);
        if g.players[pid].gold < UPKEEP_RUNWAY_TURNS() * added
            || !Self::widespread_amenity_crisis(g, pid)
        {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Detail) {
            let (cities, short, missing) = Self::amenity_pressure(g, pid).unwrap_or_default();
            let name = g
                .cities
                .get(&cid)
                .map(|city| city.name.clone())
                .unwrap_or_default();
            think!(self.journal(), Economy, Detail,
                "{} keeps its {} through the upkeep wait", name, Self::plain_item(item);
                "upkeep-spares-the-amenity-repair: {short} of {cities} cities short, {missing} \
                 Amenities missing; {added:.0} Gold a turn of upkeep against {:.0} Gold banked",
                g.players[pid].gold);
        }
        true
    }
}

#[cfg(test)]
mod tests;
