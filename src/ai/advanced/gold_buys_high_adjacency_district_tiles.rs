//! `gold-buys-high-adjacency-district-tiles`: spend surplus peacetime Gold to
//! buy unowned Ring-2/3 tiles that unlock a major adjacency leap (`+3+` total
//! and at least `+2` above our best currently owned legal placement) for a
//! city's next core specialty district (Campus, Industrial Zone, Holy Site,
//! Theater Square, Commercial Hub).
//!
//! Why:
//! - `gold-buys-the-production-tile` only buys tiles for raw worked
//!   `Production >= 2 && Food >= 1`, ignoring Ring-2/3 tiles whose raw yield
//!   is ordinary (e.g., flat Plains/Grassland beside 3 Mountains, 2 Reefs, a
//!   Geothermal Fissure, a Natural Wonder, or an Aqueduct/Dam cluster) yet
//!   deliver a `+4` to `+6` district adjacency — doubling district output and
//!   crossing the `+4` policy threshold (`Rationalism`, `Grand Opera`,
//!   `Simultaneum`, `Free Market`, `Natural Philosophy`, `Craftsmen`).
//! - Buying one premier `+4/+5` district plot for 50-90 Gold instead of placing
//!   a `+0/+1` ring-1 district pays dividends every single turn for the rest
//!   of the game.
//!
//! Uses only own cities, own unlocked techs/civics, visible tiles, and
//! standard Civ VI `Action::BuyPlot` legality. Opt-in
//! (`gold_buys_high_adjacency_district_tiles = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;

const ADJACENCY_PLOT_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Choose at most one unowned Ring-2/3 plot whose purchase unlocks a large
    /// adjacency leap (`>= 3.0` and `>= best_owned + 2.0`) for a core specialty
    /// district the city still needs and has unlocked. Exact `None` when the
    /// gene is off or `!self.plays_planning_rules()`.
    pub(super) fn high_adjacency_district_tile_choice(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(f64, u32, Pos)> {
        if !self.gold_buys_high_adjacency_district_tiles
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
            || self.besieged_capital_holds_the_chest(g, pid)
        {
            return None;
        }
        let budget = g.players[pid].gold
            - self.purchase_upkeep_floor(g, pid, 0.0)
            - self.watched_capital_defender_reserve(g, pid).max(0.0)
            - self.opening_builder_reserve(g, pid, plan)
            - 50.0;
        if budget <= 0.0 || g.least_plot_price(pid) > budget + 1e-9 {
            return None;
        }

        let player = &g.players[pid];
        let families: &[(&str, f64)] = match plan.strategy {
            GrandStrategy::Science => &[
                ("campus", 1.5),
                ("industrial_zone", 1.35),
                ("commercial_hub", 0.9),
            ],
            GrandStrategy::Culture => &[
                ("theater_square", 1.45),
                ("campus", 1.0),
                ("holy_site", 1.0),
                ("commercial_hub", 0.9),
            ],
            GrandStrategy::Religion => &[
                ("holy_site", 1.55),
                ("campus", 1.0),
                ("industrial_zone", 1.0),
            ],
            GrandStrategy::Conquest => &[
                ("campus", 1.35),
                ("industrial_zone", 1.35),
                ("commercial_hub", 1.0),
            ],
            _ => &[
                ("campus", 1.3),
                ("industrial_zone", 1.25),
                ("commercial_hub", 1.0),
                ("holy_site", 1.0),
            ],
        };

        let mut best: Option<(f64, u32, Pos, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= ADJACENCY_PLOT_ATTACK_MEMORY
            {
                continue;
            }
            // Collect candidate unlocked specialty districts this city still lacks.
            let mut needed: Vec<(Name, f64, f64)> = Vec::new();
            for &(fam, weight) in families {
                let fam_name = Name::new(fam);
                let has_or_queued = g.city_has_district_family(city, fam_name)
                    || city.queue.iter().any(|item| {
                        matches!(
                            item,
                            Item::District { district, .. } if g.district_family(*district) == fam_name
                        )
                    })
                    || city.owned_tiles.iter().any(|&p| {
                        g.map
                            .get(p)
                            .and_then(|t| t.district_foundation.as_ref())
                            .is_some_and(|f| g.district_family(f.district) == fam_name)
                    });
                if has_or_queued {
                    continue;
                }
                let district = BasicAi::civ_district(g, pid, fam);
                let Some(spec) = g.rules.districts.get(district) else {
                    continue;
                };
                if spec.tech.is_some_and(|t| !player.techs.contains(&t))
                    || spec.civic.is_some_and(|c| !player.civics.contains(&c))
                {
                    continue;
                }
                let best_owned = g
                    .district_sites(cid, district)
                    .into_iter()
                    .map(|p| g.district_yields(district, p).total())
                    .fold(0.0_f64, f64::max);
                needed.push((district, weight, best_owned));
            }
            if needed.is_empty() {
                continue;
            }

            for pos in g.wdisk(city.pos, 3) {
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if cost > budget + 1e-9 {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if g.rules.is_water(tile)
                    || tile.terrain == "mountain"
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                // Do not buy a plot locked by an unremovable Luxury or revealed Strategic.
                if let Some(res) = tile.resource {
                    let blocked = g.rules.resources.get(res).is_some_and(|spec| {
                        spec.class == "luxury"
                            || (spec.class == "strategic" && g.resource_visible_to(pid, res))
                    });
                    if blocked {
                        continue;
                    }
                }

                for &(district, weight, best_owned) in &needed {
                    let adj = g.district_yields(district, pos).total();
                    let lift = adj - best_owned;
                    if adj < 3.0 || lift < 2.0 {
                        continue;
                    }
                    let threshold_bonus = if best_owned < 4.0 && adj >= 4.0 {
                        1.5
                    } else {
                        0.0
                    };
                    let score = ((lift + threshold_bonus) * weight) / cost.max(25.0);
                    let better = match best {
                        None => true,
                        Some((old_score, old_cid, old_pos, _)) => {
                            score > old_score + 1e-9
                                || ((score - old_score).abs() <= 1e-9
                                    && (cid, pos) < (old_cid, old_pos))
                        }
                    };
                    if better {
                        best = Some((score, cid, pos, cost));
                    }
                }
            }
        }

        best.map(|(_, cid, pos, cost)| (cost, cid, pos))
    }

    /// Execute at most one high-adjacency district plot purchase per turn.
    /// Exact no-op when the gene is off or `!self.plays_planning_rules()`.
    pub(super) fn high_adjacency_district_tile_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cost, city, pos)) = self.high_adjacency_district_tile_choice(g, pid, plan) else {
            return false;
        };
        g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_ok()
    }
}

#[cfg(test)]
mod tests;
