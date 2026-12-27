//! Buy high-adjacency ring-2/3 tiles before placing weak ring-1 specialty
//! districts (`plays_planning_rules`).
//!
//! Previously, `Action::BuyPlot` was only used for Greek Acropolis hills,
//! Mongolian Keshig pastures, barbarian camps, strategic resources, chokepoints,
//! and worked 2-Production tiles — never for ring-2/3 `+3..+6` Mountain/Reef/
//! Geothermal Campuses, Aqueduct/Dam/Mine Industrial Zones, Natural-Wonder/
//! Mountain Holy Sites, Wonder Theater Squares, or River/Harbor Commercial
//! Hubs. Buying a single 60-Gold `+4` Campus tile turns a `+0` ring-1 Campus
//! into a `+4` Rationalism-qualifying Campus (`+8` with Natural Philosophy,
//! plus `+50%` on Library, University, and Research Lab).
//!
//! Runs inside `buy_at_peace` ahead of generic `production_tile_purchase`,
//! strictly at peace (`!at_war_with_a_major`), with `threatened_city.is_none()`,
//! and respecting the full upkeep, watched-capital, and opening-Builder Gold
//! reserves. Buys at most one high-adjacency tile per turn.

use super::*;

const DISTRICT_SITE_ATTACK_MEMORY: u32 = 4;
const MIN_CANDIDATE_ADJACENCY: f64 = 3.0;
const MIN_ADJACENCY_GAIN: f64 = 2.0;

impl AdvancedAi {
    fn planning_unlocked_district_for_family(g: &Game, pid: usize, family: Name) -> Option<Name> {
        let player = &g.players[pid];
        let unlocked = |spec: &crate::rules::DistrictSpec| {
            spec.buildable
                && spec
                    .tech
                    .as_ref()
                    .is_none_or(|tech| player.techs.contains(tech))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|civic| player.civics.contains(civic))
        };
        if let Some((&unique, _)) = g.rules.districts.iter().find(|(_, spec)| {
            spec.replaces == Some(family)
                && spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| g.owns_civ_unique(pid, civ))
                && unlocked(spec)
        }) {
            return Some(unique);
        }
        g.rules
            .districts
            .get_interned(family)
            .filter(|spec| unlocked(spec))
            .map(|_| family)
    }

    fn planning_plot_accepts_land_district(
        g: &Game,
        pid: usize,
        cid: u32,
        dname: Name,
        pos: Pos,
    ) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        let city = &g.cities[&cid];
        let spec = &g.rules.districts[dname];
        let dist = g.wdist(pos, city.pos);
        if pos == city.pos || dist > 3 || spec.water {
            return false;
        }
        if tile.flooded
            || tile.fallout_until > g.turn
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
            || tile.wonder_foundation.is_some()
            || tile.improvement == Some(crate::name!("national_park"))
            || !g.rules.is_passable(tile)
            || g.rules.is_water(tile)
        {
            return false;
        }
        let player = &g.players[pid];
        let vietnam_specialty = player.civ == "Vietnam" && spec.specialty && !spec.water;
        if vietnam_specialty
            && !matches!(
                tile.feature.map(|f| f.as_str()),
                Some("forest" | "jungle" | "marsh")
            )
        {
            return false;
        }
        if player.civ == "Gaul" && spec.specialty && dist == 1 {
            return false;
        }
        if let Some(feature) = tile.feature {
            let blocked = g
                .rules
                .features
                .get_interned(feature)
                .is_some_and(|f| f.natural_wonder || f.blocks_district);
            if blocked {
                return false;
            }
            if !vietnam_specialty && spec.placement != "forest" {
                let clear_tech = match feature.as_str() {
                    "forest" => Some(crate::name!("mining")),
                    "jungle" => Some(crate::name!("bronze_working")),
                    "marsh" => Some(crate::name!("irrigation")),
                    _ => None,
                };
                if let Some(tech) = clear_tech {
                    if !player.techs.contains(&tech)
                        || g.congress_effect_active("deforestation_treaty", "A", &feature)
                    {
                        return false;
                    }
                }
            }
        }
        if let Some(resource) = tile.resource {
            if g.resource_visible_to(pid, resource.as_str()) {
                let barred = g
                    .rules
                    .resources
                    .get_interned(resource)
                    .is_some_and(|rspec| {
                        rspec.harvest.as_ref().is_none_or(|harvest| {
                            player.civ == "Maori"
                                || harvest
                                    .tech
                                    .is_some_and(|tech| !player.techs.contains(&tech))
                        })
                    });
                if barred {
                    return false;
                }
            }
        }
        match spec.placement.as_str() {
            "hills" => tile.hills,
            "hills_adjacent_city" => tile.hills && dist == 1,
            "flat_land" => !tile.hills,
            "not_adjacent_city" => !g.nbrs(pos).into_iter().any(|n| g.city_at(n).is_some()),
            "forest" => matches!(tile.feature.map(|f| f.as_str()), Some("forest" | "jungle")),
            "vietnam_feature" => matches!(
                tile.feature.map(|f| f.as_str()),
                Some("forest" | "jungle" | "marsh")
            ),
            "coast_or_water_park" | "aqueduct" | "dam" | "canal" => false,
            _ => true,
        }
    }

    fn planning_district_primary_adjacency(g: &Game, family: &str, dname: Name, pos: Pos) -> f64 {
        let y = g.district_yields(dname, pos);
        match family {
            "campus" => y.science,
            "industrial_zone" => y.production,
            "holy_site" => y.faith,
            "theater_square" => y.culture,
            "commercial_hub" => y.gold,
            _ => 0.0,
        }
    }

    /// Pick the best affordable ring-2/3 plot that upgrades an open core
    /// district's adjacency by at least +2 to at least +3 (with a strong bonus
    /// when crossing Campus Rationalism's +4 threshold).
    pub(super) fn planning_district_site_buyout_pick(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(f64, u32, Pos, Name, f64, f64)> {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let budget = g.players[pid].gold
            - self.purchase_upkeep_floor(g, pid, 0.0)
            - self.watched_capital_defender_reserve(g, pid).max(0.0)
            - self.opening_builder_reserve(g, pid, plan);
        if budget <= 0.0 || g.least_plot_price(pid) > budget + 1e-9 {
            return None;
        }

        let target = self.active_victory_target(g);
        let families: &[(&str, f64)] = match target {
            Some(VictoryTarget::Science) => &[
                ("campus", 3.5),
                ("industrial_zone", 2.8),
                ("commercial_hub", 1.8),
            ],
            Some(VictoryTarget::Culture) => &[
                ("theater_square", 3.2),
                ("campus", 2.6),
                ("holy_site", 2.5),
                ("industrial_zone", 2.2),
                ("commercial_hub", 1.8),
            ],
            Some(VictoryTarget::Religion) => &[
                ("holy_site", 3.5),
                ("campus", 2.5),
                ("industrial_zone", 2.0),
                ("commercial_hub", 1.6),
            ],
            _ => &[
                ("campus", 3.0),
                ("industrial_zone", 2.6),
                ("commercial_hub", 2.0),
                ("theater_square", 1.8),
            ],
        };

        let unlocked: Vec<(&str, f64, Name)> = families
            .iter()
            .filter_map(|&(family, weight)| {
                Self::planning_unlocked_district_for_family(g, pid, Name::new(family))
                    .map(|dname| (family, weight, dname))
            })
            .collect();
        if unlocked.is_empty() {
            return None;
        }

        let _memo = g.query_memo();
        let mut best: Option<(f64, u32, Pos, f64, Name, f64, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= DISTRICT_SITE_ATTACK_MEMORY)
            {
                continue;
            }
            let purchasable: Vec<(Pos, f64)> = g
                .wdisk(city.pos, 3)
                .into_iter()
                .filter_map(|pos| {
                    let cost = g.plot_purchase_cost(pid, cid, pos)?;
                    (cost <= budget + 1e-9).then_some((pos, cost))
                })
                .collect();
            if purchasable.is_empty() {
                continue;
            }

            for &(family, weight, dname) in &unlocked {
                let family_name = Name::new(family);
                if g.city_has_district_family(city, family_name)
                    || !g.city_accepts_new_district_site(city, dname)
                    || city.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == family_name)
                    })
                {
                    continue;
                }
                let owned_best = g
                    .district_sites(cid, dname)
                    .into_iter()
                    .map(|pos| Self::planning_district_primary_adjacency(g, family, dname, pos))
                    .max_by(f64::total_cmp)
                    .unwrap_or(0.0);

                for &(pos, cost) in &purchasable {
                    if !Self::planning_plot_accepts_land_district(g, pid, cid, dname, pos) {
                        continue;
                    }
                    let adj = Self::planning_district_primary_adjacency(g, family, dname, pos);
                    let gain = adj - owned_best;
                    if adj < MIN_CANDIDATE_ADJACENCY || gain < MIN_ADJACENCY_GAIN {
                        continue;
                    }
                    let rationalism_cross = if family == "campus" && adj >= 4.0 && owned_best < 4.0
                    {
                        4.0
                    } else {
                        0.0
                    };
                    let score = gain * weight + rationalism_cross - cost / 45.0;
                    if score <= 0.0 {
                        continue;
                    }
                    let better = best.as_ref().is_none_or(|old| {
                        score
                            .total_cmp(&old.0)
                            .then_with(|| old.1.cmp(&cid))
                            .then_with(|| old.2.cmp(&pos))
                            .is_gt()
                    });
                    if better {
                        best = Some((score, cid, pos, cost, dname, adj, owned_best));
                    }
                }
            }
        }
        best.map(|(_, cid, pos, cost, dname, adj, owned_best)| {
            (cost, cid, pos, dname, adj, owned_best)
        })
    }

    pub(super) fn planning_district_site_buyout(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cost, city, pos, dname, adj, owned_best)) =
            self.planning_district_site_buyout_pick(g, pid, plan)
        else {
            return false;
        };
        let before = g.players[pid].gold;
        if g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_err() {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys a +{adj:.0} {} site at {pos:?}", g.cities[&city].name, plain(dname.as_str());
            "district site buyout: {:.0} of {before:.0} Gold upgrades owned best +{owned_best:.0} to +{adj:.0}",
            before - g.players[pid].gold);
        true
    }
}
