//! What a district or a wonder may be built over.
//!
//! The shipped rule is one rule for both, and the game's own lists of plots
//! follow it (docs/FIDELITY.md, "a district or a wonder needs ground that can
//! be cleared"). What lies on the plot has to come off first:
//!
//! * a feature comes off if it is `Removable` (Woods, Rainforest, Marsh), once
//!   its `RemoveTech` is known and no Deforestation Treaty protects it, and one
//!   with `Valid…Placement` (Floodplains, Volcanic Soil) may stay underneath;
//! * a resource comes off if `Resource_Harvests` has a row for it (the Bonus
//!   resources), once that row's technology is known, unless the player's
//!   people may never harvest (Mana). A resource not discovered yet stops
//!   nothing.
//!
//! Everything else bars the plot: an Oasis, a Reef, a Geothermal Fissure, Woods
//! on fire or burnt over, and an Antiquity Site or a Shipwreck once in sight.

use super::*;

/// What one player can clear away today.
pub(in crate::game::city) struct Clearing {
    forest: bool,
    jungle: bool,
    marsh: bool,
    /// Whether this player harvests at all.
    pub(in crate::game::city) harvests: bool,
}

impl Clearing {
    /// Whether nothing removable is left on the plot after today's clearing.
    pub(in crate::game::city) fn clears(&self, feature: Option<Name>) -> bool {
        match feature {
            Some(feature) if feature == crate::name!("forest") => self.forest,
            Some(feature) if feature == crate::name!("jungle") => self.jungle,
            Some(feature) if feature == crate::name!("marsh") => self.marsh,
            _ => true,
        }
    }
}

impl Game {
    pub(in crate::game::city) fn clearing(
        &self,
        pid: usize,
        bits: Option<(u128, u128)>,
    ) -> Clearing {
        let clears = |tech: Name, feature: &str| {
            self.has_tech_with_bits(pid, bits, tech)
                && !self.congress_effect_active("deforestation_treaty", "A", feature)
        };
        Clearing {
            forest: clears(crate::name!("mining"), "forest"),
            jungle: clears(crate::name!("bronze_working"), "jungle"),
            marsh: clears(crate::name!("irrigation"), "marsh"),
            harvests: !self.has_ability(pid, "mana"),
        }
    }

    /// Whether `tile`'s feature keeps every new district and wonder off it for
    /// good: neither `Removable` nor marked `ValidDistrictPlacement`.
    pub(crate) fn feature_is_never_built_over(&self, tile: &crate::game::Tile) -> bool {
        tile.feature.is_some_and(|feature| {
            self.rules
                .features
                .get_interned(feature)
                .is_some_and(|feature| feature.blocks_district)
        })
    }

    /// Whether `resource`, if this player can see it, cannot be cleared today.
    pub(in crate::game::city) fn resource_keeps_buildings_off(
        &self,
        pid: usize,
        bits: Option<(u128, u128)>,
        clearing: &Clearing,
        resource: Name,
    ) -> bool {
        self.rules
            .resources
            .get_interned(resource)
            .is_some_and(|spec| {
                self.unlocked_with_bits(pid, bits, &spec.tech, &spec.civic)
                    && spec.harvest.as_ref().is_none_or(|harvest| {
                        !clearing.harvests
                            || harvest
                                .tech
                                .is_some_and(|tech| !self.has_tech_with_bits(pid, bits, tech))
                    })
            })
    }

    /// [`Self::resource_keeps_buildings_off`] for a single question.
    pub(crate) fn resource_bars_buildings(&self, pid: usize, resource: Name) -> bool {
        let bits = self.player_tech_civic_bits(pid);
        self.resource_keeps_buildings_off(pid, bits, &self.clearing(pid, bits), resource)
    }

    /// A wonder already begun on a plot keeps it whatever has turned up or been
    /// voted since, also while another item heads the queue.
    pub(in crate::game::city) fn wonder_is_under_way(city: &City, wonder: Name, pos: Pos) -> bool {
        let item = Item::Wonder { wonder, pos };
        city.queue.first() == Some(&item)
            || city
                .production_progress
                .contains_key(&Self::item_progress_key(&item))
    }

    /// Whether a Canal at `pos` joins two waters. Going once round the plot,
    /// water and the city's own center have to lie in exactly two stretches
    /// with other ground between them: one stretch leaves nothing to join, and
    /// three would be a fork. Another city's center is only ground.
    pub(in crate::game::city) fn canal_joins_two_waters(&self, pos: Pos, center: Pos) -> bool {
        let around = self.nbrs(pos);
        let opens = |at: Pos| {
            at == center
                || self
                    .map
                    .get(at)
                    .is_some_and(|tile| self.rules.is_water(tile))
        };
        let Some(&last) = around.last() else {
            return false;
        };
        let mut before = opens(last);
        let mut stretches = 0;
        for &at in around.iter() {
            let open = opens(at);
            stretches += usize::from(open && !before);
            before = open;
        }
        stretches == 2
    }
}

#[cfg(test)]
mod tests;
