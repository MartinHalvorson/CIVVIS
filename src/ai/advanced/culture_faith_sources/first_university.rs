//! Keep a quick first University ahead of a fresh extra Culture Holy Site.

use super::*;

impl AdvancedAi {
    // Deity Trajan 20261204T082003Z t92: Rome selected its first University
    // (five turns), then replaced it with a new five-turn Holy Site although
    // two other cities already had sites and Kongo led by nine technologies.
    pub(super) fn culture_first_university_beats_fresh_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        site_quote: Option<f64>,
    ) -> bool {
        let city = &g.cities[&cid];
        let Some(head @ Item::Building { building }) = city.queue.first() else {
            return false;
        };
        if !g.building_is_family(*building, crate::name!("university"))
            || !matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "holy_site")
            || pid != crate::game::MIRRORED_SEAT
            || !self.culture_faith_site_per_theater_3
            || !g.victory_conditions.science
            || g.host_observed.is_empty()
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || g.players[pid].techs.contains(&crate::name!("flight"))
            || g.item_invested_production(cid, item) > 0.0
            || !city.buildings.iter().any(|building| {
                g.building_is_family(*building, crate::name!("amphitheater"))
                    && !city.pillaged_buildings.contains(building)
            })
        {
            return false;
        }
        let (Some(university), Some(site)) = (g.host_production_turns(cid, head), site_quote)
        else {
            return false;
        };
        // Use the production cost curve, so ten Standard turns become five
        // Online. Do not infer native menu times from projected yields.
        if !university.is_finite()
            || university <= 0.0
            || university > g.game_speed.scale(10.0).ceil().max(1.0)
            || !site.is_finite()
            || site < university
        {
            return false;
        }
        let ours = g.players[pid].techs.len();
        if !g
            .observed_public_empire_stats
            .iter()
            .any(|(&seat, public)| {
                seat != pid
                    && public.techs.is_some_and(|techs| techs >= ours + 8)
                    && g.players.get(seat).is_some_and(|rival| {
                        rival.alive && !rival.is_minor && !rival.is_barbarian && !rival.is_free_city
                    })
                    && g.has_met(pid, seat)
                    && !g.same_team(pid, seat)
            })
        {
            return false;
        }
        let mut standing_site = false;
        for own in g.cities.values().filter(|own| own.owner == pid) {
            if own
                .buildings
                .iter()
                .any(|building| g.building_is_family(*building, crate::name!("university")))
            {
                return false;
            }
            standing_site |= own.id != cid
                && g.city_district_family_position(own, crate::name!("holy_site"))
                    .and_then(|pos| g.map.get(pos))
                    .is_some_and(|tile| !tile.pillaged);
        }
        standing_site && self.religious_veto_engaged(g, pid).is_none()
    }
}

#[cfg(test)]
mod tests;
