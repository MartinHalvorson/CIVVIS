//! Ruleset loaded from the shared JSON data files (embedded at compile time).
use crate::shared_sort::SharedSort;
use serde::{Deserialize, Serialize};

use crate::name::Name;
use crate::name_set::NameSet;
use crate::rng::Rng;
use crate::specmap::SpecMap;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

mod abilities;
mod cpl;
mod future_technology;
mod parameters;
pub mod space_race;
pub use abilities::Abilities;
pub use cpl::{AdditionalBias, StartPlacement};
pub use parameters::{GreatWorkRate, GreatWorkRates, HappinessBand, Parameters};
mod world_congress;
pub use world_congress::{Resolution, ResolutionSide};

fn default_true() -> bool {
    true
}

fn default_one_limit() -> Option<usize> {
    Some(1)
}

/// Read-only tile surface required by [`Rules`] yield, passability, and
/// movement queries without depending on the world-map crate.
pub trait RuleTile {
    fn terrain(&self) -> Name;
    fn hills(&self) -> bool;
    fn feature(&self) -> Option<Name>;
    fn resource(&self) -> Option<Name>;
    fn improvement(&self) -> Option<Name>;
    fn assumed_traversable(&self) -> bool;
}

impl<T: RuleTile + ?Sized> RuleTile for &T {
    #[inline(always)]
    fn terrain(&self) -> Name {
        (**self).terrain()
    }

    #[inline(always)]
    fn hills(&self) -> bool {
        (**self).hills()
    }

    #[inline(always)]
    fn feature(&self) -> Option<Name> {
        (**self).feature()
    }

    #[inline(always)]
    fn resource(&self) -> Option<Name> {
        (**self).resource()
    }

    #[inline(always)]
    fn improvement(&self) -> Option<Name> {
        (**self).improvement()
    }

    #[inline(always)]
    fn assumed_traversable(&self) -> bool {
        (**self).assumed_traversable()
    }
}

impl<T: RuleTile + ?Sized> RuleTile for &mut T {
    #[inline(always)]
    fn terrain(&self) -> Name {
        (**self).terrain()
    }

    #[inline(always)]
    fn hills(&self) -> bool {
        (**self).hills()
    }

    #[inline(always)]
    fn feature(&self) -> Option<Name> {
        (**self).feature()
    }

    #[inline(always)]
    fn resource(&self) -> Option<Name> {
        (**self).resource()
    }

    #[inline(always)]
    fn improvement(&self) -> Option<Name> {
        (**self).improvement()
    }

    #[inline(always)]
    fn assumed_traversable(&self) -> bool {
        (**self).assumed_traversable()
    }
}

/// Whether Gathering Storm permits Volcanic Soil on this ground.
///
/// `Feature_ValidTerrains` names every Grassland, Plains, Desert, Tundra and
/// Snow flat/hills variant, but no Mountain or water terrain. CIVVIS stores
/// hills separately, so the five base terrain names are the complete rule.
#[inline]
pub fn volcanic_soil_valid_terrain(tile: &impl RuleTile) -> bool {
    matches!(
        tile.terrain().as_str(),
        "grassland" | "plains" | "desert" | "tundra" | "snow"
    )
}

/// The improvements whose Culture is Tourism too once Flight is known: the
/// `TOURISMSOURCE_CULTURE` rows of `Improvement_Tourism`. A Pasture or a
/// Plantation has Culture only from a pantheon or a leader. Gaul's Mines are
/// a row of 0 that a trait raises.
pub const CULTURE_DRAWS_AFTER_FLIGHT: [&str; 15] = [
    "alcazar",
    "batey",
    "chateau",
    "chemamull",
    "city_park",
    "conuco",
    "golf_course",
    "great_wall",
    "ice_hockey_rink",
    "moai",
    "pairidaeza",
    "pasture",
    "plantation",
    "sphinx",
    "ziggurat",
];

/// The rows of the same kind that name no `PrereqTech`.
pub const CULTURE_DRAWS_AT_ONCE: [&str; 2] = ["open_air_museum", "seastead"];

pub const ERA_NAMES: [&str; 9] = [
    "ancient",
    "classical",
    "medieval",
    "renaissance",
    "industrial",
    "modern",
    "atomic",
    "information",
    "future",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Yields {
    pub food: f64,
    pub production: f64,
    pub gold: f64,
    pub science: f64,
    pub culture: f64,
    pub faith: f64,
}

impl Yields {
    /// Multiply every yield by one factor.
    #[inline]
    pub fn scale(&mut self, factor: f64) {
        self.food *= factor;
        self.production *= factor;
        self.gold *= factor;
        self.science *= factor;
        self.culture *= factor;
        self.faith *= factor;
    }

    #[inline]
    pub fn add(&mut self, o: Yields) {
        self.food += o.food;
        self.production += o.production;
        self.gold += o.gold;
        self.science += o.science;
        self.culture += o.culture;
        self.faith += o.faith;
    }

    #[inline]
    pub fn total(&self) -> f64 {
        self.food + self.production + self.gold + self.science + self.culture + self.faith
    }

    /// Every yield times `factor`.
    #[inline]
    #[must_use]
    pub fn times(mut self, factor: f64) -> Self {
        self.scale(factor);
        self
    }

    /// Every yield without its fraction.
    #[inline]
    #[must_use]
    pub fn trunc(self) -> Self {
        Self {
            food: self.food.trunc(),
            production: self.production.trunc(),
            gold: self.gold.trunc(),
            science: self.science.trunc(),
            culture: self.culture.trunc(),
            faith: self.faith.trunc(),
        }
    }

    #[inline]
    pub fn add_scaled(&mut self, other: Yields, scale: f64) {
        self.food += other.food * scale;
        self.production += other.production * scale;
        self.gold += other.gold * scale;
        self.science += other.science * scale;
        self.culture += other.culture * scale;
        self.faith += other.faith * scale;
    }
}

fn dtrue() -> bool {
    true
}
fn done() -> f64 {
    1.0
}
fn dsight() -> i32 {
    2
}
fn done_i() -> i64 {
    1
}
fn done_usize() -> usize {
    1
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TerrainSpec {
    #[serde(default)]
    pub yields: Yields,
    /// Synthetic terrain used only when an external partial-map source has not
    /// disclosed what occupies a coordinate. It makes no land/water claim.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
    #[serde(default)]
    pub water: bool,
    #[serde(default = "dtrue")]
    pub passable: bool,
    #[serde(default = "done")]
    pub move_cost: f64,
    /// The shipped ``Terrains.DefenseModifier``, added to a defender's Combat
    /// Strength. Every Hills terrain ships 3 and everything else 0, so CIVVIS'
    /// hills flag carries it.
    #[serde(default)]
    pub defense: f64,
}

/// The exact multi-hex silhouette a Natural Wonder uses.
///
/// `Features.Tiles` only gives the area. Firaxis's default feature placement
/// uses compact triangles and diamonds, while `CustomPlacement` names the
/// exceptional straight Zhangye Danxia and Mount Roraima's triangle-and-tail.
/// Keeping that distinction in the rules prevents four-hex wonders from being
/// grown as arbitrary paths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WonderShape {
    #[default]
    Single,
    Adjacent,
    Triangle,
    /// A compact four-hex rhombus: two triangles sharing an edge.
    Diamond,
    /// Three hexes in one straight line (Zhangye Danxia).
    Straight,
    /// A three-hex line with a fourth hex beside its first edge.
    Roraima,
    /// Piopiotahi/Lysefjord's triangle with land behind and water in front.
    CoastalTriangle,
    /// `PLACEMENT_TORRES_DEL_PAINE` and `PLACEMENT_YOSEMITE`: a hex and the
    /// one due east of it, in no other heading. Eyjafjallajokull uses it too.
    EastWest,
    /// `PLACEMENT_PAITITI`: a triangle that always points north.
    PointingUp,
    /// `PLACEMENT_CLIFFS_DOVER`: a hex with two hexes of sea side by side, and
    /// the next one along that shore.
    Shore,
    /// `PLACEMENT_GIANTS_CAUSEWAY`: a flat hex and the first sea beside it.
    Causeway,
}

impl WonderShape {
    /// Whether `Features.CustomPlacement` names this layout. The script cuts
    /// a cliff along every shore of a wonder it lays out itself
    /// (`SetNaturalCliff`) and leaves the others' alone.
    pub fn is_custom(self) -> bool {
        match self {
            Self::Single | Self::Adjacent | Self::Triangle | Self::Diamond => false,
            Self::Straight
            | Self::Roraima
            | Self::CoastalTriangle
            | Self::EastWest
            | Self::PointingUp
            | Self::Shore
            | Self::Causeway => true,
        }
    }
}

/// Where on the map a Natural Wonder is allowed to appear.
///
/// This is the shipped placement rule, transcribed from the game database:
/// `Feature_ValidTerrains` for the ground it stands on, `Feature_AdjacentTerrains`
/// / `Feature_NotAdjacentTerrains` (plus the `Coast` and `NoCoast` columns) for
/// the ground around it, `Feature_AdjacentFeatures` / `Feature_NotNearFeatures`
/// for the vegetation, `Features.Tiles` for how many hexes it covers, and
/// `MinDistanceLand` / `MaxDistanceLand` for how far offshore a water wonder
/// sits. It is what decides whether a wonder is eligible to be *rolled* for a
/// given map at all, so it is the input to the generation odds rather than a
/// cosmetic hint.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FeaturePlacement {
    /// CIVVIS terrains the wonder can stand on.
    #[serde(default)]
    pub terrain: Vec<Name>,
    /// Base biomes allowed under `mountain`. Civ VI stores mountains as
    /// `TERRAIN_GRASS_MOUNTAIN`, `TERRAIN_DESERT_MOUNTAIN`, and so on, while
    /// CIVVIS renders them all as `mountain`; this retains the placement
    /// distinction. Empty means every mountain biome is valid.
    #[serde(default)]
    pub mountain_terrain: Vec<Name>,
    /// `Some(true)` for the hills-only wonders (the Cliffs of Dover),
    /// `Some(false)` for the flat-only ones (Crater Lake, Pantanal, Yosemite,
    /// the Dead Sea, Lake Retba, the Giant's Causeway), `None` when the shipped
    /// valid-terrain rows list both forms.
    #[serde(default)]
    pub hills: Option<bool>,
    /// `Features.Tiles`: the size of the wonder's footprint. Absent in the
    /// database means one hex.
    #[serde(default = "one_tile")]
    pub tiles: usize,
    /// The shipped default or `CustomPlacement` footprint for those tiles.
    #[serde(default)]
    pub shape: WonderShape,
    /// How many of those hexes are water rather than land. Only the Giant's
    /// Causeway, whose columns step off a headland into the sea, sets this.
    #[serde(default)]
    pub water_tiles: usize,
    /// At least one neighbour must be one of these terrains. Carries the
    /// `Coast` column for the shore wonders and `Feature_AdjacentTerrains` for
    /// the peaks, which must not be walled in by their own mountain range.
    #[serde(default)]
    pub adjacent_terrain: Vec<Name>,
    /// No neighbour may be one of these. Carries `NoCoast` as `coast`.
    #[serde(default)]
    pub not_adjacent_terrain: Vec<Name>,
    /// Exact terrain and height exclusions. A bare biome denotes flat
    /// ground, while suffixes identify hills and mountains.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_adjacent_types: Vec<Name>,
    /// A coast requirement independent of the adjacent terrain group.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_coast: bool,
    /// The source hex must touch at least one river edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_river: bool,
    /// At least one neighbour must carry one of these features (Yosemite wants
    /// Woods, Ik-Kil wants Rainforest).
    #[serde(default)]
    pub adjacent_feature: Vec<Name>,
    /// `Feature_NotNearFeatures`: none of these may lie near, and near is a
    /// distance that grows with the map. Every shipped row names Sea Ice,
    /// keeping the water wonders in warm seas.
    #[serde(default)]
    pub avoid_feature: Vec<Name>,
    /// `NoAdjacentFeatures`: no neighbour may carry *any* feature.
    #[serde(default)]
    pub no_adjacent_features: bool,
    /// `NoRiver`: the hex may not have a river on it.
    #[serde(default)]
    pub no_river: bool,
    /// `MinDistanceLand` / `MaxDistanceLand`: how many hexes of open water lie
    /// between this wonder and the nearest land. The Great Barrier Reef and Ha
    /// Long Bay hug the shore at 1, the Galapagos sit 2-3 hexes out.
    #[serde(default)]
    pub land_distance: Option<[i32; 2]>,
}

fn one_tile() -> usize {
    1
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FeatureSpec {
    #[serde(default)]
    pub yields: Yields,
    /// `Features.Appeal`: what standing beside this does to a tile. Most
    /// natural wonders are +2, but the Cliffs of Dover and Uluru are +4.
    #[serde(default)]
    pub appeal: f64,
    /// Natural wonders whose Civilopedia entry reads "to adjacent tiles"
    /// project these yields onto each neighbouring tile instead of their own.
    #[serde(default)]
    pub adjacent_yields: Yields,
    /// `Features.DoubleAdjacentTerrainYield`, Torres del Paine's alone: what
    /// the bare ground of a neighbouring tile pays, Hills included, is paid
    /// twice. However many of its tiles touch, it is twice and no more.
    #[serde(default)]
    pub doubles_adjacent_ground: bool,
    /// Movement added on top of the terrain cost, the game database's
    /// ``MovementChange`` column: Woods on Hills costs 1 + 1 + 1 = 3 MP.
    #[serde(default)]
    pub move_cost: f64,
    #[serde(default)]
    pub natural_wonder: bool,
    /// `Features.AddsFreshWater`: land beside this has fresh water. The Oasis
    /// and four Natural Wonders: Crater Lake, Ik-Kil, Pamukkale and the
    /// Fountain of Youth.
    #[serde(default)]
    pub fresh_water: bool,
    /// `Features.Lake`: the wonder is a lake, so its hexes are water. Crater
    /// Lake, the Dead Sea and Lake Retba; only the first waters a city.
    #[serde(default)]
    pub lake: bool,
    /// `Features_XP2.Volcano`: this feature is a volcanic cone that can go
    /// active and erupt. Gathering Storm ships the flag on four features, not
    /// one — the generic Volcano and the three volcanic Natural Wonders,
    /// Vesuvius, Kilimanjaro and Eyjafjallajokull. Reading only the generic
    /// cone left the three wonders permanently dormant, so no eruption ever
    /// came out of them and no Volcanic Soil was ever laid down around one.
    #[serde(default)]
    pub volcano: bool,
    /// Civilization VI refuses a district and a Wonder on this feature, and a
    /// Builder cannot remove it: the Oasis, the Reef, the Geothermal Fissure,
    /// and Woods and Rainforest that burn or have burnt. The rule was half-modelled —
    /// city founding knew it, district siting did not — so run
    /// civvis-20260811T230324Z asked the host for a Campus on one oasis tile
    /// 40 times and was refused every time.
    #[serde(default)]
    pub blocks_district: bool,
    /// `Features_XP2.ValidDistrictPlacement` (Gathering Storm sets
    /// `ValidWonderPlacement` on the same rows): a district or wonder is built
    /// over this feature and the feature stays under it, so a flood or an
    /// eruption still reaches what stands there. The three Floodplains and
    /// Volcanic Soil. Only a removable feature (Woods, Rainforest, Marsh) is
    /// cleared, as a City Center clears it (`Game::prepare_city_center`).
    #[serde(default)]
    pub stays_under_districts: bool,
    /// Present on every Natural Wonder and on nothing else: the ground the map
    /// generator is allowed to seat it on.
    #[serde(default)]
    pub placement: FeaturePlacement,
    /// How much this feature adds to the height of the terrain under it for
    /// line of sight, the game database's ``SightThroughModifier``: Woods and
    /// Rainforest 1 — burnt over as well as standing — Everest and Yosemite 2,
    /// and every other Natural Wonder 0.
    #[serde(default)]
    pub sight_through: i32,
    #[serde(default)]
    pub impassable: bool,
    /// The shipped ``Features.DefenseModifier``, added to a defender's Combat
    /// Strength: Woods, Rainforest and Reef 3, Floodplains and Marsh -2.
    #[serde(default)]
    pub defense: f64,
    /// The shipped Feature_Removes yields a Builder collects for clearing
    /// this feature (base values; the payout scales with the era).
    #[serde(default)]
    pub chop: BTreeMap<String, f64>,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Contextual `data/modifiers.json` bundles owned by this feature (e.g.
    /// Natural Wonder proximity unit abilities granted from `GameModifiers`).
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
}

impl FeatureSpec {
    /// What a tile beside this can expect of it, for judging land before its
    /// ground is read. Doubled ground is mostly 2 yields; the usual pair is
    /// one Food and one Production (Plains).
    pub fn expected_adjacent_yields(&self) -> Yields {
        if self.doubles_adjacent_ground {
            Yields {
                food: 1.0,
                production: 1.0,
                ..Yields::default()
            }
        } else {
            self.adjacent_yields
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ResourceSpec {
    pub class: String,
    /// The shipped `Resources.Frequency` land-placement weight. A zero means
    /// this resource does not participate in the ordinary land lottery; some
    /// resources are placed by a dedicated quota pass instead.
    #[serde(default)]
    pub frequency: u32,
    /// The shipped `Resources.SeaFrequency` water-placement weight. Firaxis
    /// keeps this separate from the land value: Fish (23) and Crabs (17) are
    /// intentionally much more common than Pearls and Whales (1 each).
    #[serde(default)]
    pub sea_frequency: u32,
    /// Strategic and archaeological resources remain hidden until this node.
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub yields: Yields,
    #[serde(default)]
    pub terrain: Vec<Name>,
    #[serde(default)]
    pub feature: Vec<Name>,
    /// Some(true) for hills-only spawns (Sheep), Some(false) for flat-only
    /// (Wheat, Rice, Maize, Bananas), None when either form works.
    #[serde(default)]
    pub hills: Option<bool>,
    /// Some resources have different lists of valid ground on hills
    /// and flats. An omitted list reuses terrain for both elevations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hill_terrain: Option<Vec<Name>>,
    /// The shipped Resource_Harvests row: only these bonus resources can be
    /// harvested by a Builder, for this yield, from this technology on.
    #[serde(default)]
    pub harvest: Option<HarvestSpec>,
    /// Empty for luxuries no tile improvement works (Toys, Jeans, Perfume,
    /// Cosmetics — manufactured, never map-placed).
    #[serde(default)]
    pub improvement: String,
    /// The city effect associated with an Industry on this Luxury. A
    /// Corporation applies it twice and every housed Product applies it once.
    /// Keeping the selector on the resource makes all 28 Product projects use
    /// one execution path instead of a hardcoded resource-name switch.
    #[serde(default)]
    pub industry_effects: ResourceIndustryEffects,
    /// Effect attached to each housed Product. Usually this is one Industry
    /// bundle, but it is kept explicit because shipped Product modifiers are
    /// their own rows (Coffee is the notable distinct value).
    #[serde(default)]
    pub product_effects: ResourceIndustryEffects,
    /// Flat Great Work yields of one housed Product. These are distinct from
    /// the percentage/production/growth effect above and both apply.
    #[serde(default)]
    pub product_yields: Yields,
    /// What the Moon holds of this resource, if the ruleset says it holds any.
    /// Absent everywhere in the stock data: the Moon is a milestone there and
    /// not a place with ore in it. The Modified Future Era is what fills this
    /// in, and a resource without it is simply not on the Moon.
    #[serde(default)]
    pub lunar: Option<LunarDeposit>,
}

/// How much of one resource the Moon spawns with, as the range a game rolls
/// from.
///
/// There is one Moon and one set of piles on it, shared by everybody: this is
/// rolled once at setup, not once per civilization, and it is drawn down by
/// whoever gets a mass driver over it first. Unlike almost everything else a
/// civilization spends, it does not scale with game speed — the ore is a
/// physical quantity of rock, and a Quick game is a shorter race for the same
/// Moon rather than a smaller one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LunarDeposit {
    pub min: f64,
    pub max: f64,
}

/// One Industry-sized economic effect for a Luxury resource. Civ VI doubles
/// this bundle for the Corporation improvement and attaches one bundle to
/// each Product housed in a Stock Exchange or Seaport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceIndustryEffects {
    pub city_yield_pct: Yields,
    pub growth_pct: f64,
    pub housing: f64,
    pub military_unit_production_pct: f64,
    pub civilian_unit_production_pct: f64,
    pub building_production_pct: f64,
}

impl ResourceIndustryEffects {
    #[inline]
    pub fn add_scaled(&mut self, other: Self, scale: f64) {
        self.city_yield_pct.add_scaled(other.city_yield_pct, scale);
        self.growth_pct += other.growth_pct * scale;
        self.housing += other.housing * scale;
        self.military_unit_production_pct += other.military_unit_production_pct * scale;
        self.civilian_unit_production_pct += other.civilian_unit_production_pct * scale;
        self.building_production_pct += other.building_production_pct * scale;
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct HarvestSpec {
    #[serde(rename = "yield")]
    pub yield_type: String,
    pub amount: f64,
    #[serde(default)]
    pub tech: Option<Name>,
}

/// Additional Standard-speed spoils from a pillage modifier. Non-healing
/// rewards scale with game speed and world era.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PillageReward {
    #[serde(rename = "yield")]
    pub yield_type: String,
    pub amount: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ImprovementSpec {
    #[serde(default)]
    pub tech: Option<Name>,
    /// `PlunderType` and `PlunderAmount`: which yield pillaging this pays and
    /// how much. Gold and heal pay 50, Science, Culture and Faith pay 25.
    #[serde(default)]
    pub plunder_type: Option<String>,
    #[serde(default)]
    pub plunder_amount: f64,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub yields: Yields,
    #[serde(default)]
    pub housing: f64,
    #[serde(default)]
    pub terrain: Vec<Name>,
    #[serde(default)]
    pub feature: Vec<Name>,
    /// Features the improvement may also sit on once a civic is unlocked --
    /// Gathering Storm opens the Lumber Mill to Rainforest at Mercantilism.
    /// The civic is held interned: `valid_improvements` asks it for every
    /// improvement on every such tile a Builder weighs, and interning text
    /// there took the global name registry's lock each time.
    #[serde(default)]
    pub feature_after_civic: BTreeMap<String, Name>,
    #[serde(default)]
    pub resources: Vec<Name>,
    #[serde(default)]
    pub resource_only: bool,
    #[serde(default)]
    pub requires_hills: bool,
    #[serde(default)]
    pub hills_or_resource: bool,
    /// The plot may be Hills, or qualify through a valid resource or feature.
    /// Gathering Storm's Mine permits its normal resource route and Volcanic
    /// Soil as independent alternatives.
    #[serde(default)]
    pub hills_or_resource_or_feature: bool,
    /// The plot must be Hills unless it qualifies through a valid feature.
    /// Ethiopia's Rock-Hewn Church uses this for its Volcanic Soil route.
    #[serde(default)]
    pub hills_or_feature: bool,
    #[serde(default)]
    pub requires_flat: bool,
    /// Those of `terrain` whose Hills are not in `Improvement_ValidTerrains`, for an
    /// improvement that may stand on the Hills of another.
    #[serde(default)]
    pub flat_terrain: Vec<Name>,
    /// Resource classes at least one adjacent plot must carry. Firaxis's
    /// `RequiresAdjacentBonusOrLuxury` uses both classes for the Mekewap.
    #[serde(default)]
    pub requires_adjacent_resource_classes: Vec<String>,
    /// Number of traversable land plots that must neighbour this improvement.
    /// Polders need three reclaimed-land neighbours; Portugal's Feitorias need
    /// one shore tile beside their water plot.
    #[serde(default)]
    pub requires_adjacent_passable_land: usize,
    /// Requires a neighbouring water tile that contains a resource. Indonesia's
    /// Kampung is the stock example.
    #[serde(default)]
    pub requires_adjacent_water_resource: bool,
    /// The improvement is placed in another civilization's territory rather
    /// than the builder owner's. This is deliberately a per-improvement rule:
    /// ordinary Builder work remains restricted to owned or suzerained land.
    #[serde(default)]
    pub requires_foreign_territory: bool,
    /// Foreign-territory placement additionally needs an Open Borders treaty.
    #[serde(default)]
    pub requires_open_borders: bool,
    /// Firaxis `CanBuildOutsideTerritory`: this improvement can also stand
    /// on neutral ground. Foreign owned land retains its existing rules.
    #[serde(default)]
    pub can_build_outside_territory: bool,
    /// Firaxis `BuildOnAdjacentPlot`: the unit stands beside the tile and
    /// never on it. The Ski Resort, the Mountain Tunnel and Qhapaq Ñan.
    #[serde(default)]
    pub build_on_adjacent_plot: bool,
    /// Features that may not occur on any adjacent tile. Rapa Nui's Moai
    /// cannot stand beside Woods or Rainforest.
    #[serde(default)]
    pub forbids_adjacent_features: Vec<Name>,
    /// Minimum live tile Appeal required before this improvement is offered.
    /// Mapuche Chemamulls require a Breathtaking (4+) plot.
    #[serde(default)]
    pub min_appeal: Option<i32>,
    /// Some unique leisure and culture improvements are limited to one copy
    /// in each city territory, rather than one globally or per empire.
    #[serde(default)]
    pub one_per_city: bool,
    /// Firaxis `SameAdjacentValid`; false for improvements such as Sphinxes,
    /// Ski Resorts, City Parks, and Rock-Hewn Churches.
    #[serde(default = "default_true")]
    pub same_adjacent_valid: bool,
    #[serde(default)]
    pub unique_to: Option<String>,
    #[serde(default)]
    pub replaces: Option<Name>,
    #[serde(default)]
    pub removes_feature: bool,
    #[serde(default)]
    pub water: bool,
    #[serde(default)]
    pub unbuildable: bool,
    #[serde(default = "default_true")]
    pub builder_buildable: bool,
    /// False for what "cannot be pillaged": a Ski Resort and the mountain
    /// portals. A Fort can be, though it pays no plunder.
    #[serde(default = "default_true")]
    pub unit_pillageable: bool,
    /// Shipped `Improvements_XP2.DisasterResistant`: a disaster may pillage
    /// it and never destroys it.
    #[serde(default)]
    pub disaster_resistant: bool,
    /// Ability-keyed extra spoils, currently Harald's improvement bonuses.
    #[serde(default)]
    pub bonus_pillage: BTreeMap<String, PillageReward>,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Contextual `data/modifiers.json` bundles owned by this feature (e.g.
    /// Natural Wonder proximity unit abilities granted from `GameModifiers`).
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
}

impl ImprovementSpec {
    /// Whether a game can have this improvement. Traps, barricades and the
    /// like belong to scenarios and modes no game here is played in, and a
    /// Rock Band plays and leaves nothing on the tile, so its row is unused.
    pub fn is_in_play(&self, id: &str) -> bool {
        id != "rock_concert" && !self.effects.contains_key("scenario_only")
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UnitSpec {
    pub class: String,
    pub cost: f64,
    /// Gold paid every turn; formations apply their Civ VI 150%/200% factor.
    #[serde(default)]
    pub maintenance: f64,
    pub moves: f64,
    /// False for units which only enter play through a special effect.
    #[serde(default = "default_true")]
    pub buildable: bool,
    /// False only for units which can never exist as a Corps/Fleet or
    /// Army/Armada, including the Giant Death Robot.
    #[serde(default = "default_true")]
    pub can_formations: bool,
    /// Shipped `Units_XP2.MajorCivOnly`: no city-state builds or buys it.
    #[serde(default)]
    pub major_civ_only: bool,
    /// Whether two copies may be combined in the field. Aircraft Carriers are
    /// the Civ VI exception: formations can be trained or purchased directly,
    /// but existing carriers cannot merge.
    #[serde(default = "default_true")]
    pub can_combine: bool,
    #[serde(default = "default_true")]
    pub earns_xp: bool,
    /// Theocracy and the Grand Master's Chapel enable Faith purchase by unit
    /// class, and the Giant Death Robot is its own class outside that list.
    #[serde(default = "default_true")]
    pub faith_purchasable: bool,
    /// Extra Movement when the unit begins its turn on clear terrain -- flat,
    /// with no Woods, Rainforest or Hills. The Chariot line carries it.
    #[serde(default)]
    pub clear_terrain_start_movement: f64,
    /// Pay the ordinary one-point terrain cost even on rough ground.
    #[serde(default)]
    pub ignores_terrain_movement_cost: bool,
    /// Do not add the unbridged river crossing surcharge.
    #[serde(default)]
    pub ignores_river_movement_cost: bool,
    #[serde(default)]
    pub strength: f64,
    #[serde(default)]
    pub ranged_strength: f64, // 0 = no ranged attack
    #[serde(default)]
    pub bombard_strength: f64, // 0 = no anti-district bombard attack
    /// Automatic defense against hostile air missions. This is distinct from
    /// an ordinary ranged attack: anti-air support units cannot attack ground
    /// targets, while several late naval units expose both capabilities.
    #[serde(default)]
    pub anti_air_strength: f64,
    #[serde(default)]
    pub anti_air_range: i32,
    /// Explicit overrides for hybrid and interception-only units. Most units
    /// infer these capabilities from their strength profile; the Giant Death
    /// Robot can use both ordinary attacks.
    #[serde(default)]
    pub can_melee: Option<bool>,
    #[serde(default)]
    pub can_ranged: Option<bool>,
    #[serde(default)]
    pub range: i32,
    #[serde(default)]
    pub charges: i32,
    #[serde(default = "dsight")]
    pub sight: i32,
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub requires_resource: Option<Name>,
    /// Strategic material paid once when construction or purchase starts.
    #[serde(default)]
    pub resource_cost: f64,
    /// Strategic fuel consumed at the beginning of every owner turn.
    #[serde(default)]
    pub resource_maintenance: f64,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub unique_to: Option<String>, // civ that alone may build this unit
    #[serde(default)]
    pub replaces: Option<Name>, // base unit this unique replaces
    #[serde(default)]
    pub promotion_class: String,
    #[serde(default)]
    pub zone_of_control: bool,
    #[serde(default)]
    pub cavalry: bool, // light, heavy, and ranged cavalry ignore enemy ZOC
    #[serde(default)]
    pub siege: bool, // full damage vs city walls
    /// `CLASS_FIELD_SETUP`: sets up before it fires, as siege units do.
    #[serde(default)]
    pub field_setup: bool,
    #[serde(default)]
    pub religious_strength: f64,
    /// Base pressure from one Spread Religion charge.
    #[serde(default)]
    pub religious_spread: f64,
    /// A building the city must have for training or purchase.
    #[serde(default)]
    pub requires_building: Option<Name>,
    /// Also require one of these building families when the list is nonempty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_any_buildings: Vec<Name>,
    #[serde(default)]
    pub requires_district: Option<Name>,
    /// Improvements this specialist can construct (builders use the whole
    /// ordinary improvement catalog; engineers/archaeologists are explicit).
    #[serde(default)]
    pub builds: Vec<Name>,
    /// The unit this one becomes when upgraded for Gold, from the shipped
    /// `UnitUpgrades` table. A civilization's unique replacement stands in for
    /// the base unit whenever it owns one.
    #[serde(default, alias = "upgrades_to")]
    pub upgrade_to: Option<Name>,
    /// The shipped `MandatoryObsoleteTech`. Once its owner researches this,
    /// the unit can no longer be trained or purchased; existing copies live on
    /// until they are upgraded.
    #[serde(default)]
    pub obsolete_tech: Option<Name>,
    /// The shipped `ObsoleteCivic`, the same for a civic. Civil Engineering
    /// takes the Battering Ram and the Siege Tower off the menu.
    #[serde(default)]
    pub obsolete_civic: Option<Name>,
    /// Data-driven auras and special unit rules. Support units currently use
    /// `adjacent_siege_range`, `adjacent_siege_bombard`, `adjacent_heal`, and
    /// `adjacent_movement`; unknown entries remain forward-compatible.
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    /// `Units.WMDCapable`: this unit can carry a nuclear or thermonuclear
    /// device to its target. The shipped rows are the Bomber, the Jet Bomber
    /// and the Nuclear Submarine (`Base/Assets/Gameplay/Data/Units.xml`).
    #[serde(default)]
    pub wmd_capable: bool,
    /// `Units.CostProgressionParam1` when `CostProgressionModel` is
    /// `COST_PROGRESSION_PREVIOUS_COPIES`: flat Standard-speed Production step
    /// added per prior copy trained or purchased by the player.
    #[serde(default)]
    pub cost_per_copy: f64,
    /// `Units.CostProgressionParam1` when `CostProgressionModel` is
    /// `COST_PROGRESSION_GAME_PROGRESS`: maximum percentage of base cost at
    /// 100% leading-tree progress (400 for Trader and Lahore Nihang).
    #[serde(default)]
    pub cost_progression_max_pct: f64,
}

impl UnitSpec {
    #[inline]
    pub fn ranged_attack_strength(&self) -> f64 {
        self.ranged_strength.max(self.bombard_strength)
    }

    /// `ABILITY_NO_MOVE_AND_SHOOT` (`CLASS_SIEGE_SETUP`, `CLASS_FIELD_SETUP`):
    /// a turn it moved is a turn it cannot fire, unless something lifts it
    /// (`Game::siege_may_attack_after_moving`).
    #[inline]
    pub fn sets_up(&self) -> bool {
        self.siege || self.field_setup
    }

    /// Whether the strongest of these its owner ever had sets what all its
    /// cities defend and strike with. Aircraft and the Giant Death Robot do
    /// not, though a robot still garrisons the city it stands in
    /// (`docs/FIDELITY.md`, "Units that arm no city").
    #[inline]
    pub fn arms_cities(&self) -> bool {
        self.class == "military"
            && self.domain.as_deref() != Some("air")
            && self.promotion_class != "giant_death_robot"
    }

    #[inline]
    pub fn has_ranged_attack(&self) -> bool {
        self.can_ranged
            .unwrap_or_else(|| self.ranged_attack_strength() > 0.0)
    }

    #[inline]
    pub fn is_melee_capable(&self) -> bool {
        self.can_melee.unwrap_or_else(|| {
            self.class == "military"
                && self.domain.as_deref() != Some("air")
                && !self.has_ranged_attack()
        })
    }

    /// A land unit that can fight and is not a scout.
    #[inline]
    pub fn is_land_soldier(&self) -> bool {
        self.class == "military"
            && self.domain.as_deref().is_none_or(|domain| domain == "land")
            && self.promotion_class != "recon"
            && (self.is_melee_capable() || self.has_ranged_attack())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DistrictSpec {
    pub cost: f64,
    /// `PlunderType` and `PlunderAmount`: which yield pillaging this pays and
    /// how much. Gold and heal pay 50, Science, Culture and Faith pay 25.
    #[serde(default)]
    pub plunder_type: Option<String>,
    #[serde(default)]
    pub plunder_amount: f64,
    #[serde(default)]
    pub maintenance: f64,
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub yields: Yields,
    /// Yield of one citizen assigned as a specialist in this district.
    #[serde(default)]
    pub citizen_yields: Yields,
    #[serde(default)]
    pub adjacency: BTreeMap<String, Yields>,
    /// The districts that `adjacency` names do not include their replacements:
    /// a Hansa gains nothing special from a Suguba or a Bath.
    #[serde(default)]
    pub adjacency_to_originals: bool,
    /// Great Person points produced by the completed district itself.
    /// Buildings contribute their own points separately.
    #[serde(default)]
    pub great_person_points: BTreeMap<String, f64>,
    #[serde(default)]
    pub water: bool,
    #[serde(default)]
    pub defense: f64,
    #[serde(default)]
    pub amenity: f64,
    #[serde(default)]
    pub housing: f64,
    /// Specialty districts consume the 1/4/7/... population capacity.
    #[serde(default = "default_true")]
    pub specialty: bool,
    #[serde(default = "default_true")]
    pub buildable: bool,
    /// `null` means that a city may construct multiple copies (for example
    /// Neighborhoods, Canals and eligible Dams); omitted entries default to the
    /// normal one-per-city rule.
    #[serde(default = "default_one_limit")]
    pub max_per_city: Option<usize>,
    /// `null` means no empire-wide cap. Government Plaza and Diplomatic
    /// Quarter use one; ordinary districts omit it.
    #[serde(default)]
    pub max_per_empire: Option<usize>,
    #[serde(default)]
    pub unique_to: Option<String>,
    #[serde(default)]
    pub replaces: Option<Name>,
    /// IDs of district families that cannot coexist in the same city (for
    /// example Entertainment Complex and Water Park).
    #[serde(default)]
    pub excludes: Vec<Name>,
    /// Placement rule interpreted by `Game::district_sites`.
    #[serde(default)]
    pub placement: String,
    #[serde(default)]
    pub trade_route_capacity: i32,
    #[serde(default)]
    pub air_slots: i32,
    #[serde(default)]
    pub appeal: f64,
    #[serde(default)]
    pub loyalty: f64,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Contextual `data/modifiers.json` bundles owned by this feature (e.g.
    /// Natural Wonder proximity unit abilities granted from `GameModifiers`).
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
}

impl DistrictSpec {
    /// The districts Vietnam must place on Woods, Rainforest or Marsh. The
    /// shipped text of Nine Dragon River Delta says "all land specialty
    /// districts", so a Harbor or a Water Park goes on the open coast.
    #[inline]
    pub fn is_land_specialty(&self) -> bool {
        self.specialty && !self.water
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BuildingSpec {
    pub cost: f64,
    #[serde(default = "default_true")]
    pub buildable: bool,
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub district: Option<Name>,
    #[serde(default)]
    pub yields: Yields,
    #[serde(default)]
    pub housing: f64,
    #[serde(default)]
    pub amenity: f64,
    #[serde(default)]
    pub unique_to: Option<String>,
    #[serde(default)]
    pub replaces: Option<Name>,
    /// Buildings that must already exist in this city.
    #[serde(default)]
    pub requires: Vec<Name>,
    /// At least one member of this list must exist. Replacement-family
    /// matching applies, so a unique replacement satisfies a base entry.
    #[serde(default)]
    pub requires_any: Vec<Name>,
    /// Mutually exclusive buildings in the same tier or Government Plaza
    /// choice.
    #[serde(default)]
    pub excludes: Vec<Name>,
    /// The government tier its owner must have reached, 0 for none
    /// (`Buildings.GovernmentTierRequirement`: the Government Plaza's
    /// buildings are Tier1, Tier2 and Tier3).
    #[serde(default)]
    pub government_tier: u8,
    #[serde(default)]
    pub power: f64,
    #[serde(default)]
    pub maintenance: f64,
    #[serde(default)]
    pub outer_defense: i32,
    #[serde(default)]
    pub citizen_slots: i32,
    #[serde(default)]
    pub great_work_slots: BTreeMap<String, i32>,
    #[serde(default)]
    pub great_person_points: BTreeMap<String, f64>,
    #[serde(default)]
    pub regional_range: i32,
    #[serde(default)]
    pub regional_group: String,
    #[serde(default)]
    pub trade_route_capacity: i32,
    /// Free-form numeric rule primitives used by named effects that are not
    /// plain yields (production modifiers, combat strength, tourism, etc.).
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    /// Worship buildings are unlocked by this religion belief. Civilization VI
    /// sells them for Faith and builds them with Production alike: no shipped
    /// worship building sets `MustPurchase`, and the host's production menu
    /// offers the Mosque at its 190 Production. Faith-only worship buildings
    /// were the Civilization V rule.
    #[serde(default)]
    pub worship_belief: Option<Name>,
}

impl BuildingSpec {
    /// Whether the building adds to its city's outer defences: the three tiers of
    /// walls, and Georgia's Tsikhe in place of the last.
    pub fn is_wall(&self) -> bool {
        self.outer_defense > 0
    }

    /// The group of `building`, whose row this is, among the buildings that pay
    /// every city in their range. A city is paid by the best of each group.
    pub fn regional_group_of(&self, building: Name) -> &str {
        if self.regional_group.is_empty() {
            self.replaces.unwrap_or(building).as_str()
        } else {
            &self.regional_group
        }
    }

    /// `Buildings_XP2.Pillage="false"`: neither a natural disaster nor the
    /// capture of its city pillages this building.
    pub fn not_pillaged(&self) -> bool {
        self.effects.get("not_pillaged").is_some_and(|on| *on > 0.0)
    }
}

/// A world wonder occupies a map tile, unlike an ordinary district building.
/// Placement fields deliberately mirror the predicates used by stock Civ VI
/// so requirements remain data-driven and testable.
#[derive(Clone, Serialize, Deserialize)]
pub struct WonderSpec {
    pub cost: f64,
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub yields: Yields,
    #[serde(default)]
    pub housing: f64,
    #[serde(default)]
    pub amenity: f64,
    /// Radius in which the wonder's listed yields and Amenities affect city
    /// centers. Zero means that the values belong only to the constructing
    /// city; Colosseum and other regional wonders set an explicit range.
    #[serde(default)]
    pub regional_range: i32,
    /// Loyalty per turn granted to every city inside `regional_range`.
    #[serde(default)]
    pub regional_loyalty: f64,
    #[serde(default)]
    pub great_work_slots: BTreeMap<String, i32>,
    #[serde(default)]
    pub great_person_points: BTreeMap<String, f64>,
    #[serde(default)]
    pub requires_buildings: Vec<Name>,
    #[serde(default)]
    pub requires_any_buildings: Vec<Name>,
    #[serde(default)]
    pub adjacent_district: Option<Name>,
    #[serde(default)]
    pub adjacent_resource: Option<Name>,
    #[serde(default)]
    pub adjacent_improvement: Option<Name>,
    #[serde(default)]
    pub terrain: Vec<Name>,
    #[serde(default)]
    pub feature: Vec<Name>,
    #[serde(default)]
    pub hills: Option<bool>,
    #[serde(default)]
    pub water: bool,
    #[serde(default)]
    pub coast: bool,
    #[serde(default)]
    pub river: bool,
    #[serde(default)]
    pub adjacent_mountain: bool,
    #[serde(default)]
    pub founded_religion: bool,
    #[serde(default)]
    pub placement: String,
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    /// Named modifier bundles whose collection or requirements cannot be
    /// flattened statically (e.g. Mont St. Michel's `player_units` Martyr
    /// promotion grant). Evaluated dynamically against [`ModifierContext`].
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
}

/// A named entry in the global Great Person market. Effects deliberately use
/// the same primitive keys as the rest of the ruleset so mods can add people
/// without engine-side ID checks.
#[derive(Clone, Serialize, Deserialize)]
pub struct GreatPersonSpec {
    pub name: String,
    pub kind: String,
    pub era: usize,
    pub cost: f64,
    #[serde(default = "done_usize")]
    pub charges: usize,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Restricts `tech_boosts` when the action names an era or technology.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boost_targets: Option<Box<GreatPersonBoostTargets>>,
    #[serde(default)]
    pub gifts: Option<Box<GreatPersonGifts>>,
    /// A Great General's or Admiral's place, when not every tile will do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retires: Option<Box<RetirePlace>>,
}

/// Where a Great General or Admiral has to stand to retire, by the shipped
/// `ActionRequires*` columns. A place of [`GreatPersonErrand`] is not here.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RetirePlace {
    /// `MilitaryUnitDomain`, "land" or "sea": with a unit of the owner's.
    pub with: Option<String>,
    /// `UnitCanGainExperience`: one that has a promotion to earn.
    pub promotable: bool,
    /// `UnitMilitaryFormation` STANDARD: one that is no Corps, Fleet, Army or
    /// Armada.
    pub single: bool,
    /// `NoMilitaryUnit`: the unit they bring stands there.
    pub alone: bool,
    /// `CompletedDistrictType`.
    pub district: Option<Name>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GreatPersonBoostTargets {
    /// Named technologies each occupy one slot, even if already learned.
    #[serde(default)]
    pub technologies: Vec<Name>,
    #[serde(default)]
    pub grant_if_boosted: bool,
    /// Inclusive window for the random Eurekas and Inspirations only.
    #[serde(default)]
    pub eras: Option<[usize; 2]>,
    #[serde(default)]
    pub inspirations: usize,
}

/// Where a retired commander's free unit is mustered when the modifier
/// names a city instead of using the commander's tile.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GreatPersonUnitSite {
    Capital,
    NearestCity,
}

/// What a Great Person hands over that an amount alone cannot name.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GreatPersonGifts {
    /// `ActionRequiresCompletedDistrictType`, when it is not the City Center.
    pub district: Option<Name>,
    /// A unit, in the owner's own version of it.
    pub unit: Option<Name>,
    /// The newest unit of a promotion class the owner can train.
    pub unit_class: Option<String>,
    /// Without a named site a commander gives the unit where they retire.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_site: Option<GreatPersonUnitSite>,
    /// Whether that unit has its first promotion earned.
    pub unit_promoted: bool,
    /// Movement that unit has beyond others of its kind.
    pub unit_movement: f64,
    /// Building families one city gets, where it lacks them.
    pub buildings: Vec<Name>,
    /// What stays for good with the city, or the district, they retire in.
    pub keeps: CityKeepsakes,
    /// The same for every city the empire has when they retire. A city it gets
    /// later has none of it: these modifiers have `RunOnce` set.
    pub every_city: CityKeepsakes,
    /// Where they must stand to act, when their owner may have no such place.
    pub errand: Option<GreatPersonErrand>,
}

/// A place a Great Person acts in that an empire may lack for a long time.
/// They are recruited all the same, and wait until it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GreatPersonErrand {
    /// The owner's own `district`, which keeps the gift.
    OwnDistrict,
    /// `ActionRequiresAdjacentBarbarianUnit`: those Barbarians change sides.
    AdjacentBarbarians,
    /// `ActionRequiresEnemyTerritory`: a `unit` on each open district there.
    EnemyDistricts,
    /// `ActionRequiresCityStateTerritory`: its Suzerain, and no Envoys left of
    /// anybody else's.
    BecomeSuzerain,
    /// `ActionRequiresSuzerainTerritory`: the city-state joins the empire.
    AbsorbCityState,
}

/// What Great People who retired in one city left there for good.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CityKeepsakes {
    pub housing: i16,
    pub amenities: i16,
    /// Loyalty a turn.
    pub loyalty: i16,
    /// Appeal of every tile the city owns.
    pub appeal: i16,
    /// Gold on Breathtaking plots worked by this city.
    #[serde(skip_serializing_if = "is_zero")]
    pub breathtaking_gold: i16,
    /// Specialty districts beyond what the population allows.
    pub district_slots: i16,
    /// Production each regional building of its Industrial Zone also provides.
    pub industry_production: i16,
    /// How many tiles farther those buildings reach.
    pub industry_reach: i16,
    /// Amenities each regional building of its Entertainment Complex also
    /// provides, and how many tiles farther those reach.
    pub entertainment_amenities: i16,
    pub entertainment_reach: i16,
    /// Copies of a luxury no map holds, which a Great Merchant left here.
    pub jeans: i16,
    pub perfume: i16,
    pub cosmetics: i16,
    pub toys: i16,
    /// Great Works of any kind its Bank also holds.
    pub bank_works: i16,
    /// What Colaeus and Magellan sent to this Capital: a copy of the luxury
    /// they retired on.
    #[serde(skip_serializing_if = "no_luxuries")]
    pub sent_home: [Option<Name>; 2],
    /// Its Holy Site's Faith adjacency is paid in Science too.
    pub holy_site_science: i16,
    /// Aircraft its Aerodrome bases beyond the usual.
    pub air_slots: i16,
    /// Its districts pay their adjacency in Tourism too.
    pub adjacency_tourism: i16,
    /// Percent more of five yields while it is happy, twice that in ecstasy.
    pub happiness_yield_pct: i16,
    /// Percent more Production toward military units.
    pub military_unit_production_pct: i16,
    /// What its owner's Great People had already given every building of a
    /// kind when this city came to them from somebody else. It never gets it.
    #[serde(skip_serializing_if = "GreatPersonBuildingYields::is_none")]
    pub missed: GreatPersonBuildingYields,
    /// Admirals Ahiram has recruited while this was one of his cities.
    #[serde(skip_serializing_if = "is_zero")]
    pub royal_tomb_science: i16,
    /// The game asks whether a city is on the coast once, when it hands a bonus
    /// out. 1 where the rising sea reached the City Center later than that: its
    /// owner had it while no sea was beside it, or while no lake was either, or
    /// its Lighthouse stood first. The same for ships, which a City Center launches only
    /// where they could lie from the first; the Ice that melts later opens none either.
    #[serde(skip_serializing_if = "is_zero")]
    pub sea_came_late: i16,
    #[serde(skip_serializing_if = "is_zero")]
    pub water_came_late: i16,
    #[serde(skip_serializing_if = "is_zero")]
    pub lighthouse_came_first: i16,
    #[serde(skip_serializing_if = "is_zero")]
    pub port_came_late: i16,
    /// How often its Electronics Factory was pillaged while Electricity had it
    /// pay Culture. Each time the game leaves that Culture with the city and
    /// adds it once more when the factory is repaired.
    #[serde(skip_serializing_if = "is_zero")]
    pub electronics_left: i16,
    /// The religion most of its people followed when it came to its owner from
    /// somebody else, and how many of them did. The religion's beliefs do nothing here
    /// until either is different.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came_following: Option<(Name, i16)>,
    /// 1 where its Holy Site was finished while they waited.
    #[serde(skip_serializing_if = "is_zero")]
    pub holy_site_came_later: i16,
    /// Percent of a building's own yield that Rationalism, Free Market, Grand Opera and
    /// Simultaneum, in this order, gave this city for a district's adjacency on the day it
    /// came to its owner. The game forgets it at once, and still takes it away again with
    /// the card.
    #[serde(skip_serializing_if = "no_cards")]
    pub cards_forgotten: [i16; 4],
}

fn no_cards(forgotten: &[i16; 4]) -> bool {
    *forgotten == [0; 4]
}

fn is_zero(count: &i16) -> bool {
    *count == 0
}

/// What Great People give every building of a kind in an empire: Hypatia 1
/// Science to a Library, Newton 2 to a University, Einstein 4 to a Research
/// Lab, Leonardo 3 Culture to a Workshop, Watt 2 Production to a Factory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GreatPersonBuildingYields {
    pub library_science: i16,
    pub university_science: i16,
    pub research_lab_science: i16,
    pub workshop_culture: i16,
    pub factory_production: i16,
}

impl GreatPersonBuildingYields {
    #[inline]
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

fn no_luxuries(sent_home: &[Option<Name>; 2]) -> bool {
    sent_home.iter().all(Option::is_none)
}

impl CityKeepsakes {
    fn fields(&self) -> [i16; 34] {
        let [science, gold, culture, faith] = self.cards_forgotten;
        [
            self.housing,
            self.amenities,
            self.loyalty,
            self.appeal,
            self.district_slots,
            self.industry_production,
            self.industry_reach,
            self.entertainment_amenities,
            self.entertainment_reach,
            self.jeans,
            self.perfume,
            self.cosmetics,
            self.toys,
            self.holy_site_science,
            self.air_slots,
            self.adjacency_tourism,
            self.happiness_yield_pct,
            self.military_unit_production_pct,
            self.bank_works,
            self.missed.library_science,
            self.missed.university_science,
            self.missed.research_lab_science,
            self.missed.workshop_culture,
            self.missed.factory_production,
            self.royal_tomb_science,
            self.sea_came_late,
            self.water_came_late,
            self.lighthouse_came_first,
            self.port_came_late,
            self.electronics_left,
            science,
            gold,
            culture,
            faith,
        ]
    }

    /// Whether [`Self::luxuries`] can have any: for a caller that asks city by
    /// city, since hardly any city keeps one.
    #[inline]
    pub fn may_keep_luxuries(&self) -> bool {
        (self.jeans | self.perfume | self.cosmetics | self.toys) != 0 || self.sent_home != [None; 2]
    }

    /// The luxuries kept here, with the copies of each.
    pub fn luxuries(&self) -> impl Iterator<Item = (Name, i32)> {
        [
            (crate::name!("jeans"), self.jeans),
            (crate::name!("perfume"), self.perfume),
            (crate::name!("cosmetics"), self.cosmetics),
            (crate::name!("toys"), self.toys),
        ]
        .into_iter()
        .filter(|(_, copies)| *copies > 0)
        .map(|(luxury, copies)| (luxury, i32::from(copies)))
        .chain(
            self.sent_home
                .into_iter()
                .flatten()
                .map(|luxury| (luxury, 1)),
        )
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `missed` and the late coast are a city's own past, and no Great Person's
    /// gift.
    #[inline]
    pub fn add(&mut self, other: &Self) {
        self.housing += other.housing;
        self.amenities += other.amenities;
        self.loyalty += other.loyalty;
        self.appeal += other.appeal;
        self.breathtaking_gold += other.breathtaking_gold;
        self.district_slots += other.district_slots;
        self.industry_production += other.industry_production;
        self.industry_reach += other.industry_reach;
        self.entertainment_amenities += other.entertainment_amenities;
        self.entertainment_reach += other.entertainment_reach;
        self.jeans += other.jeans;
        self.perfume += other.perfume;
        self.cosmetics += other.cosmetics;
        self.toys += other.toys;
        for luxury in other.sent_home.into_iter().flatten() {
            self.send_home(luxury);
        }
        self.holy_site_science += other.holy_site_science;
        self.air_slots += other.air_slots;
        self.adjacency_tourism += other.adjacency_tourism;
        self.happiness_yield_pct += other.happiness_yield_pct;
        self.military_unit_production_pct += other.military_unit_production_pct;
        self.bank_works += other.bank_works;
    }

    /// One more luxury somebody retired on. There are two such people.
    pub fn send_home(&mut self, luxury: Name) {
        if let Some(free) = self.sent_home.iter_mut().find(|kept| kept.is_none()) {
            *free = Some(luxury);
        }
    }

    /// For the keys of kept answers: 0 for a city nobody retired in.
    #[inline]
    pub fn stamp(&self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        let sent_home = self
            .sent_home
            .iter()
            .map(|kept| kept.map_or(0, |luxury| 1 + u64::from(luxury.id())));
        let waiting = self.came_following.map_or(0, |(religion, followers)| {
            (1 + u64::from(religion.id())) << 16 | u64::from(followers as u16)
        });
        (self.fields().iter())
            .map(|&field| u64::from(field as u16))
            .chain(sent_home)
            .chain([waiting])
            .chain((self.breathtaking_gold != 0).then_some(self.breathtaking_gold as u64))
            .fold(1, |stamp: u64, field| {
                stamp
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .rotate_left(17)
                    .wrapping_add(field)
            })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GovernorPromotionSpec {
    pub tier: i32,
    #[serde(default)]
    pub requires: Vec<Name>,
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GovernorSpec {
    pub name: String,
    pub title: String,
    /// The civilization whose leader's trait brings this Governor; `None` for
    /// one that every player may appoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_to: Option<String>,
    pub establish_turns: u32,
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    #[serde(default)]
    pub promotions: BTreeMap<String, GovernorPromotionSpec>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ProjectSpec {
    pub cost: f64,
    /// `Project_ResourceCosts.ResourceType` and `StartProductionCost`: the
    /// strategic resource, in Standard-speed units, that starting the project
    /// takes from the stockpile.
    #[serde(default)]
    pub requires_resource: Option<Name>,
    #[serde(default)]
    pub resource_cost: f64,
    /// COST_PROGRESSION_GAME_PROGRESS maximum cost as a percentage of the
    /// base cost (1500 means the project grows linearly from 1x to 15x).
    #[serde(default)]
    pub cost_progression_max_pct: f64,
    #[serde(default)]
    pub tech: Option<Name>,
    #[serde(default)]
    pub civic: Option<Name>,
    #[serde(default)]
    pub district: Option<Name>,
    /// The leader whose trait opens the project (`UnlocksFromEffect`), as the
    /// game names them: "LEADER_YONGLE". Nobody else is offered it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    #[serde(default)]
    pub alternate_districts: Vec<Name>,
    #[serde(default)]
    pub requires: Vec<Name>,
    #[serde(default)]
    pub requires_buildings: Vec<String>,
    /// Building families this project consumes on completion. Firaxis uses
    /// this for Climate Accords: every decommissioning project spends the
    /// matching power plant rather than becoming an infinite score source.
    #[serde(default)]
    pub consumes_buildings: Vec<String>,
    /// A host-tracked competition that must currently be active before this
    /// project is legal. These projects use Firaxis's `UnlocksFromEffect`
    /// rather than a normal tech or civic gate, so they must never appear in a
    /// native CIVVIS production menu.
    #[serde(default)]
    pub host_competition: Option<String>,
    /// Additional host competitions that can grant this same project. Firaxis
    /// uses one Send Aid project for both ordinary and military Aid Requests.
    #[serde(default)]
    pub host_competitions: Vec<String>,
    /// Competition points the host awards when this project completes.  Kept
    /// in the rules row beside the exact project cost, rather than in an AI
    /// name switch, so another host-unlocked competition can use the same
    /// legal-production and valuation path.
    #[serde(default)]
    pub competition_score: f64,
    /// Gold the player who asked for the aid receives when this project completes. The
    /// sender pays none of it.
    #[serde(default)]
    pub gold_to_the_target: f64,
    #[serde(default)]
    pub repeatable: bool,
    /// Per-turn yield conversion percentages while this project is active.
    #[serde(default)]
    pub ongoing_yields: BTreeMap<String, f64>,
    /// Base completion points. Stock district projects scale these from 1x
    /// to 8x with the same whole-percent game-progress model as their cost.
    #[serde(default)]
    pub completion_gpp: BTreeMap<String, f64>,
    #[serde(default)]
    pub full_power_while_active: bool,
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Contextual `data/modifiers.json` bundles owned by this feature (e.g.
    /// Natural Wonder proximity unit abilities granted from `GameModifiers`).
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
}

impl ProjectSpec {
    /// Every authoritative host competition that can make this project legal.
    /// `host_competition` remains the compact, backwards-compatible form for
    /// the common one-host case.
    pub fn host_competition_kinds(&self) -> impl Iterator<Item = &str> {
        self.host_competition
            .as_deref()
            .into_iter()
            .chain(self.host_competitions.iter().map(String::as_str))
    }

    pub fn requires_host_competition(&self) -> bool {
        self.host_competition.is_some() || !self.host_competitions.is_empty()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BoostSpec {
    pub trigger: String,
    #[serde(default = "done_i")]
    pub count: i64,
    /// Research granted on triggering, in percent. The database ships 40 for
    /// every boost except Near Future Governance's 90.
    #[serde(default)]
    pub percent: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TreeUnlock {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TechSpec {
    pub cost: f64,
    /// Zero-based historical era: Ancient through Future.
    pub era: usize,
    pub requires: Vec<Name>,
    /// Gathering Storm asks the game core to draw this node's prerequisites
    /// when the game is created instead of shipping fixed prerequisite rows.
    #[serde(default)]
    pub random_prereqs: bool,
    /// The costs the shipped database permits for the randomized columns.
    /// Empty for the fixed-cost gateway and repeatable terminal nodes.
    #[serde(default)]
    pub random_costs: Vec<f64>,
    /// A preceding-era node the game core hangs a randomized tree's first
    /// column from. When any node of that era carries it, only those do;
    /// otherwise every preceding-era leaf does.
    ///
    /// The shipped database draws no such link: `Expansion2_Technologies.xml`
    /// gives the Future technologies `RandomPrereqs="true"` and no
    /// `TechnologyPrereqs` rows, so the rule is read from live games. In the
    /// 14 Gathering Storm ledger games of 2026-11-23..28 whose Future tree was
    /// fully revealed, every first-column technology required Nanotechnology,
    /// Nuclear Fusion or Robotics (42 links: 14, 15 and 13) and none required
    /// Stealth Technology or Telecommunications, the other two leaves. The three
    /// are also the base game's Future Tech prerequisites with no fixed child
    /// (`Technologies.xml`: Satellites, Robotics, Nanotechnology, Nuclear Fusion;
    /// Satellites leads to Robotics). Civics carry no mark: the live frames show
    /// no civic tree, so their first column keeps every leaf.
    #[serde(default)]
    pub random_tree_root: bool,
    /// Shipped `Technologies.BarbarianFree`: the Barbarians know it from the start.
    #[serde(default)]
    pub barbarian_free: bool,
    #[serde(default)]
    pub boost: Option<BoostSpec>,
    /// Indexed from the reverse gates in the rules catalog at load time.
    #[serde(default)]
    pub unlocks: Vec<TreeUnlock>,
    /// Global abilities unlocked by the node. Every key has an engine handler.
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Named modifier bundles whose collection or requirements cannot be
    /// flattened statically (e.g. Giant Death Robot technology promotion
    /// upgrades gated on `UNIT_TAG_MATCHES(CLASS_GIANT_DEATH_ROBOT)`).
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
    #[serde(default)]
    pub repeatable: bool,
    /// Governor titles the node awards on completion. Fourteen civics carry
    /// one each; technologies carry none.
    #[serde(default)]
    pub governor_title: usize,
}

/// The part of a randomized research node that the game core decides at
/// setup. Keeping it separate from [`TechSpec`] lets every clone of one game
/// share a complete immutable rules snapshot while saves retain the exact
/// tree they were created with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeLayoutEntry {
    pub cost: f64,
    pub requires: Vec<Name>,
}

/// Gathering Storm randomizes the Future-era technology and civic graphs once
/// per game. Both trees are global to the match, never per-player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FutureTreeLayout {
    pub techs: BTreeMap<Name, TreeLayoutEntry>,
    pub civics: BTreeMap<Name, TreeLayoutEntry>,
}

impl FutureTreeLayout {
    fn generate(rules: &RuleSheet, seed: u64) -> Result<Self, String> {
        // Dedicated streams keep the map, runtime RNG, and the other tree
        // stable if one catalog gains content in a mod or later rules pass.
        let mut tech_rng = Rng::new(seed ^ 0x5445_4348_5452_4545);
        let mut civic_rng = Rng::new(seed ^ 0x4349_5649_4354_5245);
        Ok(Self {
            techs: random_tree_layout("technology", &rules.techs, &mut tech_rng)?,
            civics: random_tree_layout("civic", &rules.civics, &mut civic_rng)?,
        })
    }

    fn is_empty(&self) -> bool {
        self.techs.is_empty() && self.civics.is_empty()
    }
}

#[derive(Deserialize)]
struct TreeEffectsData {
    techs: BTreeMap<String, BTreeMap<String, f64>>,
    civics: BTreeMap<String, BTreeMap<String, f64>>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GovEffects {
    pub production_pct: f64,
    pub science_pct: f64,
    pub gold_pct: f64,
    pub governor_gold_pct: f64,
    pub governor_faith_per_pop: f64,
    pub governor_production_per_pop: f64,
    pub gold_purchase_discount_pct: f64,
    /// Theocracy's GOVERNMENTBONUS_FAITH_PURCHASES, the Faith-side twin of the
    /// Gold discount above.
    #[serde(default)]
    pub faith_purchase_discount_pct: f64,
    pub district_production_pct: f64,
    pub wonder_production_pct: f64,
    pub unit_production_pct: f64,
    pub war_weariness_reduction_pct: f64,
    pub commercial_encampment_production_pct: f64,
    pub improved_strategic_resource_rate: f64,
    pub power_per_city: f64,
    pub tourism_pct: f64,
    /// Combat Strength of every unit: no robot, Monk or Aircraft Carrier unless
    /// the two fields after next say so, for this and the next two alike.
    pub combat_strength: f64,
    /// ... of a unit that attacks (Fascism).
    pub attack_combat_strength: f64,
    /// ... in a fight outside the owner's own land (Fascism's card, league).
    pub away_combat_strength: f64,
    pub strength_reaches_robots: f64,
    pub strength_reaches_carriers: f64,
    /// ... of melee, anti-cavalry, naval melee and Warrior Monks (Oligarchy).
    pub melee_combat_strength: f64,
    /// ... for each promotion a unit has, a Giant Death Robot's aside.
    pub promotion_combat_strength: f64,
    pub unit_xp_pct: f64,
    /// Movement for a civilian or support unit whose turn starts on friendly
    /// land, for a ship and for an embarked unit.
    pub civilian_home_start_movement: f64,
    pub naval_movement: f64,
    pub embarked_movement: f64,
    pub amenity: f64,
    pub housing: f64,
    pub district_city_amenity: f64,
    pub district_city_housing: f64,
    pub wall_level_housing: f64,
    /// Diplomatic Favor per turn for every city holding Renaissance Walls,
    /// which Gathering Storm ships as `BUILDING_STAR_FORT`. Monarchy alone.
    pub walled_city_diplomatic_favor: f64,
    pub renaissance_walls_culture: f64,
    pub influence_pct: f64,
    pub great_people_pct: f64,
    pub production_per_pop: f64,
    pub faith_per_pop: f64,
    pub culture_per_district: f64,
    pub trade_food: f64,
    pub trade_production: f64,
    pub allied_suzerain_trade_food: f64,
    pub allied_suzerain_trade_production: f64,
    pub allied_suzerain_trade_gold: f64,
    /// `ADJUST_ALLIANCE_POINTS_FOR_MODIFIER`, in quarters of a point a turn.
    pub alliance_points: f64,
    pub project_production_pct: f64,
    /// Toward the projects of the space race, the laser stations among them.
    pub space_project_production_pct: f64,
    /// Toward the Campus, Harbor, Industrial Zone and Spaceport and what is
    /// built in them.
    pub works_production_pct: f64,
    /// Toward military units in a city with a Harbor, Encampment or Aerodrome.
    pub armed_city_unit_production_pct: f64,
    /// Science of a city with a Campus, and Gold of one with a Commercial Hub.
    pub campus_science_pct: f64,
    pub commercial_hub_gold_pct: f64,
    /// Gold, Culture and Faith of a city 8 or more Amenities over its need.
    pub euphoric_yield_pct: f64,
    /// Oil, Aluminum and Uranium a turn, of each.
    pub fuel_per_turn: f64,
    pub tourism_per_district: f64,
    /// Added to the Tourism of every other civilization here.
    pub incoming_tourism_pct: f64,
    pub religious_strength: f64,
    pub trade_route_capacity: f64,
    pub capital_yields: Yields,
    /// For each building of a Government Plaza or Diplomatic Quarter, and for
    /// each of the two districts itself.
    pub government_building_yields: Yields,
    pub government_district_yields: Yields,
    /// For a Monument in a city with a specialty district.
    pub monument_yields: Yields,
}

impl GovEffects {
    /// Whether any of it goes to a city for a district, a building or the
    /// Amenities it has, as only the league's governments pay.
    #[inline]
    pub fn pays_a_city_by_what_it_holds(&self) -> bool {
        self.campus_science_pct != 0.0
            || self.commercial_hub_gold_pct != 0.0
            || self.euphoric_yield_pct != 0.0
            || self.renaissance_walls_culture != 0.0
            || self.government_district_yields != Yields::default()
            || self.monument_yields != Yields::default()
    }

    /// Add what the card of a government left behind still pays. Combat
    /// Strength is not here: which units it reaches depends on the government,
    /// and on the unit, so `game/government_legacies.rs` adds it to each.
    #[inline]
    pub fn add_legacy(&mut self, card: &GovEffects) {
        self.governor_gold_pct += card.governor_gold_pct;
        self.governor_faith_per_pop += card.governor_faith_per_pop;
        self.governor_production_per_pop += card.governor_production_per_pop;
        self.war_weariness_reduction_pct += card.war_weariness_reduction_pct;
        self.wall_level_housing += card.wall_level_housing;
        self.walled_city_diplomatic_favor += card.walled_city_diplomatic_favor;
        self.allied_suzerain_trade_food += card.allied_suzerain_trade_food;
        self.allied_suzerain_trade_production += card.allied_suzerain_trade_production;
        self.allied_suzerain_trade_gold += card.allied_suzerain_trade_gold;
        self.alliance_points += card.alliance_points;
        self.renaissance_walls_culture += card.renaissance_walls_culture;
        self.unit_xp_pct += card.unit_xp_pct;
        self.naval_movement += card.naval_movement;
        self.embarked_movement += card.embarked_movement;
        self.religious_strength += card.religious_strength;
        self.capital_yields.add(card.capital_yields);
        self.government_building_yields
            .add(card.government_building_yields);
        self.government_district_yields
            .add(card.government_district_yields);
        self.monument_yields.add(card.monument_yields);
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicySlots {
    pub military: i64,
    pub economic: i64,
    pub diplomatic: i64,
    pub wildcard: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GovSpec {
    #[serde(default)]
    pub civic: Option<Name>,
    /// Its bonuses, for a reader. The figures are `effects`'.
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub influence_per_turn: f64,
    #[serde(default)]
    pub influence_threshold: f64,
    #[serde(default)]
    pub envoys_per_threshold: i64,
    #[serde(default)]
    pub diplomatic_favor_per_turn: f64,
    /// `OtherGovernmentIntolerance`: what it takes off the Tourism between its
    /// people and those of a civilization under another government, in percent.
    #[serde(default)]
    pub tourism_intolerance: f64,
    #[serde(default)]
    pub effects: GovEffects,
    #[serde(default)]
    pub slots: PolicySlots,
}

/// Shipped `StartBias*` rows for a civilization or a city-state. A lower
/// `Tier` chooses its start sooner; 0 is no row.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct StartBias {
    #[serde(default)]
    pub terrain: Vec<TerrainBias>,
    #[serde(default)]
    pub feature: Vec<Name>,
    #[serde(default)]
    pub feature_tier: i32,
    #[serde(default)]
    pub resource: Vec<String>,
    #[serde(default)]
    pub resource_tier: i32,
    #[serde(default)]
    pub river_tier: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional: Vec<AdditionalBias>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<StartPlacement>,
}

/// One terrain of `StartBiasTerrains`. The game has a Hills variant of each
/// terrain; here `hills` says which of the two is asked for, or both without
/// it. A Mountain is one terrain here whatever its climate.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TerrainBias {
    pub terrain: Name,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hills: Option<bool>,
    pub tier: i32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CivSpec {
    pub leader: String,
    /// Key into `Rules::agendas`.
    #[serde(default)]
    pub agenda: Option<String>,
    /// The leader's preference traits, as the shipped data names them —
    /// `expansionist`, `science_major_civ`, `aggressive_military` and so on.
    #[serde(default)]
    pub traits: Vec<String>,
    pub ability: String,
    /// What the signature ability is worth, for the abilities whose whole
    /// effect is a modifier the engine already applies from somewhere else.
    /// The vocabulary is small and deliberately so — `city_food`,
    /// `city_production`, `city_gold`, `city_science`, `city_culture` and
    /// `city_faith` are flat yields every city of this civilization earns;
    /// `unit_production_pct`, `settler_production_pct`,
    /// `building_production_pct`, `district_production_pct`,
    /// `dam_district_production_pct` and `wonder_production_pct` speed what a
    /// city is building (what asks for a leader, a river or a class of unit is
    /// in `game/leader_production.rs`);
    /// `science_pct` is a percentage of every city's Science (Babylon's -50);
    /// `happy_science_pct`, `happy_production_pct`,
    /// `happy_campus_scientist_gpp`, and `happy_industrial_engineer_gpp` are
    /// Scotland's Happy-city effects, which double in Ecstatic cities;
    /// `combat_strength` and `unit_xp_pct` belong to its units;
    /// `levied_unit_combat_strength` and `levied_unit_movement` belong only
    /// to city-state units under that civilization's temporary control;
    /// `free_trading_posts` and `own_trading_post_route_gold` are Rome's
    /// All Roads Lead to Rome — every city holds a Trading Post from founding
    /// and a route pays that many Gold per own city it passes through
    /// (`Game::trading_post_route_gold`). An ability that does something the
    /// engine cannot express this way — Rome's free monument, Scythia's
    /// healing — stays keyed by name in `has_ability` instead.
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    /// Named modifier bundles whose collection or requirements cannot be
    /// flattened statically (e.g. `player_units` sight or tech-gated spy
    /// capacity). Evaluated dynamically against [`ModifierContext`].
    #[serde(default)]
    pub contextual_modifiers: Vec<String>,
    #[serde(default)]
    pub unique_unit: Option<String>,
    #[serde(default)]
    pub note: String,
    /// Shipped start bias, absent for the civilizations that have none.
    #[serde(default)]
    pub start_bias: Option<StartBias>,
    /// `Leaders_XP2.OceanStart`: opens at sea, wherever the map has room.
    #[serde(default)]
    pub starts_at_sea: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BeliefSpec {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BeliefsData {
    pub pantheon: SpecMap<BeliefSpec>,
    pub founder: SpecMap<BeliefSpec>,
    pub follower: SpecMap<BeliefSpec>,
    #[serde(default)]
    pub enhancer: SpecMap<BeliefSpec>,
    #[serde(default)]
    pub worship: SpecMap<BeliefSpec>,
}

/// Read `"replaces": "x"` and `"replaces": ["x", "y"]` alike.
///
/// The one-card form is by far the common one and there are 19 of them already in
/// `data/policies.json`; rewriting every one of them into a single-element list to
/// express the three that need two would be a large diff for no gain.
fn one_or_many_names<'de, D>(deserializer: D) -> Result<Vec<Name>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(Name),
        Many(Vec<Name>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(name) => vec![name],
        OneOrMany::Many(names) => names,
    })
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PolicySpec {
    pub slot: String, // military | economic | diplomatic | wildcard
    #[serde(default)]
    pub civic: Option<Name>,
    /// Cards this one retires when it unlocks.
    ///
    /// Gathering Storm keys `ObsoletePolicies` by predecessor and successor.
    /// Five-Year Plan retires both Craftsmen and Natural Philosophy. In the
    /// other direction, either Gothic Architecture or Skyscrapers retires Corvée.
    ///
    /// A bare string is still accepted, so entries naming one card stay one line.
    #[serde(default, deserialize_with = "one_or_many_names")]
    pub replaces: Vec<Name>,
    /// ObsoletePolicies.RequiresAvailableGreatPersonClass. These cards
    /// retire when the named class runs out, even without a successor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_great_person: Option<Name>,
    #[serde(default)]
    pub note: String,
    /// Numeric, data-driven policy primitives consumed by the game engine.
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    /// Unit-Production cards apply only to units of these eras. Agoge boosts
    /// Ancient and Classical infantry and nothing later; an empty list means
    /// the card is not era-gated. `ADJUST_UNIT_TAG_ERA_PRODUCTION` ships one
    /// row per (era, promotion class) pair, and each card in a ladder repeats
    /// its predecessor's eras rather than starting where that one stopped.
    #[serde(default)]
    pub unit_eras: Vec<usize>,
    /// Eras a single promotion class is missing from an otherwise covered
    /// window. Firaxis wrote the infantry ladder's rows one per era and left
    /// Classical out of the ranged set for every card after Agoge, which is
    /// invisible except to a Classical ranged unique.
    #[serde(default)]
    pub unit_era_gaps: BTreeMap<String, Vec<usize>>,
    /// Dark Age cards are not unlocked by a civic. They open a Wildcard slot
    /// to a civilization living through a Dark Age, and close again the moment
    /// it climbs out.
    #[serde(default)]
    pub dark_age: bool,
    /// Inclusive world-era span a Dark Age card is offered in, as indices into
    /// [`ERA_NAMES`]. Ignored for ordinary cards.
    #[serde(default)]
    pub eras: Option<(usize, usize)>,
    /// `Governments.PolicyToUnlock`, read from the card: the government that
    /// leaves it behind. The Plaza building of that government's tier earns
    /// it, and it cannot sit beside the government itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_of: Option<Name>,
    /// `Policy_GovernmentExclusives_XP2`: the one government the card may be
    /// slotted under. It is not offered under another, and leaves with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_under: Option<Name>,
    /// What the card keeps of its government's own bonuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_effects: Option<Box<GovEffects>>,
}

/// A government's tier, which Government Plaza buildings and Legacy cards go
/// by. Chiefdom has none.
pub fn government_tier(government: &str) -> Option<u8> {
    match government {
        "autocracy" | "oligarchy" | "classical_republic" => Some(1),
        "monarchy" | "merchant_republic" | "theocracy" => Some(2),
        "communism" | "democracy" | "fascism" => Some(3),
        "corporate_libertarianism" | "digital_democracy" | "synthetic_technocracy" => Some(4),
        _ => None,
    }
}

impl PolicySpec {
    /// Whether this card is on offer to a civilization in `age` during
    /// `era`. Ordinary cards ignore both; Dark Age cards need the age and the
    /// era together.
    pub fn offered(&self, age: &str, era: usize) -> bool {
        if !self.dark_age {
            return true;
        }
        age == "dark"
            && self
                .eras
                .is_none_or(|(first, last)| era >= first && era <= last)
    }
}

/// A stock unit-promotion node. Effects are numeric flags so rules data can
/// add promotions without changing the action/state protocol.
#[derive(Clone, Serialize, Deserialize)]
pub struct PromotionSpec {
    pub class: String,
    pub tier: i32,
    #[serde(default)]
    pub requires: Vec<Name>,
    #[serde(default)]
    pub effects: crate::effect_map::EffectMap,
    #[serde(default)]
    pub note: String,
}

/// The collection a modifier targets when it is attached to a player.
///
/// Civ VI names many more collection types than CIVVIS can execute today.
/// These three cover the player-wide, city-wide, and unit-wide paths that the
/// engine already has a stable consumer for. Keeping the scope in the data
/// means a newly imported modifier row cannot silently become an empire-wide
/// effect just because it happened to use the same numeric key.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModifierCollection {
    #[default]
    Player,
    PlayerCities,
    PlayerUnits,
    AllUnits,
}

/// One atomic predicate in a modifier requirement set.
///
/// Civ VI's requirement tables are much larger than this deliberately small
/// slice. These predicates cover the high-frequency player facts (government,
/// identity, religion, age, and completed research/cards), unit state and
/// identity (`unit_embarked`, `unit_wounded`, `unit_kind`, `unit_tag`,
/// `unit_promotion_class`, `unit_domain`, `unit_ability`), and plot predicates
/// (`plot_adjacent_feature`, `plot_is_hills`). A row may combine fields with
/// AND semantics; requirement sets provide `all`, `any`, and `none` groups
/// around them.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ModifierRequirement {
    #[serde(alias = "player_type")]
    pub player_type: Option<String>,
    #[serde(alias = "civ")]
    pub civilization: Option<String>,
    pub government: Option<String>,
    pub religion: Option<String>,
    pub pantheon: Option<String>,
    pub secret_society: Option<String>,
    pub age: Option<String>,
    pub policy: Option<String>,
    #[serde(alias = "tech")]
    pub technology: Option<String>,
    pub civic: Option<String>,
    pub unit_embarked: Option<bool>,
    pub unit_wounded: Option<bool>,
    pub unit_kind: Option<String>,
    pub unit_tag: Option<String>,
    pub unit_promotion_class: Option<String>,
    pub unit_domain: Option<String>,
    pub unit_ability: Option<String>,
    pub plot_adjacent_feature: Option<String>,
    pub plot_is_hills: Option<bool>,
}

impl ModifierRequirement {
    fn is_empty(&self) -> bool {
        self.player_type.is_none()
            && self.civilization.is_none()
            && self.government.is_none()
            && self.religion.is_none()
            && self.pantheon.is_none()
            && self.secret_society.is_none()
            && self.age.is_none()
            && self.policy.is_none()
            && self.technology.is_none()
            && self.civic.is_none()
            && self.unit_embarked.is_none()
            && self.unit_wounded.is_none()
            && self.unit_kind.is_none()
            && self.unit_tag.is_none()
            && self.unit_promotion_class.is_none()
            && self.unit_domain.is_none()
            && self.unit_ability.is_none()
            && self.plot_adjacent_feature.is_none()
            && self.plot_is_hills.is_none()
    }

    /// See [`ModifierRequirements::ask_only_of_the_unit`]. Every field is
    /// named, so that a new one has to be placed here before this compiles.
    fn asks_only_of_the_unit(&self) -> bool {
        let Self {
            player_type,
            civilization,
            government,
            religion,
            pantheon,
            secret_society,
            age,
            policy,
            technology,
            civic,
            unit_embarked: _,
            unit_wounded: _,
            unit_kind: _,
            unit_tag: _,
            unit_promotion_class: _,
            unit_domain: _,
            unit_ability,
            plot_adjacent_feature,
            plot_is_hills,
        } = self;
        [
            player_type,
            civilization,
            government,
            religion,
            pantheon,
            secret_society,
            age,
            policy,
            technology,
            civic,
            unit_ability,
            plot_adjacent_feature,
        ]
        .into_iter()
        .all(Option::is_none)
            && plot_is_hills.is_none()
    }

    fn validate(&self, modifier: &str, group: &str, index: usize) -> Result<(), String> {
        if self.is_empty() {
            return Err(format!(
                "modifier {modifier} has an empty {group} requirement at index {index}"
            ));
        }
        for (field, value) in [
            ("player_type", self.player_type.as_deref()),
            ("civilization", self.civilization.as_deref()),
            ("government", self.government.as_deref()),
            ("religion", self.religion.as_deref()),
            ("pantheon", self.pantheon.as_deref()),
            ("secret_society", self.secret_society.as_deref()),
            ("age", self.age.as_deref()),
            ("policy", self.policy.as_deref()),
            ("technology", self.technology.as_deref()),
            ("civic", self.civic.as_deref()),
            ("unit_kind", self.unit_kind.as_deref()),
            ("unit_tag", self.unit_tag.as_deref()),
            ("unit_promotion_class", self.unit_promotion_class.as_deref()),
            ("unit_domain", self.unit_domain.as_deref()),
            ("unit_ability", self.unit_ability.as_deref()),
            (
                "plot_adjacent_feature",
                self.plot_adjacent_feature.as_deref(),
            ),
        ] {
            if value.is_some_and(str::is_empty) {
                return Err(format!(
                    "modifier {modifier} has an empty {field} value in {group} requirement {index}"
                ));
            }
        }
        Ok(())
    }

    fn matches(&self, context: &ModifierContext<'_>) -> bool {
        fn same(expected: Option<&String>, actual: Option<&str>) -> bool {
            expected.is_none_or(|expected| {
                actual.is_some_and(|actual| expected.eq_ignore_ascii_case(actual))
            })
        }
        fn same_bool(expected: Option<bool>, actual: Option<bool>) -> bool {
            expected.is_none_or(|expected| actual == Some(expected))
        }
        fn contains(expected: Option<&String>, actual: Option<&NameSet>) -> bool {
            expected.is_none_or(|expected| {
                actual.is_some_and(|actual| actual.contains(&Name::new(expected)))
            })
        }
        fn has_ability(expected: Option<&String>, actual: Option<&[&str]>) -> bool {
            expected.is_none_or(|expected| {
                actual.is_some_and(|list| {
                    list.iter()
                        .any(|ability| expected.eq_ignore_ascii_case(ability))
                })
            })
        }
        fn tag_matches(expected: Option<&String>, context: &ModifierContext<'_>) -> bool {
            let Some(expected) = expected else {
                return true;
            };
            if expected.eq_ignore_ascii_case("class_all_units") {
                return context.unit_kind.is_some() || context.unit_tag.is_some();
            }
            if expected.eq_ignore_ascii_case("class_all_combat_units") {
                return context.unit_class == Some("military");
            }
            if expected.eq_ignore_ascii_case("class_landcivilian") {
                return matches!(context.unit_class, Some("civilian" | "religious"))
                    && context.unit_domain.unwrap_or("land") == "land";
            }
            if expected.eq_ignore_ascii_case("class_support") {
                return context.unit_class == Some("support");
            }
            if expected.eq_ignore_ascii_case("class_religious_all") {
                return context.unit_class == Some("religious")
                    || context
                        .unit_tag
                        .is_some_and(|actual| expected.eq_ignore_ascii_case(actual));
            }
            context
                .unit_tag
                .is_some_and(|actual| expected.eq_ignore_ascii_case(actual))
        }

        same(self.player_type.as_ref(), context.player_type)
            && same(self.civilization.as_ref(), context.civilization)
            && same(self.government.as_ref(), context.government)
            && same(self.religion.as_ref(), context.religion)
            && same(self.pantheon.as_ref(), context.pantheon)
            && same(self.secret_society.as_ref(), context.secret_society)
            && same(self.age.as_ref(), context.age)
            && contains(self.policy.as_ref(), context.policies)
            && contains(self.technology.as_ref(), context.technologies)
            && contains(self.civic.as_ref(), context.civics)
            && same_bool(self.unit_embarked, context.unit_embarked)
            && same_bool(self.unit_wounded, context.unit_wounded)
            && same(self.unit_kind.as_ref(), context.unit_kind)
            && tag_matches(self.unit_tag.as_ref(), context)
            && same(
                self.unit_promotion_class.as_ref(),
                context.unit_promotion_class,
            )
            && same(self.unit_domain.as_ref(), context.unit_domain)
            && has_ability(self.unit_ability.as_ref(), context.unit_abilities)
            && same(
                self.plot_adjacent_feature.as_ref(),
                context.plot_adjacent_feature,
            )
            && same_bool(self.plot_is_hills, context.plot_is_hills)
    }
}

/// Facts supplied by the game state when a modifier is collected.
///
/// This is intentionally a borrowed view: checking a modifier must not clone
/// a player's policy or research sets on every yield query.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModifierContext<'a> {
    pub player_type: Option<&'a str>,
    pub civilization: Option<&'a str>,
    pub government: Option<&'a str>,
    pub religion: Option<&'a str>,
    pub pantheon: Option<&'a str>,
    pub secret_society: Option<&'a str>,
    pub age: Option<&'a str>,
    pub policies: Option<&'a NameSet>,
    pub technologies: Option<&'a NameSet>,
    pub civics: Option<&'a NameSet>,
    pub unit_embarked: Option<bool>,
    pub unit_wounded: Option<bool>,
    pub unit_kind: Option<&'a str>,
    pub unit_class: Option<&'a str>,
    pub unit_tag: Option<&'a str>,
    pub unit_promotion_class: Option<&'a str>,
    pub unit_domain: Option<&'a str>,
    pub unit_abilities: Option<&'a [&'a str]>,
    pub plot_adjacent_feature: Option<&'a str>,
    pub plot_is_hills: Option<bool>,
}

/// A Civ VI-style requirement set with explicit Boolean grouping.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ModifierRequirements {
    #[serde(default)]
    pub all: Vec<ModifierRequirement>,
    #[serde(default)]
    pub any: Vec<ModifierRequirement>,
    #[serde(default)]
    pub none: Vec<ModifierRequirement>,
}

impl ModifierRequirements {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.any.is_empty() && self.none.is_empty()
    }

    fn validate(&self, modifier: &str) -> Result<(), String> {
        for (group, requirements) in [("all", &self.all), ("any", &self.any), ("none", &self.none)]
        {
            for (index, requirement) in requirements.iter().enumerate() {
                requirement.validate(modifier, group, index)?;
            }
        }
        Ok(())
    }

    /// Whether these ask nothing but what kind of unit it is, whether it is
    /// embarked and whether it is wounded: nothing of its player or its plot.
    pub fn ask_only_of_the_unit(&self) -> bool {
        self.all
            .iter()
            .chain(&self.any)
            .chain(&self.none)
            .all(ModifierRequirement::asks_only_of_the_unit)
    }

    #[inline]
    pub fn matches(&self, context: &ModifierContext<'_>) -> bool {
        self.all
            .iter()
            .all(|requirement| requirement.matches(context))
            && (self.any.is_empty()
                || self
                    .any
                    .iter()
                    .any(|requirement| requirement.matches(context)))
            && self
                .none
                .iter()
                .all(|requirement| !requirement.matches(context))
    }
}

/// A reusable bundle of numeric engine effects.
///
/// Civ VI's `ATTACH_MODIFIER` effect composes named modifiers rather than
/// copying every argument onto every owning object. A rules object opts into
/// the same model with a `modifiers: ["name"]` field. The loader resolves the
/// graph once, adds the resulting values to that object's ordinary `effects`
/// map, and rejects dangling references or cycles before a game can start.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModifierSpec {
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
    /// Flat yield changes keyed by the building or replacement family they
    /// target. `"*"` targets every building. The loader compiles these into
    /// ordinary numeric effects so nested attachments retain additive
    /// composition and any effect-bearing rules object can consume them.
    #[serde(default)]
    pub building_yields: BTreeMap<String, Yields>,
    /// Percentage purchase discounts keyed by unit or replacement family.
    /// `"*"` targets every unit and the same modifier applies to Gold and
    /// Faith, matching `ADJUST_UNIT_PURCHASE_COST`.
    #[serde(default)]
    pub unit_purchase_discount_pct: BTreeMap<String, f64>,
    /// Extra Rock Band performance levels keyed by venue district (or `"wonder"`
    /// for World Wonders, matching Civ VI's `DISTRICT_WONDER`), matching
    /// `ADJUST_UNIT_ROCK_BAND_LEVEL_DISTRICT`.
    #[serde(default)]
    pub rock_band_level_district: BTreeMap<String, f64>,
    /// Flat Tourism Bomb venue bonus keyed by district, matching
    /// `ADJUST_UNIT_TOURISM_BOMB_DISTRICT`. A positive bonus on a district also
    /// unlocks that district as a valid concert venue.
    #[serde(default)]
    pub tourism_bomb_district: BTreeMap<String, f64>,
    /// Extra Rock Band performance levels keyed by venue improvement, matching
    /// `ADJUST_UNIT_ROCK_BAND_LEVEL_IMPROVEMENT`.
    #[serde(default)]
    pub rock_band_level_improvement: BTreeMap<String, f64>,
    /// Flat Tourism Bomb venue bonus keyed by improvement, matching
    /// `ADJUST_UNIT_TOURISM_BOMB_IMPROVEMENT`.
    #[serde(default)]
    pub tourism_bomb_improvement: BTreeMap<String, f64>,
    /// Ability identities granted while this modifier is active. Ability
    /// semantics remain in their normal engine consumers; this removes the
    /// fixed owner list from `GRANT_ABILITY` itself.
    #[serde(default)]
    pub abilities: BTreeSet<String>,
    /// Promotions granted to matching units while this modifier is active,
    /// matching Civ VI's `GRANT_PROMOTION` (`PromotionType`).
    #[serde(default)]
    pub promotions: BTreeSet<String>,
    /// Other named bundles this modifier attaches, in application order.
    #[serde(default)]
    pub modifiers: Vec<String>,
    /// Collection targeted by this bundle when it is attached at runtime.
    #[serde(default)]
    pub collection: ModifierCollection,
    /// Optional player/unit predicates. Requirements are evaluated when a live
    /// attachment or contextual modifier is collected, not at load time.
    #[serde(default)]
    pub requirements: ModifierRequirements,
}

pub const BUILDING_YIELD_EFFECT_PREFIX: &str = "building_yield:";
/// `city_yield_with:<district>:<yield>`: a card's flat yield for a city that has
/// the district, whatever the district itself earns.
pub const DISTRICT_CITY_YIELD_PREFIX: &str = "city_yield_with:";
pub const UNIT_PURCHASE_EFFECT_PREFIX: &str = "unit_purchase_discount_pct:";
pub const GRANT_ABILITY_EFFECT_PREFIX: &str = "grant_ability:";
const GRANT_PROMOTION_EFFECT_PREFIX: &str = "grant_promotion:";
pub const ROCK_BAND_LEVEL_DISTRICT_PREFIX: &str = "rock_band_level_district:";
pub const TOURISM_BOMB_DISTRICT_PREFIX: &str = "tourism_bomb_district:";
pub const ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX: &str = "rock_band_level_improvement:";
pub const TOURISM_BOMB_IMPROVEMENT_PREFIX: &str = "tourism_bomb_improvement:";

pub fn building_yield_effect_key(building: &str, yield_type: &str) -> String {
    format!("{BUILDING_YIELD_EFFECT_PREFIX}{building}:{yield_type}")
}

pub fn unit_purchase_discount_effect_key(unit: &str) -> String {
    format!("{UNIT_PURCHASE_EFFECT_PREFIX}{unit}")
}

pub fn grant_ability_effect_key(ability: &str) -> String {
    format!("{GRANT_ABILITY_EFFECT_PREFIX}{ability}")
}

/// A namespaced family of effect keys that a seat's bundles are asked about
/// as a whole, before a key of the family is assembled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectFamily {
    BuildingYield = 1,
    UnitPurchase = 2,
}

impl EffectFamily {
    pub const ALL: [Self; 2] = [Self::BuildingYield, Self::UnitPurchase];

    /// What every key of the family begins with.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::BuildingYield => BUILDING_YIELD_EFFECT_PREFIX,
            Self::UnitPurchase => UNIT_PURCHASE_EFFECT_PREFIX,
        }
    }
}

/// What each modifier bundle of a set of rules names in its `effects`.
///
/// A seat that carries bundles is asked on every effect lookup whether one of
/// them names the effect. Each bundle's own table answered that by text: a
/// search of sorted strings, for every bundle the seat carries. Here it is a
/// bit, and an effect no bundle of the rules names is ruled out before the
/// seat's bundles are looked at ([`Rules::bundle_index`]).
#[derive(Debug)]
pub struct BundleIndex {
    /// Every effect some bundle names. A bundle's bits go by position here.
    effects: SpecMap<()>,
    /// A row of `words` words for each bundle, in the order of `modifiers`.
    bits: Box<[u64]>,
    words: usize,
    /// The [`EffectFamily`] bits of each bundle, in the order of `modifiers`.
    families: Box<[u8]>,
    /// The bits of every family some bundle names.
    any_family: u8,
    /// Each ability some bundle grants, and where its key stands in `effects`.
    abilities: Box<[(Name, usize)]>,
}

impl BundleIndex {
    fn of(bundles: &SpecMap<ModifierSpec>) -> Self {
        let named: BTreeSet<&str> = bundles
            .values()
            .flat_map(|bundle| bundle.effects.keys())
            .map(String::as_str)
            .collect();
        let effects: SpecMap<()> = named
            .into_iter()
            .map(|effect| (Name::new(effect), ()))
            .collect();
        let words = effects.len().div_ceil(64);
        let mut bits = vec![0u64; bundles.len() * words].into_boxed_slice();
        let mut families = vec![0u8; bundles.len()].into_boxed_slice();
        for (bundle, spec) in bundles.values().enumerate() {
            for key in spec.effects.keys() {
                let (effect, _) = effects
                    .get_index_key(key.as_str())
                    .expect("every bundle's effects were just listed");
                bits[bundle * words + (effect >> 6)] |= 1 << (effect & 63);
                for family in EffectFamily::ALL {
                    if key.starts_with(family.prefix()) {
                        families[bundle] |= family as u8;
                    }
                }
            }
        }
        let any_family = families.iter().fold(0, |any, bundle| any | bundle);
        let abilities = effects
            .keys()
            .enumerate()
            .filter_map(|(at, key)| {
                let ability = key.as_str().strip_prefix(GRANT_ABILITY_EFFECT_PREFIX)?;
                Some((Name::new(ability), at))
            })
            .collect();
        Self {
            effects,
            bits,
            words,
            families,
            any_family,
            abilities,
        }
    }

    /// Where `effect` stands among the effects bundles name, for
    /// [`Self::names`]. `None`: no bundle of these rules names it.
    #[inline]
    pub fn effect(&self, effect: impl crate::specmap::SpecKey) -> Option<usize> {
        self.effects.get_index_key(effect).map(|(at, _)| at)
    }

    /// [`Self::effect`] of the key that grants `ability`, found without putting
    /// the key together. The shipped bundles grant three.
    #[inline]
    pub fn ability(&self, ability: &str) -> Option<usize> {
        self.abilities
            .iter()
            .find(|(granted, _)| granted.as_str() == ability)
            .map(|&(_, at)| at)
    }

    /// Whether the bundle at `bundle` in `modifiers` names the effect at
    /// `effect` ([`Self::effect`]).
    #[inline]
    pub fn names(&self, bundle: usize, effect: usize) -> bool {
        self.bits
            .get(bundle * self.words + (effect >> 6))
            .is_some_and(|word| word & (1 << (effect & 63)) != 0)
    }

    /// Whether some bundle of these rules names a key of `family`.
    #[inline]
    pub fn family_is_named(&self, family: EffectFamily) -> bool {
        self.any_family & family as u8 != 0
    }

    /// Whether the bundle at `bundle` in `modifiers` names a key of `family`.
    #[inline]
    pub fn names_family(&self, bundle: usize, family: EffectFamily) -> bool {
        self.families
            .get(bundle)
            .is_some_and(|families| families & family as u8 != 0)
    }
}

pub fn grant_promotion_effect_key(promotion: &str) -> String {
    format!("{GRANT_PROMOTION_EFFECT_PREFIX}{promotion}")
}

pub fn rock_band_level_district_effect_key(district: &str) -> String {
    format!("{ROCK_BAND_LEVEL_DISTRICT_PREFIX}{district}")
}

pub fn tourism_bomb_district_effect_key(district: &str) -> String {
    format!("{TOURISM_BOMB_DISTRICT_PREFIX}{district}")
}

pub fn rock_band_level_improvement_effect_key(improvement: &str) -> String {
    format!("{ROCK_BAND_LEVEL_IMPROVEMENT_PREFIX}{improvement}")
}

pub fn tourism_bomb_improvement_effect_key(improvement: &str) -> String {
    format!("{TOURISM_BOMB_IMPROVEMENT_PREFIX}{improvement}")
}

fn compile_modifier_selectors(
    name: &str,
    spec: &ModifierSpec,
    effects: &mut BTreeMap<String, f64>,
) -> Result<(), String> {
    for (building, yields) in &spec.building_yields {
        if building.is_empty() || building.contains(':') {
            return Err(format!(
                "modifier {name} has invalid building selector {building:?}"
            ));
        }
        for (yield_type, value) in [
            ("food", yields.food),
            ("production", yields.production),
            ("gold", yields.gold),
            ("science", yields.science),
            ("culture", yields.culture),
            ("faith", yields.faith),
        ] {
            if value != 0.0 {
                *effects
                    .entry(building_yield_effect_key(building, yield_type))
                    .or_insert(0.0) += value;
            }
        }
    }
    for (unit, value) in &spec.unit_purchase_discount_pct {
        if unit.is_empty() || unit.contains(':') {
            return Err(format!(
                "modifier {name} has invalid unit selector {unit:?}"
            ));
        }
        *effects
            .entry(unit_purchase_discount_effect_key(unit))
            .or_insert(0.0) += value;
    }
    for (district, value) in &spec.rock_band_level_district {
        if district.is_empty() || district.contains(':') {
            return Err(format!(
                "modifier {name} has invalid rock-band district selector {district:?}"
            ));
        }
        *effects
            .entry(rock_band_level_district_effect_key(district))
            .or_insert(0.0) += value;
    }
    for (district, value) in &spec.tourism_bomb_district {
        if district.is_empty() || district.contains(':') {
            return Err(format!(
                "modifier {name} has invalid tourism-bomb district selector {district:?}"
            ));
        }
        *effects
            .entry(tourism_bomb_district_effect_key(district))
            .or_insert(0.0) += value;
    }
    for (improvement, value) in &spec.rock_band_level_improvement {
        if improvement.is_empty() || improvement.contains(':') {
            return Err(format!(
                "modifier {name} has invalid rock-band improvement selector {improvement:?}"
            ));
        }
        *effects
            .entry(rock_band_level_improvement_effect_key(improvement))
            .or_insert(0.0) += value;
    }
    for (improvement, value) in &spec.tourism_bomb_improvement {
        if improvement.is_empty() || improvement.contains(':') {
            return Err(format!(
                "modifier {name} has invalid tourism-bomb improvement selector {improvement:?}"
            ));
        }
        *effects
            .entry(tourism_bomb_improvement_effect_key(improvement))
            .or_insert(0.0) += value;
    }
    for ability in &spec.abilities {
        if ability.is_empty() || ability.contains(':') {
            return Err(format!("modifier {name} has invalid ability {ability:?}"));
        }
        *effects
            .entry(grant_ability_effect_key(ability))
            .or_insert(0.0) += 1.0;
    }
    for promotion in &spec.promotions {
        if promotion.is_empty() || promotion.contains(':') {
            return Err(format!(
                "modifier {name} has invalid promotion {promotion:?}"
            ));
        }
        *effects
            .entry(grant_promotion_effect_key(promotion))
            .or_insert(0.0) += 1.0;
    }
    Ok(())
}

/// A leader's historical agenda: the standing opinion they hold about how
/// other civilizations ought to behave.
///
/// Unciv gives each leader a personality vector and weights its AI by it,
/// which is what stops every AI civ from playing the same game. Civ VI ships
/// the content for the same idea — `Leaders.xml` assigns each leader an
/// agenda and a set of preference traits — so we take Unciv's shape and the
/// game's own assignments. See `docs/UNCIV_LESSONS.md`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct AgendaSpec {
    /// The agenda's name in Civilization VI.
    pub name: String,
    /// What the leader goes by here: the sentence of its `measure`.
    pub description: String,
    /// What the leader goes by in Civilization VI, where that is something
    /// else than `measure`. Empty where it is the same.
    pub in_civ6: String,
    /// What the leader measures other civilizations by. Each value has an
    /// engine handler in `Game::agenda_measure`.
    pub measure: String,
    /// `more` to approve of a high measure, `less` to approve of a low one.
    pub approves_of: String,
}

/// One row of Civilization VI's `StartingBuildings` table, as it applies to a
/// rung of the difficulty ladder: a *completed* building a city already holds
/// the moment the game opens, before anything is produced and regardless of
/// whether its own technology has been researched.
///
/// The shipped table has 24 rows and exactly one of them carries a
/// `MinDifficulty`, so exactly one is a property of the ladder rather than of
/// the start era. The other 23 are `MinorOnly = 0` with no `MinDifficulty` at
/// all: they are what a game *opened past the Ancient era* hands a major
/// civilization, which is a start-era rule and belongs nowhere near a
/// handicap. See `docs/FIDELITY.md`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct StartingBuildingSpec {
    /// The building's id in `buildings.json` — the shipped `Building` column
    /// under this engine's spelling.
    pub building: String,
    /// `StartingBuildings.MinorOnly`. True grants the building to city-states
    /// and to nobody else; false grants it to major civilizations only. The
    /// column is a partition, not a permission, which is why one flag decides
    /// both sides.
    pub minor_only: bool,
}

/// A difficulty level, in the Civ VI sense: a bag of handicaps applied to the
/// AI seats above Prince and to the human seats below it. Prince is the
/// reference level and carries no modifiers at all.
///
/// The numbers come from the scaling modifiers the game itself ships in
/// `Leaders.xml` (`HIGH_DIFFICULTY_SCIENCE_SCALING` and its siblings, each
/// declared `LinearScaleFromDefaultHandicap` off Prince), so a level here is
/// the shipped per-step delta multiplied by that level's distance from Prince.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct DifficultySpec {
    pub name: String,
    /// Position on the ladder, Settler 0 through Deity 7. Also the sort order.
    pub order: usize,
    /// Percentage added to each AI city yield of the named kind.
    pub ai_yield_pct: Yields,
    /// Flat Combat Strength added to every AI unit.
    pub ai_combat_strength: f64,
    /// How much of [`DifficultySpec::ai_combat_strength`] a test table put there for
    /// something else than the rung (`gene_screen --rival-mod rhai-5-live`). A rule that
    /// asks what the difficulty gives takes it off. 0 in every shipped rung.
    #[serde(skip)]
    pub ai_strength_not_the_rungs: f64,
    /// Percentage added to AI experience awards.
    pub ai_xp_pct: f64,
    /// Random Eurekas and Inspirations granted to each AI on a new world era.
    ///
    /// Zero on every shipped rung, because Gathering Storm grants none. The
    /// base game attaches one a rung above Prince
    /// (`HIGH_DIFFICULTY_FREE_{TECH,CIVIC}_BOOSTS`), and both expansions take
    /// the attachment away: `DLC/Expansion2/Data/Expansion1_Leaders.xml:136`,
    /// `<Delete TraitType="TRAIT_LEADER_MAJOR_CIV"
    /// ModifierId="HIGH_DIFFICULTY_FREE_TECH_BOOSTS"/>`, and 137 for the civic
    /// one. A mod's `difficulties.json` can still set it, which plays the base
    /// game's rule. King to Deity carried 1 to 4 here until 2026-12-23.
    pub ai_era_boosts: usize,
    /// Extra units each AI receives on its start tile.
    pub ai_bonus_units: BTreeMap<String, usize>,
    /// Completed buildings a city already holds when a game at this rung
    /// opens, from the shipped `StartingBuildings` table's `MinDifficulty`
    /// gate.
    ///
    /// That table gates one row on difficulty — `BUILDING_WALLS`,
    /// `ERA_ANCIENT`, `DISTRICT_CITY_CENTER`, `MinorOnly = 1`,
    /// `MinDifficulty = DIFFICULTY_IMMORTAL` — so Immortal and Deity
    /// city-states open behind Ancient Walls and every rung below them opens
    /// behind none. **This runs the opposite way to every other field here:**
    /// the rest of the ladder hands its bonuses to the AI *major* seats, and
    /// this one hardens the minor seats the challenger has to take a city off.
    /// Leaving it out did not make CIVVIS's Immortal harder than the game's,
    /// it made it *easier*, which is the direction an audit does not look for.
    ///
    /// No rung grants a major civilization anything: every major-side row of
    /// the shipped table is keyed on the start era instead, and CIVVIS's
    /// Advanced Start deliberately does not grant them (`open_in_start_era`).
    pub starting_buildings: Vec<StartingBuildingSpec>,
    /// Flat Combat Strength added to every human unit.
    pub human_combat_strength: f64,
    /// Percentage added to human experience awards.
    pub human_xp_pct: f64,
    /// Extra Gold a human receives for clearing a Barbarian camp.
    pub human_camp_gold: f64,
    /// What this rung adds to the 8 Loyalty a turn a human's garrison is worth
    /// in a city they occupy: `LOW_DIFFICULTY_HUMAN_MARTIAL_LAW` +7 below
    /// Warlord, `HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW` -3 from Emperor up.
    pub human_garrison_loyalty: f64,
    /// Scales the size of barbarian raiding parties. Read at the level of
    /// whoever owns the city they go for (`Game::barbarian_level_against`); in
    /// a game nobody sits at, and at a measured table, at the Barbarians' own
    /// rung (`Game::barbarian_spec`, Emperor by default).
    #[serde(default = "done")]
    pub barb_force_scale: f64,
    /// Scales how long a camp waits between spawns.
    /// `BarbarianAttackForces.SpawnRate` is 2 for every band up to Emperor and
    /// 1 from Immortal, so the top band would assemble its forces twice as often.
    /// Kept as shipped, and read by nothing: the game logs a rate of 2 at Deity
    /// too, and its speed sets the pace (`docs/FIDELITY.md`, "Barbarian camps
    /// and soldiers, as logged").
    #[serde(default = "done")]
    pub barb_spawn_scale: f64,
    /// ⭐ THE FIELD CLOCK (2026-12-13): the Online-speed turn by which half of
    /// a live table's rival majors at this rung know each technology
    /// (`tools/civ6_barbarian_field.py --table`, 90 live Deity games).
    ///
    /// Shipped `BARBARIAN_TECH_PERCENT` (50) hands the Barbarians a
    /// technology once half the majors know it, and on a live table five of
    /// the six majors are the game's AI at this rung: the Barbarians of a
    /// Deity game fight with the Deity AIs' technology whatever our seat
    /// knows. A board whose majors do not play the rung has no such field.
    /// Every self-play tournament is one, six of our seats at Prince, and its
    /// Barbarians would know only what our own seats do. So at a measured
    /// table (`Game::fixed_barbarian_level`) the barbarian seat's rung
    /// (`Game::barbarian_spec`) brings its field's clock with it: a technology
    /// listed here is the Barbarians' from its turn on, beside whatever half
    /// the board's own majors know (`Game::barbarians_learn`). An ordinary
    /// game's Barbarians learn from its civilizations alone.
    ///
    /// Measured, not shipped: the game has no such table, it has the AIs.
    /// Empty on every rung nobody has measured, and only Deity has been.
    pub barb_field_techs: BTreeMap<String, u32>,
}

/// A game speed: everything a civilization buys with a stockpiled yield scales
/// by `cost_pct`, and the game runs for `turns` turns. Both are the values the
/// shipped `GameSpeeds.xml` uses (`CostMultiplier`, and the sum of that speed's
/// turn-length table).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SpeedSpec {
    pub name: String,
    pub order: usize,
    #[serde(default = "dhundred")]
    pub cost_pct: f64,
    #[serde(default = "dstandard_turns")]
    pub turns: u32,
}

/// One positive Historic Moment from the shipped ruleset. Era numbers use
/// [`ERA_NAMES`] indices. Minimum and maximum bounds are inclusive; an
/// obsolete era is exclusive, matching the game's `ObsoleteEra` column.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct HistoricMomentSpec {
    pub era_score: i64,
    pub minimum_game_era: Option<usize>,
    pub maximum_game_era: Option<usize>,
    pub obsolete_era: Option<usize>,
}

fn dhundred() -> f64 {
    100.0
}

fn dstandard_turns() -> u32 {
    500
}

struct AnyCacheEntry {
    type_id: std::any::TypeId,
    value: Box<dyn std::any::Any + Send + Sync>,
}

/// Type-erased `OnceLock` cache carried directly on [`Rules`] for derived
/// tables owned by downstream engine/AI modules (avoiding TLS lookups,
/// `RefCell` borrows, and `Arc::strong_count` refcount guards). Stores the
/// concrete [`std::any::TypeId`] beside the boxed value so hot-path reads check
/// the type inline without an indirect `dyn Any::type_id()` vtable call.
/// It is filled once and never emptied: changed rules are other [`Rules`].
pub struct DerivedAnyCache(std::sync::OnceLock<AnyCacheEntry>);

impl Default for DerivedAnyCache {
    #[inline]
    fn default() -> Self {
        Self(std::sync::OnceLock::new())
    }
}

impl DerivedAnyCache {
    #[inline(always)]
    pub fn get_or_init<T: Send + Sync + 'static>(&self, init: impl FnOnce() -> T) -> &T {
        let entry = match self.0.get() {
            Some(entry) => entry,
            None => self.init_slow(init),
        };
        assert!(
            entry.type_id == std::any::TypeId::of::<T>(),
            "DerivedAnyCache type mismatch"
        );
        // SAFETY: `entry.type_id == TypeId::of::<T>()` guarantees `entry.value`
        // was constructed via `Box::new::<T>(...)`, so its data pointer points
        // to a valid, initialized `T` borrowed for the lifetime of `&self`.
        unsafe { &*(&*entry.value as *const dyn std::any::Any as *const T) }
    }

    #[cold]
    #[inline(never)]
    fn init_slow<T: Send + Sync + 'static>(&self, init: impl FnOnce() -> T) -> &AnyCacheEntry {
        self.0.get_or_init(|| AnyCacheEntry {
            type_id: std::any::TypeId::of::<T>(),
            value: Box::new(init()),
        })
    }
}

/// The rules a game is played by: the [`RuleSheet`] that was loaded, read
/// straight through, and the tables the engine and the AI work out from it.
///
/// The tables are only right for the sheet they were worked out from, so the two
/// never part. Rules cannot be copied or changed as they stand: [`Rules::edit`]
/// gives its caller a sheet with no tables yet.
pub struct Rules {
    sheet: RuleSheet,
    id: u64,
    replacements: std::sync::OnceLock<SpecMap<Vec<Name>>>,
    bundle_index: std::sync::OnceLock<BundleIndex>,
    pub movement_tables: DerivedAnyCache,
    pub zoc_tables: DerivedAnyCache,
    pub embark_tables: DerivedAnyCache,
    pub worked_yield_tables: DerivedAnyCache,
    pub adjacency_tables: DerivedAnyCache,
    pub amenity_rule_tables: DerivedAnyCache,
    pub cs_type_cache: DerivedAnyCache,
    pub terrain_flags_table: DerivedAnyCache,
    pub unit_vision_table: DerivedAnyCache,
    pub governor_effect_table: DerivedAnyCache,
    pub unit_power_table: DerivedAnyCache,
    pub building_yield_table: DerivedAnyCache,
    pub citizen_rule_tables: DerivedAnyCache,
    pub policy_catalog: DerivedAnyCache,
    pub belief_effect_table: DerivedAnyCache,
    pub tourism_rule_tables: DerivedAnyCache,
    pub building_district_lookup: DerivedAnyCache,
    pub production_tables: DerivedAnyCache,
    pub imp_fortification_table: DerivedAnyCache,
    pub turn_unit_land_military: DerivedAnyCache,
    pub envelope_unit_flags: DerivedAnyCache,
    pub assessment_terrain_table: DerivedAnyCache,
    pub raider_unit_meta_table: DerivedAnyCache,
    pub science_road_boost_cache: DerivedAnyCache,
    pub waterway_rules_info: DerivedAnyCache,
    pub cached_boost_rules: DerivedAnyCache,
    pub site_rule_tables: DerivedAnyCache,
    pub research_tech_lookahead: DerivedAnyCache,
}

impl std::ops::Deref for Rules {
    type Target = RuleSheet;

    #[inline(always)]
    fn deref(&self) -> &RuleSheet {
        &self.sheet
    }
}

/// A ruleset as loaded, with the indexes made of it at load.
#[derive(Clone)]
pub struct RuleSheet {
    /// Deterministic fingerprint of the effective source JSON before derived
    /// indexes are built. Tournament evidence binds to this so changing a
    /// stock rule or a mod's contents cannot silently reuse an old baseline.
    source_fingerprint: String,
    pub terrains: SpecMap<TerrainSpec>,
    pub features: SpecMap<FeatureSpec>,
    pub resources: SpecMap<ResourceSpec>,
    pub improvements: SpecMap<ImprovementSpec>,
    pub units: SpecMap<UnitSpec>,
    pub districts: SpecMap<DistrictSpec>,
    pub buildings: SpecMap<BuildingSpec>,
    pub wonders: SpecMap<WonderSpec>,
    pub great_people: SpecMap<GreatPersonSpec>,
    pub governors: SpecMap<GovernorSpec>,
    pub projects: SpecMap<ProjectSpec>,
    pub techs: SpecMap<TechSpec>,
    pub civics: SpecMap<TechSpec>,
    pub governments: SpecMap<GovSpec>,
    pub policies: SpecMap<PolicySpec>,
    pub promotions: SpecMap<PromotionSpec>,
    /// Named, recursively composable modifier bundles. Entries are flattened
    /// and cycle-free by the time a [`Rules`] value is constructed.
    pub modifiers: SpecMap<ModifierSpec>,
    pub beliefs: BeliefsData,
    pub civs: SpecMap<CivSpec>,
    pub agendas: SpecMap<AgendaSpec>,
    pub difficulties: SpecMap<DifficultySpec>,
    /// ⭐ THE CHEAT SCALE PAST DEITY (operator, 2026-12-08: "add a lv 5 and lv
    /// 6 on the cheat scale (so what a lv 9 ai and a lv 10 ai would cheat
    /// at)"). The scale of cheating counts the steps of AI bonus over Prince:
    /// 0 at Prince to 4 at Deity are `difficulties`' own rungs, and the game
    /// ships no rung past Deity, so 5 and 6 live here: the same shipped
    /// per-step amounts carried one and two steps on (`data/cheat_scale.json`,
    /// `order` 8 and 9). These are never a game's difficulty: `difficulties`
    /// stays the game's eight rungs, which the AI behaviours, the lobby and
    /// the fidelity audit all read. They are only ever a SEAT's bonus package
    /// (`Game::seat_cheat_levels`, [`Rules::cheat_rung`]), so only the `ai_*`
    /// fields mean anything on them.
    pub cheat_scale: SpecMap<DifficultySpec>,
    pub speeds: SpecMap<SpeedSpec>,
    /// Constants of the game that a rules mod may change.
    pub parameters: Parameters,
    pub abilities: Abilities,
    /// Tribal village reward tables, the shipped seven categories.
    pub goody_huts: SpecMap<BTreeMap<String, GoodyRewardSpec>>,
    /// Per-era constants from the shipped Eras table, keyed by ERA_NAMES.
    pub eras: SpecMap<EraSpec>,
    /// The shipped WMDs table. Blast radius, fallout duration and ICBM range
    /// all drive `Action::WmdStrike` — launched from an unpillaged Missile
    /// Silo or carried by a `wmd_capable` unit — and the per-turn Gold
    /// maintenance is charged every turn a device is stockpiled.
    pub wmds: SpecMap<WmdSpec>,
    /// Gathering Storm's random-disaster classes and their tuning.
    pub disasters: SpecMap<DisasterSpec>,
    /// Rise & Fall's Dedications, both halves.
    pub dedications: SpecMap<DedicationSpec>,
    /// Every positive Historic Moment supported by the engine, including the
    /// six Monopoly and Corporations mode moments absent from the base GS
    /// `Moments` table.
    pub historic_moments: SpecMap<HistoricMomentSpec>,
    /// The city-state seats this ruleset can hand out, in seating order.
    pub city_states: CityStateRoster,
    /// Per-effect technology and civic sources, compiled when loading a ruleset.
    /// One lookup retrieves both lists. Each keeps node order so technologies
    /// are accumulated before civics without changing floating-point results.
    pub tree_effects: SpecMap<TreeEffectSources>,
    /// Every node a given node depends on, however far back.
    ///
    /// Asking whether one technology leads to another used to walk the
    /// prerequisite graph from the target every time, re-exploring nodes that
    /// several paths reach. The closure is taken once instead.
    pub tech_ancestors: SpecMap<BTreeSet<String>>,
    /// Rocketry and every technology it depends on. The victory planner
    /// counts how many of them each civilization holds, many times a turn.
    pub rocketry_path: Vec<Name>,
    /// For each technology, in the order of `techs`: the places in `techs` of
    /// itself and of every technology it depends on.
    pub tech_paths: Vec<Vec<u16>>,
    pub civic_ancestors: SpecMap<BTreeSet<String>>,
    /// Which effect keys each family of specs declares at all.
    pub effect_index: EffectIndex,
}

/// The effect keys each family of specs actually grants something towards.
///
/// Every path that collects a numeric modifier ends in `spec.effects.get(key)`
/// over some family — a player's policies, their cities' buildings, the
/// wonders they have built, a Governor's promotions. A key that no spec in the
/// family declares can only contribute `None`, so the whole sweep is a
/// guaranteed zero. Asking the family first turns the common answer into one
/// lookup instead of a walk over every city, building or roster entry.
///
/// Built once with the ruleset, alongside the inverted tree tables and for the
/// same reason. A mod overlay merges into the raw JSON before a [`Rules`] is
/// constructed, so the index covers modded content too.
#[derive(Clone, Default)]
pub struct EffectIndex {
    pub policies: SpecMap<()>,
    pub civs: SpecMap<()>,
    pub buildings: SpecMap<()>,
    /// Effects with exactly one possible building in the loaded rules.
    /// A replacement or mod that grants the same effect removes this shortcut.
    pub sole_building: SpecMap<Name>,
    pub districts: SpecMap<()>,
    /// With the Wonders that grant it, a [`wonder_bit`] for each.
    pub wonders: SpecMap<u32>,
    pub beliefs: SpecMap<()>,
    pub governors: SpecMap<()>,
    /// The union of every family above, including the trees.
    ///
    /// This is what `Game::city_modifier_effect` and `modifier_grants_ability`
    /// are ruled out on, so it has to cover every *ruleset* source those two
    /// collect from — policies, the trees, civilization traits, buildings,
    /// districts, wonders, beliefs, pantheons and Governors. It deliberately
    /// does not cover families nothing collects this way (unit promotions,
    /// improvements, projects, Great People): a narrower union skips more.
    /// Add a family here the moment a collection path starts reading it, or
    /// that path will read a zero that is wrong.
    ///
    /// Runtime attachments are deliberately **absent**. `Rules::modifiers` is
    /// the one table swapped in after a ruleset is built — that is how a
    /// World Congress resolution installs an arbitrary bundle — so an index
    /// of it would go stale the moment it mattered. The collection paths
    /// instead fall through whenever the seat has any attachment at all,
    /// which needs no index and cannot be stale.
    pub any: SpecMap<()>,
    /// The selectors named by the three namespaced effect families.
    ///
    /// `building_yield:<building>:<yield>` and its two siblings are assembled
    /// with [`format!`] at the call site, so asking whether the key exists
    /// costs an allocation before the lookup can even miss. These sets are
    /// keyed on the selector alone, which the caller already holds borrowed,
    /// so the common "nothing modifies this" answer costs nothing.
    pub building_yield_selectors: SpecMap<()>,
    pub unit_purchase_selectors: SpecMap<()>,
    pub granted_abilities: SpecMap<()>,
    /// Whether any policy card gives Recon units sight. Sight is asked for every
    /// unit at every step, and no card of the shipped rules touches it.
    pub recon_sight_card: bool,
}

impl EffectIndex {
    #[inline]
    pub fn policies(&self, effect: &str) -> bool {
        self.policies.contains_key(effect)
    }
    #[inline]
    pub fn civs(&self, effect: &str) -> bool {
        self.civs.contains_key(effect)
    }
    #[inline]
    pub fn buildings(&self, effect: &str) -> bool {
        self.buildings.contains_key(effect)
    }
    #[inline]
    pub fn districts(&self, effect: &str) -> bool {
        self.districts.contains_key(effect)
    }
    #[inline]
    pub fn wonders(&self, effect: &str) -> bool {
        self.wonders.contains_key(effect)
    }
    #[inline]
    pub fn beliefs(&self, effect: &str) -> bool {
        self.beliefs.contains_key(effect)
    }
    #[inline]
    pub fn governors(&self, effect: &str) -> bool {
        self.governors.contains_key(effect)
    }
    /// Whether anything at all in the ruleset grants this effect.
    #[inline]
    pub fn any(&self, effect: &str) -> bool {
        self.any.contains_key(effect)
    }
    /// Whether any modifier changes the yields a named building produces.
    #[inline]
    pub fn modifies_building_yields(&self, selector: &str) -> bool {
        self.building_yield_selectors.contains_key(selector)
    }
    /// Whether any modifier discounts the purchase of a named unit.
    #[inline]
    pub fn discounts_unit_purchase(&self, selector: &str) -> bool {
        self.unit_purchase_selectors.contains_key(selector)
    }
    /// Whether any modifier grants a named ability.
    #[inline]
    pub fn grants_ability(&self, ability: &str) -> bool {
        self.granted_abilities.contains_key(ability)
    }
}

/// Collect a whole family before building its lookup tables. Each separate
/// SpecMap insertion rebuilds both the hash table and the name slots. A
/// rival loading Standard or Rise and Fall pays for that work in Lua.
fn effect_key_set<'a>(keys: impl Iterator<Item = &'a String>) -> SpecMap<()> {
    keys.map(|key| (Name::new(key), ())).collect()
}

/// The bit that stands for a Wonder in a set of them. Two Wonders may share one, so a set
/// without the bit has no such Wonder and a set with it may have another.
#[inline]
pub fn wonder_bit(wonder: Name) -> u32 {
    1 << (wonder.id() % 32)
}

fn shuffle_strings(values: &mut [Name], rng: &mut Rng) {
    for index in (1..values.len()).rev() {
        let other = rng.below(index + 1);
        values.swap(index, other);
    }
}

/// Join two adjacent randomized columns with the smallest bipartite graph
/// that gives every node on both sides an edge. Used for civics and custom
/// trees without the Gathering Storm technology ending.
fn connect_random_layers(
    parents: &[Name],
    children: &[Name],
    rng: &mut Rng,
    requirements: &mut BTreeMap<Name, Vec<Name>>,
) -> Result<(), String> {
    if parents.is_empty() || children.is_empty() {
        return Err("a randomized research column is empty".to_string());
    }
    let mut parents = parents.to_vec();
    let mut children = children.to_vec();
    shuffle_strings(&mut parents, rng);
    shuffle_strings(&mut children, rng);
    for index in 0..parents.len().max(children.len()) {
        let parent = &parents[index % parents.len()];
        let child = &children[index % children.len()];
        let prerequisites = requirements
            .get_mut(child)
            .ok_or_else(|| format!("randomized child {child:?} is not in the layout"))?;
        if !prerequisites.contains(parent) {
            prerequisites.push(*parent);
        }
    }
    Ok(())
}

/// The preceding-era nodes a randomized tree's first column hangs from: those
/// marked `random_tree_root`, or, when the era marks none, every leaf of it (a
/// node with no fixed child). A mark outside that era is an error.
fn random_tree_roots(
    kind: &str,
    tree: &SpecMap<TechSpec>,
    previous_era: usize,
) -> Result<BTreeSet<Name>, String> {
    let fixed_parents: BTreeSet<Name> = tree
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .flat_map(|(_, spec)| spec.requires.iter().copied())
        .collect();
    let leaves: BTreeSet<Name> = tree
        .iter()
        .filter(|(name, spec)| spec.era == previous_era && !fixed_parents.contains(*name))
        .map(|(name, _)| *name)
        .collect();
    if leaves.is_empty() {
        return Err(format!(
            "randomized {kind} tree has no leaves in its preceding era"
        ));
    }
    let mut roots = BTreeSet::new();
    for (name, spec) in tree.iter().filter(|(_, spec)| spec.random_tree_root) {
        if spec.era != previous_era || spec.random_prereqs {
            return Err(format!(
                "{kind} {name:?} is marked a randomized-tree root outside the preceding era"
            ));
        }
        roots.insert(*name);
    }
    Ok(if roots.is_empty() { leaves } else { roots })
}

fn random_tree_layout(
    kind: &str,
    tree: &SpecMap<TechSpec>,
    rng: &mut Rng,
) -> Result<BTreeMap<Name, TreeLayoutEntry>, String> {
    let randomized: Vec<Name> = tree
        .iter()
        .filter(|(_, spec)| spec.random_prereqs)
        .map(|(name, _)| *name)
        .collect();
    if randomized.is_empty() {
        return Ok(BTreeMap::new());
    }

    let eras: BTreeSet<usize> = randomized.iter().map(|name| tree[name].era).collect();
    if eras.len() != 1 {
        return Err(format!(
            "randomized {kind} nodes span more than one era: {eras:?}"
        ));
    }
    let randomized_era = *eras.iter().next().unwrap();
    let previous_era = tree
        .values()
        .filter(|spec| spec.era < randomized_era)
        .map(|spec| spec.era)
        .max()
        .ok_or_else(|| format!("randomized {kind} tree has no preceding era"))?;

    let mut regular = Vec::new();
    let mut gateways = Vec::new();
    let mut terminals = Vec::new();
    for name in &randomized {
        let spec = &tree[name];
        if !spec.requires.is_empty() {
            return Err(format!(
                "randomized {kind} {name:?} also carries fixed prerequisites"
            ));
        }
        if spec.repeatable {
            if !spec.random_costs.is_empty() {
                return Err(format!(
                    "repeatable randomized {kind} {name:?} carries column costs"
                ));
            }
            terminals.push(*name);
        } else if spec.random_costs.is_empty() {
            gateways.push(*name);
        } else if spec.random_costs.len() == 2 {
            regular.push(*name);
        } else {
            return Err(format!(
                "randomized {kind} {name:?} needs exactly two column costs"
            ));
        }
    }
    if regular.len() < 2 {
        return Err(format!(
            "randomized {kind} tree needs at least two column nodes"
        ));
    }
    if gateways.len() > 1 || terminals.len() != 1 {
        return Err(format!(
            "randomized {kind} tree needs one repeatable terminal and at most one gateway"
        ));
    }

    // The first randomized column hangs from the preceding era's marked roots
    // (`TechSpec::random_tree_root`), or from every leaf of that era when it
    // marks none. Gathering Storm's technologies take theirs by price instead
    // (`future_technology::column_before`).
    let roots: Vec<Name> = random_tree_roots(kind, tree, previous_era)?
        .into_iter()
        .collect();

    shuffle_strings(&mut regular, rng);
    let future = future_technology::applies(kind, regular.len(), &gateways, &terminals);
    let first_len = if future {
        future_technology::first_count(regular.len(), rng)
    } else if regular.len() == 2 {
        1
    } else {
        2 + rng.below(regular.len() - 2)
    };
    let (first, second) = regular.split_at(first_len);
    let mut requirements: BTreeMap<Name, Vec<Name>> =
        randomized.iter().map(|name| (*name, Vec::new())).collect();
    if future {
        future_technology::connect(
            tree,
            previous_era,
            first,
            second,
            gateways[0],
            rng,
            &mut requirements,
        );
    } else {
        connect_random_layers(&roots, first, rng, &mut requirements)?;
        connect_random_layers(first, second, rng, &mut requirements)?;
    }

    let terminal = terminals.pop().unwrap();
    if let Some(gateway) = gateways.pop() {
        if !future {
            requirements.insert(gateway, second.to_vec());
        }
        requirements.insert(terminal, vec![gateway]);
    } else {
        requirements.insert(terminal, second.to_vec());
    }

    let first: BTreeSet<&str> = first.iter().map(|name| name.as_str()).collect();
    let mut layout = BTreeMap::new();
    for name in randomized {
        let spec = &tree[&name];
        let cost = if spec.random_costs.is_empty() {
            spec.cost
        } else if first.contains(name.as_str()) {
            spec.random_costs[0]
        } else {
            spec.random_costs[1]
        };
        let mut requires = requirements.remove(&name).unwrap_or_default();
        requires.sort();
        requires.dedup();
        layout.insert(name, TreeLayoutEntry { cost, requires });
    }
    Ok(layout)
}

pub fn apply_tree_layout(
    kind: &str,
    tree: &mut SpecMap<TechSpec>,
    layout: &BTreeMap<Name, TreeLayoutEntry>,
) -> Result<(), String> {
    let expected: BTreeSet<Name> = tree
        .iter()
        .filter(|(_, spec)| spec.random_prereqs)
        .map(|(name, _)| *name)
        .collect();
    let actual: BTreeSet<Name> = layout.keys().copied().collect();
    if expected != actual {
        return Err(format!(
            "saved randomized {kind} nodes do not match the active ruleset"
        ));
    }

    let randomized_era = expected
        .iter()
        .map(|name| tree[name].era)
        .max()
        .ok_or_else(|| format!("saved randomized {kind} tree is empty"))?;
    let previous_era = tree
        .values()
        .filter(|spec| spec.era < randomized_era)
        .map(|spec| spec.era)
        .max()
        .ok_or_else(|| format!("saved randomized {kind} tree has no preceding era"))?;
    let fixed_parents: BTreeSet<Name> = tree
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .flat_map(|(_, spec)| spec.requires.iter().copied())
        .collect();
    let previous_leaves: BTreeSet<Name> = tree
        .iter()
        .filter(|(name, spec)| spec.era == previous_era && !fixed_parents.contains(*name))
        .map(|(name, _)| *name)
        .collect();

    let mut first = BTreeSet::new();
    let mut second = BTreeSet::new();
    let mut gateways = Vec::new();
    let mut terminals = Vec::new();
    for (name, entry) in layout {
        let spec = tree
            .get(name)
            .ok_or_else(|| format!("saved randomized {kind} {name:?} is unknown"))?;
        if entry.cost <= 0.0 {
            return Err(format!(
                "saved randomized {kind} {name:?} has invalid cost {}",
                entry.cost
            ));
        }
        if spec.repeatable {
            if entry.cost != spec.cost {
                return Err(format!(
                    "saved randomized {kind} terminal {name:?} has invalid cost {}",
                    entry.cost
                ));
            }
            terminals.push(*name);
        } else if spec.random_costs.is_empty() {
            if entry.cost != spec.cost {
                return Err(format!(
                    "saved randomized {kind} gateway {name:?} has invalid cost {}",
                    entry.cost
                ));
            }
            gateways.push(*name);
        } else if spec.random_costs.len() != 2 {
            return Err(format!(
                "randomized {kind} {name:?} does not define exactly two column costs"
            ));
        } else if entry.cost == spec.random_costs[0] {
            first.insert(*name);
        } else if entry.cost == spec.random_costs[1] {
            second.insert(*name);
        } else {
            return Err(format!(
                "saved randomized {kind} {name:?} has invalid cost {}",
                entry.cost
            ));
        }
        let unique: BTreeSet<&str> = entry.requires.iter().map(|name| name.as_str()).collect();
        if unique.len() != entry.requires.len() {
            return Err(format!(
                "saved randomized {kind} {name:?} repeats a prerequisite"
            ));
        }
        for prerequisite in &entry.requires {
            if prerequisite == name || !tree.contains_key(prerequisite) {
                return Err(format!(
                    "saved randomized {kind} {name:?} has invalid prerequisite {prerequisite:?}"
                ));
            }
        }
    }
    let future =
        future_technology::applies(kind, first.len() + second.len(), &gateways, &terminals);
    if (!future && (first.is_empty() || second.is_empty()))
        || terminals.len() != 1
        || gateways.len() > 1
    {
        return Err(format!(
            "saved randomized {kind} tree does not contain two columns, one terminal, and at most one gateway"
        ));
    }

    let validate_layer = |children: &BTreeSet<Name>,
                          parents: &BTreeSet<Name>,
                          require_all: bool,
                          label: &str|
     -> Result<(), String> {
        let mut used = BTreeSet::new();
        for child in children {
            let requires: BTreeSet<Name> = layout[child].requires.iter().cloned().collect();
            if requires.is_empty() || !requires.is_subset(parents) {
                return Err(format!(
                    "saved randomized {kind} {label} node {child:?} has prerequisites outside the preceding column"
                ));
            }
            used.extend(requires);
        }
        if require_all && used != *parents {
            return Err(format!(
                "saved randomized {kind} {label} column leaves a preceding node disconnected"
            ));
        }
        Ok(())
    };
    // A layout saved before the roots were marked hangs from every leaf; it
    // still loads, so a saved game keeps the tree it was played on.
    let roots = random_tree_roots(kind, tree, previous_era)?;
    let initial = if first.is_empty() { &second } else { &first };
    let final_column = if second.is_empty() { &first } else { &second };
    // A tree saved before the columns were ordered by price (2027-01-02) is held
    // to the older shape below.
    if future
        && future_technology::fits(
            tree,
            previous_era,
            layout,
            [&first, &second],
            gateways[0],
            terminals[0],
        )
    {
        install_tree_layout(tree, layout);
        return Ok(());
    }
    validate_layer(initial, &roots, !future, "first-column").or_else(|error| {
        if roots == previous_leaves {
            Err(error)
        } else {
            validate_layer(initial, &previous_leaves, true, "first-column")
        }
    })?;
    if !first.is_empty() && !second.is_empty() {
        validate_layer(&second, &first, !future, "second-column")?;
    }

    let terminal = terminals.pop().unwrap();
    let terminal_requires: BTreeSet<Name> = layout[&terminal].requires.iter().cloned().collect();
    if let Some(gateway) = gateways.pop() {
        let gateway_requires: BTreeSet<Name> = layout[&gateway].requires.iter().cloned().collect();
        if gateway_requires.is_empty()
            || !gateway_requires.is_subset(final_column)
            || (!future && gateway_requires != *final_column)
            || terminal_requires != BTreeSet::from([gateway])
        {
            return Err(format!(
                "saved randomized {kind} gateway and terminal do not close the last column"
            ));
        }
    } else if terminal_requires != second {
        return Err(format!(
            "saved randomized {kind} terminal does not close the second column"
        ));
    }

    install_tree_layout(tree, layout);
    Ok(())
}

fn install_tree_layout(tree: &mut SpecMap<TechSpec>, layout: &BTreeMap<Name, TreeLayoutEntry>) {
    for (name, entry) in layout {
        let spec = tree
            .get_interned_mut(*name)
            .expect("the randomized tree entry was just checked");
        spec.cost = entry.cost;
        spec.requires = entry.requires.clone();
    }
}

/// The transitive prerequisites of every node in a tree.
pub fn ancestry(nodes: &SpecMap<TechSpec>) -> SpecMap<BTreeSet<String>> {
    let mut ancestry: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, spec) in nodes.iter() {
        let mut reached: BTreeSet<String> = BTreeSet::new();
        let mut pending: Vec<&str> = spec.requires.iter().map(|name| name.as_str()).collect();
        while let Some(node) = pending.pop() {
            // A node several paths reach is only followed once, which is also
            // what keeps a malformed cyclic tree from spinning here.
            if !reached.insert(node.to_string()) {
                continue;
            }
            if let Some(parent) = nodes.get(node) {
                pending.extend(parent.requires.iter().map(|name| name.as_str()));
            }
        }
        ancestry.insert(name.to_string(), reached);
    }
    SpecMap::from(ancestry)
}

/// The technologies and civics that give one effect, and how much each gives.
#[derive(Clone, Default)]
pub struct TreeEffectSources {
    pub techs: Vec<(Name, f64)>,
    pub civics: Vec<(Name, f64)>,
}

impl TreeEffectSources {
    /// What the effect comes to for a player with these technologies and civics:
    /// one running total, technologies first.
    #[inline]
    pub fn worth(&self, techs: &NameSet, civics: &NameSet) -> f64 {
        let techs = self.techs.iter().filter(|(tech, _)| techs.contains(tech));
        let civics = (self.civics.iter()).filter(|(civic, _)| civics.contains(civic));
        techs.chain(civics).map(|(_, amount)| amount).sum()
    }
}

/// Both trees turned round: from an effect to what gives it, in the order of the trees.
fn effect_sources(
    techs: &SpecMap<TechSpec>,
    civics: &SpecMap<TechSpec>,
) -> SpecMap<TreeEffectSources> {
    let mut sources: BTreeMap<String, TreeEffectSources> = BTreeMap::new();
    for (tech, spec) in techs {
        for (effect, amount) in &spec.effects {
            let effect = sources.entry(effect.clone()).or_default();
            effect.techs.push((*tech, *amount));
        }
    }
    for (civic, spec) in civics {
        for (effect, amount) in &spec.effects {
            let effect = sources.entry(effect.clone()).or_default();
            effect.civics.push((*civic, *amount));
        }
    }
    SpecMap::from(sources)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct WmdSpec {
    pub blast_radius: i32,
    pub fallout_duration: u32,
    pub icbm_strike_range: i32,
    pub maintenance: f64,
}

/// The shipped per-era ladder: Great Person recruitment base cost, embarked
/// unit combat strength, and the warmonger weight of a declaration.
#[derive(Clone, Serialize, Deserialize)]
pub struct EraSpec {
    pub great_person_base_cost: f64,
    pub embarked_strength: f64,
    #[serde(default)]
    pub warmonger_points: f64,
    /// Shipped `Eras_XP1.LiberatedEnvoys`: how many Envoys liberating a
    /// city-state in this era grants its liberator.
    #[serde(default)]
    pub liberated_envoys: u32,
}

/// One tribal village reward: its selection weight within the rolled
/// category, the earliest turn it appears, whether it needs a founded city,
/// and what it grants.
#[derive(Clone, Serialize, Deserialize)]
pub struct GoodyRewardSpec {
    pub weight: i64,
    #[serde(default)]
    pub min_turn: u32,
    #[serde(default)]
    pub requires_city: bool,
    /// Shipped `RequiresUnit`: only for a village a unit walked into.
    #[serde(default)]
    pub requires_unit: bool,
    #[serde(default)]
    pub reward: BTreeMap<String, f64>,
}

/// One severity's `RandomEvent_Damages` rows from `Expansion2_RandomEvents.xml`:
/// on every tile the disaster reaches, each is rolled on its own.
///
/// A Category 4 hurricane destroys an improvement 25% of the time and
/// otherwise pillages it half the time; it pillages a district 15% of the time
/// and each of its buildings 40%; it harms only ships. Its Category 5 sister
/// pillages everything it does not destroy, drowns a civilian one time in five
/// and wounds every unit, at sea worse. A single pillage roll used to take the
/// improvement, the district and all its buildings at once and wound every
/// unit alike.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DisasterDamage {
    /// `IMPROVEMENT_DESTROYED`: the improvement is gone, not pillaged.
    #[serde(default)]
    pub improvement_destroyed: f64,
    /// `IMPROVEMENT_PILLAGED`, for an improvement that was not destroyed.
    #[serde(default)]
    pub improvement_pillaged: f64,
    /// `DISTRICT_PILLAGED`.
    #[serde(default)]
    pub district_pillaged: f64,
    /// `BUILDING_PILLAGED`, rolled for each building on the tile.
    #[serde(default)]
    pub building_pillaged: f64,
    /// `CoastalLowlandPercentage`: the improvement and district pillage chance
    /// on a coastal lowland, where it is higher than the rows above.
    #[serde(default)]
    pub coastal_lowland_pillaged: f64,
    /// `UNIT_KILLED_CIVILIAN`.
    #[serde(default)]
    pub civilian_killed: f64,
    /// `POPULATION_LOSS`: the citizen working the tile dies. A City Center is
    /// always worked. See `Game::citizen_at_work`.
    #[serde(default)]
    pub citizen_killed: f64,
    /// `CITY_GARRISON`: the chance, then the least and most HP a City Center on
    /// the tile loses.
    #[serde(default)]
    pub city_garrison: [f64; 3],
    /// `CITY_WALLS`, in the same shape, rolled apart from the garrison.
    #[serde(default)]
    pub city_walls: [f64; 3],
    /// `UNIT_DAMAGE_LAND`: the chance, then the least and most HP taken.
    #[serde(default)]
    pub land_units: [f64; 3],
    /// `UNIT_DAMAGE_NAVAL`, in the same shape.
    #[serde(default)]
    pub naval_units: [f64; 3],
}

impl DisasterDamage {
    /// The HP a land unit caught in it expects to lose.
    pub fn expected_land_damage(&self) -> f64 {
        let [chance, least, most] = self.land_units;
        chance * (least + most) / 2.0
    }

    /// The same rows with every chance half, but the one on a coastal lowland.
    fn halved(self) -> DisasterDamage {
        let wound = |[own, least, most]: [f64; 3]| [half_a_chance(own), least, most];
        DisasterDamage {
            improvement_destroyed: half_a_chance(self.improvement_destroyed),
            improvement_pillaged: half_a_chance(self.improvement_pillaged),
            district_pillaged: half_a_chance(self.district_pillaged),
            building_pillaged: half_a_chance(self.building_pillaged),
            coastal_lowland_pillaged: self.coastal_lowland_pillaged,
            civilian_killed: half_a_chance(self.civilian_killed),
            citizen_killed: half_a_chance(self.citizen_killed),
            city_garrison: wound(self.city_garrison),
            city_walls: wound(self.city_walls),
            land_units: wound(self.land_units),
            naval_units: wound(self.naval_units),
        }
    }

    /// The same rows on the outer ring of the worst eruptions, each with
    /// `ExtraRangePercentage` in place of its own chance.
    pub fn on_the_outer_ring(self, chance: f64) -> DisasterDamage {
        let one = |own: f64| if own > 0.0 { chance } else { 0.0 };
        let wound = |[own, least, most]: [f64; 3]| [one(own), least, most];
        DisasterDamage {
            improvement_destroyed: one(self.improvement_destroyed),
            improvement_pillaged: one(self.improvement_pillaged),
            district_pillaged: one(self.district_pillaged),
            building_pillaged: one(self.building_pillaged),
            coastal_lowland_pillaged: one(self.coastal_lowland_pillaged),
            civilian_killed: one(self.civilian_killed),
            citizen_killed: one(self.citizen_killed),
            city_garrison: wound(self.city_garrison),
            city_walls: wound(self.city_walls),
            land_units: wound(self.land_units),
            naval_units: wound(self.naval_units),
        }
    }
}

/// Half a chance the way the game halves it: in whole percents, rounded down.
fn half_a_chance(chance: f64) -> f64 {
    f64::from((chance * 100.0).round() as i32 / 2) / 100.0
}

/// What an eruption does at a volcano that is a Natural Wonder, by severity from
/// the mildest. The game gives Vesuvius, Kilimanjaro and Eyjafjallajokull rows of
/// their own. The fields are those of [`DisasterSpec`], which they replace.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct EruptionRows {
    pub damage: Vec<DisasterDamage>,
    pub fertility_chance: Vec<f64>,
    pub fertility_production_chance: Vec<f64>,
    pub fertility_science_chance: Vec<f64>,
    pub fertility_culture_chance: Vec<f64>,
    pub outer_ring: Vec<f64>,
}

/// One Gathering Storm random-disaster class.
///
/// The numbers are the shipped `Expansion2_RandomEvents.xml` rows; how the engine
/// counts them is `Game::disaster_wheel`. `per_game` is for a ruleset without
/// those rows. Every per-severity list is indexed by severity tier minus one.
/// Civ VI rolls three tiers for floods and eruptions and two for droughts and
/// storms.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DisasterSpec {
    pub per_game: f64,
    /// Expected occurrences per game at each `--disasters` setting, indexed by
    /// that setting (0 Minimal, 1 Light, 2 Moderate, 3 Heavy, 4 Hyperreal), when
    /// the class has the shipped `RandomEvent_Frequencies` rows. A class with
    /// this list uses it in place of `per_game` times the generic intensity
    /// ladder; an absent list keeps that ladder.
    #[serde(default)]
    pub per_intensity: Vec<f64>,
    /// The shipped `RandomEvent_Frequencies` rows one by one: at each
    /// `--disasters` setting (indexed as [`Self::per_intensity`]), the
    /// expected occurrences per game of each severity, mildest first. A class
    /// with these rows takes its rate from their sum and its severity from
    /// their shares, in place of `per_intensity` and the generic weighting
    /// toward the mild end: Gathering Storm's Moderate setting has 15
    /// Category 4 hurricanes to 3 Category 5, not 2 to 1.
    #[serde(default)]
    pub per_intensity_tiers: Vec<Vec<f64>>,
    /// The same table for a volcano that is a Natural Wonder, by its feature.
    /// The game gives each of the three its own rows: Vesuvius only ever has
    /// the worst eruption.
    #[serde(default)]
    pub natural_wonders: BTreeMap<Name, Vec<Vec<f64>>>,
    /// How much likelier each severity grows with every degree the world has
    /// warmed (`RandomEvents.ChanceIncreasePerDegree`), as a share: 0.5 is
    /// half as likely again. An absent list is a class that does not care.
    #[serde(default)]
    pub warming: Vec<f64>,
    #[serde(default = "one_u8")]
    pub severities: u8,
    /// What each severity does to a tile it reaches, mildest first: the
    /// shipped `RandomEvent_Damages` rows. See [`DisasterDamage`].
    #[serde(default)]
    pub damage: Vec<DisasterDamage>,
    /// The only improvements it harms (`RandomEvent_PillagedImprovements`),
    /// which is a drought's list. Empty for the classes that harm any.
    #[serde(default)]
    pub improvements: Vec<Name>,
    /// Chance an affected tile gains a permanent point of FOOD fertility.
    ///
    /// Taken from `RandomEvent_Yields` in `Expansion2_RandomEvents.xml`, whose
    /// rows are per yield type and not one rate for "fertility": the same
    /// eruption that has a 50% chance of leaving Food has a separate 25% chance
    /// of leaving Production, and they are rolled apart. See
    /// [`Self::fertility_production_chance`].
    #[serde(default)]
    pub fertility_chance: Vec<f64>,
    /// Chance an affected tile gains a permanent point of PRODUCTION fertility,
    /// the `YIELD_PRODUCTION` half of `RandomEvent_Yields`.
    ///
    /// ⚠ `Tile::disaster_production` has been summed into a tile's yields since
    /// the disasters shipped and **nothing ever wrote it**: fertility was
    /// modelled as Food alone, so a plot the game paid 3 Food 3 Production
    /// after an eruption was paid 3 Food 2 Production here. An absent list
    /// reads as zero, which is what every ruleset older than this field meant.
    #[serde(default)]
    pub fertility_production_chance: Vec<f64>,
    /// `YIELD_SCIENCE` and `YIELD_CULTURE` of the same table: only the worse
    /// eruptions leave Science, and only Vesuvius leaves Culture.
    #[serde(default)]
    pub fertility_science_chance: Vec<f64>,
    #[serde(default)]
    pub fertility_culture_chance: Vec<f64>,
    /// The chance of each kind of damage one ring further out
    /// (`RandomEvent_Damages.ExtraRangePercentage`), on the two settings that
    /// have such a ring (`RealismSettings.ExtraRange`).
    #[serde(default)]
    pub outer_ring: Vec<f64>,
    /// The rows of a volcano that is a Natural Wonder, by its feature.
    #[serde(default)]
    pub wonder_rows: BTreeMap<Name, EruptionRows>,
    /// The same two chances where `RandomEvent_Yields` rates the ground's
    /// features apart: a flood leaves Food most readily on Plains Floodplains
    /// and Production on Grassland ones. Ground without a row gains nothing.
    #[serde(default)]
    pub fertility_by_feature: BTreeMap<Name, FertilityChances>,
    /// Share of those chances lost where infrastructure held the water back
    /// (`RandomEvents.MitigatedYieldReduction`).
    #[serde(default)]
    pub mitigated_fertility_loss: f64,
    /// Turns the effect persists — droughts linger, storms drift.
    #[serde(default)]
    pub duration: Vec<u32>,
    /// Movement a storm spends on each turn after its first
    /// (`RandomEvents.Movement`): one at sea, two on land.
    #[serde(default)]
    pub movement: u32,
    /// Tiles a storm covers at once (`RandomEvents.Hexes`), by severity. In
    /// place of `radius`, because 3 is no disc.
    #[serde(default)]
    pub hexes: Vec<u32>,
    /// Tile radius of the affected area.
    #[serde(default)]
    pub radius: Vec<i32>,
    /// Terrains a storm or drought of this class starts on
    /// (`RandomEvent_Terrains`, whose hills are the same terrain here).
    #[serde(default)]
    pub terrains: Vec<Name>,
}

/// Chances per severity, mildest first, that one feature gains a permanent
/// point of Food and of Production. See [`DisasterSpec::fertility_by_feature`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FertilityChances {
    #[serde(default)]
    pub food: Vec<f64>,
    #[serde(default)]
    pub production: Vec<f64>,
}

impl DisasterSpec {
    /// A per-severity entry, clamped to the list the ruleset supplies so a
    /// short or absent list degrades to its last value rather than panicking.
    fn tier<T: Copy + Default>(list: &[T], severity: u8) -> T {
        if list.is_empty() {
            return T::default();
        }
        list[(severity.max(1) as usize - 1).min(list.len() - 1)]
    }

    /// What this severity does to a tile; nothing when the class has no rows.
    pub fn damage(&self, severity: u8) -> DisasterDamage {
        Self::tier(&self.damage, severity)
    }

    pub fn fertility_chance(&self, severity: u8) -> f64 {
        Self::tier(&self.fertility_chance, severity)
    }

    pub fn fertility_production_chance(&self, severity: u8) -> f64 {
        Self::tier(&self.fertility_production_chance, severity)
    }

    pub fn fertility_science_chance(&self, severity: u8) -> f64 {
        Self::tier(&self.fertility_science_chance, severity)
    }

    pub fn fertility_culture_chance(&self, severity: u8) -> f64 {
        Self::tier(&self.fertility_culture_chance, severity)
    }

    /// See the field of this name.
    pub fn outer_ring(&self, severity: u8) -> f64 {
        Self::tier(&self.outer_ring, severity)
    }

    /// A storm's rows on its last turn, when every chance is half.
    pub fn on_a_storms_last_turn(&self) -> DisasterSpec {
        let mut spec = self.clone();
        for rows in &mut spec.damage {
            *rows = rows.halved();
        }
        for chances in [
            &mut spec.fertility_chance,
            &mut spec.fertility_production_chance,
            &mut spec.fertility_science_chance,
            &mut spec.fertility_culture_chance,
        ] {
            for chance in chances {
                *chance = half_a_chance(*chance);
            }
        }
        spec
    }

    /// An eruption's rows at the volcano `feature`: its own where it has them.
    pub fn erupting_from(&self, feature: Option<Name>) -> DisasterSpec {
        let mut spec = self.clone();
        if let Some(own) = feature.and_then(|feature| self.wonder_rows.get(&feature)) {
            let own = own.clone();
            spec.damage = own.damage;
            spec.fertility_chance = own.fertility_chance;
            spec.fertility_production_chance = own.fertility_production_chance;
            spec.fertility_science_chance = own.fertility_science_chance;
            spec.fertility_culture_chance = own.fertility_culture_chance;
            spec.outer_ring = own.outer_ring;
        }
        spec
    }

    /// Food and Production chances on ground carrying `feature`; zero where the
    /// class has no row for it.
    pub fn feature_fertility(&self, feature: Option<Name>, severity: u8) -> (f64, f64) {
        feature
            .and_then(|feature| self.fertility_by_feature.get(&feature))
            .map_or((0.0, 0.0), |chances| {
                (
                    Self::tier(&chances.food, severity),
                    Self::tier(&chances.production, severity),
                )
            })
    }

    pub fn duration(&self, severity: u8) -> u32 {
        Self::tier(&self.duration, severity)
    }

    pub fn radius(&self, severity: u8) -> i32 {
        Self::tier(&self.radius, severity)
    }

    pub fn hexes(&self, severity: u8) -> u32 {
        Self::tier(&self.hexes, severity)
    }

    /// See [`Self::warming`].
    pub fn warming(&self, severity: u8) -> f64 {
        Self::tier(&self.warming, severity)
    }
}

fn one_u8() -> u8 {
    1
}

/// One Rise & Fall Dedication. Every Dedication has two halves: the Normal-Age
/// one, which turns the behaviour it names into Era Score whatever age chose
/// it, and the Golden-Age one, which only a Golden or Heroic Age turns on.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DedicationSpec {
    /// Inclusive world-era span the Dedication can be chosen in, as indices
    /// into [`ERA_NAMES`].
    pub eras: (usize, usize),
    /// Era Score this Dedication pays for each named trigger.
    #[serde(default)]
    pub triggers: BTreeMap<String, i64>,
    /// The Normal-Age text, for clients and the Civilopedia.
    #[serde(default)]
    pub normal: String,
    /// The Golden-Age text. Its effects live in the engine.
    #[serde(default)]
    pub golden: String,
}

impl DedicationSpec {
    pub fn available_in(&self, era: usize) -> bool {
        era >= self.eras.0 && era <= self.eras.1
    }
}

/// One city-state seat: the identity a game stores, the shipped type whose
/// 1/3/6 Envoy thresholds it pays, and the Suzerain bonus it carries.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CityStateSpec {
    pub name: String,
    /// `scientific`, `cultural`, `religious`, `militaristic`, `industrial` or
    /// `trade` — the shipped `MinorCivBonuses` rows.
    #[serde(rename = "type")]
    pub kind: String,
    /// Engine key for the bespoke Suzerain bonus, absent for a seat that
    /// carries only its type bonus.
    #[serde(default)]
    pub bonus: Option<String>,
    /// Whether the engine actually implements `bonus`. A seat whose bonus is
    /// declared but unimplemented still pays its type bonus; this flag is what
    /// `every_declared_suzerain_bonus_is_implemented` reads so an unfinished
    /// entry cannot be mistaken for a working one.
    #[serde(default)]
    pub implemented: bool,
    /// Whether Civilization VI itself seats this city-state. The roster keeps
    /// names beyond the shipped 48 so the largest maps have distinct
    /// identities to hand out.
    #[serde(default)]
    pub shipped: bool,
    /// The shipped Suzerain text, for clients and the Civilopedia.
    #[serde(default)]
    pub effect: String,
    /// `StartBias*` rows. Three shipped city-states have any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_bias: Option<StartBias>,
    /// Where this city-state really stood, in the WGS84 degrees
    /// `data/leader_roster.json` already uses for a civilization's homeland.
    /// True Start Earth seats it here; every other script ignores the position
    /// but the selector still reads it, to keep a game's city-states spread
    /// across the world rather than piled into one region.
    ///
    /// ⚠ OPTIONAL, AND DELIBERATELY NOT A `TrueStartPoint` WITH A `Default`.
    /// `CityStateSpec` derives `Default`, so a flattened point would make a
    /// roster row that forgot its coordinates read as 0°N 0°E — the Gulf of
    /// Guinea, a real place a thousand miles from anywhere this roster names,
    /// and indistinguishable from a genuine answer. A mod overlay that omits
    /// them should fall back to the regional model, so absence is a state the
    /// data can hold and `site()` is the only way to ask.
    ///
    /// Four sites carry two names apiece — Visby/Wisby, Turku City/Abo,
    /// Bandar Brunei/Brunei, Ayutthaya/Ayutthaya City — and both entries hold
    /// the same real coordinates, because that is what is true of them.
    /// Declining to seat both is the selector's job, not the datum's.
    #[serde(default)]
    pub latitude: Option<f64>,
    #[serde(default)]
    pub longitude: Option<f64>,
}

impl CityStateSpec {
    /// The real site, when the roster carries one.
    pub fn site(&self) -> Option<crate::leader_roster::TrueStartPoint> {
        match (self.latitude, self.longitude) {
            (Some(latitude), Some(longitude)) => Some(crate::leader_roster::TrueStartPoint {
                latitude,
                longitude,
            }),
            _ => None,
        }
    }
}

/// The city-state roster in seating order.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CityStateRoster {
    pub roster: Vec<CityStateSpec>,
}

/// Every ruleset file the engine ships, by the name a mod overlay uses.
///
/// The non-wasm table keeps direct `../data/*.json` paths so
/// `tools/rules_fingerprint.py` reads the authoritative list verbatim; the
/// `wasm32` build embeds whitespace-minified copies from `build.rs` whose
/// parsed values and `source_fingerprint()` are identical.
#[cfg(not(target_arch = "wasm32"))]
pub const DATA_FILES: [(&str, &str); 33] = [
    ("terrains", include_str!("../../../data/terrains.json")),
    ("features", include_str!("../../../data/features.json")),
    ("resources", include_str!("../../../data/resources.json")),
    (
        "improvements",
        include_str!("../../../data/improvements.json"),
    ),
    ("units", include_str!("../../../data/units.json")),
    ("districts", include_str!("../../../data/districts.json")),
    ("buildings", include_str!("../../../data/buildings.json")),
    ("wonders", include_str!("../../../data/wonders.json")),
    (
        "great_people",
        include_str!("../../../data/great_people.json"),
    ),
    ("governors", include_str!("../../../data/governors.json")),
    ("projects", include_str!("../../../data/projects.json")),
    ("techs", include_str!("../../../data/techs.json")),
    ("civics", include_str!("../../../data/civics.json")),
    (
        "governments",
        include_str!("../../../data/governments.json"),
    ),
    ("policies", include_str!("../../../data/policies.json")),
    ("promotions", include_str!("../../../data/promotions.json")),
    ("modifiers", include_str!("../../../data/modifiers.json")),
    ("beliefs", include_str!("../../../data/beliefs.json")),
    ("civs", include_str!("../../../data/civs.json")),
    ("agendas", include_str!("../../../data/agendas.json")),
    (
        "difficulties",
        include_str!("../../../data/difficulties.json"),
    ),
    (
        "cheat_scale",
        include_str!("../../../data/cheat_scale.json"),
    ),
    ("speeds", include_str!("../../../data/speeds.json")),
    ("goody_huts", include_str!("../../../data/goody_huts.json")),
    ("eras", include_str!("../../../data/eras.json")),
    ("wmds", include_str!("../../../data/wmds.json")),
    (
        "tree_effects",
        include_str!("../../../data/tree_effects.json"),
    ),
    ("disasters", include_str!("../../../data/disasters.json")),
    (
        "dedications",
        include_str!("../../../data/dedications.json"),
    ),
    (
        "historic_moments",
        include_str!("../../../data/historic_moments.json"),
    ),
    (
        "city_states",
        include_str!("../../../data/city_states.json"),
    ),
    ("parameters", include_str!("../../../data/parameters.json")),
    ("abilities", include_str!("../../../data/abilities.json")),
];

#[cfg(target_arch = "wasm32")]
pub const DATA_FILES: [(&str, &str); 33] = [
    (
        "terrains",
        include_str!(concat!(env!("OUT_DIR"), "/data/terrains.json")),
    ),
    (
        "features",
        include_str!(concat!(env!("OUT_DIR"), "/data/features.json")),
    ),
    (
        "resources",
        include_str!(concat!(env!("OUT_DIR"), "/data/resources.json")),
    ),
    (
        "improvements",
        include_str!(concat!(env!("OUT_DIR"), "/data/improvements.json")),
    ),
    (
        "units",
        include_str!(concat!(env!("OUT_DIR"), "/data/units.json")),
    ),
    (
        "districts",
        include_str!(concat!(env!("OUT_DIR"), "/data/districts.json")),
    ),
    (
        "buildings",
        include_str!(concat!(env!("OUT_DIR"), "/data/buildings.json")),
    ),
    (
        "wonders",
        include_str!(concat!(env!("OUT_DIR"), "/data/wonders.json")),
    ),
    (
        "great_people",
        include_str!(concat!(env!("OUT_DIR"), "/data/great_people.json")),
    ),
    (
        "governors",
        include_str!(concat!(env!("OUT_DIR"), "/data/governors.json")),
    ),
    (
        "projects",
        include_str!(concat!(env!("OUT_DIR"), "/data/projects.json")),
    ),
    (
        "techs",
        include_str!(concat!(env!("OUT_DIR"), "/data/techs.json")),
    ),
    (
        "civics",
        include_str!(concat!(env!("OUT_DIR"), "/data/civics.json")),
    ),
    (
        "governments",
        include_str!(concat!(env!("OUT_DIR"), "/data/governments.json")),
    ),
    (
        "policies",
        include_str!(concat!(env!("OUT_DIR"), "/data/policies.json")),
    ),
    (
        "promotions",
        include_str!(concat!(env!("OUT_DIR"), "/data/promotions.json")),
    ),
    (
        "modifiers",
        include_str!(concat!(env!("OUT_DIR"), "/data/modifiers.json")),
    ),
    (
        "beliefs",
        include_str!(concat!(env!("OUT_DIR"), "/data/beliefs.json")),
    ),
    (
        "civs",
        include_str!(concat!(env!("OUT_DIR"), "/data/civs.json")),
    ),
    (
        "agendas",
        include_str!(concat!(env!("OUT_DIR"), "/data/agendas.json")),
    ),
    (
        "difficulties",
        include_str!(concat!(env!("OUT_DIR"), "/data/difficulties.json")),
    ),
    (
        "cheat_scale",
        include_str!(concat!(env!("OUT_DIR"), "/data/cheat_scale.json")),
    ),
    (
        "speeds",
        include_str!(concat!(env!("OUT_DIR"), "/data/speeds.json")),
    ),
    (
        "goody_huts",
        include_str!(concat!(env!("OUT_DIR"), "/data/goody_huts.json")),
    ),
    (
        "eras",
        include_str!(concat!(env!("OUT_DIR"), "/data/eras.json")),
    ),
    (
        "wmds",
        include_str!(concat!(env!("OUT_DIR"), "/data/wmds.json")),
    ),
    (
        "tree_effects",
        include_str!(concat!(env!("OUT_DIR"), "/data/tree_effects.json")),
    ),
    (
        "disasters",
        include_str!(concat!(env!("OUT_DIR"), "/data/disasters.json")),
    ),
    (
        "dedications",
        include_str!(concat!(env!("OUT_DIR"), "/data/dedications.json")),
    ),
    (
        "historic_moments",
        include_str!(concat!(env!("OUT_DIR"), "/data/historic_moments.json")),
    ),
    (
        "city_states",
        include_str!(concat!(env!("OUT_DIR"), "/data/city_states.json")),
    ),
    (
        "parameters",
        include_str!(concat!(env!("OUT_DIR"), "/data/parameters.json")),
    ),
    (
        "abilities",
        include_str!(concat!(env!("OUT_DIR"), "/data/abilities.json")),
    ),
];

fn add_effects(target: &mut BTreeMap<String, f64>, source: &BTreeMap<String, f64>) {
    for (effect, value) in source {
        *target.entry(effect.clone()).or_insert(0.0) += value;
    }
}

/// Resolve the modifier graph into bundles that contain no further links.
fn resolve_modifiers(source: &SpecMap<ModifierSpec>) -> Result<SpecMap<ModifierSpec>, String> {
    fn resolve_one(
        name: &str,
        source: &SpecMap<ModifierSpec>,
        resolved: &mut BTreeMap<String, ModifierSpec>,
        stack: &mut Vec<String>,
    ) -> Result<ModifierSpec, String> {
        if let Some(spec) = resolved.get(name) {
            return Ok(spec.clone());
        }
        let Some(spec) = source.get(name) else {
            let owner = stack.last().map(|name| name.as_str()).unwrap_or("ruleset");
            return Err(format!("modifier {owner} attaches missing modifier {name}"));
        };
        spec.requirements.validate(name)?;
        if let Some(start) = stack.iter().position(|entry| entry == name) {
            let mut cycle = stack[start..].to_vec();
            cycle.push(name.to_string());
            return Err(format!("modifier attachment cycle: {}", cycle.join(" -> ")));
        }

        stack.push(name.to_string());
        let mut effects = spec.effects.clone();
        compile_modifier_selectors(name, spec, &mut effects)?;
        for attached in &spec.modifiers {
            let nested = resolve_one(attached, source, resolved, stack)?;
            if nested.collection != spec.collection || !nested.requirements.is_empty() {
                return Err(format!("modifier {name} cannot flatten contextual attachment {attached}; nested modifiers must use the parent collection and no requirements"));
            }
            add_effects(&mut effects, &nested.effects);
        }
        stack.pop();

        let flat = ModifierSpec {
            effects,
            building_yields: BTreeMap::new(),
            unit_purchase_discount_pct: BTreeMap::new(),
            rock_band_level_district: BTreeMap::new(),
            tourism_bomb_district: BTreeMap::new(),
            rock_band_level_improvement: BTreeMap::new(),
            tourism_bomb_improvement: BTreeMap::new(),
            abilities: BTreeSet::new(),
            promotions: BTreeSet::new(),
            modifiers: Vec::new(),
            collection: spec.collection,
            requirements: spec.requirements.clone(),
        };
        resolved.insert(name.to_string(), flat.clone());
        Ok(flat)
    }

    let mut resolved = BTreeMap::new();
    for name in source.keys() {
        resolve_one(name, source, &mut resolved, &mut Vec::new())?;
    }
    Ok(resolved.into())
}

/// Expand `modifiers: [..]` on any rules object into its local effect map.
/// Walking raw JSON keeps the primitive available uniformly to buildings,
/// policies, technologies, beliefs, promotions, and mod-defined content
/// without adding a parallel attachment field to every individual spec.
fn expand_modifier_attachments(
    file: &str,
    value: &mut serde_json::Value,
    modifiers: &SpecMap<ModifierSpec>,
) -> Result<(), String> {
    fn walk(
        value: &mut serde_json::Value,
        path: &str,
        modifiers: &SpecMap<ModifierSpec>,
    ) -> Result<(), String> {
        match value {
            serde_json::Value::Array(values) => {
                for (index, value) in values.iter_mut().enumerate() {
                    walk(value, &format!("{path}[{index}]"), modifiers)?;
                }
            }
            serde_json::Value::Object(object) => {
                let attached = object.remove("modifiers");
                for (name, value) in object.iter_mut() {
                    walk(value, &format!("{path}.{name}"), modifiers)?;
                }
                let Some(attached) = attached else {
                    return Ok(());
                };
                let serde_json::Value::Array(attached) = attached else {
                    return Err(format!("{path}.modifiers must be an array of names"));
                };
                let effects = object
                    .entry("effects".to_string())
                    .or_insert_with(|| serde_json::Value::Object(Default::default()));
                let Some(effects) = effects.as_object_mut() else {
                    return Err(format!("{path}.effects must be an object"));
                };
                for reference in attached {
                    let Some(name) = reference.as_str() else {
                        return Err(format!("{path}.modifiers must contain only names"));
                    };
                    let Some(modifier) = modifiers.get(name) else {
                        return Err(format!("{path} attaches missing modifier {name}"));
                    };
                    if modifier.collection != ModifierCollection::Player
                        || !modifier.requirements.is_empty()
                    {
                        return Err(format!("{path} attaches contextual modifier {name}; use a runtime player attachment instead"));
                    }
                    for (effect, value) in &modifier.effects {
                        let previous = effects
                            .get(effect)
                            .and_then(serde_json::Value::as_f64)
                            .unwrap_or(0.0);
                        let Some(sum) = serde_json::Number::from_f64(previous + value) else {
                            return Err(format!("{path}.{effect} is not a finite effect"));
                        };
                        effects.insert(effect.clone(), serde_json::Value::Number(sum));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    walk(value, &format!("{file}.json"), modifiers)
}

/// The ruleset every `Rules::embedded()` call sees. It is the shipped data
/// until a mod overlay is installed, which can only happen once, before a
/// game exists. Keeping it here rather than threading a ruleset through every
/// call site is what lets a save deserialize without knowing about mods.
/// Behind a handle, so that games share this one copy.
static ACTIVE: OnceLock<Arc<Rules>> = OnceLock::new();

/// The JSON the active ruleset was built from, kept so a per-game overlay can
/// merge onto the same data a mod already changed instead of onto the shipped
/// files underneath it. Absent until mods are installed, which is the ordinary
/// checkout: there the shipped values are the active ones.
static ACTIVE_VALUES: OnceLock<BTreeMap<String, serde_json::Value>> = OnceLock::new();

/// The active ruleset with each pick of overlays a lobby can ask for merged
/// on, built at most once per process and shared exactly like the stock one.
/// See [`Rules::variant`].
static VARIANTS: [OnceLock<Arc<Rules>>; 2 * crate::setup::BaseRuleset::ALL.len()] =
    [const { OnceLock::new() }; 2 * crate::setup::BaseRuleset::ALL.len()];

/// Native builds read the files in the checkout. WebAssembly reads the
/// same files with insignificant whitespace removed by the build script.
macro_rules! overlay_files {
    ($folder:literal, $($file:literal),* $(,)?) => {
        [$((
            $file,
            {
                #[cfg(target_arch = "wasm32")]
                { include_str!(concat!(env!("OUT_DIR"), "/mods/", $folder, "/", $file, ".json")) }
                #[cfg(not(target_arch = "wasm32"))]
                { include_str!(concat!("../../../mods/", $folder, "/", $file, ".json")) }
            },
        )),*]
    };
}

/// Supported BBG Expanded and BBM features, applied after the BBG overlay.
pub const CPL_PRACTICE_FILES: &[(&str, &str)] = &overlay_files!(
    "cpl-practice",
    "governors",
    "resources",
    "improvements",
    "districts",
    "buildings",
    "features",
    "units",
    "civs",
    "parameters",
    "civics",
    "tree_effects",
    "modifiers",
);

/// The Modified Future Era, as the same kind of JSON overlay any mod is.
///
/// It is embedded from `mods/modified-future-era/` rather than copied into
/// `data/`, so there is one source of truth for it: the lobby setting loads
/// these rules, and `--mods mods/modified-future-era` loads the same folder
/// off disk. Growing it is editing those files, not this array.
pub const FUTURE_ERA_MODIFIED_FILES: [(&str, &str); 2] =
    overlay_files!("modified-future-era", "projects", "resources",);

/// The numbers of Better Balanced Game, embedded from
/// `mods/better-balanced-game/` the same way: `tools/civ6_bbg_overlay.py`
/// writes that folder.
pub const BETTER_BALANCED_GAME_FILES: [(&str, &str); 25] = overlay_files!(
    "better-balanced-game",
    "abilities",
    "beliefs",
    "buildings",
    "civics",
    "civs",
    "dedications",
    "disasters",
    "districts",
    "features",
    "goody_huts",
    "governments",
    "governors",
    "great_people",
    "improvements",
    "modifiers",
    "parameters",
    "policies",
    "projects",
    "promotions",
    "resources",
    "techs",
    "terrains",
    "tree_effects",
    "units",
    "wonders",
);

/// What Rise and Fall does otherwise than Gathering Storm, and the base game
/// otherwise than both. `tools/civ6_older_rules_overlay.py` writes the folders
/// from the installed game's own files.
pub const RISE_AND_FALL_FILES: [(&str, &str); 26] = overlay_files!(
    "rise-and-fall",
    "abilities",
    "beliefs",
    "buildings",
    "civics",
    "civs",
    "dedications",
    "difficulties",
    "disasters",
    "districts",
    "features",
    "goody_huts",
    "governments",
    "governors",
    "great_people",
    "historic_moments",
    "improvements",
    "modifiers",
    "parameters",
    "policies",
    "projects",
    "promotions",
    "resources",
    "techs",
    "tree_effects",
    "units",
    "wonders",
);
pub const STANDARD_RULES_FILES: [(&str, &str); 26] = overlay_files!(
    "standard-rules",
    "abilities",
    "beliefs",
    "buildings",
    "civics",
    "civs",
    "dedications",
    "difficulties",
    "disasters",
    "districts",
    "features",
    "goody_huts",
    "governments",
    "governors",
    "great_people",
    "historic_moments",
    "improvements",
    "modifiers",
    "parameters",
    "policies",
    "projects",
    "promotions",
    "resources",
    "techs",
    "tree_effects",
    "units",
    "wonders",
);

/// Merge one embedded overlay into a ruleset's JSON.
fn merge_embedded(
    values: &mut BTreeMap<String, serde_json::Value>,
    what: &str,
    files: &[(&str, &str)],
) {
    for (file, text) in files {
        let overlay: serde_json::Value = serde_json::from_str(text)
            .unwrap_or_else(|error| panic!("{what}'s {file}.json is malformed: {error}"));
        let base = values
            .get_mut(*file)
            .unwrap_or_else(|| panic!("{what} overlays unknown file {file}.json"));
        crate::mods::merge(base, overlay)
            .unwrap_or_else(|error| panic!("cannot merge {what}'s {file}.json: {error}"));
    }
}

impl From<RuleSheet> for Rules {
    fn from(sheet: RuleSheet) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        Self {
            sheet,
            id: MADE.fetch_add(1, Ordering::Relaxed),
            replacements: std::sync::OnceLock::new(),
            bundle_index: std::sync::OnceLock::new(),
            movement_tables: DerivedAnyCache::default(),
            zoc_tables: DerivedAnyCache::default(),
            embark_tables: DerivedAnyCache::default(),
            worked_yield_tables: DerivedAnyCache::default(),
            adjacency_tables: DerivedAnyCache::default(),
            amenity_rule_tables: DerivedAnyCache::default(),
            cs_type_cache: DerivedAnyCache::default(),
            terrain_flags_table: DerivedAnyCache::default(),
            unit_vision_table: DerivedAnyCache::default(),
            governor_effect_table: DerivedAnyCache::default(),
            unit_power_table: DerivedAnyCache::default(),
            building_yield_table: DerivedAnyCache::default(),
            citizen_rule_tables: DerivedAnyCache::default(),
            policy_catalog: DerivedAnyCache::default(),
            belief_effect_table: DerivedAnyCache::default(),
            tourism_rule_tables: DerivedAnyCache::default(),
            building_district_lookup: DerivedAnyCache::default(),
            production_tables: DerivedAnyCache::default(),
            imp_fortification_table: DerivedAnyCache::default(),
            turn_unit_land_military: DerivedAnyCache::default(),
            envelope_unit_flags: DerivedAnyCache::default(),
            assessment_terrain_table: DerivedAnyCache::default(),
            raider_unit_meta_table: DerivedAnyCache::default(),
            science_road_boost_cache: DerivedAnyCache::default(),
            waterway_rules_info: DerivedAnyCache::default(),
            cached_boost_rules: DerivedAnyCache::default(),
            site_rule_tables: DerivedAnyCache::default(),
            research_tech_lookahead: DerivedAnyCache::default(),
        }
    }
}

impl Rules {
    /// BBG moves the Railroad to Scientific Theory and removes its Coal cost.
    pub fn railroad_iron_only(&self) -> bool {
        self.techs.get("scientific_theory").is_some_and(|tech| {
            tech.effects
                .get("railroad_iron_only")
                .copied()
                .unwrap_or(0.)
                > 0.
        })
    }

    pub fn railroad_tech(&self) -> Name {
        if self.railroad_iron_only() {
            crate::name!("scientific_theory")
        } else {
            crate::name!("steam_power")
        }
    }

    /// The rules held here, to be changed.
    ///
    /// The holder gets rules of their own: nobody else who holds these sees the
    /// change, and no table worked out from the old rules outlives it, whether it
    /// is kept in [`Rules`] or in a store that knows rules by their address. The
    /// indexes made at load ([`RuleSheet::index_tech_ancestors`] and the like)
    /// come along as they were.
    pub fn edit(rules: &mut Arc<Rules>) -> &mut RuleSheet {
        *rules = Arc::new(Rules::from(rules.sheet.clone()));
        let rules = Arc::get_mut(rules).expect("nobody else holds rules just made");
        &mut rules.sheet
    }

    /// A number no other rules of this process have had, for a store that keeps
    /// what it read in them. An address is used again once its rules are gone.
    #[inline]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The units that some civilization or leader fields in place of `unit`, in
    /// the order of `units`.
    #[inline]
    pub fn replacements_of(&self, unit: Name) -> &[Name] {
        let replacements = self.replacements.get_or_init(|| {
            let mut replacements: BTreeMap<Name, Vec<Name>> = BTreeMap::new();
            for (&name, spec) in &self.units {
                if let Some(base) = spec.replaces {
                    replacements.entry(base).or_default().push(name);
                }
            }
            replacements.into_iter().collect()
        });
        replacements.get_interned(unit).map_or(&[], Vec::as_slice)
    }

    /// What each bundle of `modifiers` names. `modifiers` is the table a
    /// World Congress resolution replaces mid-game, and that is an edit
    /// ([`Rules::edit`]): the rules it leaves have this to work out again.
    #[inline]
    pub fn bundle_index(&self) -> &BundleIndex {
        self.bundle_index
            .get_or_init(|| BundleIndex::of(&self.sheet.modifiers))
    }
}

impl RuleSheet {
    /// The unhandicapped rung's `order`: the zero of the scale of cheating.
    fn fair_order(&self) -> usize {
        self.difficulties.get("prince").map_or(3, |spec| spec.order)
    }

    /// ⭐ The rung whose AI bonuses stand at `level` on the scale of cheating:
    /// that many steps over Prince. 0 is Prince (nothing), 1 to 4 are King to
    /// Deity off the game's own ladder, and 5 and 6 are the two steps past
    /// Deity off `cheat_scale` (Lv 9 and Lv 10). `None` past the top of the
    /// scale. Only the `ai_*` fields are the seat's: see `cheat_scale`.
    pub fn cheat_rung(&self, level: usize) -> Option<&DifficultySpec> {
        let order = self.fair_order() + level;
        self.difficulties
            .values()
            .chain(self.cheat_scale.values())
            .find(|spec| spec.order == order)
    }

    /// The top of the scale of cheating: 6 with the shipped data.
    pub fn top_cheat_level(&self) -> usize {
        self.difficulties
            .values()
            .chain(self.cheat_scale.values())
            .map(|spec| spec.order)
            .max()
            .unwrap_or(0)
            .saturating_sub(self.fair_order())
    }

    /// Stable identity of the effective rules data. The algorithm name is
    /// part of the value so a future fingerprint upgrade is an explicit
    /// protocol change rather than an accidental mismatch.
    pub fn source_fingerprint(&self) -> &str {
        &self.source_fingerprint
    }
}

impl Rules {
    /// The active ruleset — shipped data unless mods were installed.
    pub fn embedded() -> Rules {
        Rules::from(Rules::shared().sheet.clone())
    }

    /// The active ruleset, shared rather than copied.
    ///
    /// A game holds the whole ruleset, and the AI's tactical search clones a
    /// game for every branch it examines. Copying several hundred specs —
    /// each with its own strings and lists — for a search that never writes
    /// to any of them was the largest single cost in a simulated turn.
    pub fn shared() -> Arc<Rules> {
        ACTIVE.get_or_init(|| Arc::new(Rules::shipped())).clone()
    }

    /// Record the JSON an installed ruleset was built from. Called once by
    /// [`crate::mods::activate`]; without it the shipped files are the active
    /// ones, which is what an unmodded checkout has.
    pub fn record_active_values(values: BTreeMap<String, serde_json::Value>) {
        let _ = ACTIVE_VALUES.set(values);
    }

    /// The JSON behind the active ruleset: the shipped files, with any
    /// installed mod already merged into them.
    pub fn active_values() -> BTreeMap<String, serde_json::Value> {
        ACTIVE_VALUES
            .get()
            .cloned()
            .unwrap_or_else(Rules::shipped_values)
    }

    /// The active ruleset with the overlays these two lobby settings name.
    ///
    /// They merge onto [`Rules::active_values`] rather than onto the shipped
    /// files, so a game played with a mod and one of them gets both rather
    /// than silently losing the mod.
    fn variant(
        base_ruleset: crate::setup::BaseRuleset,
        future_era: crate::setup::FutureEra,
    ) -> Arc<Rules> {
        use crate::setup::BaseRuleset;
        let overlay: Option<(&str, &[(&str, &str)])> = match base_ruleset {
            BaseRuleset::Civ6 => None,
            BaseRuleset::Bbg | BaseRuleset::CplPractice => {
                Some(("Better Balanced Game", &BETTER_BALANCED_GAME_FILES))
            }
            BaseRuleset::RiseAndFall => Some(("Rise and Fall", &RISE_AND_FALL_FILES)),
            BaseRuleset::Standard => Some(("the base game", &STANDARD_RULES_FILES)),
        };
        let modified = future_era == crate::setup::FutureEra::Modified;
        if overlay.is_none() && !modified {
            return Self::shared();
        }
        VARIANTS[base_ruleset as usize * 2 + usize::from(modified)]
            .get_or_init(|| {
                let mut values = Rules::active_values();
                if let Some((what, files)) = overlay {
                    merge_embedded(&mut values, what, files);
                }
                if base_ruleset == BaseRuleset::CplPractice {
                    merge_embedded(&mut values, "CPL practice", CPL_PRACTICE_FILES);
                }
                if modified {
                    merge_embedded(
                        &mut values,
                        "the Modified Future Era",
                        &FUTURE_ERA_MODIFIED_FILES,
                    );
                }
                Arc::new(
                    Rules::from_values(values)
                        .unwrap_or_else(|error| panic!("a lobby's ruleset does not load: {error}")),
                )
            })
            .clone()
    }

    /// The active ruleset plus the Modified Future Era.
    pub fn modified_future_era() -> Arc<Rules> {
        Self::variant(
            crate::setup::BaseRuleset::Civ6,
            crate::setup::FutureEra::Modified,
        )
    }

    /// The active ruleset as `base_ruleset` has it, with the classic Future Era.
    pub fn base(base_ruleset: crate::setup::BaseRuleset) -> Arc<Rules> {
        Self::variant(base_ruleset, crate::setup::FutureEra::Classic)
    }

    /// The active ruleset with Better Balanced Game's numbers.
    pub fn better_balanced_game() -> Arc<Rules> {
        Self::variant(
            crate::setup::BaseRuleset::Bbg,
            crate::setup::FutureEra::Classic,
        )
    }

    /// Build the immutable rules snapshot for one match. Gathering Storm's
    /// Future trees are the only rules rows that vary by game seed; cloning
    /// once here keeps that variation out of every hot-path query, while
    /// tactical/search clones continue to share the resulting [`Arc`].
    ///
    /// `base_ruleset` and `future_era` are the lobby settings that change the
    /// rules rather than the world, so they are resolved here too: the stock
    /// pair is the active ruleset unchanged, and the others merge Better
    /// Balanced Game's numbers, or the Moon's ore and the mass driver, onto it.
    pub fn for_game(
        seed: u64,
        saved: Option<&FutureTreeLayout>,
        base_ruleset: crate::setup::BaseRuleset,
        future_era: crate::setup::FutureEra,
    ) -> Arc<Rules> {
        let shared = Self::variant(base_ruleset, future_era);
        let layout = match saved {
            Some(layout) => layout.clone(),
            None => FutureTreeLayout::generate(&shared, seed)
                .unwrap_or_else(|error| panic!("cannot generate Future research trees: {error}")),
        };
        if layout.is_empty() {
            return shared;
        }
        let mut rules = shared.sheet.clone();
        apply_tree_layout("technology", &mut rules.techs, &layout.techs)
            .unwrap_or_else(|error| panic!("cannot install Future technology tree: {error}"));
        apply_tree_layout("civic", &mut rules.civics, &layout.civics)
            .unwrap_or_else(|error| panic!("cannot install Future civic tree: {error}"));
        rules.index_tech_ancestors();
        rules.civic_ancestors = ancestry(&rules.civics);
        Arc::new(rules.into())
    }
}

impl RuleSheet {
    /// Extract the generated part of a live rules snapshot for save/restore.
    /// Persisting the concrete graph means a future engine update cannot
    /// silently reroll an in-progress match.
    pub fn future_tree_layout(&self) -> FutureTreeLayout {
        let extract = |tree: &SpecMap<TechSpec>| {
            tree.iter()
                .filter(|(_, spec)| spec.random_prereqs)
                .map(|(name, spec)| {
                    (
                        *name,
                        TreeLayoutEntry {
                            cost: spec.cost,
                            requires: spec.requires.clone(),
                        },
                    )
                })
                .collect()
        };
        FutureTreeLayout {
            techs: extract(&self.techs),
            civics: extract(&self.civics),
        }
    }
}

impl Rules {
    /// The future technology tree a seat guesses before Civilization VI shows
    /// it: the randomized technologies' prerequisites and prices drawn again from
    /// `seed`, with every fixed technology unchanged.
    ///
    /// The live mirror is built on its own seed. On the live board, every
    /// node the host has not revealed carries the mirror's own draw
    /// (`Game::set_host_research_prerequisites`), and the host quotes only the
    /// nodes it has revealed. A simulated seat's view plans on this guess
    /// the same way (`Game::plan_on_the_shown_research_tree`).
    pub fn with_guessed_future_techs(&self, seed: u64) -> Rules {
        let mut rules = self.sheet.clone();
        let mut unseen = self.techs.clone();
        for (_, spec) in unseen.iter_mut() {
            if spec.random_prereqs {
                spec.requires.clear();
            }
        }
        let mut rng = Rng::new(seed ^ 0x5445_4348_5452_4545);
        let Ok(layout) = random_tree_layout("technology", &unseen, &mut rng) else {
            return rules.into();
        };
        for (name, entry) in layout {
            if let Some(spec) = rules.techs.get_mut(name) {
                spec.requires = entry.requires;
                spec.cost = entry.cost;
            }
        }
        rules.index_tech_ancestors();
        rules.into()
    }

    /// The shipped ruleset, ignoring any installed mods.
    pub fn shipped() -> Rules {
        Rules::from_values(Rules::shipped_values()).expect("the shipped ruleset is well formed")
    }

    /// The shipped data as raw JSON, which is what a mod overlay merges into.
    pub fn shipped_values() -> BTreeMap<String, serde_json::Value> {
        DATA_FILES
            .iter()
            .map(|(name, text)| {
                let value = serde_json::from_str(text)
                    .unwrap_or_else(|error| panic!("shipped {name}.json is malformed: {error}"));
                (name.to_string(), value)
            })
            .collect()
    }

    /// The shipped ruleset files with extra bundles merged into the imported
    /// modifier catalog.
    ///
    /// Tests used to hand `Rules::from_values` a `modifiers` map containing
    /// only their own fixture. That was harmless while `data/modifiers.json`
    /// was empty and is not now: the catalog is imported from the shipped
    /// `Modifiers` tables, and civics, technologies, wonders, districts,
    /// buildings, governments, promotions and Great People attach its bundles
    /// by name. Replacing it outright leaves every one of those references
    /// dangling, so the ruleset refuses to build and the fixture's own subject
    /// is never reached.
    #[doc(hidden)]
    pub fn shipped_values_with(bundles: serde_json::Value) -> BTreeMap<String, serde_json::Value> {
        let mut files = Rules::shipped_values();
        let catalog = files
            .get_mut("modifiers")
            .and_then(serde_json::Value::as_object_mut)
            .expect("the shipped modifier catalog is an object");
        let serde_json::Value::Object(bundles) = bundles else {
            panic!("test bundles must be a JSON object");
        };
        catalog.extend(bundles);
        files
    }

    /// Install a ruleset as the active one. Fails if a game has already read
    /// the ruleset, because half a game on one set of rules and half on
    /// another is not a state worth supporting.
    pub fn install(rules: Rules) -> Result<(), String> {
        ACTIVE
            .set(Arc::new(rules))
            .map_err(|_| "the ruleset is already in use and cannot be replaced".to_string())
    }

    /// Build a ruleset from raw JSON, one value per entry in [`DATA_FILES`].
    pub fn from_values(mut files: BTreeMap<String, serde_json::Value>) -> Result<Rules, String> {
        // BTreeMap and serde_json's default sorted object map make this byte
        // representation stable across processes. FNV-1a is used as a compact
        // change detector, not as a security boundary.
        let encoded = serde_json::to_vec(&files)
            .map_err(|error| format!("cannot fingerprint ruleset: {error}"))?;
        let mut fingerprint = 0xcbf29ce484222325u64;
        for byte in encoded {
            fingerprint ^= u64::from(byte);
            fingerprint = fingerprint.wrapping_mul(0x100000001b3);
        }
        let source_fingerprint = format!("fnv1a64:{fingerprint:016x}");

        fn take<T: serde::de::DeserializeOwned>(
            files: &mut BTreeMap<String, serde_json::Value>,
            name: &str,
        ) -> Result<T, String> {
            let value = files
                .remove(name)
                .ok_or_else(|| format!("ruleset is missing {name}.json"))?;
            serde_json::from_value(value).map_err(|error| format!("{name}.json: {error}"))
        }
        let modifiers = resolve_modifiers(&take(&mut files, "modifiers")?)?;
        for (name, value) in files.iter_mut() {
            expand_modifier_attachments(name, value, &modifiers)?;
        }
        let mut rules = RuleSheet {
            source_fingerprint,
            terrains: take(&mut files, "terrains")?,
            features: take(&mut files, "features")?,
            resources: take(&mut files, "resources")?,
            improvements: take(&mut files, "improvements")?,
            units: take(&mut files, "units")?,
            districts: take(&mut files, "districts")?,
            buildings: take(&mut files, "buildings")?,
            wonders: take(&mut files, "wonders")?,
            great_people: take(&mut files, "great_people")?,
            governors: take(&mut files, "governors")?,
            projects: take(&mut files, "projects")?,
            techs: take(&mut files, "techs")?,
            civics: take(&mut files, "civics")?,
            governments: take(&mut files, "governments")?,
            policies: take(&mut files, "policies")?,
            promotions: take(&mut files, "promotions")?,
            modifiers,
            beliefs: take(&mut files, "beliefs")?,
            civs: take(&mut files, "civs")?,
            agendas: take(&mut files, "agendas")?,
            difficulties: take(&mut files, "difficulties")?,
            // Absent from a hand-built bundle written before the file
            // existed: the scale then stops at the ladder's own top rung.
            cheat_scale: if files.contains_key("cheat_scale") {
                take(&mut files, "cheat_scale")?
            } else {
                SpecMap::default()
            },
            speeds: take(&mut files, "speeds")?,
            parameters: take(&mut files, "parameters")?,
            abilities: take(&mut files, "abilities")?,
            goody_huts: take(&mut files, "goody_huts")?,
            eras: take(&mut files, "eras")?,
            wmds: take(&mut files, "wmds")?,
            disasters: take(&mut files, "disasters")?,
            dedications: take(&mut files, "dedications")?,
            historic_moments: take(&mut files, "historic_moments")?,
            city_states: take(&mut files, "city_states")?,
            tree_effects: SpecMap::default(),
            tech_ancestors: SpecMap::default(),
            tech_paths: Vec::new(),
            rocketry_path: Vec::new(),
            civic_ancestors: SpecMap::default(),
            effect_index: EffectIndex::default(),
        };
        for (civ, spec) in &rules.civs {
            for name in &spec.contextual_modifiers {
                if !rules.modifiers.contains_key(name) {
                    return Err(format!(
                        "civs.json.{civ} attaches missing contextual modifier {name}"
                    ));
                }
            }
        }
        for (tech, spec) in &rules.techs {
            for name in &spec.contextual_modifiers {
                if !rules.modifiers.contains_key(name) {
                    return Err(format!(
                        "techs.json.{tech} attaches missing contextual modifier {name}"
                    ));
                }
            }
        }
        for (wonder, spec) in &rules.wonders {
            for name in &spec.contextual_modifiers {
                if !rules.modifiers.contains_key(name) {
                    return Err(format!(
                        "wonders.json.{wonder} attaches missing contextual modifier {name}"
                    ));
                }
            }
        }
        for (feature, spec) in &rules.features {
            for name in &spec.contextual_modifiers {
                if !rules.modifiers.contains_key(name) {
                    return Err(format!(
                        "features.json.{feature} attaches missing contextual modifier {name}"
                    ));
                }
            }
        }
        let effects: TreeEffectsData = take(&mut files, "tree_effects")?;
        for (node, values) in effects.techs {
            let spec = rules
                .techs
                .get_mut(&node)
                .ok_or_else(|| format!("tree_effects.json references missing technology {node}"))?;
            add_effects(&mut spec.effects, &values);
        }
        for (node, values) in effects.civics {
            let spec = rules
                .civics
                .get_mut(&node)
                .ok_or_else(|| format!("tree_effects.json references missing civic {node}"))?;
            add_effects(&mut spec.effects, &values);
        }
        if rules.has_ages() && rules.historic_moments.is_empty() {
            return Err("historic_moments.json contains no positive Moments".to_string());
        }
        for (moment, spec) in &rules.historic_moments {
            if !moment.starts_with("MOMENT_") || spec.era_score <= 0 {
                return Err(format!(
                    "historic_moments.json entry {moment} must be a positive MOMENT_* row"
                ));
            }
            for (field, era) in [
                ("minimum_game_era", spec.minimum_game_era),
                ("maximum_game_era", spec.maximum_game_era),
                ("obsolete_era", spec.obsolete_era),
            ] {
                if era.is_some_and(|era| era >= ERA_NAMES.len()) {
                    return Err(format!(
                        "historic_moments.json entry {moment} has invalid {field}"
                    ));
                }
            }
            if spec.minimum_game_era.unwrap_or(0)
                > spec.maximum_game_era.unwrap_or(ERA_NAMES.len() - 1)
                || spec.obsolete_era.is_some_and(|obsolete| {
                    obsolete <= spec.minimum_game_era.unwrap_or(0)
                        || spec
                            .maximum_game_era
                            .is_some_and(|maximum| maximum >= obsolete)
                })
            {
                return Err(format!(
                    "historic_moments.json entry {moment} has an empty era window"
                ));
            }
        }
        rules.index_tree_unlocks();
        rules.tree_effects = effect_sources(&rules.techs, &rules.civics);
        rules.index_tech_ancestors();
        rules.civic_ancestors = ancestry(&rules.civics);
        rules.effect_index = rules.build_effect_index();
        Ok(rules.into())
    }
}

impl RuleSheet {
    /// Each Great Person class's people, earliest era first and by id within
    /// an era: the order in which they come on offer. Worked out anew by each
    /// call: a game asks `Game::great_people_of`.
    pub fn great_people_by_kind(&self) -> SpecMap<Vec<Name>> {
        let mut by_kind: SpecMap<Vec<Name>> = SpecMap::new();
        for (id, spec) in self.great_people.iter() {
            match by_kind.get_mut(spec.kind.as_str()) {
                Some(people) => people.push(*id),
                None => {
                    by_kind.insert(spec.kind.clone(), vec![*id]);
                }
            }
        }
        for people in by_kind.values_mut() {
            people.sort_by_key_shared(|id| (self.great_people[*id].era, *id));
        }
        by_kind
    }

    /// Whether `building` is a wall ([`BuildingSpec::is_wall`]).
    pub fn is_wall(&self, building: Name) -> bool {
        let spec = self.buildings.get_interned(building);
        spec.is_some_and(BuildingSpec::is_wall)
    }

    /// The base family `district` replaces, following the chain. The
    /// ruleset-side twin of `Game::district_family`, which cannot be used here
    /// because no `Game` exists while the ruleset is still being built.
    pub fn district_family_of(&self, district: Name) -> Name {
        let mut current = district;
        for _ in 0..self.districts.len() {
            let Some(parent) = self
                .districts
                .get_interned(current)
                .and_then(|spec| spec.replaces)
            else {
                break;
            };
            current = parent;
        }
        current
    }

    /// Index which effect keys each family of specs declares. See
    /// [`EffectIndex`] for why the collection paths ask this first.
    fn build_effect_index(&self) -> EffectIndex {
        let mut sources = BTreeMap::new();
        for (building, spec) in &self.buildings {
            for (key, _) in spec.effects.iter_named() {
                sources
                    .entry(key)
                    .and_modify(|only| *only = None)
                    .or_insert(Some(*building));
            }
        }
        let mut wonders = BTreeMap::<Name, u32>::new();
        for (&wonder, spec) in &self.wonders {
            for (key, _) in spec.effects.iter_named() {
                *wonders.entry(key).or_default() |= wonder_bit(wonder);
            }
        }
        let beliefs = [
            &self.beliefs.pantheon,
            &self.beliefs.founder,
            &self.beliefs.follower,
            &self.beliefs.enhancer,
            &self.beliefs.worship,
        ];
        let index = EffectIndex {
            policies: effect_key_set(self.policies.values().flat_map(|spec| spec.effects.keys())),
            civs: effect_key_set(self.civs.values().flat_map(|spec| spec.effects.keys())),
            buildings: effect_key_set(self.buildings.values().flat_map(|spec| spec.effects.keys())),
            sole_building: sources
                .into_iter()
                .filter_map(|(key, only)| only.map(|building| (key.to_string(), building)))
                .collect(),
            districts: effect_key_set(self.districts.values().flat_map(|spec| spec.effects.keys())),
            wonders: wonders.into_iter().collect(),
            beliefs: effect_key_set(
                beliefs
                    .into_iter()
                    .flat_map(|table| table.values())
                    .flat_map(|spec| spec.effects.keys()),
            ),
            // A Governor grants through the title itself and through each
            // promotion its holder has taken.
            governors: effect_key_set(self.governors.values().flat_map(|spec| {
                spec.effects.keys().chain(
                    spec.promotions
                        .values()
                        .flat_map(|promotion| promotion.effects.keys()),
                )
            })),
            any: SpecMap::new(),
            building_yield_selectors: SpecMap::new(),
            unit_purchase_selectors: SpecMap::new(),
            granted_abilities: SpecMap::new(),
            recon_sight_card: false,
        };
        // The union has to include the trees, which are indexed by effect
        // already, even though no caller asks about them on their own.
        let any: SpecMap<()> = [
            &index.policies,
            &index.civs,
            &index.buildings,
            &index.districts,
            &index.beliefs,
            &index.governors,
        ]
        .into_iter()
        .flat_map(|family| family.keys())
        .chain(index.wonders.keys())
        .chain(self.tree_effects.keys())
        .map(|&key| (key, ()))
        .collect();
        // Split the three namespaced families back into the selectors they
        // name. A selector may not itself contain a colon — the modifier
        // compiler rejects that — so the shape of each key is exact.
        let mut building_yield_selectors = SpecMap::new();
        let mut unit_purchase_selectors = SpecMap::new();
        let mut granted_abilities = SpecMap::new();
        for key in any.keys() {
            if let Some(rest) = key.strip_prefix(BUILDING_YIELD_EFFECT_PREFIX) {
                if let Some((selector, _yield_type)) = rest.split_once(':') {
                    building_yield_selectors.insert(selector.to_string(), ());
                }
            } else if let Some(unit) = key.strip_prefix(UNIT_PURCHASE_EFFECT_PREFIX) {
                unit_purchase_selectors.insert(unit.to_string(), ());
            } else if let Some(ability) = key.strip_prefix(GRANT_ABILITY_EFFECT_PREFIX) {
                granted_abilities.insert(ability.to_string(), ());
            }
        }
        EffectIndex {
            recon_sight_card: index.policies.contains_key("recon_sight"),
            any,
            building_yield_selectors,
            unit_purchase_selectors,
            granted_abilities,
            ..index
        }
    }

    /// Take every technology's ancestry again, and what is read off it.
    pub fn index_tech_ancestors(&mut self) {
        self.tech_ancestors = ancestry(&self.techs);
        let mut path: BTreeSet<&str> = self
            .tech_ancestors
            .get("rocketry")
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        path.insert("rocketry");
        self.rocketry_path = path
            .into_iter()
            .filter(|tech| self.techs.contains_key(*tech))
            .map(Name::new)
            .collect();
        self.tech_paths = self
            .techs
            .keys()
            .map(|tech| {
                let before = self.tech_ancestors.get(tech).into_iter().flatten();
                before
                    .filter_map(|tech| self.techs.position_str(tech))
                    .chain(self.techs.position_of(*tech))
                    .map(|at| at as u16)
                    .collect()
            })
            .collect();
    }

    /// Take every civic's ancestry again after replacing observed prerequisites.
    pub fn index_civic_ancestors(&mut self) {
        self.civic_ancestors = ancestry(&self.civics);
    }

    /// Build the one authoritative unlock list from each content object's
    /// technology/civic gate. This prevents the UI, legality checks, and tree
    /// documentation from drifting into three separate catalogs.
    fn index_tree_unlocks(&mut self) {
        let mut indexed: Vec<(bool, String, TreeUnlock)> = Vec::new();
        let mut add = |kind: &str, id: &str, tech: &Option<Name>, civic: &Option<Name>| {
            if let Some(node) = tech {
                indexed.push((
                    true,
                    node.to_string(),
                    TreeUnlock {
                        kind: kind.to_string(),
                        id: id.to_string(),
                    },
                ));
            }
            if let Some(node) = civic {
                indexed.push((
                    false,
                    node.to_string(),
                    TreeUnlock {
                        kind: kind.to_string(),
                        id: id.to_string(),
                    },
                ));
            }
        };
        for (id, spec) in &self.units {
            add("unit", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.buildings {
            add("building", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.wonders {
            add("wonder", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.districts {
            add("district", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.improvements {
            if spec.is_in_play(id) {
                add("improvement", id, &spec.tech, &spec.civic);
            }
        }
        for (id, spec) in &self.resources {
            add("resource", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.projects {
            add("project", id, &spec.tech, &spec.civic);
        }
        for (id, spec) in &self.policies {
            add("policy", id, &None, &spec.civic);
        }
        for (id, spec) in &self.governments {
            add("government", id, &None, &spec.civic);
        }

        for spec in self.techs.values_mut().chain(self.civics.values_mut()) {
            spec.unlocks.clear();
        }
        for (technology, node, unlock) in indexed {
            let tree = if technology {
                &mut self.techs
            } else {
                &mut self.civics
            };
            // A gate naming a node that does not exist is a ruleset defect,
            // and `civvis validate` reports it as one with the file and entry
            // to fix. Indexing simply skips it: panicking here would turn
            // every bad mod into a crash instead of a message.
            if let Some(spec) = tree.get_mut(&node) {
                spec.unlocks.push(unlock);
            }
        }
        for spec in self.techs.values_mut().chain(self.civics.values_mut()) {
            spec.unlocks
                .sort_by_shared(|a, b| (&a.kind, &a.id).cmp(&(&b.kind, &b.id)));
        }
    }

    /// The catalogue's sum for a tile: terrain, hills, feature, resource,
    /// improvement. This is what map generation and settle valuation read, and
    /// its outputs are pinned by the cross-platform world hashes, so it keeps
    /// the plain additive shape. What a Citizen is PAID for the tile is
    /// [`Self::worked_tile_yields`], which applies the one host rule the sum
    /// misses.
    #[inline]
    pub fn tile_yields(&self, t: &impl RuleTile) -> Yields {
        let mut ys = self.terrains[t.terrain()].yields;
        if t.hills() {
            ys.production += 1.0;
        }
        if let Some(f) = t.feature() {
            ys.add(self.features[f].yields);
        }
        if let Some(r) = t.resource() {
            ys.add(self.resources[r].yields);
        }
        if let Some(i) = t.improvement() {
            ys.add(self.improvements[i].yields);
        }
        ys
    }

    /// What a Citizen is paid for working the tile, as the host pays it.
    ///
    /// One rule on top of [`Self::tile_yields`]: a natural wonder's tile pays
    /// the wonder's own `Feature_YieldChanges` and nothing from the terrain or
    /// hills under it. Ubsunur Hollow (1 Food, 1 Production, 2 Faith) on Tundra
    /// reads exactly 1/1/2 in the host, not 2/1/2 — 389 worked-tile-turns of +1
    /// Food on run civvis-20260816T040537Z, every one the terrain's Food added
    /// on top; the same is why the Great Barrier Reef shows 3 Food 2 Science and
    /// no Coast Gold. Resources and improvements (Ha Long Bay's fishing boats)
    /// still add. Kept out of `tile_yields` because map generation reads that
    /// one to place starts, and its worlds are pinned by hash.
    #[inline]
    pub fn worked_tile_yields(&self, t: &impl RuleTile) -> Yields {
        let mut ys = if let Some(f) = t.feature() {
            let feat = &self.features[f];
            if feat.natural_wonder {
                let mut base = Yields::default();
                base.add(feat.yields);
                base
            } else {
                let mut base = self.terrains[t.terrain()].yields;
                if t.hills() {
                    base.production += 1.0;
                }
                base.add(feat.yields);
                base
            }
        } else {
            let mut base = self.terrains[t.terrain()].yields;
            if t.hills() {
                base.production += 1.0;
            }
            base
        };
        if let Some(r) = t.resource() {
            ys.add(self.resources[r].yields);
        }
        if let Some(i) = t.improvement() {
            ys.add(self.improvements[i].yields);
        }
        ys
    }

    /// Add the synthetic terrain used by an external partial-map reconstruction.
    /// This deliberately happens after ruleset loading so a mirror-only knowledge
    /// marker cannot change the audited source fingerprint or invalidate ratings.
    pub fn enable_unknown_terrain(&mut self) {
        self.terrains.insert(
            "unknown".to_string(),
            TerrainSpec {
                yields: Yields::default(),
                unknown: true,
                water: false,
                passable: false,
                move_cost: 1.0,
                defense: 0.0,
            },
        );
    }

    #[inline]
    pub fn is_water(&self, t: &impl RuleTile) -> bool {
        self.terrains[t.terrain()].water
    }

    /// Whether this tile gives fresh water to the land beside it, a river
    /// apart (a river belongs to the edges of the land it waters): any lake,
    /// and every `Features.AddsFreshWater` feature. The Dead Sea and Lake
    /// Retba are lakes without the flag, and water nobody.
    #[inline]
    pub fn is_fresh_water_source(&self, t: &impl RuleTile) -> bool {
        let lake = t.terrain() == crate::name!("lake");
        match t.feature() {
            Some(feature) => {
                let spec = &self.features[feature];
                spec.fresh_water || (lake && !spec.natural_wonder)
            }
            None => lake,
        }
    }

    /// Whether this tile carries a volcanic cone — the shipped
    /// `Features_XP2.Volcano` flag rather than the generic `volcano` feature
    /// name, so Vesuvius, Kilimanjaro and Eyjafjallajokull count as the
    /// volcanoes Gathering Storm says they are.
    #[inline]
    pub fn is_volcano(&self, t: &impl RuleTile) -> bool {
        t.feature()
            .is_some_and(|feature| self.features[feature].volcano)
    }

    #[inline]
    pub fn is_unknown(&self, t: &impl RuleTile) -> bool {
        self.terrains[t.terrain()].unknown
    }

    #[inline]
    pub fn is_passable(&self, t: &impl RuleTile) -> bool {
        if let Some(f) = t.feature() {
            if self.features[f].impassable {
                return false;
            }
        }
        let terrain = &self.terrains[t.terrain()];
        if terrain.unknown {
            t.assumed_traversable()
        } else {
            terrain.passable
        }
    }

    #[inline]
    pub fn move_cost(&self, t: &impl RuleTile) -> f64 {
        // Civ 6 movement is additive: terrain cost, +1 for Hills (the
        // database ships Hills as separate terrain rows costing 2), plus the
        // feature's MovementChange.
        let terrain = &self.terrains[t.terrain()];
        let mut c = terrain.move_cost;
        if t.hills() {
            c += 1.0;
        }
        if let Some(f) = t.feature() {
            c += self.features[f].move_cost;
        }
        // This is terrain cost only. Route discounts require a connection
        // from the origin and are applied by Game::unit_step_cost. Flattening
        // this tile alone underprices entry onto a road from off-road.
        c
    }
}

#[cfg(test)]
mod tests;
