//! The research a Domination army still needs: the catch-up threshold, and
//! the placed Campus that opens its research buildings.

use super::*;

impl AdvancedAi {
    /// A placed Campus already owns its tile and district slot. Finishing it
    /// opens the research-building chain without committing a new site.
    pub(super) fn placed_campus_research_item(g: &Game, item: &Item) -> bool {
        let Item::District { district, pos } = item else {
            return false;
        };
        g.district_family(*district) == "campus"
            && g.map.get(*pos).is_some_and(|tile| {
                tile.district_foundation
                    .as_ref()
                    .is_some_and(|foundation| foundation.district == *district)
            })
    }

    pub(super) fn campus_research_building(g: &Game, item: &Item) -> bool {
        let Item::Building { building } = item else {
            // This predicate protects the catch-up pass's fresh reservation
            // before it has invested its first hammer, including completion
            // of the district that makes those buildings possible.
            return Self::placed_campus_research_item(g, item);
        };
        let spec = &g.rules.buildings[building];
        !spec.wonder
            && spec.yields.science > 0.0
            && spec
                .district
                .is_some_and(|district| g.district_family(district) == "campus")
    }
}

#[cfg(test)]
mod tests;
