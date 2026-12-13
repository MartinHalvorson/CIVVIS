//! Bring forward a Science payout on the existing Divine Right route.
//!
//! Recorded History and Theology are both required. Gathering Storm's
//! NATURALPHILOSOPHY_DISTRICTSCIENCE adds 100% of Campus adjacency and
//! the Recorded History Inspiration normally comes from two Campuses.
//! In 56 T11 Science games with both observations, the median gap from the
//! second working Campus to Recorded History was 15 turns. Natural
//! Philosophy usually entered the deck on the turn the civic finished.

use super::*;

impl AdvancedAi {
    pub(super) fn natural_philosophy_step(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        ordinary: Name,
        steps: &[Name],
    ) -> Option<Name> {
        let player = &g.players[pid];
        let history = crate::name!("recorded_history");
        if objective != GrandStrategy::Science
            || !self.government_ladder_2
            || self.lane_lost
            || !matches!(ordinary.as_str(), "mysticism" | "theology")
            || player.religion.is_some()
            || !player
                .civics
                .contains(&crate::name!("political_philosophy"))
            || player.civics.contains(&history)
            || !player.boosted_civics.contains(&history)
            || !self.civic_leads_to(g, history.as_str(), "divine_right")
        {
            return None;
        }

        // Only reorder open steps already on the government's path.
        let drama = crate::name!("drama_poetry");
        let next = if steps.contains(&history) {
            history
        } else if steps.contains(&drama) && self.civic_leads_to(g, drama.as_str(), history.as_str())
        {
            drama
        } else {
            return None;
        };
        let cities = g.player_city_ids(pid);
        if next == drama
            && !player.boosted_civics.contains(&drama)
            && cities
                .iter()
                .any(|cid| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { .. })))
        {
            // Leave room for the wonder to inspire Drama and Poetry.
            return None;
        }
        cities
            .iter()
            .any(|cid| {
                g.cities[cid].districts.iter().any(|(&kind, &pos)| {
                    g.district_family(kind) == "campus"
                        && g.map.get(pos).is_some_and(|tile| !tile.pillaged)
                        && g.district_adjacency_assuming(kind, pos, None, None).science > 0.0
                })
            })
            .then_some(next)
    }
}

#[cfg(test)]
mod tests;
