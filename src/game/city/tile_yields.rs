//! What a tile pays the empire that holds it.
//!
//! The ground pays anybody ([`Game::ground_tile_yields`]). On top of that come what an empire's
//! research and civilization add to the improvement on it, what stands beside it, and what its
//! city adds: [`CityTileBonuses`], worked out once for all the tiles of a city.

use super::pantheon_ground::PantheonGround;
use super::*;

/// What a building adds to the tiles of its city.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct BuildingTileYields {
    cereal_resource_food: f64,
    fresh_water_tile_food: f64,
    /// On fresh water under any improvement but a Farm: the league's Palgum.
    fresh_water_improved_food: f64,
    farm_production: f64,
    terrace_farm_production: f64,
    fishery_production: f64,
    coast_tile: Yields,
    unimproved_coast_production: f64,
    coastal_resource_production: f64,
    visible_resource_faith: f64,
    rainforest_marsh_science: f64,
    reef_science: f64,
    coast_resource_science: f64,
    passable_feature: Yields,
    /// Beside a Preserve, by the Appeal of the tile.
    breathtaking_adjacent: Yields,
    charming_adjacent: Yields,
}

impl BuildingTileYields {
    pub(super) fn of(effects: &crate::effect_map::EffectMap) -> Option<Self> {
        read_row(effects, Self::cell)
    }

    fn cell<'a>(&'a mut self, effect: &str) -> Option<&'a mut f64> {
        Some(match effect {
            "cereal_resource_food" => &mut self.cereal_resource_food,
            "fresh_water_tile_food" => &mut self.fresh_water_tile_food,
            "fresh_water_improved_food" => &mut self.fresh_water_improved_food,
            "farm_production" => &mut self.farm_production,
            "terrace_farm_production" => &mut self.terrace_farm_production,
            "fishery_production" => &mut self.fishery_production,
            "coast_tile_food" => &mut self.coast_tile.food,
            "coast_tile_gold" => &mut self.coast_tile.gold,
            "unimproved_coast_production" => &mut self.unimproved_coast_production,
            "coastal_resource_production" => &mut self.coastal_resource_production,
            "visible_resource_faith" => &mut self.visible_resource_faith,
            "rainforest_marsh_science" => &mut self.rainforest_marsh_science,
            "reef_science" => &mut self.reef_science,
            "coast_resource_science" => &mut self.coast_resource_science,
            "passable_feature_culture" => &mut self.passable_feature.culture,
            "passable_feature_faith" => &mut self.passable_feature.faith,
            "breathtaking_adjacent_food" => &mut self.breathtaking_adjacent.food,
            "breathtaking_adjacent_production" => &mut self.breathtaking_adjacent.production,
            "breathtaking_adjacent_gold" => &mut self.breathtaking_adjacent.gold,
            "breathtaking_adjacent_science" => &mut self.breathtaking_adjacent.science,
            "breathtaking_adjacent_culture" => &mut self.breathtaking_adjacent.culture,
            "breathtaking_adjacent_faith" => &mut self.breathtaking_adjacent.faith,
            "charming_adjacent_food" => &mut self.charming_adjacent.food,
            "charming_adjacent_gold" => &mut self.charming_adjacent.gold,
            "charming_adjacent_science" => &mut self.charming_adjacent.science,
            "charming_adjacent_faith" => &mut self.charming_adjacent.faith,
            _ => return None,
        })
    }

    fn add(&mut self, other: &Self) {
        self.cereal_resource_food += other.cereal_resource_food;
        self.fresh_water_tile_food += other.fresh_water_tile_food;
        self.fresh_water_improved_food += other.fresh_water_improved_food;
        self.farm_production += other.farm_production;
        self.terrace_farm_production += other.terrace_farm_production;
        self.fishery_production += other.fishery_production;
        self.coast_tile.add(other.coast_tile);
        self.unimproved_coast_production += other.unimproved_coast_production;
        self.coastal_resource_production += other.coastal_resource_production;
        self.visible_resource_faith += other.visible_resource_faith;
        self.rainforest_marsh_science += other.rainforest_marsh_science;
        self.reef_science += other.reef_science;
        self.coast_resource_science += other.coast_resource_science;
        self.passable_feature.add(other.passable_feature);
        self.breathtaking_adjacent.add(other.breathtaking_adjacent);
        self.charming_adjacent.add(other.charming_adjacent);
    }

    /// Without what it pays for Coast.
    fn ashore(&self) -> Self {
        Self {
            coast_tile: Yields::default(),
            fishery_production: 0.0,
            unimproved_coast_production: 0.0,
            coastal_resource_production: 0.0,
            coast_resource_science: 0.0,
            ..*self
        }
    }
}

/// What a Wonder adds to the tiles of the city it stands in.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct WonderTileYields {
    floodplain: Yields,
    coast: Yields,
    desert: Yields,
    rainforest: Yields,
    tundra: Yields,
    mine_quarry_production: f64,
}

impl WonderTileYields {
    pub(super) fn of(effects: &crate::effect_map::EffectMap) -> Option<Self> {
        read_row(effects, Self::cell)
    }

    fn cell<'a>(&'a mut self, effect: &str) -> Option<&'a mut f64> {
        Some(match effect {
            "city_floodplain_science" => &mut self.floodplain.science,
            "city_floodplain_production" => &mut self.floodplain.production,
            "city_floodplain_food" => &mut self.floodplain.food,
            "city_coast_science" => &mut self.coast.science,
            "city_coast_culture" => &mut self.coast.culture,
            "city_coast_faith" => &mut self.coast.faith,
            "city_desert_food" => &mut self.desert.food,
            "city_desert_production" => &mut self.desert.production,
            "city_desert_gold" => &mut self.desert.gold,
            "city_rainforest_culture" => &mut self.rainforest.culture,
            "city_rainforest_production" => &mut self.rainforest.production,
            "city_tundra_food" => &mut self.tundra.food,
            "city_tundra_production" => &mut self.tundra.production,
            "city_tundra_culture" => &mut self.tundra.culture,
            "city_mine_quarry_production" => &mut self.mine_quarry_production,
            _ => return None,
        })
    }

    fn add(&mut self, other: &Self) {
        self.floodplain.add(other.floodplain);
        self.coast.add(other.coast);
        self.desert.add(other.desert);
        self.rainforest.add(other.rainforest);
        self.tundra.add(other.tundra);
        self.mine_quarry_production += other.mine_quarry_production;
    }

    /// Without what it pays for Coast.
    fn ashore(&self) -> Self {
        Self {
            coast: Yields::default(),
            ..*self
        }
    }

    /// What it pays for a tile of `terrain`, if it asks for land.
    pub(super) fn for_land(&self, terrain: Name) -> Yields {
        if terrain == crate::name!("desert") {
            self.desert
        } else if terrain == crate::name!("tundra") {
            self.tundra
        } else {
            Yields::default()
        }
    }
}

/// What a pantheon adds to the tiles of its followers' cities.
///
/// ★ Lady of the Reeds and Marshes, Goddess of Fire and Earth Goddess are ONE modifier over three
/// plot tests: every one of them is `MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD` with a
/// `REQUIREMENTSET_TEST_ANY` subject and a `CITY_FOLLOWS_PANTHEON` owner. The rows for
/// improvements are the same modifier (`EFFECT_ADJUST_PLOT_YIELD` on the city's plots), so they
/// are paid only while a citizen works the plot. CIVVIS once added them to the city per improved
/// plot in the territory, worked or not.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct PantheonTileYields {
    reeds_production: f64,
    volcanic_geothermal_faith: f64,
    breathtaking_appeal_faith: f64,
    pasture_culture: f64,
    fishing_boats_production: f64,
    fishing_boats_culture: f64,
    camp_food: f64,
    camp_production: f64,
    camp_gold: f64,
    quarry_faith: f64,
    quarry_production: f64,
    plantation_culture: f64,
    resource_mine_faith: f64,
    resource_mine_gold: f64,
    strategic_improved_production: f64,
    strategic_improved_faith: f64,
    ground: Option<PantheonGround>,
}

impl PantheonTileYields {
    pub(super) fn of(effects: &crate::effect_map::EffectMap) -> Option<Self> {
        let row = read_row(effects, Self::cell);
        let Some(ground) = PantheonGround::of(effects) else {
            return row;
        };
        Some(Self {
            ground: Some(ground),
            ..row.unwrap_or_default()
        })
    }

    fn cell<'a>(&'a mut self, effect: &str) -> Option<&'a mut f64> {
        Some(match effect {
            "reeds_production" => &mut self.reeds_production,
            "volcanic_geothermal_faith" => &mut self.volcanic_geothermal_faith,
            "breathtaking_appeal_faith" => &mut self.breathtaking_appeal_faith,
            "pasture_culture" => &mut self.pasture_culture,
            "fishing_boats_production" => &mut self.fishing_boats_production,
            "fishing_boats_culture" => &mut self.fishing_boats_culture,
            "camp_food" => &mut self.camp_food,
            "camp_production" => &mut self.camp_production,
            "camp_gold" => &mut self.camp_gold,
            "quarry_faith" => &mut self.quarry_faith,
            "quarry_production" => &mut self.quarry_production,
            "plantation_culture" => &mut self.plantation_culture,
            "resource_mine_faith" => &mut self.resource_mine_faith,
            "resource_mine_gold" => &mut self.resource_mine_gold,
            "strategic_improved_production" => &mut self.strategic_improved_production,
            "strategic_improved_faith" => &mut self.strategic_improved_faith,
            _ => return None,
        })
    }

    fn add_improved(
        &self,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        improvement: Name,
        resource: Option<Name>,
        yields: &mut Yields,
    ) {
        if improvement == names.pasture {
            yields.culture += self.pasture_culture;
        } else if improvement == names.fishing_boats {
            yields.production += self.fishing_boats_production;
            yields.culture += self.fishing_boats_culture;
        } else if improvement == names.camp {
            yields.food += self.camp_food;
            yields.production += self.camp_production;
            yields.gold += self.camp_gold;
        } else if improvement == names.quarry {
            yields.faith += self.quarry_faith;
            yields.production += self.quarry_production;
        } else if improvement == names.plantation {
            yields.culture += self.plantation_culture;
        }
        let class = tables.class_of(resource);
        // Religious Idols: a Mine over a bonus or luxury resource.
        if improvement == names.mine && (class == 1 || class == 2) {
            yields.faith += self.resource_mine_faith;
            yields.gold += self.resource_mine_gold;
        }
        // God of Craftsmen: any improved strategic resource.
        if class == 3 {
            yields.production += self.strategic_improved_production;
            yields.faith += self.strategic_improved_faith;
        }
    }
}

/// The effects a row has a `cell` for, or `None` where it has none of them.
fn read_row<T: Default>(
    effects: &crate::effect_map::EffectMap,
    cell: for<'a> fn(&'a mut T, &str) -> Option<&'a mut f64>,
) -> Option<T> {
    let mut row = T::default();
    let mut any = false;
    for (effect, value) in effects.iter_named() {
        if let Some(cell) = cell(&mut row, effect.as_str()) {
            *cell += value;
            any = true;
        }
    }
    any.then_some(row)
}

/// What the league's Chichen Itza, Mont St. Michel and Huey Teocalli add to the tiles
/// of their owner's whole empire.
#[derive(Clone, Copy, Default, PartialEq)]
struct LeagueWonderLand {
    rainforest: Yields,
    floodplain: Yields,
    lake_culture: f64,
}

/// What the Governors established in a city add to its tiles.
#[derive(Clone, PartialEq)]
struct GovernorTileYields {
    /// Magnus's, in Rise and Fall, for every strategic resource there is to see.
    strategic_resource_production: f64,
    unimproved_feature_gold: f64,
    forestry_gold: f64,
    renewable_gold: f64,
    /// Liang's, for the Fishery and the City Park.
    fishery: bool,
    city_park: bool,
    /// BBG grants both resource bonuses on the founding tile too.
    improved_resource_food: f64,
    improved_resource_production: f64,
    floodplain_volcanic_production: f64,
}

/// What an empire adds to the common improvements: its technologies and civics, and for a Mine
/// its civilization.
#[derive(Clone, Copy, PartialEq)]
struct ImprovementPay {
    mine: Yields,
    pasture: Yields,
    plantation: Yields,
    camp: Yields,
    fishing_boats: Yields,
    quarry_production: f64,
    lumber_mill_production: f64,
    oil_production: f64,
    /// Food of a Farm for each Farm beside it, and for each two.
    farm_beside_farm: f64,
    farm_beside_two: f64,
    /// A Pasture is paid for an Outback Station beside it.
    knows_steam_power: bool,
    /// A Plantation is paid for each Hacienda beside it, not for each two.
    knows_rapid_deployment: bool,
}

/// What an empire adds to the tiles of each of its cities alike. No policy card has a say
/// in it.
pub(in crate::game) struct EmpireTileBonuses {
    neighbors: Arc<AdjYieldNeighborMask>,
    improvements: ImprovementPay,
    /// What Wonders anywhere in the empire add to its tiles.
    marsh: Yields,
    lake: Yields,
    woods_rainforest_faith: f64,
    pub(super) mother_russia: bool,
    last_best_west: bool,
    great_mountains: bool,
    leader_land: Option<leader_land::LeaderLand>,
}

/// What a city adds to its tiles, whichever of them it works.
#[derive(Clone)]
pub(in crate::game) struct CityTileBonuses {
    pub(super) empire: Arc<EmpireTileBonuses>,
    /// With what a card pays for improved strategic resources.
    pantheon: Option<PantheonTileYields>,
    league_wonders: LeagueWonderLand,
    /// Auckland's, on coast and lakes.
    pub(super) auckland_production: f64,
    governor: Option<GovernorTileYields>,
    pub(super) buildings: Option<BuildingTileYields>,
    pub(super) wonders: Option<WonderTileYields>,
}

impl CityTileBonuses {
    /// Whether all of it pays by what lies on a tile and beside it. The rest asks for a tile's
    /// Appeal, or for what lies further away.
    pub(super) fn pays_by_the_ground(&self) -> bool {
        let empire = &self.empire;
        let asks_for_appeal =
            |row: &PantheonTileYields| row.breathtaking_appeal_faith != 0.0 || row.ground.is_some();
        !empire.great_mountains
            && empire.leader_land.is_none()
            && !self.pantheon.as_ref().is_some_and(asks_for_appeal)
            && !(self.governor.as_ref()).is_some_and(|governor| governor.forestry_gold != 0.0)
    }

    /// Whether a tile gets the same of both.
    pub(super) fn pays_like(&self, other: &Self) -> bool {
        // Which tiles stand beside something that pays is read from the map with the tile.
        let of_the_empire = |bonuses: &Self| {
            let EmpireTileBonuses {
                neighbors: _,
                improvements,
                marsh,
                lake,
                woods_rainforest_faith,
                mother_russia,
                last_best_west,
                great_mountains,
                leader_land,
            } = &*bonuses.empire;
            (
                (*marsh, *lake, *woods_rainforest_faith, *leader_land),
                (*mother_russia, *last_best_west, *great_mountains),
                *improvements,
            )
        };
        // Every field by name, so that one somebody adds cannot be left out of this: the
        // Wonders of BBG were, and their owner's cities kept the yields from before them.
        let Self {
            empire,
            pantheon,
            league_wonders,
            auckland_production,
            governor,
            buildings,
            wonders,
        } = self;
        *pantheon == other.pantheon
            && *league_wonders == other.league_wonders
            && *auckland_production == other.auckland_production
            && *governor == other.governor
            && *buildings == other.buildings
            && *wonders == other.wonders
            && (Arc::ptr_eq(empire, &other.empire) || of_the_empire(self) == of_the_empire(other))
    }
}

/// What a tile is paid for standing beside, counted in one walk over its neighbors.
#[derive(Default)]
struct Beside {
    nazca_lines: usize,
    /// Improvements of the kind this one pairs with.
    partners: usize,
    sea_resources: usize,
    fresh_water: bool,
    /// What the buildings of the Preserves beside it pay a Breathtaking tile and a Charming one.
    breathtaking: Yields,
    charming: Yields,
}

/// What of [`Beside`] can pay a tile. The Nazca Lines pay any.
struct Wanted {
    partner: Option<Name>,
    sea_resources: bool,
    fresh_water: bool,
    preserve: bool,
}

impl Wanted {
    fn any(&self) -> bool {
        self.partner.is_some() || self.sea_resources || self.fresh_water || self.preserve
    }
}

impl Game {
    /// What `tile` at `pos` pays `pid`, the city it belongs to included if that is theirs.
    pub(in crate::game) fn player_tile_yields(
        &self,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
    ) -> Yields {
        let city = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .filter(|city| city.owner == pid);
        let pays = |bonuses: Option<(&City, &CityTileBonuses)>| {
            let tables = worked_yield_tables(&self.rules);
            self.tile_yields_with(tables, pid, pos, None, tile, bonuses)
        };
        let Some(city) = city else {
            return pays(None);
        };
        // A policy trace works them out every time, to note what they read.
        let kept = &self.memo.tile_bonuses;
        if !kept.is_open() || self.query_memo.policy_reads_on.get() {
            return pays(Some((city, &self.city_tile_bonuses(city, None))));
        }
        let bonuses = kept.remembered(city.id, || Arc::new(self.city_tile_bonuses(city, None)));
        pays(Some((city, &bonuses)))
    }

    /// [`Self::player_tile_yields`] for a caller that has the city's bonuses at hand.
    fn tile_yields_with(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city: Option<(&City, &CityTileBonuses)>,
    ) -> Yields {
        if self.tile_pays_nothing(tile) {
            // A City Center has its least all the same.
            return match city {
                Some((city, _)) if city.pos == pos => Yields {
                    food: CITY_CENTER_FOOD,
                    production: CITY_CENTER_PRODUCTION,
                    ..Yields::default()
                },
                _ => Yields::default(),
            };
        }
        // A citizen in Xi’an worked the same Plains for 1/1 on turns 7–8
        // and 2/2 on turn 9 when Animal Husbandry revealed Horses. Project
        // the owner's knowledge before applying resource-dependent bonuses
        // or drought. The deposit and any existing improvement stay put.
        let hidden = tile
            .resource
            .is_some_and(|resource| !self.resource_visible_to(pid, resource));
        if hidden {
            let ground = crate::world::Tile {
                resource: None,
                ..*tile
            };
            self.known_tile_yields(tables, pid, pos, tile_index, &ground, city)
        } else {
            self.known_tile_yields(tables, pid, pos, tile_index, tile, city)
        }
    }

    /// Whether [`Self::known_tile_yields`] reads nothing for this tile of `city` but the tile,
    /// its `neighbors`, the city's bonuses and whether its owner sees the resource. An answer
    /// may then be kept until one of them changes (`citizens::kept_ground`). Whatever else a
    /// tile comes to ask for has to be named here.
    pub(super) fn tile_pays_by_the_ground<'a>(
        &self,
        tables: &WorkedYieldTables,
        city: &City,
        tile: &crate::world::Tile,
        mut neighbors: impl Iterator<Item = &'a crate::world::Tile>,
    ) -> bool {
        let names = CityYieldNames::get();
        let is_plain = |improvement: Name| {
            let kind = tables.imp_kind(improvement);
            improvement != names.fishery
                && improvement != names.city_park
                && tables.imp_appeal(improvement).is_none()
                && matches!(
                    kind,
                    ImpYieldKind::Other
                        | ImpYieldKind::Mine
                        | ImpYieldKind::Pasture
                        | ImpYieldKind::Quarry
                        | ImpYieldKind::Plantation
                        | ImpYieldKind::Camp
                        | ImpYieldKind::FishingBoats
                        | ImpYieldKind::LumberMill
                        | ImpYieldKind::Oil
                        | ImpYieldKind::Farm
                )
        };
        tile.owner_city == Some(city.id)
            && tile.fallout_until == 0
            && !tile.drought
            && !tile.still_walked
            && tile.feature != Some(crate::name!("eye_of_the_sahara"))
            && tile.improvement.is_none_or(is_plain)
            && neighbors.all(|neighbor| {
                neighbor.improvement != Some(names.nazca_line)
                    && !self.is_a_preserve(neighbor, names)
            })
    }

    #[inline(never)]
    fn known_tile_yields(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city: Option<(&City, &CityTileBonuses)>,
    ) -> Yields {
        let kind = tile
            .improvement
            .map(|improvement| tables.imp_kind(improvement));
        let bonuses = city.map(|(_, bonuses)| bonuses);
        let of_nobodys_city;
        let improvements = match (kind, bonuses) {
            (None, _) => None,
            (Some(_), Some(bonuses)) => Some(&bonuses.empire.improvements),
            (Some(_), None) => {
                of_nobodys_city = self.improvement_pay(pid);
                Some(&of_nobodys_city)
            }
        };
        let wanted = self.wanted_beside(tile, kind, improvements, bonuses);
        let mut beside = Beside::default();
        let city_center = city.is_some_and(|(city, _)| city.pos == pos);
        let mut yields = self.paying_tile_yields_with_tables(
            tables,
            pos,
            tile_index,
            tile,
            city_center,
            wanted.any(),
            bonuses.map(|bonuses| &*bonuses.empire.neighbors),
            |neighbor| self.count_beside(tables, pid, tile, neighbor, &wanted, &mut beside),
        );
        if let Some((kind, pay)) = kind.zip(improvements) {
            let partners = beside.partners;
            self.add_improvement_yields(tables, pid, pos, tile, kind, pay, partners, &mut yields);
        }
        if self.base_ruleset == BaseRuleset::CplPractice && self.players[pid].civ == "Thule" {
            self.hunters_house_neighbors(pid, pos, tile, city_center, &mut yields);
        }
        // Nazca Lines deliberately have no workable yield of their own. Their
        // value is the pattern they create around them, so apply every active
        // neighbouring line to this tile rather than teaching the governor to
        // work an unworkable geoglyph.
        if beside.nazca_lines > 0 {
            self.add_nazca_line_yields(tables, pid, tile, beside.nazca_lines, &mut yields);
        }
        if let Some(improvement) = tile.improvement.filter(|_| !tile.pillaged) {
            self.add_improvement_appeal_yields(tables, pos, improvement, &mut yields);
        }
        if let Some((city, bonuses)) = city {
            self.add_city_bonuses(tables, city, bonuses, pos, tile, &beside, &mut yields);
        }
        if tile.drought {
            self.apply_drought_food_penalty(tile, &mut yields);
        }
        self.expanded_plot_yields(pid, pos, tile, &mut yields);
        yields
    }

    fn wanted_beside(
        &self,
        tile: &crate::world::Tile,
        kind: Option<ImpYieldKind>,
        improvements: Option<&ImprovementPay>,
        bonuses: Option<&CityTileBonuses>,
    ) -> Wanted {
        let names = CityYieldNames::get();
        let on_the_map = |is_there: fn(&AdjYieldNeighborMask) -> bool| {
            bonuses.is_none_or(|bonuses| is_there(&bonuses.empire.neighbors))
        };
        let farms_pay = || {
            improvements.is_some_and(|pay| pay.farm_beside_farm > 0.0 || pay.farm_beside_two != 0.0)
        };
        let partner = match kind {
            Some(ImpYieldKind::Farm) => farms_pay().then_some(names.farm),
            Some(ImpYieldKind::Plantation) => {
                on_the_map(AdjYieldNeighborMask::has_any_hacienda).then_some(names.hacienda)
            }
            Some(ImpYieldKind::FishingBoats) => {
                on_the_map(AdjYieldNeighborMask::has_any_seastead).then_some(names.seastead)
            }
            Some(ImpYieldKind::Pasture) => {
                on_the_map(AdjYieldNeighborMask::has_any_outback).then_some(names.outback_station)
            }
            _ => None,
        };
        let watered = |buildings: &BuildingTileYields| {
            buildings.fresh_water_tile_food != 0.0 || buildings.fresh_water_improved_food != 0.0
        };
        Wanted {
            partner,
            sea_resources: !tile.pillaged && tile.improvement == Some(names.fishery),
            fresh_water: !tile.has_river()
                && bonuses
                    .and_then(|bonuses| bonuses.buildings.as_ref())
                    .is_some_and(watered),
            preserve: bonuses.is_some_and(|bonuses| bonuses.empire.neighbors.has_any_preserve())
                && parks::is_unimproved(tile)
                && tile.district.is_none()
                && tile.wonder.is_none(),
        }
    }

    #[inline]
    fn count_beside(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        tile: &crate::world::Tile,
        neighbor: &crate::world::Tile,
        wanted: &Wanted,
        beside: &mut Beside,
    ) {
        let names = CityYieldNames::get();
        if let Some(improvement) = neighbor.improvement.filter(|_| !neighbor.pillaged) {
            let is_ours = |city| self.cities.owner_of(city) == Some(pid);
            if improvement == names.nazca_line
                && !tile.pillaged
                && neighbor.owner_city.is_some_and(is_ours)
            {
                beside.nazca_lines += 1;
            }
            if wanted.partner == Some(improvement) {
                beside.partners += 1;
            }
        }
        if wanted.sea_resources
            && (neighbor.resource).is_some_and(|resource| self.resource_pays_beside(pid, resource))
            && tables.terrain_flag(neighbor.terrain) & WYT_T_WATER != 0
        {
            beside.sea_resources += 1;
        }
        if wanted.fresh_water && !beside.fresh_water {
            beside.fresh_water = self.rules.is_fresh_water_source(neighbor);
        }
        // Every Preserve of the empire's beside the tile pays it, whichever of its cities the
        // tile belongs to: the game asks who owns the plot and which city has the Grove.
        if wanted.preserve && !neighbor.pillaged && self.is_a_preserve(neighbor, names) {
            let city = neighbor.owner_city.and_then(|city| self.cities.get(&city));
            let city = city.filter(|city| city.owner == pid);
            if let Some(row) = city.and_then(|city| self.building_tile_yields(tables, city, None)) {
                beside.breathtaking.add(row.breathtaking_adjacent);
                beside.charming.add(row.charming_adjacent);
            }
        }
    }

    /// What `pid`'s research and civilization add to an improvement, and what its `partners`
    /// beside it do.
    #[allow(clippy::too_many_arguments)]
    fn add_improvement_yields(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        kind: ImpYieldKind,
        pay: &ImprovementPay,
        partners: usize,
        yields: &mut Yields,
    ) {
        let names = CityYieldNames::get();
        let partners = partners as f64;
        let partner_pays = |partner: Name, effect: &str| {
            let effects = &self.rules.improvements[partner].effects;
            effects.get(effect).copied().unwrap_or(0.0)
        };
        match kind {
            ImpYieldKind::Other => {}
            ImpYieldKind::Mine => yields.add(pay.mine),
            ImpYieldKind::Pasture => {
                yields.add(pay.pasture);
                // `Pasture_Outback_Production` asks who owns the Pasture
                // for Steam Power and nobody for the Outback Station.
                if partners > 0.0 && pay.knows_steam_power {
                    yields.production += partners
                        * partner_pays(
                            names.outback_station,
                            "adjacent_pasture_production_after_steam_power",
                        );
                }
            }
            ImpYieldKind::Quarry => yields.production += pay.quarry_production,
            ImpYieldKind::Plantation => {
                yields.add(pay.plantation);
                if !tile.hills {
                    yields.production += partner_pays(names.plantation, "flat_production");
                }
                if partners > 0.0 {
                    yields.production += if pay.knows_rapid_deployment {
                        partners
                            * partner_pays(
                                names.hacienda,
                                "adjacent_hacienda_production_after_rapid_deployment",
                            )
                    } else {
                        (partners / 2.0).floor()
                            * partner_pays(names.hacienda, "adjacent_hacienda_pair_production")
                    };
                }
            }
            ImpYieldKind::Camp => {
                yields.add(pay.camp);
            }
            ImpYieldKind::FishingBoats => {
                yields.add(pay.fishing_boats);
                if tile.jahazi_boats
                    && self.base_ruleset == BaseRuleset::CplPractice
                    && self.owns_civ_unique(pid, "Swahili")
                {
                    yields.gold += 2.0;
                }
                if partners > 0.0 {
                    yields.production += partners
                        * partner_pays(names.seastead, "adjacent_fishing_boats_production");
                }
            }
            ImpYieldKind::LumberMill => {
                yields.production += pay.lumber_mill_production;
            }
            ImpYieldKind::Oil => yields.production += pay.oil_production,
            ImpYieldKind::Farm => {
                // Farms_MedievalAdjacency pays Feudalism +1 Food per TWO
                // adjacent Farms and carries ObsoleteTech
                // TECH_REPLACEABLE_PARTS; Farms_MechanizedAdjacency then pays
                // +1 per Farm. The second replaces the first rather than
                // stacking with it, exactly as Stirrups does to the Kurgan.
                let mechanized = pay.farm_beside_farm;
                yields.food += if mechanized > 0.0 {
                    partners * mechanized
                } else {
                    (partners / 2.0).floor() * pay.farm_beside_two
                };
            }
            _ => self.apply_unique_improvement_tile_yields(tables, pid, pos, tile, kind, yields),
        }
    }

    #[cold]
    #[inline(never)]
    fn add_nazca_line_yields(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        tile: &crate::world::Tile,
        lines: usize,
        yields: &mut Yields,
    ) {
        let effects = &self.rules.improvements[CityYieldNames::get().nazca_line].effects;
        let each = |effect: &str| lines as f64 * effects.get(effect).copied().unwrap_or(0.0);
        yields.faith += each("adjacent_tile_faith");
        if tile.resource.is_some() {
            yields.faith += each("adjacent_resource_faith");
        }
        if tile.terrain == crate::name!("desert")
            && self.players[pid]
                .civics
                .contains(&crate::name!("civil_service"))
        {
            yields.food += each("adjacent_desert_food_after_civil_service");
        }
        let is_flat_land = tables.terrain_flag(tile.terrain) & WYT_T_WATER == 0 && !tile.hills;
        if is_flat_land
            && self.players[pid]
                .techs
                .contains(&crate::name!("mass_production"))
        {
            yields.production += each("adjacent_flat_production_after_mass_production");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_city_bonuses(
        &self,
        tables: &WorkedYieldTables,
        city: &City,
        bonuses: &CityTileBonuses,
        pos: Pos,
        tile: &crate::world::Tile,
        beside: &Beside,
        yields: &mut Yields,
    ) {
        let sunk;
        let bonuses = match city.sunk_land_at(pos, tile) {
            Some(land) => {
                sunk = self.bonuses_for_sunk_land(tables, city, bonuses, land, yields);
                &sunk
            }
            None => bonuses,
        };
        let names = CityYieldNames::get();
        let feature = tables.feature_flag(tile.feature);
        let is_coast_or_lake = tables.terrain_flag(tile.terrain) & WYT_T_COAST_OR_LAKE != 0;
        let is_lake = tile.terrain == names.lake;
        let improvement = tile.improvement.filter(|_| !tile.pillaged);
        if let Some(pantheon) = &bonuses.pantheon {
            if feature & WYT_F_REEDS != 0 {
                yields.production += pantheon.reeds_production;
            }
            if feature & WYT_F_VOLC_GEO != 0 {
                yields.faith += pantheon.volcanic_geothermal_faith;
            }
            if pantheon.breathtaking_appeal_faith != 0.0 && self.tile_appeal(pos) >= 4 {
                yields.faith += pantheon.breathtaking_appeal_faith;
            }
            if let Some(ground) = &pantheon.ground {
                self.add_pantheon_ground(ground, city.pos, pos, tile, yields);
            }
            if let Some(improvement) = improvement {
                pantheon.add_improved(tables, names, improvement, tile.resource, yields);
            }
        }
        if city.keepsakes.breathtaking_gold != 0 && self.tile_appeal(pos) >= 4 {
            yields.gold += f64::from(city.keepsakes.breathtaking_gold);
        }
        // Both BBG Auckland tiers also require a working improvement.
        if is_coast_or_lake && (!self.base_ruleset.uses_bbg() || improvement.is_some()) {
            yields.production += bonuses.auckland_production;
        }
        if let Some(governor) = &bonuses.governor {
            // A single BBG reward even when a plot meets both conditions.
            if governor.forestry_gold != 0.0
                && ((tile.feature.is_some() && parks::is_unimproved(tile))
                    || self.tile_appeal(pos) >= 4)
            {
                yields.gold += governor.forestry_gold;
            }
            if governor.strategic_resource_production != 0.0 && tables.class_of(tile.resource) == 3
            {
                yields.production += governor.strategic_resource_production;
            }
            if tile.resource.is_some() && (pos == city.pos || improvement.is_some()) {
                yields.food += governor.improved_resource_food;
                yields.production += governor.improved_resource_production;
            }
            if feature & WYT_F_FLOODPLAIN != 0 || tile.feature == Some(names.volcanic_soil) {
                yields.production += governor.floodplain_volcanic_production;
            }
        }
        if let Some(governor) = bonuses.governor.as_ref().filter(|_| !tile.pillaged) {
            if parks::is_unimproved(tile) && tile.feature.is_some() {
                yields.gold += governor.unimproved_feature_gold;
            }
            if tables.is_renewable(tile.improvement) {
                yields.gold += governor.renewable_gold;
            }
        }
        if let Some(improvement) = improvement {
            if improvement == names.fishery || improvement == names.city_park {
                let governor = bonuses.governor.as_ref();
                self.add_liang_yields(improvement, beside.sea_resources, governor, yields);
            }
        }
        if let Some(buildings) = &bonuses.buildings {
            self.add_building_tile_yields(tables, buildings, tile, beside, yields);
        }
        if beside.breathtaking != Yields::default() || beside.charming != Yields::default() {
            match self.tile_appeal(pos) {
                4.. => yields.add(beside.breathtaking),
                2..=3 => yields.add(beside.charming),
                _ => {}
            }
        }
        // BBG's REQSET_PLOT_IS_MARSH_OR_MARSH_WONDER_BBG applies to both
        // Etemenanki modifiers, without making those Wonders marshes for other bonuses.
        if tile.feature == Some(crate::name!("marsh"))
            || (self.base_ruleset.uses_bbg()
                && matches!(tile.feature.as_deref(), Some("pantanal" | "ubsunur_hollow")))
        {
            yields.add(bonuses.empire.marsh);
        }
        if is_lake {
            yields.add(bonuses.empire.lake);
        }
        if matches!(tile.feature.as_deref(), Some("forest" | "jungle")) {
            yields.faith += bonuses.empire.woods_rainforest_faith;
        }
        if tile.feature == Some(crate::name!("jungle")) {
            yields.add(bonuses.league_wonders.rainforest);
        }
        if is_lake {
            yields.culture += bonuses.league_wonders.lake_culture;
        }
        if feature & WYT_F_FLOODPLAIN != 0 {
            yields.add(bonuses.league_wonders.floodplain);
        }
        if let Some(wonders) = &bonuses.wonders {
            let is_floodplain = feature & WYT_F_FLOODPLAIN != 0;
            if is_floodplain {
                // BBG requires a Farm for the Science only, on all three Floodplains.
                let mut floodplain = wonders.floodplain;
                if self.base_ruleset.uses_bbg() && improvement != Some(crate::name!("farm")) {
                    floodplain.science = 0.0;
                }
                yields.add(floodplain);
            }
            // `HALICARNASSUS_MAUSOLEUM_YIELD_MODIFIER` leaves lakes out.
            if is_coast_or_lake && !is_lake {
                yields.add(wonders.coast);
            }
            if tile.terrain == crate::name!("desert") && !is_floodplain {
                yields.add(wonders.desert);
            }
            if tile.feature == Some(crate::name!("jungle")) {
                yields.add(wonders.rainforest);
            }
            if tile.terrain == crate::name!("tundra") {
                yields.add(wonders.tundra);
            }
            if tile.improvement == Some(names.mine) || tile.improvement == Some(names.quarry) {
                yields.production += wonders.mine_quarry_production;
            }
        }
        if bonuses.empire.mother_russia {
            self.add_mother_russia_plot(city, pos, tile.terrain, yields);
        }
        if let Some(improvement) = improvement {
            if bonuses.empire.last_best_west {
                yields.add(self.last_best_west_plot(tile.terrain, improvement));
            }
            if let Some(land) = bonuses.empire.leader_land {
                yields.add(self.leader_land_plot(land, pos, tile.resource, improvement));
            }
        }
        if let Some(land) = bonuses.empire.leader_land {
            yields.add(self.leader_ground_yields(land, pos, tile));
        }
        if bonuses.empire.great_mountains {
            self.add_great_mountains_plot(pos, tile, yields);
        }
    }

    /// The Fishery's Food for the sea resources beside it, and what both of Liang's improvements
    /// give a city she is established in.
    #[cold]
    #[inline(never)]
    fn add_liang_yields(
        &self,
        improvement: Name,
        sea_resources: usize,
        governor: Option<&GovernorTileYields>,
        yields: &mut Yields,
    ) {
        let spec = &self.rules.improvements[improvement];
        let effect = |effect: &str| spec.effects.get(effect).copied();
        if improvement == CityYieldNames::get().fishery {
            yields.food +=
                sea_resources as f64 * effect("adjacent_sea_resource_food").unwrap_or(0.0);
            if governor.is_some_and(|governor| governor.fishery) {
                yields.production += effect("liang_production").unwrap_or(0.0);
            }
        } else if governor.is_some_and(|governor| governor.city_park) {
            // `CITY_PARK_GOVERNOR_CULTURE`, on top of the Park's own.
            yields.culture += effect("liang_culture").unwrap_or(0.0);
        }
    }

    fn add_building_tile_yields(
        &self,
        tables: &WorkedYieldTables,
        buildings: &BuildingTileYields,
        tile: &crate::world::Tile,
        beside: &Beside,
        yields: &mut Yields,
    ) {
        let terrain = tables.terrain_flag(tile.terrain);
        let feature = tables.feature_flag(tile.feature);
        // The Water Mill names three resources and asks nothing of the tile
        // beyond carrying one: WATERMILL_* ship a RESOURCE_TYPE_MATCHES each
        // for Maize, Rice and Wheat, with no improvement requirement.
        if tables.is_cereal(tile.resource) {
            yields.food += buildings.cereal_resource_food;
        }
        let improvement = tile.improvement.filter(|_| !tile.pillaged);
        let farm = improvement == Some(CityYieldNames::get().farm);
        if tile.has_river() || beside.fresh_water {
            yields.food += buildings.fresh_water_tile_food;
            if improvement.is_some() && !farm {
                yields.food += buildings.fresh_water_improved_food;
            }
        }
        if farm {
            yields.production += buildings.farm_production;
        } else if improvement == Some(crate::name!("terrace_farm")) {
            yields.production += buildings.terrace_farm_production;
        } else if improvement == Some(CityYieldNames::get().fishery) {
            yields.production += buildings.fishery_production;
        }
        if terrain & WYT_T_COAST_OR_LAKE != 0 {
            yields.add(buildings.coast_tile);
            if parks::is_unimproved(tile) {
                yields.production += buildings.unimproved_coast_production;
            }
            if tile.resource.is_some() {
                yields.science += buildings.coast_resource_science;
            }
        }
        // tile_yields_with has already concealed unrevealed strategic resources.
        if tile.resource.is_some() {
            yields.faith += buildings.visible_resource_faith;
            if terrain & WYT_T_WATER != 0 {
                yields.production += buildings.coastal_resource_production;
            }
        }
        if feature & WYT_F_JUNGLE_MARSH != 0 {
            yields.science += buildings.rainforest_marsh_science;
        }
        if feature & WYT_F_REEF != 0 {
            yields.science += buildings.reef_science;
        }
        if tile.feature.is_some() && tables.is_passable(tile) {
            yields.add(buildings.passable_feature);
        }
    }

    /// What `city` adds to its tiles. `cs_mask` holds the city-states known to pay its owner, for a
    /// caller that has asked.
    #[inline(never)]
    pub(super) fn city_tile_bonuses(&self, city: &City, cs_mask: Option<u16>) -> CityTileBonuses {
        let pid = city.owner;
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        let cs_mask =
            cs_mask.unwrap_or_else(|| self.city_yield_cs_bonus_mask(pid, CS_BONUS_AUCKLAND));
        let auckland_production = match cs_mask & CS_BONUS_AUCKLAND {
            0 => 0.0,
            // `REQUIRES_PLAYER_IS_INDUSTRIAL_ERA` is `REQUIREMENT_PLAYER_ERA_AT_LEAST`: the
            // suzerain's own era.
            _ if self.player_era(pid) >= great_mountains::INDUSTRIAL => 2.0,
            _ => 1.0,
        };
        let governor = self.city_has_established_governor(pid, city.id).then(|| {
            let effect = |effect: Name| self.governor_effect(pid, city.id, effect);
            let league = |name| {
                if self.base_ruleset.uses_bbg() {
                    effect(name)
                } else {
                    0.0
                }
            };
            GovernorTileYields {
                strategic_resource_production: effect(names.strategic_resource_production),
                unimproved_feature_gold: effect(names.unimproved_feature_gold),
                forestry_gold: if self.base_ruleset.uses_bbg() {
                    effect(crate::name!("forestry_gold"))
                } else {
                    0.0
                },
                renewable_gold: effect(names.renewable_gold),
                fishery: effect(names.fishery) > 0.0,
                city_park: effect(names.city_park) > 0.0,
                improved_resource_food: league(crate::name!("improved_resource_food")),
                improved_resource_production: league(crate::name!("improved_resource_production")),
                floodplain_volcanic_production: league(crate::name!(
                    "floodplain_volcanic_production"
                )),
            }
        });
        let buildings = self.building_tile_yields(tables, city, None);
        let wonders = Self::wonder_tile_yields_of(tables, city, None);
        let of_the_empire = || Arc::new(self.empire_tile_bonuses(pid, tables));
        CityTileBonuses {
            empire: self.memo.empire_tiles.remembered(pid, of_the_empire),
            pantheon: self.pantheon_tile_yields(pid, tables, names),
            auckland_production,
            league_wonders: self.league_wonder_land(pid),
            governor,
            buildings,
            wonders,
        }
    }

    fn improvement_pay(&self, pid: usize) -> ImprovementPay {
        let names = CityYieldNames::get();
        let research = |effect: Name| self.tree_effect(pid, effect);
        let player = &self.players[pid];
        let mut pasture = Yields::default();
        self.add_pasture_research(pid, &mut pasture);
        ImprovementPay {
            mine: self.mine_yield_changes(pid),
            pasture,
            plantation: Yields {
                food: research(names.plantation_food),
                gold: research(names.plantation_gold),
                ..Yields::default()
            },
            camp: Yields {
                food: research(names.camp_food),
                production: research(names.camp_production),
                gold: research(names.camp_gold),
                ..Yields::default()
            },
            fishing_boats: Yields {
                food: research(names.fishing_boats_food),
                gold: research(names.fishing_boats_gold),
                // Colonialism's +1 Production (Improvement_BonusYieldChanges,
                // the row a duplicate Id hid from the audit — see
                // civ6_fidelity.py TABLE_KEYS).
                production: research(names.fishing_boats_production),
                ..Yields::default()
            },
            quarry_production: research(names.quarry_production),
            lumber_mill_production: research(names.lumber_mill_production),
            oil_production: research(names.oil_improvement_production),
            farm_beside_farm: research(names.farm_adjacency_food),
            farm_beside_two: research(names.farm_pair_adjacency_food),
            knows_steam_power: player.techs.contains(&crate::name!("steam_power")),
            knows_rapid_deployment: player.civics.contains(&names.rapid_deployment),
        }
    }

    fn empire_tile_bonuses(&self, pid: usize, tables: &WorkedYieldTables) -> EmpireTileBonuses {
        let wonders = |effect: Name| self.empire_wonder_effect(pid, effect);
        EmpireTileBonuses {
            neighbors: self.adj_yield_neighbor_mask(tables),
            improvements: self.improvement_pay(pid),
            marsh: Yields {
                science: wonders(crate::name!("empire_marsh_science")),
                production: wonders(crate::name!("empire_marsh_production")),
                ..Yields::default()
            },
            lake: Yields {
                food: wonders(crate::name!("empire_lake_food")),
                production: wonders(crate::name!("empire_lake_production")),
                ..Yields::default()
            },
            woods_rainforest_faith: wonders(crate::name!("empire_woods_rainforest_faith")),
            mother_russia: self.has_mother_russia(pid),
            last_best_west: self.has_last_best_west(pid),
            great_mountains: self.has_great_mountains(pid),
            leader_land: self.leader_land(pid),
        }
    }

    fn league_wonder_land(&self, pid: usize) -> LeagueWonderLand {
        if !self.base_ruleset.uses_bbg() || !self.cities.player_has_any_wonder(pid) {
            return LeagueWonderLand::default();
        }
        let empire = |effect: Name| self.empire_wonder_effect(pid, effect);
        LeagueWonderLand {
            rainforest: Yields {
                production: empire(crate::name!("empire_rainforest_production")),
                culture: empire(crate::name!("empire_rainforest_culture")),
                ..Yields::default()
            },
            floodplain: Yields {
                food: empire(crate::name!("empire_floodplain_food")),
                culture: empire(crate::name!("empire_floodplain_culture")),
                ..Yields::default()
            },
            lake_culture: empire(crate::name!("empire_lake_culture")),
        }
    }

    /// What the working Wonders of `city` add to its tiles, those named in `ashore`
    /// without what they pay for Coast.
    pub(super) fn wonder_tile_yields_of(
        tables: &WorkedYieldTables,
        city: &City,
        ashore: Option<&BTreeSet<Name>>,
    ) -> Option<WonderTileYields> {
        let mut total: Option<WonderTileYields> = None;
        for (wonder, _) in city.working_wonders() {
            if let Some(row) = tables.wonder_tile_yields(*wonder) {
                let total = total.get_or_insert_default();
                if ashore.is_some_and(|ashore| ashore.contains(wonder)) {
                    total.add(&row.ashore());
                } else {
                    total.add(row);
                }
            }
        }
        total
    }

    /// The same of its buildings.
    pub(super) fn building_tile_yields(
        &self,
        tables: &WorkedYieldTables,
        city: &City,
        ashore: Option<&BTreeSet<Name>>,
    ) -> Option<BuildingTileYields> {
        let mut total: Option<BuildingTileYields> = None;
        for building in &city.buildings {
            let Some(row) = tables.building_tile_yields(*building) else {
                continue;
            };
            if !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building)
            {
                let total = total.get_or_insert_default();
                if ashore.is_some_and(|ashore| ashore.contains(building)) {
                    total.add(&row.ashore());
                } else {
                    total.add(row);
                }
            }
        }
        total
    }

    /// The one effect by which a policy card changes what a plot yields.
    pub(crate) fn card_effect_on_tiles() -> Name {
        CityYieldNames::get().improved_strategic_production
    }

    /// The pantheon of `pid`, with what a policy card pays for an improved strategic resource
    /// (Resource Management in the league's rules).
    fn pantheon_tile_yields(
        &self,
        pid: usize,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
    ) -> Option<PantheonTileYields> {
        let row = self.players[pid].pantheon.as_deref().and_then(|pantheon| {
            let index = self.rules.beliefs.pantheon.position_str(pantheon)?;
            *tables.pantheon_tile_yields.get(index)?
        });
        let card = self.policy_effect(pid, names.improved_strategic_production);
        if card == 0.0 {
            return row;
        }
        let mut row = row.unwrap_or_default();
        row.strategic_improved_production += card;
        Some(row)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(in crate::game) fn workable_tile_yields_for_city_with_memo(
        &self,
        city: &City,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        tables: &WorkedYieldTables,
        bonuses: &mut Option<CityTileBonuses>,
        tile_memo: Option<&mut crate::fast_map::FastMap<Pos, Yields>>,
        has_tile_adj: bool,
        cs_mask: Option<u16>,
    ) -> Yields {
        let mut modeled =
            || self.modeled_tile_yields_for(city, pos, tile_index, tile, tables, bonuses, cs_mask);
        let modeled = match tile_memo {
            Some(memo) => *memo.entry(pos).or_insert_with(modeled),
            None => modeled(),
        };
        if has_tile_adj {
            self.corrected_tile_yields(pos, modeled)
        } else {
            modeled
        }
    }

    /// [`Self::modeled_tile_yields`] of a tile `city` may work, whose `bonuses` are kept from one
    /// tile to the next.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn modeled_tile_yields_for(
        &self,
        city: &City,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        tables: &WorkedYieldTables,
        bonuses: &mut Option<CityTileBonuses>,
        cs_mask: Option<u16>,
    ) -> Yields {
        if tile.owner_city != Some(city.id) {
            return self.modeled_tile_yields_uncached(tile);
        }
        let bonuses = bonuses.get_or_insert_with(|| self.city_tile_bonuses(city, cs_mask));
        self.tile_yields_with(
            tables,
            city.owner,
            pos,
            tile_index,
            &without_pillaged_improvement(tile),
            Some((city, bonuses)),
        )
    }

    /// [`Game::modeled_tile_yields`] of `tile`, for a caller that asks once.
    pub(crate) fn modeled_tile_yields_uncached(&self, tile: &crate::world::Tile) -> Yields {
        let pos = tile.pos;
        let tile = without_pillaged_improvement(tile);
        let city = tile.owner_city.and_then(|city| self.cities.get(&city));
        match city {
            Some(city) => self.player_tile_yields(city.owner, pos, &tile),
            None => self.ground_tile_yields(pos, &tile),
        }
    }
}

/// A pillaged improvement pays nothing, and what asks for bare ground finds it.
#[inline]
fn without_pillaged_improvement(
    tile: &crate::world::Tile,
) -> std::borrow::Cow<'_, crate::world::Tile> {
    if tile.pillaged && tile.improvement.is_some() {
        std::borrow::Cow::Owned(crate::world::Tile {
            improvement: None,
            ..*tile
        })
    } else {
        std::borrow::Cow::Borrowed(tile)
    }
}

#[cfg(test)]
mod tests;
