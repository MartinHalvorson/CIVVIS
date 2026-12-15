//! Spend a weak founding Holy Site's Faith on Campus and Theater buildings.

use super::*;

impl BasicAi {
    /// A lone Holy Site with at most one point of adjacency returns little
    /// Production from Work Ethic. Without a conversion race, a Library or a
    /// University can use that Faith and leave the city's queue free.
    pub(super) fn prioritize_faith_for_buildings(
        &self,
        g: &Game,
        pid: usize,
        followers: &mut [String],
    ) {
        let wins = &g.victory_conditions;
        if !self.founder_funds_buildings || wins.religious || !(wins.science || wins.culture) {
            return;
        }
        let Some(rank) = followers.iter().position(|b| b == "jesuit_education") else {
            return;
        };
        let mut sites = g
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|cid| &g.cities[&cid].districts)
            .filter(|(district, _)| g.district_family(*district) == "holy_site");
        let Some((district, pos)) = sites.next() else {
            return;
        };
        if sites.next().is_none() && g.district_yields(district, *pos).faith <= 1.0 {
            // A rival may already own this belief. Keep every other option
            // in its original order for the legal fallbacks in Game::apply.
            followers[..=rank].rotate_right(1);
        }
    }
}

#[cfg(test)]
mod tests;
