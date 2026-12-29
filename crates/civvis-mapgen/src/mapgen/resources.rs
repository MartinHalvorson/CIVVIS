//! Resources, placed the way `ResourceGenerator.lua` places them (Gathering
//! Storm).
//!
//! The script works class by class, in this order:
//!
//! 1. **Land luxuries** are dealt out by continent. One shuffled list of the
//!    luxury types is drawn down four to a continent, so a type grows on one
//!    continent and nowhere else, which is what sends a civilization
//!    overseas for the amenities it lacks.
//! 2. **Sea luxuries** are a few types for the whole map, one set for the
//!    cold water and one for the warm.
//! 3. **Land strategics** go to every continent in proportion to its size
//!    and each type's `Frequency`, never fewer than one of a type.
//! 4. **Sea strategics** (offshore Oil) follow the sea luxuries' rule.
//! 5. **Bonus resources** fill a share of all the ground that can hold any,
//!    split by `Frequency`, on land and then at sea.
//! 6. A bonus resource with two of its own kind beside it is taken off.
//!
//! Sites are scored rather than drawn: a plot with no resource beside it
//! outranks one with a neighbour, a random 0 to 99 settles the rest, and the
//! best scores are taken. The default is the setup screen's Standard
//! resources. Private FFA practice opts into the BBM rates below.
//!
//! Three of the script's own slips are kept, because they shape what the game
//! ships. The luxury draw steps its index after removing the entry it took,
//! so a continent takes every other type left on the list. The order types
//! are placed in is sorted on the wrong table and comes out as the shuffle
//! left it. And the sea passes share one list between their two bands and
//! shorten it mid-scan, which is what gives the bands different types.
//!
//! The dice are not the game's, and Lua's `table.sort` leaves equal scores in
//! an order of its own. A world here is drawn from the same rule, not plot
//! for plot the same.

use std::collections::BTreeMap;

use super::rows::Rows;
use super::{MapOptions, ResourceProfile};
use crate::name::Name;
use crate::rng::Rng;
use crate::rules::Rules;
use crate::setup::{MapScript, MapSize, StartPosition, CIV6_MAP_SIZES};
use crate::shared_sort::SharedSort;
use crate::world::WorldMap;
use crate::Pos;

#[cfg(test)]
mod ffa;

struct Density {
    target: f64,
    luxury: f64,
    strategic: f64,
    land_weight: f64,
    sea_divisor: f64,
    sea_adjacent: f64,
}

impl Density {
    fn new(profile: ResourceProfile, start: StartPosition, script: MapScript) -> Self {
        match profile {
            ResourceProfile::Standard => Self {
                target: 30.0,
                luxury: 19.33,
                strategic: 21.7,
                land_weight: 1.0,
                sea_divisor: 12.0,
                sea_adjacent: 3.0,
            },
            // BBS_ResourceGenerator.lua in BBM 1.40.1. The lobby sets
            // resources to 3 and BBSStratRes to 1. Only Balanced starts
            // read the extra weight. primordial.lua:129-133 passes
            // startConfig after defining startconfig, so the resource
            // generator takes its default start setting there.
            ResourceProfile::CplFfa => Self {
                target: 29.0 + 3.0,
                luxury: 20.0,
                strategic: 19.0,
                land_weight: if start == StartPosition::Balanced && script != MapScript::Primordial
                {
                    1.2
                } else {
                    1.0
                },
                sea_divisor: 6.0,
                sea_adjacent: 1.5,
            },
        }
    }
}

const LUXURIES_PER_REGION: usize = 4;

/// `Resource_SeaLuxuries` (`Resources.xml`, as `Expansion1_Resources.xml`
/// updates it): the sea luxury types a map carries, by the script's
/// `iWaterLux` argument and then by map size from Duel to Huge.
const SEA_LUXURIES: [[usize; 6]; 4] = [
    [0, 0, 0, 0, 0, 0],
    [1, 1, 1, 2, 2, 2],
    [1, 2, 2, 2, 3, 3],
    [2, 2, 3, 3, 4, 4],
];

/// The two latitude bands the sea passes work in, in percent of the way from
/// the equator to the edge of the map: the cold water first.
const SEA_BANDS: [(f64, f64); 2] = [(100.0, 35.1), (35.0, 0.0)];

/// What a map script passes `ResourceGenerator.Create`.
struct Arguments {
    /// `iWaterLux`, the row of the sea tables the script asks for.
    water_luxuries: usize,
    /// `iWaterBonus`.
    water_bonus: f64,
}

fn arguments(script: MapScript, profile: ResourceProfile) -> Arguments {
    // Primordial also asks for iWaterLux = 2 in BBM.
    let sea = if script == MapScript::Primordial && profile == ResourceProfile::CplFfa {
        MapScript::Pangaea
    } else {
        script
    };
    match sea {
        MapScript::InlandSea | MapScript::Highlands => Arguments {
            water_luxuries: 1,
            water_bonus: 1.0,
        },
        MapScript::Pangaea => Arguments {
            water_luxuries: 2,
            water_bonus: 1.25,
        },
        MapScript::Islands => Arguments {
            water_luxuries: 4,
            water_bonus: 1.25,
        },
        _ => Arguments {
            water_luxuries: 3,
            water_bonus: 1.25,
        },
    }
}

/// The row of `Maps` a world reads: its default players and the like.
pub(super) fn stock_size(wm: &WorldMap) -> &'static MapSize {
    &CIV6_MAP_SIZES[size_rank(wm)]
}

/// `Map.GetMapSize()`: the shipped size nearest this world in tiles, from
/// Duel (0) to Huge (5). The larger worlds read Huge's column.
pub(super) fn size_rank(wm: &WorldMap) -> usize {
    let tiles = wm.tiles.len() as i64;
    (0..6)
        .min_by_key(|rank| {
            let size = &CIV6_MAP_SIZES[*rank];
            (i64::from(size.width) * i64::from(size.height) - tiles).abs()
        })
        .unwrap_or(0)
}

/// `ResourceBuilder.CanHaveResource`: an open plot the resource lists,
/// by its feature where it has one and by its terrain where it has none.
pub(super) fn can_have(wm: &WorldMap, rules: &Rules, pos: Pos, resource: Name) -> bool {
    let tile = &wm.tiles[&pos];
    if tile.resource.is_some() || !rules.is_passable(tile) {
        return false;
    }
    let spec = &rules.resources[&resource];
    // A lake is Coast to the shipped rules.
    let in_a_lake = tile.terrain == "lake";
    if in_a_lake && resource == NOT_IN_A_LAKE {
        return false;
    }
    let listed = match &tile.feature {
        Some(feature) => !rules.features[feature].natural_wonder && spec.feature.contains(feature),
        None if in_a_lake => spec.terrain.contains(&crate::name!("coast")),
        None => spec.on_bare_ground(tile.terrain, tile.hills),
    };
    if !listed || spec.hills.is_some_and(|hills| hills != tile.hills) {
        return false;
    }
    let mut beside = wm
        .neighbors(pos)
        .into_iter()
        .filter_map(|plot| wm.get(plot));
    // Resources.AdjacentToLand includes Penguins in the Expanded roster.
    let mut land = !matches!(resource.as_str(), "amber" | "p0k_penguins") || !rules.is_water(tile);
    let kept_off = beside.any(|other| {
        land |= !rules.is_water(other);
        other
            .feature
            .is_some_and(|feature| feature == KEEPS_RESOURCES_OFF)
    });
    land && !kept_off
}

/// The one sea resource `Resources.LakeEligible` keeps out of a lake.
const NOT_IN_A_LAKE: &str = "whales";

/// The one feature with `Features.NoResource`: nothing grows beside it.
const KEEPS_RESOURCES_OFF: &str = "torres_del_paine";

/// The bonus resources tagged `CLASS_PRODUCTION` in `TypeTags`. Copper pays
/// Gold, and carries the tag all the same.
const PRODUCTION_BONUSES: [&str; 3] = ["copper", "deer", "stone"];

/// `__AddBonusFoodProduction`: a major whose six neighbours pay less than 5
/// Production together, or none of them 2, gets one [`PRODUCTION_BONUSES`]
/// beside it, on the first plot that can take one going round from a random
/// side.
///
/// The script means to do the same for Food under 7, or no plot with 3, and
/// never does. `__AddFood` looks for its resources by comparing a row's
/// `Index` with a `Hash`, so its list is always empty. Recorded games agree:
/// a ring short of Production has one of these resources in 125 of 143
/// starts, and a rich one in 19 of 158, while a food resource stands beside
/// 89 of 238 starts short of Food and 26 of 89 that are not.
pub(super) fn top_up_production(wm: &mut WorldMap, rules: &Rules, start: Pos, rng: &mut Rng) {
    let ring = wm.neighbors(start);
    let paid: Vec<f64> = ring
        .iter()
        .filter_map(|plot| wm.get(*plot))
        .map(|tile| rules.tile_yields(tile).production)
        .collect();
    if ring.is_empty() || (paid.iter().sum::<f64>() >= 5.0 && paid.iter().any(|paid| *paid >= 2.0))
    {
        return;
    }
    let first = rng.below(ring.len());
    for step in 0..ring.len() {
        let plot = ring[(first + step) % ring.len()];
        if wm.get(plot).is_none() {
            continue;
        }
        for bonus in shuffled(rng, &PRODUCTION_BONUSES.map(Name::new)) {
            if can_have(wm, rules, plot, bonus) {
                wm.tiles.get_mut(&plot).unwrap().resource = Some(bonus);
                return;
            }
        }
    }
}

/// `GetShuffledCopyOfTable`.
pub(super) fn shuffled<T: Copy>(rng: &mut Rng, table: &[T]) -> Vec<T> {
    let mut copy = table.to_vec();
    let mut shuffled = Vec::with_capacity(copy.len());
    while !copy.is_empty() {
        shuffled.push(copy.remove(rng.below(copy.len())));
    }
    shuffled
}

struct Generator<'a> {
    wm: &'a mut WorldMap,
    rules: &'a Rules,
    rows: Rows,
    rng: &'a mut Rng,
    arguments: Arguments,
    density: Density,
    sea_size: usize,
    /// The Start Position setting, which the script calls its start config.
    start_position: StartPosition,
    /// Every tile in plot-index order.
    by_rows: Vec<Pos>,
    /// Every tile column by column, the order the sea and bonus passes scan.
    by_columns: Vec<Pos>,
    /// Tiles adjacent to sea ice (immutable throughout resource placement).
    beside_ice_bits: crate::world::TileBits,
    /// Cached adjacent resource count per tile index when `cached_neighbor_indices`
    /// is available, updated incrementally on placement.
    adj_resources: Option<Vec<u8>>,
    /// Cached continent plot lists in ascending continent ID order.
    cached_continents: Vec<Vec<Pos>>,
    /// Cached count of shallow water plots clear of ice.
    cached_open_coast: f64,
}

pub(super) fn place_resources(
    wm: &mut WorldMap,
    rules: &Rules,
    script: MapScript,
    options: MapOptions,
    rows: Rows,
    rng: &mut Rng,
) {
    let by_rows = rows.south_to_north(wm);
    let by_columns = rows.west_to_east(wm);
    let ice = crate::name!("ice");
    let coast = crate::name!("coast");
    let lake = crate::name!("lake");
    let n = wm.tiles.len();
    let mut beside_ice_bits = crate::world::TileBits::with_capacity(n);
    let adj_resources = if let Some(adj) = wm.cached_neighbor_indices() {
        let tiles = wm.tiles.values().as_slice();
        let mut adj_res = vec![0u8; n];
        for (idx, tile) in tiles.iter().enumerate() {
            if tile.feature == Some(ice) {
                for &nb in adj[idx].as_slice() {
                    beside_ice_bits.insert(nb as usize);
                }
            }
            if tile.resource.is_some() {
                for &nb in adj[idx].as_slice() {
                    adj_res[nb as usize] = adj_res[nb as usize].saturating_add(1);
                }
            }
        }
        Some(adj_res)
    } else {
        for (idx, tile) in wm.tiles.values().enumerate() {
            if wm
                .neighbors(tile.pos)
                .into_iter()
                .any(|nb| wm.tiles.get(&nb).is_some_and(|nt| nt.feature == Some(ice)))
            {
                beside_ice_bits.insert(idx);
            }
        }
        None
    };
    let mut continents_map: BTreeMap<usize, Vec<Pos>> = BTreeMap::new();
    let mut open_coast_count = 0usize;
    for &pos in &by_rows {
        let idx = wm.tiles.index_of(pos).unwrap();
        let tile = &wm.tiles.values().as_slice()[idx];
        if let Some(continent) = tile.continent {
            continents_map.entry(continent).or_default().push(pos);
        }
        // The script counts a lake with the rest: it is Coast there.
        if (tile.terrain == coast || tile.terrain == lake) && !beside_ice_bits.contains(idx) {
            open_coast_count += 1;
        }
    }
    let cached_continents: Vec<Vec<Pos>> = continents_map.into_values().collect();
    let sea_size = if script == MapScript::RichRiverlands {
        script
            .size_for_grid(wm.width, wm.height)
            .and_then(|size| CIV6_MAP_SIZES.iter().position(|row| row.id == size.id))
            .map_or_else(|| size_rank(wm), |n| n.min(5))
    } else {
        size_rank(wm)
    };
    let mut generator = Generator {
        sea_size,
        by_rows,
        by_columns,
        beside_ice_bits,
        adj_resources,
        cached_continents,
        cached_open_coast: open_coast_count as f64,
        wm,
        rules,
        rows,
        rng,
        arguments: arguments(script, options.resources),
        density: Density::new(options.resources, options.start_position, script),
        start_position: options.start_position,
    };
    generator.land_luxuries();
    generator.sea_luxuries();
    generator.land_strategics();
    generator.sea_strategics();
    generator.bonus_resources(false);
    generator.bonus_resources(true);
    generator.thin_bonus_resources();
}

impl Generator<'_> {
    fn shuffled<T: Copy>(&mut self, table: &[T]) -> Vec<T> {
        shuffled(self.rng, table)
    }

    /// The resource types of one class the script places on land or at sea:
    /// those whose `Frequency` or `SeaFrequency` is above zero. `bonus` is
    /// the script's "other": whatever is not strategic, luxury or artifact.
    fn types(&self, class: &str, sea: bool) -> Vec<Name> {
        self.rules
            .resources
            .iter()
            .filter(|(_, spec)| match class {
                "bonus" => !matches!(spec.class.as_str(), "strategic" | "luxury" | "artifact"),
                class => spec.class == class,
            })
            .filter(|(_, spec)| self.weight(spec.frequency, spec.sea_frequency, sea) > 0.0)
            .map(|(name, _)| *name)
            .collect()
    }

    fn weight(&self, frequency: u32, sea_frequency: u32, sea: bool) -> f64 {
        f64::from(if sea { sea_frequency } else { frequency })
    }

    fn frequency(&self, resource: Name, sea: bool) -> f64 {
        let spec = &self.rules.resources[&resource];
        self.weight(spec.frequency, spec.sea_frequency, sea)
    }

    fn can_have(&self, pos: Pos, resource: Name) -> bool {
        can_have(self.wm, self.rules, pos, resource)
    }

    /// `ResourceBuilder.GetAdjacentResourceCount`.
    #[inline]
    fn crowding(&self, pos: Pos) -> usize {
        if let Some(adj_res) = &self.adj_resources {
            if let Some(idx) = self.wm.tiles.index_of(pos) {
                return usize::from(adj_res[idx]);
            }
        }
        self.wm
            .neighbors(pos)
            .into_iter()
            .filter(|neighbor| {
                self.wm
                    .tiles
                    .get(neighbor)
                    .is_some_and(|tile| tile.resource.is_some())
            })
            .count()
    }

    #[inline]
    fn set_resource(&mut self, pos: Pos, resource: Name) {
        let was_none = self
            .wm
            .tiles
            .get_mut(&pos)
            .unwrap()
            .resource
            .replace(resource)
            .is_none();
        if was_none {
            if let Some(adj_res) = &mut self.adj_resources {
                if let Some(idx) = self.wm.tiles.index_of(pos) {
                    if let Some(adj) = self.wm.cached_neighbor_indices() {
                        for &nb in adj[idx].as_slice() {
                            adj_res[nb as usize] = adj_res[nb as usize].saturating_add(1);
                        }
                    }
                }
            }
        }
    }

    /// `IsAdjacentToIce`.
    #[inline]
    fn beside_ice(&self, pos: Pos) -> bool {
        self.wm
            .tiles
            .index_of(pos)
            .is_some_and(|idx| self.beside_ice_bits.contains(idx))
    }

    /// `Map.GetContinentsInUse` with each one's `Map.GetContinentPlots`.
    fn continents(&self) -> Vec<Vec<Pos>> {
        self.cached_continents.clone()
    }

    /// A plot's score: 500 shared out over the resources already beside it,
    /// by the class's own divisor, and a random 0 to 99.
    fn score(&mut self, pos: Pos, divisor: f64) -> (f64, usize) {
        let crowding = self.crowding(pos);
        let score = 500.0 / ((crowding + 1) as f64 * divisor) + self.rng.below(100) as f64;
        (score, crowding)
    }

    /// Sort the scored plots best first and put the resource on the leading
    /// `count` of them. A Lua `for iI = 1, n` runs for the whole part of `n`.
    fn place_best(&mut self, mut scored: Vec<(f64, Pos)>, count: f64, resource: Name) {
        scored.sort_by_shared(|a, b| b.0.total_cmp(&a.0));
        for (_, pos) in scored.into_iter().take(count.max(0.0) as usize) {
            self.set_resource(pos, resource);
        }
    }

    /// `__GetLuxuryResources`.
    fn land_luxuries(&mut self) {
        let mut types = self.shuffled(&self.types("luxury", false));
        for plots in self.continents() {
            // `__ValidLuxuryPlots`. A script that asks for no sea luxuries
            // is a land-heavy map, and halves the count to match the rest,
            // unless the starts are Legendary.
            let mut size = plots.len() as f64;
            if self.arguments.water_luxuries == 1 && self.start_position != StartPosition::Legendary
            {
                size /= 2.0;
            }
            let each = self.density.target / 100.0 * size * self.density.luxury
                / 100.0
                / LUXURIES_PER_REGION as f64;
            let (mut taken, mut failed, mut index) = (0, 0, 0);
            while taken < LUXURIES_PER_REGION && failed < 2 {
                let chosen = types.get(index).copied();
                if let Some(luxury) = chosen {
                    types.remove(index);
                    self.place_luxury(luxury, &plots, each);
                    index += 1;
                    taken += 1;
                    failed = 0;
                }
                if index >= types.len() {
                    index = 0;
                    failed += 1;
                } else if chosen.is_none() {
                    failed += 1;
                }
            }
        }
    }

    /// `__PlaceLuxuryResources` over `__ScoreLuxuryPlots`.
    fn place_luxury(&mut self, luxury: Name, plots: &[Pos], each: f64) {
        let mut scored = Vec::new();
        for &pos in plots {
            if self.can_have(pos, luxury) && !self.beside_ice(pos) {
                let (score, crowding) = self.score(pos, 3.75);
                if crowding <= 1 {
                    scored.push((score, pos));
                }
            }
        }
        self.place_best(scored, each.max(1.0), luxury);
    }

    /// `iWaterPlots`: shallow water clear of the ice.
    #[inline]
    fn open_coast(&self) -> f64 {
        self.cached_open_coast
    }

    /// `__GetWaterLuxuryResources`.
    fn sea_luxuries(&mut self) {
        let mut types = self.shuffled(&self.types("luxury", true));
        let kinds = SEA_LUXURIES[self.arguments.water_luxuries - 1][self.sea_size];
        if kinds == 0 {
            return;
        }
        let mut odd = kinds % 2 == 1;
        let per_band = kinds / 2 + usize::from(odd);
        let each = self.density.target / 100.0 * self.open_coast() * self.density.luxury
            / 100.0
            / per_band as f64
            / 2.0;
        for band in SEA_BANDS {
            for index in 0..per_band {
                let Some(&luxury) = types.get(index) else {
                    return;
                };
                let weight = self.frequency(luxury, true);
                self.sea_band(
                    luxury,
                    band,
                    each,
                    each * weight,
                    weight,
                    &mut types,
                    &mut odd,
                );
            }
        }
    }

    /// `__GetWaterStrategicResources`.
    fn sea_strategics(&mut self) {
        let mut types = self.shuffled(&self.types("strategic", true));
        // `Resource_SeaStrategics`: none where a script asks for no sea
        // luxuries, and one type at every size otherwise.
        let kinds = usize::from(self.arguments.water_luxuries != 1);
        if kinds == 0 {
            return;
        }
        let mut odd = kinds % 2 == 1;
        let per_band = kinds / 2 + usize::from(odd);
        let each = self.density.target / 100.0 * self.open_coast() * self.density.strategic
            / 100.0
            / per_band as f64
            / self.density.sea_divisor;
        for band in SEA_BANDS {
            for index in 0..per_band {
                let Some(&strategic) = types.get(index) else {
                    return;
                };
                self.sea_band(strategic, band, each, each, 1.0, &mut types, &mut odd);
            }
        }
    }

    /// `__SetWaterLuxury` and `__SetWaterStrategic`: walk the map column by
    /// column and roll for the resource on every plot of the band, until
    /// `cap` of them are down. The first one to land takes the head off the
    /// shared list of types, unless the map carries an odd number of types
    /// and this is the pass that uses up the odd one.
    #[allow(clippy::too_many_arguments)]
    fn sea_band(
        &mut self,
        resource: Name,
        (below, above): (f64, f64),
        each: f64,
        cap: f64,
        weight: f64,
        types: &mut Vec<Name>,
        odd: &mut bool,
    ) {
        let mut first = true;
        let mut placed = 0.0;
        if placed > cap {
            return;
        }
        for index in 0..self.by_columns.len() {
            let pos = self.by_columns[index];
            if !self.rules.is_water(&self.wm.tiles[&pos]) || self.beside_ice(pos) {
                continue;
            }
            let latitude = self.rows.latitude(self.wm, pos) * 100.0;
            if !(latitude < below && latitude > above) {
                continue;
            }
            if !self.sea_roll(resource, pos, each, weight) {
                continue;
            }
            if first {
                if *odd {
                    *odd = false;
                } else if types.is_empty() {
                    return;
                } else {
                    types.remove(0);
                }
                first = false;
            }
            placed += 1.0;
            if placed > cap {
                break;
            }
        }
    }

    /// `__PlaceWaterLuxury` and `__PlaceWaterStrategic`.
    fn sea_roll(&mut self, resource: Name, pos: Pos, each: f64, weight: f64) -> bool {
        if !self.can_have(pos, resource) {
            return false;
        }
        let sides = (15.0 * each + 300.0) as usize;
        let score = self.rng.below(sides.max(1)) as f64
            / ((self.crowding(pos) + 1) as f64 * self.density.sea_adjacent);
        if score * weight < 85.0 + 5.0 * each {
            return false;
        }
        self.set_resource(pos, resource);
        true
    }

    /// `__GetStrategicResources`.
    fn land_strategics(&mut self) {
        let continents = self.continents();
        let mut types = self.types("strategic", false);
        let total: f64 = types
            .iter()
            .map(|resource| self.frequency(*resource, false))
            .sum();
        if total <= 0.0 {
            return;
        }
        for (index, plots) in continents.iter().enumerate() {
            types = self.shuffled(&types);
            // `Resource_Distribution`, which Gathering Storm levels: every
            // row is seven Average continents, so the first seven continents
            // weigh one and an eighth weighs nothing. The table stops at
            // eight continents. A world with more is one of CIVVIS's own
            // sizes, and takes the same even share on every continent.
            let weight = if continents.len() > 8 || index < 7 {
                self.density.land_weight
            } else {
                0.0
            };
            // `__ValidStrategicPlots`.
            let each = plots.len() as f64
                * (self.density.target / 100.0)
                * (self.density.strategic / 100.0);
            // `__PlaceStrategicResources`.
            for resource in types.clone() {
                let frequency = self.frequency(resource, false);
                let mut count = each * (frequency / total) * weight;
                let mut scored = Vec::new();
                for &pos in plots {
                    if self.can_have(pos, resource) {
                        let (score, crowding) = self.score(pos, 15.0);
                        if crowding <= 1 {
                            scored.push((score, pos));
                        }
                    }
                }
                if frequency > 1.0 && count < 1.0 {
                    count = 1.0;
                }
                self.place_best(scored, count, resource);
            }
        }
    }

    /// `__GetOtherResources` and `__GetWaterOtherResources`.
    fn bonus_resources(&mut self, sea: bool) {
        let types = self.shuffled(&self.types("bonus", sea));
        let total: f64 = types
            .iter()
            .map(|resource| self.frequency(*resource, sea))
            .sum();
        if total <= 0.0 {
            return;
        }
        // `iTotalValidPlots`: every plot that can hold one of them.
        let valid = self
            .by_rows
            .iter()
            .filter(|pos| types.iter().any(|resource| self.can_have(**pos, *resource)))
            .count() as f64;
        let mut each = self.density.target / 100.0
            * valid
            * (100.0 - self.density.strategic - self.density.luxury)
            / 100.0
            / total;
        if sea {
            each *= self.arguments.water_bonus;
        }
        // `__PlaceOtherResources` over `__ScorePlots`.
        for resource in types {
            let count = each * self.frequency(resource, sea);
            let mut scored = Vec::new();
            for index in 0..self.by_columns.len() {
                let pos = self.by_columns[index];
                if self.can_have(pos, resource) {
                    scored.push((self.score(pos, 1.1).0, pos));
                }
            }
            self.place_best(scored, count, resource);
        }
    }

    /// `__RemoveOtherDuplicateResources`.
    fn thin_bonus_resources(&mut self) {
        let bonus = [self.types("bonus", false), self.types("bonus", true)].concat();
        for index in 0..self.by_columns.len() {
            let pos = self.by_columns[index];
            let Some(resource) = self.wm.tiles[&pos].resource else {
                continue;
            };
            if !bonus.contains(&resource) {
                continue;
            }
            let same = self
                .wm
                .neighbors(pos)
                .into_iter()
                .filter(|neighbor| {
                    self.wm
                        .tiles
                        .get(neighbor)
                        .is_some_and(|tile| tile.resource == Some(resource))
                })
                .count();
            if same >= 2 {
                self.wm.tiles.get_mut(&pos).unwrap().resource = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
