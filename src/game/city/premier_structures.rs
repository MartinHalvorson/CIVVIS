//! Effects attached to the additional structures in the BBG Expanded roster.
//! Static costs, prerequisites and replacements live in the practice overlay.
use super::*;
use crate::world::Tile;

impl Game {
    /// Called after comparing the player's civilization. The Premier roster
    /// also requires a drafted, matching host leader. This excludes notably
    /// the historical Austria, even when using the practice rules.
    #[inline]
    pub(in crate::game) fn structure_owner_eligible(&self, pid: usize, civ: &str) -> bool {
        !matches!(
            civ,
            "Taino" | "Teotihuacan" | "Thule" | "Tibet" | "Swahili" | "Austria" | "Goths"
        ) || self.premier_leader(pid).is_some()
    }

    /// Both menu directions and grants must agree that Dido keeps Libraries.
    pub(in crate::game) fn may_replace_building(
        &self,
        pid: usize,
        civ: &str,
        family: Name,
    ) -> bool {
        if civ == "Phoenicia" && family == crate::name!("library") {
            self.expanded_leader_is(pid, "LEADER_LIME_PHOE_AHIRAM")
        } else {
            self.structure_owner_eligible(pid, civ)
        }
    }

    pub(super) fn conuco_yields(&self, pid: usize, pos: Pos, tile: &Tile, yields: &mut Yields) {
        if tile.pillaged || !self.expanded_leader_is(pid, "LEADER_CVS_ANACAONA") {
            return;
        }
        let civics = &self.players[pid].civics;
        for civic in [
            crate::name!("medieval_faires"),
            crate::name!("natural_history"),
        ] {
            if civics.contains(&civic) {
                yields.culture += 1.0;
            }
        }
        // Placement asks for a Bonus or Luxury. A Strategic resource
        // still qualifies for the yields if that resource is harvested.
        if self.nbrs(pos).iter().any(|p| {
            self.map.tiles[p]
                .resource
                .filter(|r| self.resource_visible_to(pid, r))
                .and_then(|r| self.rules.resources.get_interned(r))
                .is_some_and(|r| matches!(r.class.as_str(), "bonus" | "luxury" | "strategic"))
        }) {
            match tile.terrain.as_str() {
                "grassland" => yields.food += 2.0,
                "plains" => {
                    yields.food += 1.0;
                    yields.production += 1.0;
                }
                "tundra" => yields.food += 1.0,
                _ => {}
            }
        }
    }

    pub(super) fn hunters_house_yields(
        &self,
        pid: usize,
        pos: Pos,
        tile: &Tile,
        yields: &mut Yields,
    ) {
        if tile.pillaged || !self.expanded_leader_is(pid, "LEADER_LIME_THULE_DAVE") {
            return;
        }
        yields.food += cold_food(tile);
        if self.players[pid]
            .civics
            .contains(&crate::name!("foreign_trade"))
        {
            for neighbor in self.nbrs(pos) {
                let other = &self.map.tiles[&neighbor];
                if (other.improvement == Some(crate::name!("camp")) && !other.pillaged)
                    || (self.rules.is_water(other)
                        && other
                            .resource
                            .is_some_and(|r| self.resource_visible_to(pid, &r)))
                {
                    yields.culture += 1.0;
                    yields.faith += 1.0;
                }
            }
        }
    }

    /// These are one-time adjacency requirements, unlike the House's own
    /// per-neighbor income. The City Center gets its food even before Sailing.
    pub(super) fn hunters_house_neighbors(
        &self,
        pid: usize,
        pos: Pos,
        tile: &Tile,
        center: bool,
        yields: &mut Yields,
    ) {
        if !self.expanded_leader_is(pid, "LEADER_LIME_THULE_DAVE")
            || (!center && !self.players[pid].techs.contains(&crate::name!("sailing")))
        {
            return;
        }
        let improved =
            !tile.pillaged && matches!(tile.improvement.as_deref(), Some("camp" | "fishing_boats"));
        let food = cold_food(tile);
        if (food > 0.0 || improved)
            && self.nbrs(pos).iter().any(|p| {
                let other = &self.map.tiles[p];
                other.improvement == Some(crate::name!("hunters_house")) && !other.pillaged
            })
        {
            yields.food += food;
            if improved {
                yields.food += 1.0;
                yields.production += 1.0;
            }
        }
    }

    pub(super) fn premier_building_yields(
        &self,
        city: &City,
        building: Name,
        districts: &placed_districts::PlacedDistricts,
        yields: &mut Yields,
    ) {
        match building.as_str() {
            "coffee_house" if self.expanded_leader_is(city.owner, "LEADER_MER_MARIA_THERESA") => {
                // COLLECTION_CITY_DISTRICTS includes the City Center.
                let n = 1.0 + districts.working().count() as f64;
                yields.culture += n;
                yields.science += n;
            }
            "hlaiw" if self.expanded_leader_is(city.owner, "LEADER_MER_THEODORIC") => {
                yields.culture += 0.25 * city.pop as f64;
                yields.faith += 0.25 * city.pop as f64;
            }
            "royal_tomb" if self.expanded_leader_is(city.owner, "LEADER_LIME_PHOE_AHIRAM") => {
                yields.science += f64::from(city.keepsakes.royal_tomb_science);
            }
            _ => {}
        }
    }

    pub(in crate::game) fn pillar_tomb_trade(&self, origin: &City, route: &mut Yields) {
        if !self.expanded_leader_is(origin.owner, "LEADER_SUK_AL_HASAN")
            || !self.city_has_active_building_family(origin, crate::name!("pillar_tomb"))
        {
            return;
        }
        // COLLECTION_PLAYER_DISTRICTS includes the player's other cities.
        // The 6-district modifier exists but is absent from BuildingModifiers.
        let mut count = 0;
        self.cities.with_ids_for_owner(origin.owner, |ids| {
            for id in ids {
                for (_, &plot) in &self.cities[id].districts {
                    if matches!(self.wdist(origin.pos, plot), 1..=2) {
                        count += 1;
                        if count == 4 {
                            return;
                        }
                    }
                }
            }
        });
        let tiers = f64::from(count / 2);
        route.gold += 2.0 * tiers;
        route.science += tiers;
    }
}

fn cold_food(tile: &Tile) -> f64 {
    match tile.terrain.as_str() {
        "snow" => 2.0,
        "tundra" => 1.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests;
