//! Movement charged for one step. A flood prices many exits from one
//! origin. A single move asks only for the waivers it might use.

use super::*;

pub(in crate::game) struct StepOrigin<'a> {
    game: &'a Game,
    tables: &'a MovementTables,
    at: StepPosition<'a>,
    river_bank: bool,
    bridge: bool,
    indexed_free_shore: Option<bool>,
}

/// The flood already knows both tile indices. Other callers can supply
/// positions outside that index, so keep their ordinary city lookup.
#[derive(Clone, Copy)]
enum Cities<'a> {
    Positions,
    Indexed {
        slots: &'a [u32],
        from: usize,
        to: usize,
    },
}

impl Cities<'_> {
    #[inline]
    fn at_origin(self, game: &Game, pos: Pos) -> bool {
        match self {
            Self::Positions => game.city_at(pos).is_some(),
            Self::Indexed { slots, from, .. } => pos_map::CityIndex::names_a_city(slots.get(from)),
        }
    }

    #[inline]
    fn at_destination(self, game: &Game, pos: Pos) -> bool {
        match self {
            Self::Positions => game.city_at(pos).is_some(),
            Self::Indexed { slots, to, .. } => pos_map::CityIndex::names_a_city(slots.get(to)),
        }
    }
}

impl Game {
    #[inline]
    pub(in crate::game) fn step_from<'a>(
        &'a self,
        tables: &'a MovementTables,
        at: StepPosition<'a>,
    ) -> StepOrigin<'a> {
        StepOrigin {
            game: self,
            tables,
            at,
            river_bank: at.tile.river_edges != [false; 6] && !tables.is_water(at.tile),
            bridge: at.tile.wonder == Some(tables.golden_gate_bridge),
            indexed_free_shore: None,
        }
    }

    #[inline]
    pub(super) fn price_step_on_tiles(
        &self,
        unit: &Unit,
        tables: &MovementTables,
        from: &Tile,
        to: &Tile,
    ) -> f64 {
        let position = tables.position_for(unit);
        let mut source = self.step_from(tables, position(from));
        let destination = position(to);
        match self
            .memo
            .movement
            .peek(&unit.id)
            .and_then(|profile| profile.step)
        {
            Some(terms) => source.price_to(&terms, destination),
            None => source.price_uncached(unit, destination),
        }
    }
}

impl StepOrigin<'_> {
    #[inline]
    pub(in crate::game) fn price_to(
        &mut self,
        terms: &StepTerms,
        destination: StepPosition<'_>,
    ) -> f64 {
        self.price(terms, destination, Cities::Positions)
    }

    #[inline]
    pub(in crate::game) fn price_indexed(
        &mut self,
        terms: &StepTerms,
        from: usize,
        destination: StepPosition<'_>,
        to: usize,
        slots: &[u32],
    ) -> f64 {
        self.price(terms, destination, Cities::Indexed { slots, from, to })
    }

    #[inline]
    fn price(
        &mut self,
        terms: &StepTerms,
        destination: StepPosition<'_>,
        cities: Cities<'_>,
    ) -> f64 {
        let tile = destination.tile;
        let ground = self
            .game
            .ground_cost(self.tables, tile, GroundWaivers::of(terms), || {
                cities.at_destination(self.game, tile.pos)
            });
        let waived = terms.amphibious > 0.0 || terms.ignores_river_movement_cost;
        let mut cost = self.crossing(tile, cities, ground, waived, || true);
        if self.at.embarked != destination.embarked
            && terms.amphibious <= 0.0
            && !terms.ignores_shores
        {
            cost += self.shore(tile, cities);
        }
        self.finish(tile, cost)
    }

    /// A road crossing an unbridged river gives no discount even to
    /// someone who pays no river penalty. Both ends must support bridges
    /// (Medieval or later, `Routes.SupportsBridges`, GameCore_XP2.dll at
    /// `aec2ec`). A city at either end removes the crossing.
    #[inline]
    fn crossing(
        &self,
        tile: &Tile,
        cities: Cities<'_>,
        ground: f64,
        waived: bool,
        pays_river: impl FnOnce() -> bool,
    ) -> f64 {
        let origin = self.at.tile;
        let level = origin.road.min(tile.road);
        let unbridged = self.river_bank
            && level < 2
            && (level != 0 || !waived)
            && !self.tables.is_water(tile)
            && self
                .game
                .map
                .direction_to(origin.pos, tile.pos)
                .is_some_and(|d| origin.river_edges[d])
            && !cities.at_origin(self.game, origin.pos)
            && !cities.at_destination(self.game, tile.pos);
        if unbridged {
            if !waived && pays_river() {
                return ground + RIVER_CROSSING_COST;
            }
        } else if level != 0 {
            let mut route = road_price(level);
            if self.bridge || tile.wonder == Some(self.tables.golden_gate_bridge) {
                route = route.min(0.5);
            }
            return ground.min(route);
        }
        ground
    }

    /// MOVEMENT_EMBARK_COST (`GlobalParameters.xml:402`) adds two to the ground.
    /// FreeEmbark (`Districts.xml:43,47,63`, `Expansion2_Districts_Major.xml:12`,
    /// arm64 GameCore_XP2.dll at `0xaec760..0xaec7cc`) waives that fee
    /// from a coastal city, harbor or owned water, from a finished
    /// land district into a harbor, and when landing in a coastal city.
    /// Embarking from open land into a harbor still costs two.
    #[cold]
    #[inline(never)]
    fn shore(&mut self, tile: &Tile, cities: Cities<'_>) -> f64 {
        let origin = self.at.tile;
        // Only an indexed walk keeps the answer for its next exit. Its
        // prefilter can differ from a direct quote on submerged ground
        // where a unit is still walking on owned water.
        let free = match cities {
            Cities::Positions => self.game.embarkation_facility_at(origin.pos),
            Cities::Indexed { .. } => *self.indexed_free_shore.get_or_insert_with(|| {
                (origin.district.is_some()
                    || cities.at_origin(self.game, origin.pos)
                    || (self.at.embarked && origin.owner_city.is_some()))
                    && self.game.embarkation_facility_at(origin.pos)
            }),
        };
        if free {
            return 0.0;
        }
        let free_into = if self.at.embarked {
            (matches!(cities, Cities::Positions)
                || tile.district.is_some()
                || cities.at_destination(self.game, tile.pos))
                && self.game.embarkation_facility_at(tile.pos)
        } else {
            self.game
                .land_district_embarks_free_into_harbor(origin, tile)
        };
        if free_into {
            0.0
        } else {
            2.0
        }
    }

    #[inline]
    fn finish(&self, tile: &Tile, cost: f64) -> f64 {
        // A negative price lets a loop grant movement on every crossing.
        // Both flow and path_to rely on the unit's budget bounding the search.
        debug_assert!(
            cost >= 0.0,
            "step {:?} -> {:?} costs {cost}, which would grant movement",
            self.at.tile.pos,
            tile.pos
        );
        cost.max(0.0)
    }

    /// With no terms in hand, look up the promotions and modifiers only
    /// at a penalty they can waive.
    #[inline]
    pub(super) fn price_uncached(&mut self, unit: &Unit, destination: StepPosition<'_>) -> f64 {
        let (game, tables, tile) = (self.game, self.tables, destination.tile);
        let uflags = tables.unit_flags(unit.kind);
        let mut ground = tables.move_cost(&game.rules, tile);
        if ground > 1.0 {
            let ignores_all = (uflags & MOV_U_IGNORES_TERRAIN) != 0
                || game.unit_ignores_terrain_from_modifiers(unit)
                || ((uflags & MOV_U_RELIGIOUS) != 0
                    && game
                        .own_religion_effect(unit.owner, movement_names().religious_flat_movement)
                        > 0.0);
            let waivers = GroundWaivers {
                all: ignores_all,
                woods: !ignores_all
                    && tables.unit_woods_move_cost(unit.kind)
                        + MovementTables::promo_sum(
                            &tables.promo_woods_move_cost,
                            &unit.promotions,
                        )
                        + game.unit_woods_move_cost_from_modifiers(unit)
                        > 0.0,
                hills: !ignores_all
                    && tables.unit_hills_move_cost(unit.kind)
                        + MovementTables::promo_sum(
                            &tables.promo_hills_move_cost,
                            &unit.promotions,
                        )
                        + game.unit_hills_move_cost_from_modifiers(unit)
                        > 0.0,
            };
            ground = game.rough_ground(tables, tile, ground, waivers, || {
                game.city_at(tile.pos).is_some()
            });
        }
        let mut amphibious = None;
        let mut lacks_amphibious = || {
            *amphibious.get_or_insert_with(|| {
                MovementTables::promo_sum(&tables.promo_amphibious, &unit.promotions)
            }) <= 0.0
        };
        let mut cost = self.crossing(
            tile,
            Cities::Positions,
            ground,
            uflags & MOV_U_IGNORES_RIVER != 0,
            || {
                lacks_amphibious()
                    && MovementTables::promo_sum(&tables.promo_ignore_rivers, &unit.promotions)
                        <= 0.0
                    && !game.unit_ignores_rivers_from_modifiers(unit)
            },
        );
        if self.at.embarked != destination.embarked
            && lacks_amphibious()
            && MovementTables::promo_sum(&tables.promo_ignore_shores, &unit.promotions) <= 0.0
            && !game.unit_ignores_shores(unit, tables)
        {
            cost += self.shore(tile, Cities::Positions);
        }
        self.finish(tile, cost)
    }
}
