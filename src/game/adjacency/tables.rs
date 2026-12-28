//! What the rules say a district is paid for its neighbours: worked out once
//! for a ruleset.

use super::surroundings::{Kinds, NeighborKinds};
use crate::effect_map::EffectMap;
use crate::name::Name;
use crate::rules::{DistrictSpec, Rules, Yields};
use crate::specmap::SpecMap;

pub(in crate::game) struct AdjacencyTables {
    pub(in crate::game) kinds: NeighborKinds,
    pub(in crate::game) districts: SpecMap<DistrictPay>,
    /// What each pantheon adds to a Holy Site's.
    pub(super) pantheons: SpecMap<AdjacencyRows>,
}

/// What a district is paid by its own spec.
pub(in crate::game) struct DistrictPay {
    /// Wherever it stands.
    pub(in crate::game) own: Yields,
    pub(in crate::game) foreign_continent_gold: f64,
    pub(in crate::game) rows: AdjacencyRows,
    pub(super) family: Option<AdjacencyFamily>,
}

/// Keep the named wonders separate so an ordinary tile only visits the
/// usual rules. Great Barrier Reef and Pamukkale already have a Kinds bit.
#[derive(Default)]
pub(in crate::game) struct AdjacencyRows {
    pub(super) common: Box<[AdjacencyRow<Kinds>]>,
    pub(super) wonders: Box<[AdjacencyRow<u8>]>,
}

impl AdjacencyRows {
    pub(in crate::game) fn is_empty(&self) -> bool {
        self.common.is_empty() && self.wonders.is_empty()
    }
}

/// So much for each neighbour of one kind, in whole points: every source has a
/// `TilesRequired` bucket of its own in Civ VI, so the fractions of two sources
/// never make a point together.
pub(super) struct AdjacencyRow<T> {
    pub(super) kind: T,
    pub(super) each: Yields,
    /// Its name in the ledger ([`crate::game::AdjacencySource`]).
    pub(super) source: String,
}

/// The kinds of district whose neighbours Civ VI's leaders, Wonders, Governors
/// and policy cards pay for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::game) enum AdjacencyFamily {
    Campus,
    HolySite,
    CommercialHub,
    Harbor,
    TheaterSquare,
    IndustrialZone,
}

impl AdjacencyFamily {
    fn of(family: Name) -> Option<Self> {
        Some(match family.as_str() {
            "campus" => Self::Campus,
            "holy_site" => Self::HolySite,
            "commercial_hub" => Self::CommercialHub,
            "harbor" => Self::Harbor,
            "theater_square" => Self::TheaterSquare,
            "industrial_zone" => Self::IndustrialZone,
            _ => return None,
        })
    }

    /// `amount` of the yield its neighbours pay it.
    pub(in crate::game) fn earns(self, amount: f64) -> Yields {
        let mut yields = Yields::default();
        *match self {
            Self::Campus => &mut yields.science,
            Self::HolySite => &mut yields.faith,
            Self::CommercialHub | Self::Harbor => &mut yields.gold,
            Self::TheaterSquare => &mut yields.culture,
            Self::IndustrialZone => &mut yields.production,
        } = amount;
        yields
    }

    /// The effect of a policy card that pays a share of its adjacency again.
    pub(in crate::game) fn card_effect(self) -> Name {
        match self {
            Self::Campus => crate::name!("campus_adjacency_pct"),
            Self::HolySite => crate::name!("holy_site_adjacency_pct"),
            Self::CommercialHub => crate::name!("commercial_hub_adjacency_pct"),
            Self::Harbor => crate::name!("harbor_adjacency_pct"),
            Self::TheaterSquare => crate::name!("theater_square_adjacency_pct"),
            Self::IndustrialZone => crate::name!("industrial_zone_adjacency_pct"),
        }
    }
}

/// The pantheons' effects that pay a Holy Site for what stands around it: the
/// ledger's word for each, and the kind of neighbour.
///
/// Every row is the same shipped modifier — `DISTRICT_HOLY_SITE`,
/// `YIELD_FAITH`, `Amount 1`, subject `CITY_FOLLOWS_PANTHEON_REQUIREMENTS` —
/// differing only in its `TerrainType` or `FeatureType`
/// (`MODIFIER_ALL_CITIES_TERRAIN_ADJACENCY`,
/// `MODIFIER_ALL_CITIES_FEATURE_ADJACENCY`).
const PANTHEON_ROWS: [(&str, &str, Kinds); 7] = [
    // DESERT_FOLKLORE_FAITHDESERT{,HILLS}ADJACENCY
    ("holy_site_desert_faith", "desert", Kinds::DESERT),
    // DANCE_OF_THE_AURORA_FAITHTUNDRAADJACENCY, and its HILLS row, which the
    // league's rules leave out.
    ("holy_site_tundra_faith", "tundra", Kinds::TUNDRA),
    (
        "holy_site_tundra_hills_faith",
        "tundra",
        Kinds::TUNDRA_HILLS,
    ),
    // SACRED_PATH_FAITHFEATUREADJACENCY, FEATURE_JUNGLE
    ("holy_site_jungle_faith", "jungle", Kinds::JUNGLE),
    // BBG_SACRED_PATH_{WOODS,MARSHES}_FAITH_ADJACENCY, the league's.
    ("holy_site_forest_faith", "forest", Kinds::FOREST),
    ("holy_site_marsh_faith", "marsh", Kinds::MARSH),
    // BBG_RIVER_GODDESS_HOLY_SITE_FAITH_MODIFIER
    ("river_holy_site_faith", "river", Kinds::RIVER),
];

impl AdjacencyTables {
    #[inline]
    pub(in crate::game) fn get(rules: &Rules) -> &Self {
        rules.adjacency_tables.get_or_init(|| Self::build(rules))
    }

    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        let kinds = NeighborKinds::of(rules);
        let district = |(&name, spec): (&Name, &DistrictSpec)| {
            let mut common = Vec::new();
            let mut wonders = Vec::new();
            for (key, &each) in &spec.adjacency {
                let source = key.clone();
                if let Some(&kind) = kinds.named_wonders.get(key.as_str()) {
                    wonders.push(AdjacencyRow { kind, each, source });
                } else {
                    let kind = kinds.counted_by(key, spec.adjacency_to_originals);
                    common.push(AdjacencyRow { kind, each, source });
                }
            }
            let foreign_gold = spec.effects.get("foreign_continent_gold");
            let pay = DistrictPay {
                own: spec.yields,
                foreign_continent_gold: foreign_gold.copied().unwrap_or(0.0),
                rows: AdjacencyRows {
                    common: common.into(),
                    wonders: wonders.into(),
                },
                family: AdjacencyFamily::of(rules.district_family_of(name)),
            };
            (name, pay)
        };
        let districts = rules.districts.iter().map(district).collect();
        let pantheons = rules.beliefs.pantheon.iter();
        let pantheons = pantheons.map(|(&name, spec)| (name, pantheon_rows(&spec.effects)));
        Self {
            pantheons: pantheons.collect(),
            districts,
            kinds,
        }
    }
}

fn pantheon_rows(effects: &EffectMap) -> AdjacencyRows {
    let row = |(effect, plot, kind): (&str, &str, Kinds)| {
        let faith = *effects.get(effect).filter(|faith| **faith != 0.0)?;
        Some(AdjacencyRow {
            kind,
            each: AdjacencyFamily::HolySite.earns(faith),
            source: format!("pantheon_{plot}"),
        })
    };
    AdjacencyRows {
        common: PANTHEON_ROWS.into_iter().filter_map(row).collect(),
        ..Default::default()
    }
}
