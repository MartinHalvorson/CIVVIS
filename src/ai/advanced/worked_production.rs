//! `builders-improve-the-worked-for-production`: the Builder prices the
//! Production an improvement adds to a tile a city is already working.
//!
//! **The finding (10-06/07/08 Emperor runs, 40-46 games).** The operator
//! retires a game at turn 150 that is not top 2 of 4 by Production. Worked
//! tiles are about 90% of our Production, and they are what separates our top
//! third of games by Production per citizen from the bottom third: 1.66
//! Production a worked tile against 1.22 at turn 100 (2.17 against 1.46 at
//! turn 150), while cards, governors, trade and, until turn 150, Industrial
//! Zones are level. The top third's improved tiles make **2.11** Production
//! against **1.43**: its Builders laid 5.3 Mines and 3.6 Lumber Mills by turn
//! 100 against 3.5 and 2.2, with the same nine Builders and the same five
//! charges in hand. Both thirds still owned about five bare hills and five
//! forests unimproved at turn 100. From turn 30 to 110 the median game laid
//! 4.3 Farms on flat ground no citizen worked, its largest single kind of
//! job, against 1.6 Mines on worked hills and 1.2 Lumber Mills on worked
//! forests.
//!
//! **The mechanism.** `AdvancedAi::improvement_value_with_appeal` prices an
//! improvement by its printed yields, the same whether a citizen works the
//! tile today or not, and `growth-prices-the-farm` adds a Farm's Housing in
//! every small city within one citizen of its Housing — 52-60% of our cities.
//! A Farm on an idle flat therefore outbids a Mine under a citizen.
//!
//! **The gene.** On a tile one of our cities works, an improvement's
//! Production (with the tree's upgrades, Apprenticeship's +1 on a Mine) is
//! priced again at `WORKED_PRODUCTION_PREMIUM` times the lane's Production
//! weight, scaled like the growth premium by the city's production-foundation
//! shortfall. A city whose Food surplus is at most `WORKED_FOOD_SURPLUS_FLOOR`
//! with Housing to grow into is starving and pays nothing, so it still farms;
//! a city within one citizen of its Housing pays the premium, because the Food
//! a Farm adds there is mostly wasted. Off, every value is unchanged.

use super::*;

/// The top third's Production per improved tile over the bottom third's at
/// turn 100 (2.11 / 1.43): a worked tile's Production point is priced this
/// many times the lane's Production weight again, on top of its printed value.
/// Under Conquest a worked Mine then reads 6.9 against a Housing-bound city's
/// Farm at 4.2-5.8.
pub(super) const WORKED_PRODUCTION_PREMIUM: f64 = 2.11 / 1.43;
/// A city with at most this Food surplus and Housing to grow into is starving
/// and keeps the stock pricing.
pub(super) const WORKED_FOOD_SURPLUS_FLOOR: f64 = 1.0;

/// The tiles each city works this turn, for a sweep that asks about every
/// owned tile. A live mirror's observed assignment is read directly and never
/// cached; this holds the simulator's citizen plan, which is costly to derive.
#[derive(Clone, Default)]
pub(crate) struct WorkedTilesFrame {
    turn: Option<u32>,
    pid: usize,
    worked: BTreeMap<u32, Vec<Pos>>,
}

impl AdvancedAi {
    /// Whether city `cid` of `pid` works `pos` this turn.
    pub(super) fn city_works_the_tile(&self, g: &Game, pid: usize, cid: u32, pos: Pos) -> bool {
        if let Some(worked) = g.observed_city_worked_tiles.get(&cid) {
            return worked.contains(&pos);
        }
        {
            let frame = self.builder_worked_frame.borrow();
            if frame.turn == Some(g.turn) && frame.pid == pid {
                if let Some(worked) = frame.worked.get(&cid) {
                    return worked.contains(&pos);
                }
            }
        }
        let mut frame = self.builder_worked_frame.borrow_mut();
        if frame.turn != Some(g.turn) || frame.pid != pid {
            *frame = WorkedTilesFrame {
                turn: Some(g.turn),
                pid,
                worked: BTreeMap::new(),
            };
        }
        frame
            .worked
            .entry(cid)
            .or_insert_with(|| g.city_citizen_plan(cid).worked_tiles)
            .contains(&pos)
    }

    /// `builders-improve-the-worked-for-production`: the premium `improvement`
    /// earns on `pos` for the Production it adds under a citizen. Zero with the
    /// gene off, for an improvement with no Production, on a tile no city of
    /// `pid` owns or works, and in a starving city with Housing to grow into.
    pub(super) fn worked_production_premium(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.builders_improve_the_worked_for_production {
            return 0.0;
        }
        let Some(cid) = g.map.tiles.get(&pos).and_then(|tile| tile.owner_city) else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return 0.0;
        };
        let Some(spec) = g.rules.improvements.get(improvement) else {
            return 0.0;
        };
        let tree_prod = Self::improvement_tree_yields(g, pid, improvement).production;
        let mut city_ctx = builders::BuilderCityCtx::new(cid, city.pop);
        let tile_worked = std::cell::OnceCell::new();
        self.worked_production_premium_with_ctx(
            g,
            pid,
            pos,
            city,
            spec,
            tree_prod,
            strategy,
            &mut city_ctx,
            &tile_worked,
        )
    }

    /// Additional Farm adjacency Food (Feudalism pair bonus / Replaceable
    /// Parts per-Farm bonus) gained by building a Farm at `pos`: both the
    /// adjacency earned on `pos` itself and the marginal adjacency lift on
    /// neighboring owned Farms.
    fn farm_adjacency_food_gain(g: &Game, pid: usize, pos: Pos) -> f64 {
        let mechanized = g.tree_effect(pid, crate::name!("farm_adjacency_food"));
        let pair = if mechanized > 0.0 {
            0.0
        } else {
            g.tree_effect(pid, crate::name!("farm_pair_adjacency_food"))
        };
        if mechanized <= 0.0 && pair <= 0.0 {
            return 0.0;
        }
        let farm_name = crate::name!("farm");
        let is_farm = |p: Pos| {
            g.map
                .get(p)
                .is_some_and(|t| t.improvement == Some(farm_name) && !t.pillaged)
        };
        let mut adj_farms = 0usize;
        let mut neighbor_gain = 0.0;
        for nbr in g.nbrs(pos) {
            if !is_farm(nbr) {
                continue;
            }
            adj_farms += 1;
            let nbr_owned = g
                .map
                .get(nbr)
                .and_then(|t| t.owner_city)
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|c| c.owner == pid);
            if !nbr_owned {
                continue;
            }
            if mechanized > 0.0 {
                neighbor_gain += mechanized;
            } else {
                // Adding this Farm lifts a neighbor's adjacent-farm count from
                // `before` to `before + 1`; Feudalism pays on every even count.
                let before = g
                    .nbrs(nbr)
                    .into_iter()
                    .filter(|&nn| nn != pos && is_farm(nn))
                    .count();
                if (before + 1) % 2 == 0 {
                    neighbor_gain += pair;
                }
            }
        }
        let self_gain = if mechanized > 0.0 {
            adj_farms as f64 * mechanized
        } else {
            (adj_farms / 2) as f64 * pair
        };
        self_gain + neighbor_gain
    }

    /// Science Pop-15 Rationalism growth & housing premium on Food/Housing
    /// improvements in a content Pop 10..14 University/Research Lab city:
    /// credits Feudalism/Replaceable Parts Farm adjacency Food, values `+0.5`
    /// Housing when growth is housing-throttled (`headroom < 2.0`), and boosts
    /// Food improvements in low-surplus Campus cities pushing toward
    /// Rationalism's Pop-15 +50% Campus building Science tier.
    ///
    /// Gated to Pop 10..14 cities that already hold a University or Research
    /// Lab and non-negative Amenities so early-game Mines/Production and
    /// unhappy cities are never distorted.
    #[allow(clippy::too_many_arguments)]
    fn science_pop15_growth_premium_with_ctx(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        city: &crate::game::City,
        spec: &crate::rules::ImprovementSpec,
        strategy: GrandStrategy,
        city_ctx: &mut builders::BuilderCityCtx,
    ) -> f64 {
        if self.active_victory_target(g) != Some(VictoryTarget::Science)
            || city.pop < 10
            || city.pop as f64 >= g.rules.abilities.requires_city_has_high_population
            || !g.city_has_district_family(city, crate::name!("campus"))
        {
            return 0.0;
        }
        let has_uni_or_lab = city.buildings.iter().any(|b| {
            !city.pillaged_buildings.contains(b)
                && (g.building_is_family(*b, crate::name!("university"))
                    || g.building_is_family(*b, crate::name!("research_lab")))
        });
        if !has_uni_or_lab || g.city_amenity_surplus(city) < 0 {
            return 0.0;
        }
        if g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
            > crate::game::CITY_WORK_RANGE
        {
            return 0.0;
        }
        let is_farm = spec.yields.food > 0.0
            && spec.yields.production == 0.0
            && spec.housing > 0.0
            && spec.resources.iter().any(|r| r.as_str() == "wheat");
        let adj_food = if is_farm {
            Self::farm_adjacency_food_gain(g, pid, pos)
        } else {
            0.0
        };
        let mut bonus = if adj_food > 0.0 {
            self.yield_value(
                Yields {
                    food: adj_food,
                    ..Yields::default()
                },
                strategy,
            )
        } else {
            0.0
        };
        let headroom = city_ctx.housing_headroom(g, city);
        if spec.housing > 0.0 && headroom < 2.0 {
            // Crossing Housing headroom 1 -> 2 lifts growth from 25%/50% back
            // to 100%, unlocking Pop 15 for Rationalism.
            bonus += spec.housing * 6.0;
        }
        let added_food = spec.yields.food + adj_food;
        if added_food > 0.0 && headroom >= 1.0 && city_ctx.food_surplus(g) < 6.0 {
            bonus += added_food * 1.5;
        }
        bonus
    }

    /// All-lane housing-cap relief and Pop-10+ Farm triangle pricing guarded on
    /// `self.plays_planning_rules()`.
    ///
    /// Live Series 3 logs showed 32-54% of city-turns housing-capped
    /// (`housing - pop <= 1`), slashing growth by 50-75%. Previously, only
    /// Science Pop 10..14 University/Lab cities credited Feudalism/Replaceable
    /// Parts Farm adjacency and tight-housing relief. This extends:
    /// 1. Resource-tile `+0.5` Housing relief (Pastures, Camps, Fishing Boats,
    ///    Plantations, resource Farms) to any Pop >= 3 housing-capped city
    ///    across all lanes without lifting idle bare flat Farms above worked
    ///    Hill Mines.
    /// 2. Feudalism/Replaceable Parts Farm adjacency Food and housing-cap
    ///    relief to all content Pop >= 10 core cities across every lane.
    #[allow(clippy::too_many_arguments)]
    fn all_lane_housing_growth_premium_with_ctx(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        city: &crate::game::City,
        spec: &crate::rules::ImprovementSpec,
        strategy: GrandStrategy,
        city_ctx: &mut builders::BuilderCityCtx,
    ) -> f64 {
        if !self.plays_planning_rules()
            || city.pop < 3
            || g.city_amenity_surplus(city) < -1
            || g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
                > crate::game::CITY_WORK_RANGE
        {
            return 0.0;
        }
        let headroom = city_ctx.housing_headroom(g, city);
        let has_resource = g.map.get(pos).is_some_and(|t| t.resource.is_some());
        let mut bonus = 0.0;

        // Leg 1: Resource improvements with Housing (Pastures, Camps, Fishing
        // Boats, Plantations, Wheat/Rice/Maize Farms) lift housing-capped
        // cities out of the 50%/75% growth penalty without ever diverting
        // Builders to unworked bare flat Farms.
        if has_resource && spec.housing > 0.0 && headroom < 2.0 {
            let weight = if headroom <= 1.0 { 5.5 } else { 3.5 };
            bonus += spec.housing * weight;
        }

        // Leg 2: Content Pop 10..14 core cities across all lanes price real
        // Feudalism/Replaceable Parts Farm adjacency Food and break mid/late
        // housing ceilings to reach Pop 15 (unlocking Tier-2 policy multipliers
        // and district slots).
        if city.pop >= 10
            && (city.pop as f64) < g.rules.abilities.requires_city_has_high_population
            && g.city_amenity_surplus(city) >= 0
        {
            let is_farm = spec.yields.food > 0.0
                && spec.yields.production == 0.0
                && spec.housing > 0.0
                && spec.resources.iter().any(|r| r.as_str() == "wheat");
            let adj_food = if is_farm {
                Self::farm_adjacency_food_gain(g, pid, pos)
            } else {
                0.0
            };
            if adj_food > 0.0 {
                bonus += self.yield_value(
                    Yields {
                        food: adj_food,
                        ..Yields::default()
                    },
                    strategy,
                );
            }
            if !has_resource && spec.housing > 0.0 && headroom < 2.0 {
                bonus += spec.housing * 5.0;
            }
            let added_food = spec.yields.food + adj_food;
            if added_food > 0.0 && headroom >= 1.0 && city_ctx.food_surplus(g) < 6.0 {
                bonus += added_food * 1.25;
            }
        }
        bonus
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn worked_production_premium_with_ctx(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        city: &crate::game::City,
        spec: &crate::rules::ImprovementSpec,
        tree_prod: f64,
        strategy: GrandStrategy,
        city_ctx: &mut builders::BuilderCityCtx,
        tile_worked: &std::cell::OnceCell<bool>,
    ) -> f64 {
        if !self.builders_improve_the_worked_for_production {
            return 0.0;
        }
        let sci_growth_bonus =
            self.science_pop15_growth_premium_with_ctx(g, pid, pos, city, spec, strategy, city_ctx);
        let growth_bonus = if sci_growth_bonus > 0.0 {
            sci_growth_bonus
        } else {
            self.all_lane_housing_growth_premium_with_ctx(
                g, pid, pos, city, spec, strategy, city_ctx,
            )
        };
        let production = spec.yields.production + tree_prod;
        if production <= 0.0
            || !*tile_worked.get_or_init(|| self.city_works_the_tile(g, pid, city.id, pos))
        {
            return growth_bonus;
        }
        if city_ctx.food_surplus(g) <= WORKED_FOOD_SURPLUS_FLOOR
            && city_ctx.housing_headroom(g, city) > 1.0
        {
            return growth_bonus;
        }
        growth_bonus
            + self.yield_value(
                Yields {
                    production,
                    ..Yields::default()
                },
                strategy,
            ) * WORKED_PRODUCTION_PREMIUM
                * (1.0 + city_ctx.shortfall(self, g) * PRODUCTION_FOUNDATION_IMPROVEMENT_MULTIPLIER)
    }
}
