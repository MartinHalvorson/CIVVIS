//! `holdable-land-outwaits-the-queue`: the holdable-land Settler claim
//! (`holdable-land-keeps-settling`) waits behind its cities' queues for at
//! most [`HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS`] standard turns at peace. After
//! that, the next city whose head is not a wonder, Walls, a religious unit,
//! the empire's first Campus, a repair, a project or a build that is nearly
//! done gives its queue to the Settler. The displaced head keeps its
//! progress.
//!
//! ## Why (live games of 2026-12-11 and 12-12)
//!
//! The claim queues a Settler only in a city whose queue head may give way.
//! On each refused turn it journals why each city was passed over. "its queue
//! keeps its item" bundles every hold: the early floor's test (soldiers,
//! Builders and any build finishing this turn keep their queues), the
//! first-Campus, Campus-and-Library, University, Temple, Ancestral Hall and
//! Bath holds, and `nearly-built-keeps-its-queue`. Each hold is short on its
//! own. Together they rotate through every city:
//!
//! - In 79 games the claim was refused at least once for its queues. In 38
//!   of them it was refused for 15 turns or more with no Settler started
//!   anywhere, and every refusal named a queue hold. In 19 it ran 30 or more
//!   (040643Z t84-183, 213914Z t87-183, 102409Z t99-183, 201610Z t66-117).
//! - On those 1,358 refused turns, the queue heads of cities of population 2
//!   or more were a district 23%, a soldier 16% (Archers, Pikemen,
//!   Trebuchets, Crossbowmen, Galleys), a building 25% (14% within three
//!   turns of done), a Builder 6% and Walls 4%.
//! - civvis-t12-20261212T173807Z (Deity, Science, lost the space race at
//!   t175): 4 cities at t42 and 5 at t72 against a target of 10. The claim
//!   was refused for its queues on 28 journalled turns and started 2
//!   Settlers all game.
//!   At t87, all 5 cities were passed over: three Trebuchets the default
//!   picker queued at peace, a University 3 turns from done and an empty
//!   queue. A replay of t87 gives the same verdict with each named hold gene
//!   turned off one at a time: the cities' own heads hold it. The leaders
//!   held 11-14 cities to our 5 and out-teched us 48 to 29 by t105.
//!
//! ## What the gene does
//!
//! A clock starts on the first turn the claim finds no city and at least one
//! was passed over for its queue. It clears when the claim queues a Settler,
//! when a Settler is already in production or the target is met, and at war
//! or in Recovery. Once it reads [`HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS`]
//! standard turns (5 on Online), the queue holds above stop applying in the
//! claim and [`AdvancedAi::holdable_land_outwait_holds`] applies instead.
//! Every other gate of the claim still runs: the conquest opening's capital,
//! the threatened city, the war at the gates, population 3, a recent attack,
//! a raider in the ring, the Settler's build cap and a holdable seat. Its
//! Settler is protected like any of the claim's.
//!
//! Off (the default), nothing is kept and nothing changes.

use super::*;

/// Standard turns the claim waits behind its cities' queues before a head
/// gives way: 5 turns on Online, past the three of
/// `nearly-built-keeps-its-queue` and the two of `paused-district-finishes`.
pub(crate) const HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS: u32 = 10;

impl AdvancedAi {
    /// The turns the claim has waited behind its cities' queues, once the
    /// wait reaches [`HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS`]; `None` before
    /// that, with no wait running, or with the gene off.
    pub(super) fn holdable_land_outwaited(&self, g: &Game) -> Option<u32> {
        if !self.holdable_land_outwaits_the_queue {
            return None;
        }
        let since = self.holdable_land_queue_wait.get()?;
        let waited = g.turn.saturating_sub(since);
        (waited >= g.standard_duration(HOLDABLE_LAND_OUTWAIT_STANDARD_TURNS)).then_some(waited)
    }

    /// The claim ended its turn: `held` when it found no city and passed at
    /// least one over for its queue. The first such turn starts the clock and
    /// later ones keep it; anything else clears it. Kept only with the gene
    /// on.
    pub(super) fn note_holdable_land_queue_wait(&self, g: &Game, held: bool) {
        if !self.holdable_land_outwaits_the_queue {
            return;
        }
        match (held, self.holdable_land_queue_wait.get()) {
            (true, Some(_)) => {}
            (true, None) => self.holdable_land_queue_wait.set(Some(g.turn)),
            (false, _) => self.holdable_land_queue_wait.set(None),
        }
    }

    /// Whether `cid`'s queue head still keeps its place once the claim has
    /// outwaited the queues: a build finishing this turn or nearly built
    /// (`nearly-built-keeps-its-queue`), a wonder, Walls, the empire's first
    /// Campus while none stands, a religious unit, a repair, a project or a
    /// formation. Other buildings and districts, soldiers, Builders, Traders
    /// and Scouts give way, and an empty queue always does.
    pub(super) fn holdable_land_outwait_holds(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(item) = g.cities.get(&cid).and_then(|city| city.queue.first()) else {
            return false;
        };
        let remaining =
            g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if remaining <= g.city_yields(cid).production || self.nearly_built_holds(g, pid, cid) {
            return true;
        }
        match item {
            Item::Building { building } => g.rules.buildings.get(building).is_none_or(|spec| {
                spec.wonder
                    || matches!(
                        building.as_str(),
                        "walls" | "medieval_walls" | "renaissance_walls"
                    )
            }),
            Item::District { district, .. } => {
                let campus = crate::name!("campus");
                g.district_family(*district) == campus
                    && !g.player_city_ids(pid).iter().any(|other| {
                        g.cities[other]
                            .districts
                            .keys()
                            .any(|built| g.district_family(*built) == campus)
                    })
            }
            Item::Unit { unit } => g
                .rules
                .units
                .get(unit)
                .is_none_or(|spec| spec.class == "religious"),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests;
