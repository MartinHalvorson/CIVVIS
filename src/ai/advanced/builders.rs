//! Builders: what `AdvancedAi`'s Builders improve, and how they get there.
//!
//! `advanced_builder_step` moves each Builder: it ranks the jobs
//! (`builder_jobs_ranked`, `worthwhile_improvements`), walks to the first
//! reachable one, and retreats from a barbarian capture. Improvements are
//! priced by `improvement_value` (tree yields, appeal, and the production
//! foundation a city is short of). `advanced_special_improver_step` places
//! the special improvements other units build, priced by
//! `special_improvement_value`.
//!
//! Moved verbatim out of the one `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-04). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::OnceCell;
use std::ops::ControlFlow;

mod culture_ski_resorts;
mod diagnostics;
mod native_strategic_repair;
mod shore;

/// How near a launch pad a Builder behind others waits for it. Two turns' walk at most.
const PAD_QUEUE_RADIUS: i32 = 3;

/// Per-city cached values reused across every candidate tile and improvement
/// within one city during a Builder sweep, eliminating repeated
/// `city_yields`, `city_housing_headroom`, and `growth_citizens` calls.
pub(super) struct BuilderCityCtx {
    cid: u32,
    pop: i32,
    yields: Option<Yields>,
    housing_headroom: Option<f64>,
    shortfall: Option<f64>,
}

impl BuilderCityCtx {
    #[inline]
    pub(super) fn new(cid: u32, pop: i32) -> Self {
        Self {
            cid,
            pop,
            yields: None,
            housing_headroom: None,
            shortfall: None,
        }
    }

    #[inline]
    pub(super) fn city_yields(&mut self, g: &Game) -> Yields {
        *self.yields.get_or_insert_with(|| g.city_yields(self.cid))
    }

    #[inline]
    pub(super) fn food_surplus(&mut self, g: &Game) -> f64 {
        self.city_yields(g).food - 2.0 * self.pop as f64
    }

    #[inline]
    pub(super) fn housing_headroom(&mut self, g: &Game, city: &crate::game::City) -> f64 {
        *self
            .housing_headroom
            .get_or_insert_with(|| g.city_housing_headroom(city))
    }

    #[inline]
    pub(super) fn shortfall(&mut self, ai: &AdvancedAi, g: &Game) -> f64 {
        if let Some(val) = self.shortfall {
            return val;
        }
        let val = if ai.active_victory_target(g).is_none() {
            0.0
        } else {
            ((PRODUCTION_CITY_FOUNDATION_FLOOR - self.city_yields(g).production.max(0.0))
                / PRODUCTION_CITY_FOUNDATION_FLOOR)
                .clamp(0.0, 1.0)
        };
        self.shortfall = Some(val);
        val
    }
}

/// Per-sweep cache of `improvement_tree_yields(g, owner, imp)` for the 7
/// improvements that receive tech/civic tree yield bonuses.
#[derive(Default)]
struct BuilderTreeYieldsCache {
    owner: Option<usize>,
    mine: Option<Yields>,
    quarry: Option<Yields>,
    lumber_mill: Option<Yields>,
    pasture: Option<Yields>,
    plantation: Option<Yields>,
    camp: Option<Yields>,
    fishing_boats: Option<Yields>,
}

impl BuilderTreeYieldsCache {
    #[inline]
    fn get(&mut self, g: &Game, owner: usize, improvement: &str) -> Yields {
        if self.owner != Some(owner) {
            *self = Self {
                owner: Some(owner),
                ..Self::default()
            };
        }
        let slot = match improvement {
            "mine" => &mut self.mine,
            "quarry" => &mut self.quarry,
            "lumber_mill" => &mut self.lumber_mill,
            "pasture" => &mut self.pasture,
            "plantation" => &mut self.plantation,
            "camp" => &mut self.camp,
            "fishing_boats" => &mut self.fishing_boats,
            _ => return Yields::default(),
        };
        *slot.get_or_insert_with(|| AdvancedAi::improvement_tree_yields(g, owner, improvement))
    }
}

// A second decision on a later native frame of the same turn.
mod held_steps;

impl AdvancedAi {
    pub(super) fn improvement_value(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        self.improvement_value_with_appeal(g, pid, pos, improvement, strategy, &OnceCell::new())
    }

    /// See `improvement_upgrades_count`. Share the tree upgrades and the
    /// owner's Mine adjustments with `Game::player_tile_yields`.
    pub(super) fn improvement_tree_yields(g: &Game, pid: usize, improvement: &str) -> Yields {
        let tree = |effect: &str| g.tree_effect(pid, effect);
        let mut yields = Yields::default();
        match improvement {
            "mine" => return g.mine_yield_changes(pid),
            "quarry" => yields.production += tree("quarry_production"),
            "lumber_mill" => yields.production += tree("lumber_mill_production"),
            "pasture" => {
                yields.food += tree("pasture_food");
                yields.production += tree("pasture_production");
            }
            "plantation" => {
                yields.food += tree("plantation_food");
                yields.gold += tree("plantation_gold");
            }
            "camp" => {
                yields.food += tree("camp_food");
                yields.production += tree("camp_production");
                yields.gold += tree("camp_gold");
            }
            "fishing_boats" => {
                yields.food += tree("fishing_boats_food");
                yields.production += tree("fishing_boats_production");
                yields.gold += tree("fishing_boats_gold");
            }
            _ => {}
        }
        yields
    }

    pub(super) fn improvement_value_with_appeal(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
        appeal: &OnceCell<f64>,
    ) -> f64 {
        let tile = &g.map.tiles[&pos];
        let spec = &g.rules.improvements[improvement];
        let owner = tile
            .owner_city
            .and_then(|city| g.cities.get(&city))
            .map(|city| city.owner);
        let tree_yields = if self.improvement_upgrades_count {
            owner
                .map(|o| Self::improvement_tree_yields(g, o, improvement))
                .unwrap_or_default()
        } else {
            Yields::default()
        };
        self.improvement_value_with_parts(
            g,
            pid,
            pos,
            tile,
            improvement,
            spec,
            owner,
            tree_yields,
            strategy,
            appeal,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn improvement_value_with_parts(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
        owner: Option<usize>,
        tree_yields: Yields,
        strategy: GrandStrategy,
        appeal: &OnceCell<f64>,
    ) -> f64 {
        // The current improvement and all alternatives share this site.
        // A Farm, Mine or any other choice without an Appeal effect can
        // be priced without walking the six neighbours.
        let has_effects = !spec.effects.is_empty();
        let from_appeal = |key: &str| {
            if !has_effects {
                return 0.0;
            }
            match spec.effects.get(key) {
                Some(&rate) if rate != 0.0 => {
                    rate * *appeal.get_or_init(|| f64::from(g.tile_appeal(pos).max(0)))
                }
                _ => 0.0,
            }
        };
        let mut yields = spec.yields;
        if has_effects {
            yields.gold += from_appeal("appeal_gold");
        }
        if self.improvement_upgrades_count && owner.is_some() {
            yields.add(tree_yields);
        }
        // A unique improvement's neighbours, river, civics and Appeal, which
        // its printed yields leave out: a Terrace Farm is 1 Food there and 5
        // beside four Mountains.
        if self.unique_improvements_at_their_pay && spec.unique_to.is_some() {
            yields.add(g.unique_improvement_clauses(
                owner.unwrap_or(pid),
                pos,
                Name::new(improvement),
            ));
        }
        // Canada's 2 more on Tundra and Snow, as the tile will pay it.
        if let Some(owner) = owner {
            yields.add(g.last_best_west_yields(owner, tile.terrain, Name::new(improvement)));
            // Nubia's Mines, the Khmer's and the Maya's Farms, and what a Maori
            // wood stops paying once it is improved.
            yields.add(g.leader_land_job_yields(owner, pos, Name::new(improvement)));
        }
        // `korea-mines-beside-the-seowon`: Three Kingdoms' +1 Science per
        // Mine and +1 Food per Farm beside a Seowon. Zero with the gene off.
        // See `advanced/korea_mines_beside_the_seowon.rs`.
        yields.add(self.three_kingdoms_improvement_yields(g, pos, improvement));
        // ★ Rings 4 and 5 are territory, not jobs (`CITY_WORK_RANGE`): no
        // citizen works a plot there, so it pays its resource, its Tourism
        // and its eureka, never its yields. A Farm out there was a wasted
        // charge.
        let unworked_ring = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid).map(|city| (cid, city)))
            .is_some_and(|(cid, city)| {
                let work_range = g.city_work_range(cid);
                g.wdist_capped(city.pos, pos, work_range) > work_range
            });
        let mut value = if unworked_ring {
            0.0
        } else {
            self.yield_value(yields, strategy)
        };
        if self.plays_planning_rules() && !unworked_ring {
            if let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) {
                let amenity = spec.effects.get("amenity").copied().unwrap_or(0.0)
                    + if spec
                        .effects
                        .get("adjacent_water_amenity")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
                        && g.nbrs(pos).into_iter().any(|n| {
                            g.map
                                .get(n)
                                .is_some_and(|t| matches!(t.terrain.as_str(), "coast" | "ocean"))
                        })
                    {
                        spec.effects
                            .get("adjacent_water_amenity")
                            .copied()
                            .unwrap_or(0.0)
                    } else {
                        0.0
                    };
                if amenity > 0.0 {
                    let surplus = g.city_amenity_surplus(city);
                    // BBG Happy (+8%) and Ecstatic (+16%) multiply every city
                    // yield; even a non-deficit city gains strongly from
                    // Liang's City Park (+1 Amenity, +2 Housing, +3 Sci, +2 Cul)
                    // or a Golf Course.
                    let per_amenity = if surplus < 0 {
                        16.0
                    } else if surplus < 3 {
                        10.0
                    } else {
                        5.0
                    };
                    value += amenity * per_amenity;
                }
                if spec.housing >= 1.0 && city.pop >= 3 {
                    let headroom = g.city_housing_headroom(city);
                    let per_housing = if headroom <= 1.0 {
                        5.0
                    } else if headroom <= 2.0 {
                        2.5
                    } else {
                        0.0
                    };
                    value += spec.housing * per_housing;
                }
            }
            let adj_appeal = spec.effects.get("adjacent_appeal").copied().unwrap_or(0.0);
            if adj_appeal > 0.0
                && (strategy == GrandStrategy::Culture
                    || self.active_victory_target(g) == Some(VictoryTarget::Culture))
            {
                let boosted_neighbors = g
                    .nbrs(pos)
                    .into_iter()
                    .filter(|&n| {
                        g.map.get(n).is_some_and(|t| {
                            !matches!(t.terrain.as_str(), "coast" | "ocean")
                                && t.owner_city
                                    .and_then(|cid| g.cities.get(&cid))
                                    .is_some_and(|c| c.owner == pid)
                        })
                    })
                    .count() as f64;
                value += adj_appeal * boosted_neighbors * 1.5;
            }
        }
        let values_tourism = strategy == GrandStrategy::Culture
            || (self.plays_planning_rules()
                && self.active_victory_target(g) == Some(VictoryTarget::Culture));
        if values_tourism && has_effects {
            // Tourism is cumulative: delaying a resort or national park by
            // dozens of turns loses visitors that cannot be recovered by an
            // equivalent late-game yield. Treat it as a durable strategic
            // yield so builders seek tourist sites as soon as they unlock.
            let tourism = spec.effects.get("tourism").copied().unwrap_or(0.0)
                + from_appeal("appeal_tourism")
                + yields.gold * spec.effects.get("gold_tourism").copied().unwrap_or(0.0);
            value += tourism * 35.0;
        }
        // `sweden-builds-open-air-museums`: the museum's Culture and Tourism,
        // which its spec does not carry. Zero with the gene off. See
        // `advanced/sweden_builds_open_air_museums.rs`.
        value += self.open_air_museum_value(g, pid, pos, improvement, strategy);
        // `unique-improvement-closes-the-dark-age`: the first unique
        // improvement while it would turn this era's Dark Age Normal. Zero
        // with the gene off. See `advanced/unique_improvement_closes_the_age.rs`.
        value += self.unique_improvement_age_premium(g, pid, improvement);
        if let Some(resource) = &tile.resource {
            // Only the improvement that actually works the resource connects
            // it. A Farm on an Iron hill was scoring the same premium as the
            // Mine, so the deposit read as already handled and no builder ever
            // came back for it.
            let worked = spec.resources.iter().any(|entry| entry == resource);
            value += match g.rules.resources[resource].class.as_str() {
                "luxury" => 14.0 * worked as i32 as f64,
                // A strategic deposit is not a yield: it is the empire's only
                // supply of the material every modern unit costs to build and
                // to upgrade into, and the stockpile it feeds is capped at 50,
                // so a second source still earns its Builder charge. Opening
                // one outranks any ordinary tile improvement in the game.
                "strategic" if worked => 30.0,
                "strategic" => 0.0,
                // A bonus resource is only ever its yields.
                _ if unworked_ring => 0.0,
                _ => 4.0,
            };
        }
        // A suzerain may improve a city-state deposit and a Nau may build
        // abroad. Game::boost_progress counts only our own tiles. Pricing
        // the owner's research here would also replace our commitments
        // with theirs, even when inspecting an existing improvement.
        let site_value = value + self.conversion_land_penalty(g, pos, improvement);
        if owner != Some(pid) {
            return site_value;
        }
        // `eureka_chasing_builder`: the boost this improvement on this tile
        // earns. See `advanced/deity_habits.rs`.
        site_value
            + self.builder_boost_premium(g, pos, improvement, value)
            // `culture-road-builds-its-triggers`: the improvement a near road
            // civic's Inspiration counts. Zero with the gene off. See
            // `advanced/culture_road_triggers.rs`.
            + self.culture_road_builder_premium(g, pos, improvement)
            // `science-road-builds-its-eurekas`: the improvement a near road
            // technology's Eureka counts. Zero with the gene off. See
            // `advanced/science_road_builds.rs`.
            + self.science_road_builder_premium(g, pos, improvement)
    }

    /// How far this own city remains from the output that lets it construct
    /// the infrastructure every victory lane depends on. The direct launcher
    /// deliberately names a victory target (Science by default), so this is
    /// a target contract rather than another default-on adaptive gene.
    pub(super) fn city_production_foundation_shortfall(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> f64 {
        if self.active_victory_target(g).is_none()
            || !g.cities.get(&cid).is_some_and(|city| city.owner == pid)
        {
            return 0.0;
        }
        ((PRODUCTION_CITY_FOUNDATION_FLOOR - g.city_yields(cid).production.max(0.0))
            / PRODUCTION_CITY_FOUNDATION_FLOOR)
            .clamp(0.0, 1.0)
    }

    /// The extra value of an improvement that raises production in a city
    /// still below its foundation. We price the improvement's *net* printed
    /// production over the standing improvement, so replacing a Mine with a
    /// Farm never earns a production rescue bonus. Ruleset and tree bonuses
    /// only make this conservative base gain larger in play.
    ///
    /// The shortfall takes the city's whole income to know, so a job that adds
    /// no production does not ask for it.
    pub(super) fn production_foundation_improvement_bonus(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
        city_shortfall: impl FnOnce() -> f64,
    ) -> f64 {
        let standing_production = g.map.tiles[&pos]
            .improvement
            .as_ref()
            .map(|standing| g.rules.improvements[standing].yields.production)
            .unwrap_or(0.0);
        let added_production =
            (g.rules.improvements[improvement].yields.production - standing_production).max(0.0);
        if added_production <= 0.0 {
            return 0.0;
        }
        let city_shortfall = city_shortfall();
        if city_shortfall <= 0.0 {
            return 0.0;
        }
        self.yield_value(
            Yields {
                production: added_production,
                ..Yields::default()
            },
            strategy,
        ) * city_shortfall
            * PRODUCTION_FOUNDATION_IMPROVEMENT_MULTIPLIER
    }

    /// The Builder's normal improvement score, plus a bounded local
    /// production-foundation premium for a named victory lane. Keeping this
    /// wrapper at each routing site means a Builder standing in a weak city,
    /// the empire-wide target sweep, and the reachable-job fallback all make
    /// the same decision.
    pub(super) fn production_foundation_improvement_value(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
        city_shortfall: f64,
    ) -> f64 {
        self.marginal_improvement_value(g, pid, pos, improvement, strategy)
            + self.production_foundation_improvement_bonus(g, pos, improvement, strategy, || {
                city_shortfall
            })
    }

    /// The few military unique improvements are not Builder choices, so their
    /// most important effects are not ordinary tile yields. A Feitoria pays
    /// every foreign route, while a Roman Fort or Maori Pa pays when it makes
    /// a pressured frontier harder to cross. Price those effects directly so
    /// a special charge reaches the job its civilization is meant to have.
    fn special_improvement_value(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        let spec = &g.rules.improvements[improvement];
        let mut value = self.improvement_value(g, pid, pos, improvement, strategy);
        value += spec
            .effects
            .get("foreign_route_gold")
            .copied()
            .unwrap_or(0.0)
            * 6.0;
        value += spec
            .effects
            .get("foreign_route_production")
            .copied()
            .unwrap_or(0.0)
            * 9.0;

        let defensive_effect = spec.effects.get("defense").copied().unwrap_or(0.0) * 3.0
            + spec
                .effects
                .get("grant_fortification")
                .copied()
                .unwrap_or(0.0)
                * 3.0
            + spec
                .effects
                .get("hostile_movement_penalty")
                .copied()
                .unwrap_or(0.0)
                * 4.0
            + spec
                .effects
                .get("maori_heal_after_action")
                .copied()
                .unwrap_or(0.0)
                * 6.0;
        if defensive_effect <= 0.0 {
            return value;
        }
        let frontier = g.nbrs(pos).into_iter().any(|neighbor| {
            g.map
                .get(neighbor)
                .and_then(|tile| tile.owner_city)
                .and_then(|city| g.cities.get(&city))
                .is_some_and(|city| city.owner != pid)
        });
        let hostile_nearby = g.wdisk(pos, 4).into_iter().any(|neighbor| {
            g.unit_ids_at(neighbor).iter().any(|uid| {
                let unit = &g.units[uid];
                unit.owner != pid && g.is_at_war(pid, unit.owner)
            })
        });
        let at_war = g
            .players
            .iter()
            .any(|player| player.id != pid && player.alive && g.is_at_war(pid, player.id));
        let pressure = if hostile_nearby {
            3.0
        } else if at_war && frontier {
            2.0
        } else if frontier {
            1.25
        } else {
            0.5
        };
        value += defensive_effect * pressure;
        if strategy == GrandStrategy::Conquest && (frontier || hostile_nearby) {
            value += defensive_effect;
        }
        value
    }

    fn special_improvement_choice(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        pos: Pos,
        strategy: GrandStrategy,
    ) -> Option<(f64, Name)> {
        BasicAi::special_unit_improvements(g, pid, uid, pos)
            .into_iter()
            .map(|improvement| {
                (
                    self.special_improvement_value(g, pid, pos, &improvement, strategy),
                    improvement,
                )
            })
            .max_by(|(left_value, left), (right_value, right)| {
                left_value
                    .total_cmp(right_value)
                    .then_with(|| right.cmp(left))
            })
    }

    /// Route a military unique with a build charge through the same legal
    /// improvement surface as the rules engine. Unlike an ordinary Builder,
    /// this may deliberately leave our borders for an open foreign coast.
    /// Returning `None` preserves the unit's ordinary military turn whenever
    /// no legal strategic site exists.
    pub(crate) fn advanced_special_improver_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.charges <= 0 {
            return None;
        }
        let kind = unit.kind;
        if g.rules.units[kind].builds.is_empty() {
            return None;
        }
        let current = unit.pos;
        if let Some((_, improvement)) =
            self.special_improvement_choice(g, pid, uid, current, strategy)
        {
            return g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement,
                    },
                )
                .ok()
                .map(|_| true);
        }

        let mut candidates = Vec::new();
        BasicAi::for_each_special_improver_candidate(
            g,
            pid,
            &g.rules.units[kind].builds,
            current,
            |position, valid| {
                if let Some((value, _)) = valid
                    .into_iter()
                    .map(|improvement| {
                        (
                            self.special_improvement_value(
                                g,
                                pid,
                                position,
                                &improvement,
                                strategy,
                            ),
                            improvement,
                        )
                    })
                    .max_by(|(left_value, left), (right_value, right)| {
                        left_value
                            .total_cmp(right_value)
                            .then_with(|| right.cmp(left))
                    })
                {
                    candidates.push((value - g.wdist(current, position) as f64 * 0.7, position));
                }
            },
        );
        if candidates.is_empty() {
            return None;
        }
        let preferred = candidates
            .iter()
            .max_by(|(left_value, left), (right_value, right)| {
                left_value
                    .total_cmp(right_value)
                    .then_with(|| right.cmp(left))
            })
            .map(|(_, position)| *position);
        // A peak is worked from a tile beside it.
        if let Some(site) = preferred.filter(|site| g.stands_to_work(uid, *site)) {
            let (_, improvement) = self.special_improvement_choice(g, pid, uid, site, strategy)?;
            let order = g.improve_order(uid, improvement, site);
            return g.apply(pid, &order).ok().map(|_| true);
        }
        let mut fallback: FastSet<Pos> = FastSet::default();
        for &(_, position) in &candidates {
            if g.worked_from_beside(position) {
                fallback.extend(g.nbrs(position));
            } else {
                fallback.insert(position);
            }
        }
        preferred
            .and_then(|position| g.ground_to_work(uid, position))
            .and_then(|position| g.route_step(uid, position, 0))
            .or_else(|| g.route_step_to_any(uid, &fallback))
            .and_then(|to| {
                g.apply(pid, &Action::Move { unit: uid, to })
                    .ok()
                    .map(|_| true)
            })
    }

    /// Visit every improvement that genuinely upgrades `pos`, handing the
    /// caller each qualifying improvement together with its already-derived
    /// marginal value (`marginal_improvement_value`). Avoids re-pricing the
    /// tile and standing improvement when the caller only needs the best job
    /// score or existence, and avoids allocating/sorting intermediate vectors.
    fn for_each_worthwhile_improvement(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        strategy: GrandStrategy,
        active_victory: bool,
        mut on_choice: impl FnMut(Name, f64, f64),
    ) {
        let mut tree_cache = BuilderTreeYieldsCache::default();
        let tile = &g.map.tiles[&pos];
        let mut local_city_ctx = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|c| c.owner == pid)
            .map(|c| BuilderCityCtx::new(c.id, c.pop));
        let _ = self.for_each_worthwhile_improvement_with_ctx(
            g,
            pid,
            pos,
            strategy,
            active_victory,
            &mut tree_cache,
            local_city_ctx.as_mut(),
            false,
            |improvement, raw, marginal, _| {
                on_choice(improvement, raw, marginal);
                ControlFlow::Continue(())
            },
        );
    }

    /// Whether [`Self::worthwhile_improvements`] names any. It stops at the first: what a
    /// job after that would ask is not asked, as some of it is kept for the turn from then on.
    fn is_worth_a_job(&self, g: &Game, pid: usize, pos: Pos, strategy: GrandStrategy) -> bool {
        let mut tree_cache = BuilderTreeYieldsCache::default();
        let tile = &g.map.tiles[&pos];
        let mut local_city_ctx = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|c| c.owner == pid)
            .map(|c| BuilderCityCtx::new(c.id, c.pop));
        self.for_each_worthwhile_improvement_with_ctx(
            g,
            pid,
            pos,
            strategy,
            false,
            &mut tree_cache,
            local_city_ctx.as_mut(),
            true,
            |_, _, _, _| ControlFlow::Break(()),
        )
        .is_break()
    }

    #[allow(clippy::too_many_arguments)]
    fn for_each_worthwhile_improvement_with_ctx(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        strategy: GrandStrategy,
        active_victory: bool,
        tree_cache: &mut BuilderTreeYieldsCache,
        mut own_city_ctx: Option<&mut BuilderCityCtx>,
        any_will_do: bool,
        mut on_choice: impl FnMut(Name, f64, f64, Option<&mut BuilderCityCtx>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let tile = &g.map.tiles[&pos];
        if tile.improvement.is_none()
            && (tile.flooded
                || tile.district.is_some()
                || tile.is_a_building_site()
                || tile.wonder.is_some())
        {
            return ControlFlow::Continue(());
        }
        let valid = g.valid_builder_improvements(pid, pos);
        if valid.is_empty() || !g.has_ground_to_work(pos) {
            return ControlFlow::Continue(());
        }
        let owner_city = tile.owner_city.and_then(|cid| g.cities.get(&cid));
        let owner = owner_city.map(|city| city.owner);
        let own_city = owner_city.filter(|city| city.owner == pid);
        let has_resource = tile.resource.is_some();
        let appeal = OnceCell::new();
        let tile_worked = OnceCell::new();
        let need_tree_yields =
            self.improvement_upgrades_count || self.builders_improve_the_worked_for_production;
        // `first-luxury-first`: zero for every tile with the gene off, and
        // zero for any improvement that does not open the empire's first copy
        // of a luxury, so the ranking below is the shipped one until it fires.
        // Priced on BOTH sides — a plantation already standing here is not an
        // upgrade to itself — see `advanced/first_luxury.rs`.
        //
        // What the city adds takes its whole income to know, and is never less
        // than nothing: a value already above `enough` is given without it.
        let mut price = |improvement: Name, city_ctx: &mut Option<&mut BuilderCityCtx>, enough| {
            let imp_str = improvement.as_str();
            let spec = g
                .rules
                .improvements
                .get_interned(improvement)
                .unwrap_or_else(|| &g.rules.improvements[imp_str]);
            let owner_tree_yields = if self.improvement_upgrades_count {
                owner
                    .map(|o| tree_cache.get(g, o, imp_str))
                    .unwrap_or_default()
            } else {
                Yields::default()
            };
            let pid_tree_yields = if need_tree_yields && own_city.is_some() {
                if self.improvement_upgrades_count && owner == Some(pid) {
                    owner_tree_yields
                } else {
                    tree_cache.get(g, pid, imp_str)
                }
            } else {
                Yields::default()
            };
            let base = self.improvement_value_with_parts(
                g,
                pid,
                pos,
                tile,
                imp_str,
                spec,
                owner,
                owner_tree_yields,
                strategy,
                &appeal,
            );
            let lux = if has_resource {
                self.first_luxury_premium(g, pid, pos, imp_str)
            } else {
                0.0
            };
            if base + lux > enough {
                if let Some(city) = own_city {
                    let production = spec.yields.production + pid_tree_yields.production;
                    self.note_the_worked_tiles(g, pid, pos, city, production, &tile_worked);
                }
                return base + lux;
            }
            let worked = if let (Some(city), Some(ctx)) = (own_city, city_ctx.as_deref_mut()) {
                self.worked_production_premium_with_ctx(
                    g,
                    pid,
                    pos,
                    city,
                    spec,
                    pid_tree_yields.production,
                    strategy,
                    ctx,
                    &tile_worked,
                )
            } else {
                0.0
            };
            debug_assert!(worked >= 0.0);
            base + lux + worked
        };
        // Pricing our own current job also refreshes the boost planner's
        // commitments. Keep that visit even when there is no replacement.
        let current_value = tile
            .improvement
            .map(|standing| price(standing, &mut own_city_ctx, f64::INFINITY))
            .unwrap_or(0.0);
        if valid.is_empty() {
            return ControlFlow::Continue(());
        }
        let existing = if active_victory && tile.improvement.is_some() && !tile.pillaged {
            current_value
        } else {
            0.0
        };
        let worthwhile = current_value + 0.5;
        let enough = if any_will_do {
            worthwhile
        } else {
            f64::INFINITY
        };
        for improvement in valid {
            let raw = price(improvement, &mut own_city_ctx, enough);
            if raw > worthwhile {
                let marginal = if active_victory { raw - existing } else { raw };
                if on_choice(improvement, raw, marginal, own_city_ctx.as_deref_mut()).is_break() {
                    return ControlFlow::Break(());
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// Return only improvements that genuinely upgrade the tile. Comparing
    /// candidates in isolation made late-game builders oscillate between a
    /// high-value resort and a lower-value farm on successive turns.
    pub(super) fn worthwhile_improvements(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        strategy: GrandStrategy,
    ) -> Vec<Name> {
        // Score each candidate once and sort the scores. The comparator used
        // to re-derive both sides of every comparison, so ranking eight
        // improvements valued a tile's appeal and resource close to sixty
        // times instead of eight. Same order, same ties.
        let mut choices: Vec<(f64, Name)> = Vec::new();
        self.for_each_worthwhile_improvement(
            g,
            pid,
            pos,
            strategy,
            false,
            |improvement, raw, _| choices.push((raw, improvement)),
        );
        choices.sort_by_shared(|(a_value, a), (b_value, b)| {
            b_value.partial_cmp(a_value).unwrap().then(a.cmp(b))
        });
        choices
            .into_iter()
            .map(|(_, improvement)| improvement)
            .collect()
    }

    /// Take a Builder's next route step only if it is outside a direct
    /// Barbarian capture envelope. If the preferred route enters danger, a
    /// safe sidestep that still improves the route is allowed; otherwise the
    /// Builder holds on its already-safe tile until the visible raider moves.
    pub(super) fn builder_step_toward_barbarian_safe(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        self.builder_step_toward_barbarian_safe_with_routed(g, pid, uid, target)
    }

    pub(super) fn builder_step_toward_barbarian_safe_with_routed(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        self.base.step_toward(g, pid, uid, target)
    }

    /// Whether `pos` currently holds a plain resourceless Farm on a Breathtaking
    /// coastal tile that would legally host a Seaside Resort once cleared.
    fn farm_blocks_seaside_resort(&self, g: &Game, pos: Pos) -> Option<i32> {
        let tile = g.map.get(pos)?;
        if tile.improvement != Some(crate::name!("farm"))
            || tile.pillaged
            || tile.resource.is_some()
            || (tile.hills && g.rules.improvements.get("seaside_resort")?.requires_flat)
            || tile.flooded
            || tile.submerged
            || tile.drought
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || g.city_at(pos).is_some()
            || g.fallout_at(pos)
            || tile
                .feature
                .is_some_and(|feature| feature != crate::name!("volcanic_soil"))
            || !matches!(tile.terrain.as_str(), "grassland" | "plains" | "desert")
            || (!g.blocked_improvement_sites.is_empty()
                && g.blocked_improvement_sites.contains(&pos))
            || (!g.host_unmapped_improvements.is_empty()
                && g.host_unmapped_improvements.contains(&pos))
            || (!g.host_unmapped_districts.is_empty() && g.host_unmapped_districts.contains(&pos))
            || (!g.great_person_plots.is_empty() && g.great_person_plots.contains_key(&pos))
            || g.blocked_improvements
                .get(&pos)
                .is_some_and(|blocked| blocked.contains(&crate::name!("seaside_resort")))
        {
            return None;
        }
        if !g
            .nbrs(pos)
            .into_iter()
            .any(|neighbor| g.map.get(neighbor).is_some_and(|t| g.makes_a_coast(t)))
        {
            return None;
        }
        let appeal = g.tile_appeal(pos);
        (appeal
            >= g.rules
                .improvements
                .get("seaside_resort")?
                .min_appeal
                .unwrap_or(4))
        .then_some(appeal)
    }

    pub(super) fn advanced_builder_step_unfiltered(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> bool {
        if let Some(acted) = self.builder_support_step(g, pid, uid) {
            return acted;
        }
        let current = g.units[&uid].pos;
        if self.builder_reach_safety_on_for(g) {
            if let Some(acted) = self.civilian_flee_step(g, pid, uid) {
                return acted;
            }
        }
        // A City Center under fallout builds nothing until it is cleaned. See
        // `advanced/clean_the_city_center.rs`.
        if let Some(acted) = self.clean_the_city_center_step(g, pid, uid) {
            return acted;
        }
        // Keep a native Science launch's consumable crew for its space
        // projects. A vacant pad does not turn a festival into a launch.
        let reserves_space_crew = self.native_science_reserves_project_builders(g, pid)
            || self.royal_society_reserves_space_crew(g, pid);
        let project = g.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .copied()
                .filter(|city| {
                    let head = g.cities[city].queue.first();
                    matches!(head, Some(crate::game::Item::Project { .. }))
                        && (!reserves_space_crew || Self::royal_society_space_head(head))
                })
                .filter_map(|city| {
                    g.project_contribution_target(pid, city)
                        .map(|position| (g.wdist(current, position), position, city))
                })
                .min()
        });
        if let Some((_, position, city)) = project {
            self.builder_targets.remove(&uid);
            if current == position && g.can_contribute_project(pid, uid, city) {
                return g
                    .apply(pid, &Action::ContributeProject { unit: uid, city })
                    .is_ok();
            }
            if Self::waits_its_turn_at_the_pad(g, pid, uid, position) {
                return false;
            }
            let stepped = if self.builder_reach_safety_on_for(g) {
                self.builder_step_out_of_reach(g, pid, uid, position)
            } else {
                self.builder_step_toward_barbarian_safe(g, pid, uid, position)
            };
            if stepped {
                return true;
            }
        }
        if let Some(acted) = self.native_duel_keshig_pasture_step(g, pid, uid) {
            return acted;
        }
        // `chop-for-expansion`: a Settler under production is a deadline, and
        // the sweep below cannot see a chop — `worthwhile_improvements` ranks
        // improvements, and a builder operation is not one. Placed after the
        // project errand, which is an empire decision already taken, and ahead
        // of repair and improvement, which have no deadline. `None` with the
        // gene off, before anything is read.
        if let Some(acted) = self.conversion_land_builder(g, pid, uid) {
            return acted;
        }
        // `chop-feeds-the-long-build`: the same errand for a district, a
        // wonder or a space-race project. After the Settler, which is the
        // shorter deadline. `None` with the gene off, before anything is read.
        if let Some(acted) = self.chop_feeds_the_long_build_step(g, pid, uid, strategy) {
            return acted;
        }
        // `edge-unit-takes-the-soft-city`: a source of the edge unit's
        // resource inside our borders is improved first while its window is
        // open and nothing supplies it. `None` with the gene off.
        if let Some(acted) = self.edge_unit_builder_step(g, pid, uid) {
            return acted;
        }
        if let Some(acted) = self.air_resource_builder_step(g, pid, uid) {
            return acted;
        }
        if let Some((city, pos)) = BasicAi::charge_job(g, pid, uid) {
            if pos == current
                && g.can_contribute_district(pid, uid, city)
                && g.apply(pid, &Action::ContributeDistrict { unit: uid, city })
                    .is_ok()
            {
                self.builder_targets.remove(&uid);
                return true;
            }
            if pos != current {
                let stepped = if self.builder_reach_safety_on_for(g) {
                    self.builder_step_out_of_reach(g, pid, uid, pos)
                } else {
                    self.builder_step_toward_barbarian_safe(g, pid, uid, pos)
                };
                if stepped {
                    self.builder_targets.remove(&uid);
                    return true;
                }
            }
        }
        if let Some(acted) = self.native_war_strategic_repair_step(g, pid, uid) {
            return acted;
        }
        if let Some(acted) = self.planning_strategic_repair_step(g, pid, uid) {
            return acted;
        }
        if g.repairable_improvement_owner(current) == Some(pid) {
            self.builder_targets.remove(&uid);
            return g
                .apply(pid, &Action::RepairImprovement { unit: uid })
                .is_ok();
        }
        // `production-first`: the opening's own round of jobs. `None` with the
        // gene off. See `advanced/production_first/crews.rs`.
        if let Some(acted) = self.production_first_builder_step(g, pid, uid) {
            return acted;
        }
        let mut here = self.worthwhile_improvements(g, pid, current, strategy);
        let here_shortfall =
            if here.len() > 1 || (!here.is_empty() && self.journal().is_recording()) {
                g.map
                    .get(current)
                    .and_then(|tile| tile.owner_city)
                    .map(|cid| self.city_production_foundation_shortfall(g, pid, cid))
                    .unwrap_or(0.0)
            } else {
                0.0
            };
        if here_shortfall > 0.0 && here.len() > 1 {
            let mut scored_here: Vec<(f64, Name)> = here
                .into_iter()
                .map(|imp| {
                    (
                        self.production_foundation_improvement_value(
                            g,
                            pid,
                            current,
                            &imp,
                            strategy,
                            here_shortfall,
                        ),
                        imp,
                    )
                })
                .collect();
            scored_here.sort_by_shared(|(left_val, left), (right_val, right)| {
                right_val.total_cmp(left_val).then_with(|| left.cmp(right))
            });
            here = scored_here.into_iter().map(|(_, imp)| imp).collect();
        }
        if !here.is_empty() {
            if let Some(acted) = self.more_useful_builder_job(g, pid, uid, strategy) {
                return acted;
            }
            self.builder_targets.remove(&uid);
            // `worthwhile_improvements` is ranked; only its head is attempted.
            for improvement in here.iter().take(1) {
                think!(self.journal(), Expansion, Detail,
                       "Building a {} at {current:?}", plain(improvement);
                       "worth {:.1} to the {} plan, best of {} that fit this tile",
                       self.production_foundation_improvement_value(
                           g,
                           pid,
                           current,
                           improvement,
                           strategy,
                           here_shortfall,
                       ),
                       strategy.as_str(), here.len(); current);
                // Read before the order, which books the Moment itself.
                let closing = (self.unique_improvement_age_premium(g, pid, improvement) > 0.0)
                    .then(|| self.unique_improvement_age_short(g, pid))
                    .flatten();
                if g.apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: Name::new(improvement),
                    },
                )
                .is_ok()
                {
                    // ⚠ Journal AFTER the engine answers. `first-luxury-first`
                    // says nothing while it is off.
                    self.note_first_luxury_opened(g, pid, current, improvement);
                    self.note_unique_improvement_closes_the_age(g, current, improvement, closing);
                    return true;
                }
            }
            return false;
        }
        let culture_resort_active = self.plays_planning_rules()
            && (strategy == GrandStrategy::Culture
                || self.active_victory_target(g) == Some(VictoryTarget::Culture))
            && g.rules
                .improvements
                .get("seaside_resort")
                .is_some_and(|spec| {
                    spec.tech
                        .as_ref()
                        .is_none_or(|tech| g.players[pid].techs.contains(tech))
                        && spec
                            .civic
                            .as_ref()
                            .is_none_or(|civic| g.players[pid].civics.contains(civic))
                });
        if culture_resort_active
            && g.map
                .get(current)
                .and_then(|tile| tile.owner_city)
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| city.owner == pid)
            && self.farm_blocks_seaside_resort(g, current).is_some()
            && g.apply(pid, &Action::RemoveImprovement { unit: uid })
                .is_ok()
        {
            self.builder_targets.remove(&uid);
            think!(self.journal(), Expansion, Decision,
                "Clearing Farm at {current:?} for a Seaside Resort";
                "Breathtaking coastal ground produces far more Tourism and Gold as a Seaside Resort than as a resourceless Farm"; current);
            return true;
        }
        let mut reserved: FastSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid && g.units.contains_key(other))
            .map(|(_, pos)| *pos)
            .collect();
        // `commitment_patience`: a tile this Builder gave up on stays out of
        // its own sweep until the parking expires.
        if let Some((tile, until)) = self.builder_avoid.get(&uid) {
            if g.turn < *until {
                reserved.insert(*tile);
            }
        }
        if !self.held_builder_steps.is_empty()
            && self.work_after_held_step(g, pid, uid, strategy, &reserved)
        {
            return true;
        }
        // Reading every tile the empire owns: one memo scope so the
        // empire-wide questions each tile asks are answered once for the whole
        // sweep rather than once per tile. The borrow checker rejects the
        // guard the moment anything in here starts mutating the game.
        // A job tile a raider could stand on next turn is not assigned.
        let reach = self
            .builder_reach_safety_on_for(g)
            .then(|| self.builder_reach(g, pid, current, civilian_safety::REACH_SCAN_RADIUS));
        let job_out_of_reach = |pos: Pos| {
            reach
                .as_ref()
                .is_none_or(|reach| self.builder_job_out_of_reach(g, pid, uid, pos, reach))
        };
        // `builder-prices-travel-in-turns`: the untreated `0.7` a hex unless
        // the gene is on and this Builder has a charge to spare. See
        // `advanced/builder_travel_turns.rs`.
        let travel = self.builder_travel(g, uid);
        // `wanted-deposit-outruns-the-near-job`: the deposits whose work
        // keeps the untreated price. Empty with the gene off. See
        // `advanced/wanted_deposit_outruns_the_near_job.rs`.
        let wanted = std::cell::LazyCell::new(|| self.builder_wanted_deposits(g, pid));
        let journal_recording = self.journal().is_recording();
        let mut untreated_pick: Option<(f64, Pos)> = None;
        // The pick the per-turn price alone would make, to say when the
        // wanted deposit changed it.
        let mut per_turn_pick: Option<(f64, Pos)> = None;
        let best = {
            let _memo = g.query_memo();
            let current_target = self.builder_targets.get(&uid).copied().filter(|pos| {
                !reserved.contains(pos) && job_out_of_reach(*pos) && {
                    if culture_resort_active && self.farm_blocks_seaside_resort(g, *pos).is_some() {
                        true
                    } else {
                        self.is_worth_a_job(g, pid, *pos, strategy)
                    }
                }
            });
            match current_target {
                Some(pos) => Ok(pos),
                None => {
                    let active_victory = self.active_victory_target(g).is_some();
                    let mut tree_cache = BuilderTreeYieldsCache::default();
                    let mut best: Option<(f64, Pos)> = None;
                    g.cities.with_ids_for_owner(pid, |cids| {
                        for &cid in cids {
                            let city = &g.cities[&cid];
                            // Read on the first tile that prices a job: a city
                            // whose tiles are all reserved, out of reach or
                            // improved never needs its yields.
                            let mut city_ctx = BuilderCityCtx::new(cid, city.pop);
                            for pos in &city.owned_tiles {
                                if reserved.contains(pos) || !job_out_of_reach(*pos) {
                                    continue;
                                }
                                let distance = g.wdist(current, *pos);
                                let _ = self.for_each_worthwhile_improvement_with_ctx(
                                    g,
                                    pid,
                                    *pos,
                                    strategy,
                                    active_victory,
                                    &mut tree_cache,
                                    Some(&mut city_ctx),
                                    false,
                                    |improvement, _, marginal, ctx| {
                                        let value = marginal
                                            + self.production_foundation_improvement_bonus(
                                                g,
                                                *pos,
                                                &improvement,
                                                strategy,
                                                || ctx.map_or(0.0, |c| c.shortfall(self, g)),
                                            );
                                        let score = Self::builder_job_score(
                                            g,
                                            *pos,
                                            &improvement,
                                            travel,
                                            |resource| wanted.contains(resource),
                                            value,
                                            distance,
                                        );
                                        if best
                                            .map(|(old, bp)| {
                                                score > old || (score == old && *pos < bp)
                                            })
                                            .unwrap_or(true)
                                        {
                                            best = Some((score, *pos));
                                        }
                                        if journal_recording && !wanted.is_empty() {
                                            let plain = travel.score(value, distance);
                                            if per_turn_pick
                                                .map(|(old, bp)| {
                                                    plain > old || (plain == old && *pos < bp)
                                                })
                                                .unwrap_or(true)
                                            {
                                                per_turn_pick = Some((plain, *pos));
                                            }
                                        }
                                        // Only to say when the gene changed the pick.
                                        if journal_recording && travel.priced_in_turns() {
                                            let untreated =
                                                builder_travel_turns::BuilderTravel::LEGACY
                                                    .score(value, distance);
                                            if untreated_pick
                                                .map(|(old, bp)| {
                                                    untreated > old
                                                        || (untreated == old && *pos < bp)
                                                })
                                                .unwrap_or(true)
                                            {
                                                untreated_pick = Some((untreated, *pos));
                                            }
                                        }
                                        ControlFlow::Continue(())
                                    },
                                );
                                if culture_resort_active {
                                    if let Some(appeal) = self.farm_blocks_seaside_resort(g, *pos) {
                                        // Clearing spends zero charges and adds one turn before
                                        // placing the Seaside Resort worth ~appeal * 35 Tourism.
                                        let score =
                                            travel.score(f64::from(appeal) * 35.0, distance + 1);
                                        if best
                                            .map(|(old, bp)| {
                                                score > old || (score == old && *pos < bp)
                                            })
                                            .unwrap_or(true)
                                        {
                                            best = Some((score, *pos));
                                        }
                                    }
                                }
                            }
                        }
                    });
                    Err(best.map(|(_, pos)| pos))
                }
            }
        };
        if let (Err(Some(pos)), Some((_, nearer))) = (best, per_turn_pick) {
            if pos != nearer {
                let resource = g
                    .map
                    .get(pos)
                    .and_then(|tile| tile.resource)
                    .map_or_else(String::new, |resource| resource.as_str().to_string());
                think!(self.journal(), Expansion, Decision, "Builder walks to the deposit the army lacks";
                    "wanted-deposit-outruns-the-near-job: the {resource} at {pos:?} is {} turn(s) off and the job at {nearer:?} {}; the empire draws no {resource} and a unit we can train needs it, so the deposit keeps the untreated price",
                    travel.turns(g.wdist(current, pos)), travel.turns(g.wdist(current, nearer)); pos);
            }
        }
        if let (Err(Some(pos)), Some((_, farther))) = (best, untreated_pick) {
            if pos != farther {
                think!(self.journal(), Expansion, Decision, "Builder takes the nearer work";
                    "builder-prices-travel-in-turns: the job at {pos:?} is {} turn(s) off and the one at {farther:?} {}; per turn of the Builder's time the nearer one is worth more",
                    travel.turns(g.wdist(current, pos)), travel.turns(g.wdist(current, farther)); pos);
            }
        }
        let target = match best {
            Ok(pos) => Some(pos),
            Err(found) => found,
        };
        let Some(target) = target else {
            return false;
        };
        self.builder_targets.insert(uid, target);
        if g.stands_to_work(uid, target) {
            return self.improve_the_peak(g, pid, uid, target, strategy);
        }
        if self.builder_step_toward_job(g, pid, uid, target) {
            return true;
        }
        // The way to that job runs through a hostile's reach: work another one
        // today instead of standing still. With none, the Builder keeps its job.
        let Some(reach) = reach.filter(|reach| !reach.is_empty()) else {
            return false;
        };
        reserved.insert(target);
        let others: Vec<Pos> = self
            .builder_jobs_ranked(g, pid, uid, strategy, &reserved)
            .into_iter()
            .filter(|pos| self.builder_job_out_of_reach(g, pid, uid, *pos, &reach))
            .take(BUILDER_ROUTE_ATTEMPTS)
            .collect();
        for pos in others {
            if g.can_stop(uid, pos)
                && g.route_step(uid, pos, 0).is_some()
                && self.builder_step_toward_job(g, pid, uid, pos)
            {
                think!(self.journal(), Expansion, Detail, "Builder takes a job it can reach";
                       "the way to {target:?} runs through a hostile's reach; it works at {pos:?} instead"; pos);
                return true;
            }
        }
        self.builder_targets.insert(uid, target);
        false
    }

    /// A Ski Resort is built from the tile beside its mountain, where this
    /// Builder stands.
    fn improve_the_peak(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        site: Pos,
        strategy: GrandStrategy,
    ) -> bool {
        self.builder_targets.remove(&uid);
        let choices = self.worthwhile_improvements(g, pid, site, strategy);
        choices.first().is_some_and(|&improvement| {
            think!(self.journal(), Expansion, Detail,
                   "Building a {} on {site:?} from beside it", plain(&improvement);
                   "nobody stands on a mountain"; site);
            let order = g.improve_order(uid, improvement, site);
            g.apply(pid, &order).is_ok()
        })
    }

    /// A launch pad holds one Builder, and a launch takes the charges of one a turn. With others
    /// ahead of it on a narrow way in, the next Builder's road led round the whole pad, and the
    /// turn after that back again. Ten such walks a round were seen at a table of ten
    /// (Steam mod, turns 145 to 150). It waits where it stands, unless its next step is nearer.
    fn waits_its_turn_at_the_pad(g: &Game, pid: usize, uid: u32, pad: Pos) -> bool {
        let here = g.wdist(g.units[&uid].pos, pad);
        here <= PAD_QUEUE_RADIUS
            && g.player_unit_ids(pid).into_iter().any(|other| {
                let crew = &g.units[&other];
                crew.kind == "builder"
                    && crew.charges > 0
                    && (g.wdist(crew.pos, pad), other) < (here, uid)
            })
            && g.route_step(uid, pad, 0)
                .is_some_and(|next| g.wdist(next, pad) >= here)
    }

    pub(super) fn builder_step_toward_job(
        &mut self,
        game: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        self.builder_step_toward_job_with_unreachable(game, pid, uid, target, None)
    }

    fn builder_step_toward_job_with_unreachable(
        &mut self,
        game: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        unreachable_component: Option<&mut Option<crate::world::TileBits>>,
    ) -> bool {
        let before = game.units[&uid].pos;
        let Some(ground) = game.ground_to_work(uid, target).filter(|at| *at != before) else {
            return false;
        };
        let track_progress = !self.base.legacy_movement;
        let routed = if track_progress {
            match unreachable_component {
                Some(slot) => game.route_step_with_unreachable(uid, ground, 0, slot),
                None => game.route_step(uid, ground, 0),
            }
        } else {
            None
        };
        let detour = routed.and_then(|step| shore::detour(self, game, pid, uid, step, ground));
        let routed = detour.or(routed);
        let aim = detour.unwrap_or(ground);
        let precomputed_routed = track_progress.then_some(routed);
        let stepped = if self.builder_reach_safety_on_for(game) {
            self.builder_step_out_of_reach_with_routed(game, pid, uid, aim, precomputed_routed)
        } else {
            self.builder_step_toward_barbarian_safe_with_routed(game, pid, uid, aim)
        };
        if stepped {
            let after = game.units[&uid].pos;
            if track_progress
                && game.wdist(before, after) == 1
                && Some(after) != routed
                && game.wdist(after, ground) >= game.wdist(before, ground)
            {
                let until = game.turn + game.standard_duration(SETTLER_TARGET_HYSTERESIS_TURNS);
                self.builder_targets.remove(&uid);
                self.builder_avoid.insert(uid, (target, until));
                think!(self.journal(), Expansion, Decision, "Builder postpones a job after a safe retreat";
                    "Builder {uid} moves from {before:?} to {after:?}, not along the route or closer to {target:?}; keep the safe step and reconsider that job from turn {until}"; after);
            } else {
                self.builder_targets.insert(uid, target);
            }
        }
        stepped
    }

    /// Every job this Builder could take, best first, under the same score the
    /// untreated branch of [`Self::advanced_builder_step`] maximises.
    ///
    /// Reading every tile the empire owns: one memo scope so the empire-wide
    /// questions each tile asks are answered once for the whole sweep rather
    /// than once per tile. The borrow checker rejects the guard the moment
    /// anything in here starts mutating the game.
    pub(super) fn builder_jobs_ranked(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
        reserved: &FastSet<Pos>,
    ) -> Vec<Pos> {
        let current = g.units[&uid].pos;
        // `builder-prices-travel-in-turns`; untreated while the gene is off.
        let travel = self.builder_travel(g, uid);
        // `wanted-deposit-outruns-the-near-job`; empty while the gene is off.
        let wanted = std::cell::LazyCell::new(|| self.builder_wanted_deposits(g, pid));
        let _memo = g.query_memo();
        let active_victory = self.active_victory_target(g).is_some();
        let mut tree_cache = BuilderTreeYieldsCache::default();
        let mut scored: Vec<(f64, Pos)> = Vec::new();
        g.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &g.cities[&cid];
                // Read on the first tile that prices a job, as above.
                let mut city_ctx = BuilderCityCtx::new(cid, city.pop);
                for pos in &city.owned_tiles {
                    if reserved.contains(pos) {
                        continue;
                    }
                    let mut here: Option<f64> = None;
                    let distance = g.wdist(current, *pos);
                    let _ = self.for_each_worthwhile_improvement_with_ctx(
                        g,
                        pid,
                        *pos,
                        strategy,
                        active_victory,
                        &mut tree_cache,
                        Some(&mut city_ctx),
                        false,
                        |improvement, _, marginal, ctx| {
                            let value = marginal
                                + self.production_foundation_improvement_bonus(
                                    g,
                                    *pos,
                                    &improvement,
                                    strategy,
                                    || ctx.map_or(0.0, |c| c.shortfall(self, g)),
                                );
                            let score = Self::builder_job_score(
                                g,
                                *pos,
                                &improvement,
                                travel,
                                |resource| wanted.contains(resource),
                                value,
                                distance,
                            );
                            if here.is_none_or(|old| score > old) {
                                here = Some(score);
                            }
                            ControlFlow::Continue(())
                        },
                    );
                    if let Some(score) = here {
                        scored.push((score, *pos));
                    }
                }
            }
        });
        // Descending by score, position as the tiebreak: exactly the order the
        // untreated branch's running `best` would have settled on.
        scored.sort_by_shared(|(a, ap), (b, bp)| {
            b.partial_cmp(a)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(ap.cmp(bp))
        });
        scored.into_iter().map(|(_, pos)| pos).collect()
    }
}

#[cfg(test)]
mod launch_queue_tests;
#[cfg(test)]
mod value_tests;
