//! `strategic-unit-closes-the-dark-age` (opt-in): a seat one Era Score short
//! of a Normal Age before the era closes trains, or buys, the first unit of a
//! strategic resource it has not used yet: a Historic Moment
//! (`MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC`, 1; 2 first in the world)
//! that pays once per resource.
//!
//! ## What the live games say (Tournament 6/7 and Lv 8 Deity, 2026-11-21/22)
//!
//! Over 51 recorded games the seat entered 128 Dark Ages, 26 of them exactly
//! one point short of the Normal threshold on the era's last turn. The Moment
//! is per resource type: the host's `historic_moments` reads it 4 or 5 times a
//! game (Horses, Iron, Niter, Coal, Oil...), so a seat that holds a resource no
//! unit of its own has used yet has a one-point Moment one unit away.
//! `Expansion1_Moments.xml`: `MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC`
//! EraScore 1, `..._IN_WORLD` 2; the engine books it in
//! `Game::note_unit_created_moments` under `historic_moment:first_unit_using_resource:<resource>`.
//! What a Dark Age costs: `advanced/unique_unit_closes_the_age.rs`.
//!
//! ## What the gene does
//!
//! While the seat is exactly 1 Era Score short of its Normal threshold and the
//! era's end is in sight (`unique_unit_era_end`), the fastest unit it can
//! build that needs a strategic resource no unit of ours has used (the
//! engine's per-resource guard, or a unit of ours on the map that needs it) is
//! started in the city that finishes it in whole turns strictly inside the
//! era; else it is bought with Gold above the upkeep floor. It leaves a city
//! alone whose head is the seat's unique unit or a ship, the other age closers'
//! claims, and does nothing while a first ship is already under way to close
//! the same gap.

use super::*;

const STRATEGIC_MOMENT: &str = "MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC";

impl AdvancedAi {
    /// Whether a unit of ours has already used `resource`, by the engine's own
    /// guard or a unit on the map that needs it.
    fn strategic_resource_used(g: &Game, pid: usize, resource: &Name) -> bool {
        g.players[pid].counters.contains_key(&format!(
            "historic_moment:first_unit_using_resource:{resource}"
        )) || g.units.values().any(|unit| {
            unit.owner == pid
                && g.rules.units[unit.kind].requires_resource.as_ref() == Some(resource)
        })
    }

    /// The fastest unit `city` can build now that needs a strategic resource
    /// no unit of ours has used, with its whole production turns there.
    fn strategic_unit_for(&self, g: &Game, pid: usize, city: u32) -> Option<(Name, f64)> {
        g.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.requires_resource
                    .as_ref()
                    .is_some_and(|resource| !Self::strategic_resource_used(g, pid, resource))
            })
            .map(|(name, _)| *name)
            .filter(|unit| g.can_produce(pid, city, &Item::Unit { unit: *unit }))
            .map(|unit| {
                let item = Item::Unit { unit };
                (
                    unit,
                    self.production_build_turns(g, pid, city, &item).ceil(),
                )
            })
            .filter(|(_, turns)| turns.is_finite())
            .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
    }
}

#[cfg(test)]
mod tests;
