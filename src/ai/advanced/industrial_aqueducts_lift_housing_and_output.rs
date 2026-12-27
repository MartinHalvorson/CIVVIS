//! `industrial-aqueducts-lift-housing-and-output` (opt-in): selects the
//! highest-synergy Aqueduct site (maximizing Industrial Zone +2/+4/+8
//! adjacency and Geothermal Fissure amenity while avoiding bulldozed resources
//! and improvements) instead of lexicographical `.min()`, and proactively
//! claims Aqueducts on calm cities before the -50% housing slowdown or when
//! adjacent to a standing Industrial Zone.
//!
//! Simultaneously attacks the #1 (+20% Production = +23 wins) and #3 (+2
//! Housing/city = +16 wins) proven win levers under 100% Civ VI tournament
//! rules. Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical).

use super::*;
use crate::shared_sort::SharedSort;

const INDUSTRIAL_AQUEDUCT_MAX_STANDARD_TURNS: u32 = 16;
const INDUSTRIAL_AQUEDUCT_MIN_POP: i32 = 3;

impl AdvancedAi {
    /// Synergy score for placing an Aqueduct at `pos` for city `cid`.
    pub(super) fn industrial_aqueduct_site_score(g: &Game, cid: u32, pos: Pos) -> i32 {
        let Some(city) = g.cities.get(&cid) else {
            return 0;
        };
        let pid = city.owner;
        let mut score: i32 = 0;
        let mut adj_iz = 0;
        let mut future_iz_spots = 0;

        for nbr in g.nbrs(pos) {
            if let Some(tile) = g.map.get(nbr) {
                if tile
                    .feature
                    .is_some_and(|f| f == crate::name!("geothermal_fissure"))
                {
                    score += 45;
                }
                if let Some(d) = tile.district {
                    if g.district_family(d) == crate::name!("industrial_zone") {
                        adj_iz += 1;
                    }
                } else if tile.owner_city.is_some_and(|owner_cid| {
                    g.cities.get(&owner_cid).is_some_and(|c| c.owner == pid)
                }) && !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && tile.pos != city.pos
                {
                    future_iz_spots += 1;
                }
            }
        }

        // Also credit queued Industrial Zones across our cities adjacent to `pos`.
        for other_cid in g.player_city_ids(pid) {
            for item in &g.cities[&other_cid].queue {
                if let Item::District {
                    district,
                    pos: dpos,
                } = item
                {
                    if g.district_family(*district) == crate::name!("industrial_zone")
                        && g.wdist(*dpos, pos) == 1
                    {
                        adj_iz += 1;
                    }
                }
            }
        }

        score += adj_iz * 120 + future_iz_spots.min(2) * 20;
        if let Some(tile) = g.map.get(pos) {
            if tile.resource.is_some() {
                score -= 35;
            }
            if tile.improvement.is_some() {
                score -= 25;
            }
        }
        score
    }

    /// Best legal Aqueduct site for `cid` when this gene is active; falls back
    /// to lexicographical `.min()` when off or frozen.
    pub(super) fn best_industrial_aqueduct_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        aqueduct: Name,
    ) -> Option<Pos> {
        let sites: Vec<Pos> = g
            .district_sites(cid, aqueduct)
            .into_iter()
            .filter(|pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district: aqueduct,
                        pos: *pos,
                    },
                )
            })
            .collect();
        if sites.is_empty() {
            return None;
        }
        if !self.industrial_aqueducts_lift_housing_and_output || !self.plays_planning_rules() {
            return sites.into_iter().min();
        }
        sites.into_iter().max_by(|a, b| {
            Self::industrial_aqueduct_site_score(g, cid, *a)
                .cmp(&Self::industrial_aqueduct_site_score(g, cid, *b))
                .then_with(|| b.cmp(a))
        })
    }

    fn industrial_aqueduct_adjacent_iz(g: &Game, pid: usize, pos: Pos) -> bool {
        for nbr in g.nbrs(pos) {
            if let Some(tile) = g.map.get(nbr) {
                if tile
                    .district
                    .is_some_and(|d| g.district_family(d) == crate::name!("industrial_zone"))
                {
                    return true;
                }
            }
        }
        for cid in g.player_city_ids(pid) {
            if g.cities[&cid].queue.iter().any(|item| {
                matches!(item, Item::District { district, pos: dpos }
                    if g.district_family(*district) == crate::name!("industrial_zone")
                        && g.wdist(*dpos, pos) == 1)
            }) {
                return true;
            }
        }
        false
    }

    fn industrial_aqueduct_may_defer(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        let invested = g.item_invested_production(cid, head);
        let remaining = (g.item_cost_for_city(pid, cid, head) - invested).max(0.0);
        let prod = g.city_yields(cid).production.max(0.5);
        if remaining <= prod * 2.0 {
            return false;
        }
        match head {
            Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Repair { .. }
            | Item::Formation { .. }
            | Item::Product { .. } => false,
            Item::Unit { unit } => {
                !matches!(
                    unit.as_str(),
                    "settler" | "builder" | "trader" | "spy" | "archaeologist"
                ) && g.rules.units[*unit].class != "religious"
            }
            Item::Building { building } => !matches!(
                building.as_str(),
                "walls"
                    | "medieval_walls"
                    | "renaissance_walls"
                    | "tsikhe"
                    | "granary"
                    | "monument"
                    | "library"
                    | "university"
                    | "research_lab"
                    | "amphitheater"
                    | "workshop"
                    | "factory"
                    | "shrine"
                    | "temple"
                    | "market"
                    | "lighthouse"
                    | "sewer"
            ),
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "aqueduct"
                        | "campus"
                        | "industrial_zone"
                        | "government_plaza"
                        | "spaceport"
                        | "theater_square"
                        | "holy_site"
                        | "commercial_hub"
                        | "harbor"
                ) && invested <= 0.0
            }
        }
    }

    /// Proactively claim at most one high-synergy Aqueduct per turn on calm
    /// peacetime cities approaching their housing cap (`pop + 2 >= housing`)
    /// or adjacent to a standing/queued Industrial Zone.
    pub(super) fn claim_industrial_synergy_aqueduct(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.industrial_aqueducts_lift_housing_and_output || !self.plays_planning_rules() {
            return;
        }
        if plan.strategy == GrandStrategy::Recovery {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        if at_major_war {
            return;
        }

        let aqueduct = BasicAi::civ_district(g, pid, "aqueduct");
        let max_turns = g.standard_duration(INDUSTRIAL_AQUEDUCT_MAX_STANDARD_TURNS) as f64;
        let mut candidates: Vec<(i32, f64, u32, Item)> = Vec::new();

        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.pop < INDUSTRIAL_AQUEDUCT_MIN_POP
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || g.city_has_district_family(city, crate::name!("aqueduct"))
            {
                continue;
            }
            if city.queue.iter().any(|item| {
                matches!(item, Item::District { district, .. }
                    if g.district_family(*district) == crate::name!("aqueduct"))
            }) {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if !Self::industrial_aqueduct_may_defer(g, pid, cid, head) {
                    continue;
                }
            }
            let Some(pos) = self.best_industrial_aqueduct_site(g, pid, cid, aqueduct) else {
                continue;
            };
            let iz_synergy = Self::industrial_aqueduct_adjacent_iz(g, pid, pos);
            let housing = g.city_housing(city);
            let proactive_housing = city.pop as f64 + 2.0 >= housing;
            if !iz_synergy && !proactive_housing {
                continue;
            }
            let item = Item::District {
                district: aqueduct,
                pos,
            };
            let prod = g.city_yields(cid).production.max(0.5);
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let rem = (g.item_cost_for_city(pid, cid, &item)
                    - g.item_invested_production(cid, &item))
                .max(0.0);
                rem / prod
            });
            if !turns.is_finite() || turns > max_turns {
                continue;
            }
            let priority = Self::industrial_aqueduct_site_score(g, cid, pos)
                + if iz_synergy { 80 } else { 0 }
                + if proactive_housing { 50 } else { 0 };
            candidates.push((priority, turns, cid, item));
        }

        candidates.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });

        if let Some((_, _, cid, item)) = candidates.into_iter().next() {
            if let Some(city) = g.cities.get_mut(&cid) {
                city.queue.retain(|existing| existing != &item);
                city.queue.insert(0, item);
            }
        }
    }
}

#[cfg(test)]
mod tests;
