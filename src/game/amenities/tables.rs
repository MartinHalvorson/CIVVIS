//! What the rules say about Amenities and Housing, by name: worked out once
//! for a ruleset. A name that has no row in a table pays nothing of its kind.

use super::AmenityNames;
use crate::effect_map::{EffectMap, EffectRows};
use crate::game::city::placed_districts::Seat;
use crate::game::Game;
use crate::name::Name;
use crate::rules::{Rules, Yields};
use crate::specmap::SpecMap;
use std::collections::{BTreeMap, BTreeSet};

/// What an improvement houses more once its owner has a technology or a civic
/// (`MODIFIER_SINGLE_CITY_ADJUST_IMPROVEMENT_HOUSING`): the effect, what brings
/// it, and whether that is a technology.
pub(in crate::game) const LATER_HOUSING: [(&str, &str, bool); 6] = [
    ("housing_after_colonialism", "colonialism", false),
    (
        "housing_after_cultural_heritage",
        "cultural_heritage",
        false,
    ),
    ("housing_after_civil_service", "civil_service", false),
    ("housing_after_globalization", "globalization", false),
    ("housing_after_sanitation", "sanitation", true),
    ("housing_after_mass_production", "mass_production", true),
];

#[derive(Clone, Copy)]
pub(super) struct FeatureAmenities {
    /// To the city that owns it.
    pub(super) city: f64,
    /// For an Entertainment Complex beside it.
    pub(super) beside_entertainment: f64,
}

#[derive(Clone, Copy)]
pub(super) struct ImprovementAmenities {
    pub(super) national_park: bool,
    pub(super) mound: bool,
    /// Paid to `COLLECTION_OWNER_CITY`, not to whoever has the plot
    /// (`Game::amenity_works_abroad`).
    pub(super) to_owners_city: bool,
    /// A Camp, a Pasture or a Plantation: an Amenity near the Temple of Artemis.
    pub(super) near_artemis: bool,
    pub(super) own: f64,
    /// A City Park's, on a river or beside water.
    pub(super) beside_water: f64,
}

#[derive(Clone, Copy)]
pub(in crate::game) struct ImprovementHousing {
    pub(in crate::game) base: f64,
    /// In the order of [`LATER_HOUSING`].
    pub(in crate::game) later: [f64; LATER_HOUSING.len()],
    pub(in crate::game) has_later: bool,
}

/// What a building pays its own city.
#[derive(Clone, Copy)]
pub(super) struct BuildingAmenities {
    pub(super) seat: Seat,
    pub(super) own: f64,
    pub(super) powered: f64,
    /// A Stadium, for which a card pays more.
    pub(super) stadium: bool,
    pub(super) governor: f64,
    pub(super) geothermal: f64,
    pub(super) per_luxury: f64,
}

/// What a building houses, and what else a city's Housing asks about it.
#[derive(Clone, Copy)]
pub(in crate::game) struct BuildingHousing {
    pub(in crate::game) seat: Seat,
    pub(in crate::game) base: f64,
    pub(in crate::game) coastal: f64,
    pub(in crate::game) governor: f64,
    pub(in crate::game) wall: bool,
    pub(in crate::game) shrine: bool,
    pub(in crate::game) temple: bool,
}

/// What a building pays every city in its range.
pub(super) struct RegionalBuilding {
    pub(super) district: Option<Name>,
    pub(super) range: i32,
    /// How much further it reaches for the Suzerain of Mexico City.
    pub(super) mexico_city_range: i32,
    /// The place of its [`BuildingSpec::regional_group_of`] in the order of their names. A
    /// city is paid by the best of each group.
    pub(super) group: usize,
    pub(super) industrial: bool,
    pub(super) yields: Yields,
    pub(super) amenity: f64,
    pub(super) powered_yields: Yields,
    pub(super) powered_amenity: f64,
    /// Whether Power changes what it pays.
    pub(super) uses_power: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResourceClass {
    Luxury,
    Bonus,
    Other,
}

pub(super) struct ResourceEntry {
    pub(super) class: ResourceClass,
    pub(super) needs_unlock: bool,
    /// The improvements that connect it.
    pub(super) connected_by: Box<[Name]>,
}

#[derive(Clone, Copy)]
pub(in crate::game) struct DistrictEntry {
    pub(in crate::game) family: Name,
    pub(in crate::game) specialty: bool,
    pub(in crate::game) has_appeal_housing: bool,
    pub(super) base_amenity: f64,
    pub(super) geo_amenity: f64,
    pub(in crate::game) base_housing: f64,
}

#[derive(Clone, Copy)]
pub(in crate::game) struct WonderEntry {
    /// To its own city.
    pub(super) local_amenity: f64,
    pub(in crate::game) housing: f64,
    /// For each Lake beside it.
    pub(super) lake_amenity: f64,
    /// To every city this many tiles away, where that is more than none.
    pub(super) regional_range: i32,
    pub(super) regional_yields: Yields,
    pub(super) regional_amenity: f64,
    pub(super) regional_faith: f64,
    pub(super) regional_faith_range: i32,
}

pub(in crate::game) struct AmenityRuleTables {
    /// How far the Temple of Artemis reaches, in tiles.
    pub(in crate::game) artemis_range: i32,
    pub(super) ski_resort_amenity: f64,
    /// What every city has for nothing.
    pub(super) free_amenities: f64,
    pub(super) palace_amenity: f64,
    pub(in crate::game) palace_housing: f64,
    pub(super) features: SpecMap<FeatureAmenities>,
    pub(super) improvements: SpecMap<ImprovementAmenities>,
    pub(in crate::game) improvement_housing: SpecMap<ImprovementHousing>,
    pub(super) buildings: SpecMap<BuildingAmenities>,
    pub(in crate::game) building_housing: SpecMap<BuildingHousing>,
    pub(super) regional_buildings: SpecMap<RegionalBuilding>,
    /// The buildings that bear on how an empire's luxuries are shared out.
    pub(super) luxury_buildings: SpecMap<()>,
    pub(super) resources: SpecMap<ResourceEntry>,
    pub(in crate::game) districts: SpecMap<DistrictEntry>,
    pub(in crate::game) wonders: SpecMap<WonderEntry>,
    pub(super) card_amenities: EffectRows<8>,
    pub(in crate::game) card_housing: EffectRows<6>,
    /// The beliefs that pay for specialty districts (Zen Meditation).
    pub(super) specialty_beliefs: Vec<Name>,
    /// Whether any of them pays for one, as the league's does.
    pub(super) one_specialty_pays: bool,
}

#[inline]
pub(in crate::game) fn amenity_rule_tables(rules: &Rules) -> &AmenityRuleTables {
    rules
        .amenity_rule_tables
        .get_or_init(|| AmenityRuleTables::build(rules))
}

impl AmenityRuleTables {
    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        let names = AmenityNames::get();
        let artemis_range = (rules.wonders.get("temple_artemis"))
            .and_then(|spec| spec.effects.get("improvement_amenity_range"))
            .map_or(0, |range| *range as i32);
        let palace = rules.buildings.get_interned(names.palace);
        let cards = || {
            let cards = rules.policies.iter();
            cards.map(|(card, spec)| (card, &spec.effects))
        };
        let card_amenities = [
            names.city_amenities,
            names.stadium_amenity,
            names.large_city_amenity,
            names.amenity_at_1_district,
            names.garrison_amenity,
            names.amenity_at_2_districts,
            names.amenity_at_3_districts,
            names.governor_amenity,
        ];
        let card_housing = [
            crate::name!("city_housing"),
            crate::name!("housing_at_1_district"),
            crate::name!("housing_at_2_districts"),
            crate::name!("housing_at_3_districts"),
            crate::name!("governor_housing"),
            crate::name!("housing_per_specialty_district"),
        ];
        let beliefs = &rules.beliefs;
        let beliefs = [
            &beliefs.founder,
            &beliefs.follower,
            &beliefs.enhancer,
            &beliefs.worship,
        ];
        let paying = |effect: Name| {
            let beliefs = beliefs.into_iter().flatten();
            beliefs.filter_map(move |(&belief, spec)| {
                (worth(&spec.effects, effect) != 0.0).then_some(belief)
            })
        };
        Self {
            artemis_range,
            ski_resort_amenity: (rules.improvements.get_interned(names.ski_resort))
                .map_or(0.0, |spec| worth_of(&spec.effects, "amenity")),
            free_amenities: rules.parameters.city_amenities_for_free,
            palace_amenity: palace.map_or(0.0, |spec| spec.amenity),
            palace_housing: palace.map_or(0.0, |spec| spec.housing),
            features: features(rules),
            improvements: improvements(rules, artemis_range > 0),
            improvement_housing: improvement_housing(rules),
            buildings: buildings(rules),
            building_housing: building_housing(rules),
            regional_buildings: regional_buildings(rules),
            luxury_buildings: luxury_buildings(rules),
            resources: resources(rules),
            districts: districts(rules),
            wonders: wonders(rules),
            card_amenities: EffectRows::of(card_amenities, cards()),
            card_housing: EffectRows::of(card_housing, cards()),
            specialty_beliefs: paying(names.amenity_two_specialty)
                .chain(paying(names.amenity_one_specialty))
                .collect(),
            one_specialty_pays: paying(names.amenity_one_specialty).next().is_some(),
        }
    }
}

fn worth(effects: &EffectMap, effect: Name) -> f64 {
    effects.get_name(effect).unwrap_or(0.0)
}

/// [`worth`], for the rows that keep their effects by text.
fn worth_of(effects: &BTreeMap<String, f64>, effect: &str) -> f64 {
    effects.get(effect).copied().unwrap_or(0.0)
}

fn features(rules: &Rules) -> SpecMap<FeatureAmenities> {
    let rows = rules.features.iter().filter_map(|(&feature, spec)| {
        let row = FeatureAmenities {
            city: worth_of(&spec.effects, "city_amenity"),
            beside_entertainment: worth_of(&spec.effects, "entertainment_complex_adjacent_amenity"),
        };
        (row.city != 0.0 || row.beside_entertainment != 0.0).then_some((feature, row))
    });
    rows.collect()
}

fn improvements(rules: &Rules, artemis_pays: bool) -> SpecMap<ImprovementAmenities> {
    let names = AmenityNames::get();
    let rows = rules
        .improvements
        .iter()
        .filter_map(|(&improvement, spec)| {
            let row = ImprovementAmenities {
                national_park: improvement == names.national_park,
                mound: improvement == names.mound,
                to_owners_city: [names.mound, names.ski_resort].contains(&improvement),
                near_artemis: artemis_pays
                    && [names.camp, names.pasture, names.plantation].contains(&improvement),
                own: worth_of(&spec.effects, "amenity"),
                beside_water: if improvement == names.city_park {
                    worth_of(&spec.effects, "adjacent_water_amenity")
                } else {
                    0.0
                },
            };
            let pays = row.own != 0.0 || row.beside_water != 0.0;
            (pays || row.national_park || row.mound || row.near_artemis)
                .then_some((improvement, row))
        });
    rows.collect()
}

fn improvement_housing(rules: &Rules) -> SpecMap<ImprovementHousing> {
    let rows = rules
        .improvements
        .iter()
        .filter_map(|(&improvement, spec)| {
            let later =
                LATER_HOUSING.map(|(effect, ..)| spec.effects.get(effect).copied().unwrap_or(0.0));
            let row = ImprovementHousing {
                base: spec.housing,
                later,
                has_later: later.iter().any(|&more| more != 0.0),
            };
            (row.base != 0.0 || row.has_later).then_some((improvement, row))
        });
    rows.collect()
}

fn buildings(rules: &Rules) -> SpecMap<BuildingAmenities> {
    let names = AmenityNames::get();
    let rows = rules.buildings.iter().filter_map(|(&building, spec)| {
        // What reaches other cities is a `RegionalBuilding`'s.
        let local = spec.regional_range <= 0;
        let row = BuildingAmenities {
            seat: Seat::of(rules, spec),
            own: if local { spec.amenity } else { 0.0 },
            powered: if local {
                worth(&spec.effects, names.powered_amenity)
            } else {
                0.0
            },
            stadium: local && building == names.stadium,
            governor: worth(&spec.effects, names.governor_city_amenity),
            geothermal: worth(&spec.effects, names.geothermal_fissure_amenity),
            per_luxury: worth(&spec.effects, names.city_luxury_amenity),
        };
        let paid = [
            row.own,
            row.powered,
            row.governor,
            row.geothermal,
            row.per_luxury,
        ];
        (row.stadium || paid.iter().any(|&paid| paid != 0.0)).then_some((building, row))
    });
    rows.collect()
}

fn building_housing(rules: &Rules) -> SpecMap<BuildingHousing> {
    let rows = rules.buildings.iter().filter_map(|(&building, spec)| {
        let is = |wanted: Name| building == wanted || spec.replaces == Some(wanted);
        let row = BuildingHousing {
            seat: Seat::of(rules, spec),
            base: spec.housing,
            coastal: worth(&spec.effects, crate::name!("coastal_city_housing")),
            governor: worth(&spec.effects, crate::name!("governor_city_housing")),
            wall: spec.is_wall(),
            shrine: is(crate::name!("shrine")),
            temple: is(crate::name!("temple")),
        };
        let houses = row.base != 0.0 || row.coastal != 0.0 || row.governor != 0.0;
        (houses || row.wall || row.shrine || row.temple).then_some((building, row))
    });
    rows.collect()
}

fn regional_buildings(rules: &Rules) -> SpecMap<RegionalBuilding> {
    let names = AmenityNames::get();
    let regional = || {
        let buildings = rules.buildings.iter();
        buildings.filter(|(_, spec)| spec.regional_range > 0)
    };
    let groups: BTreeSet<&str> = regional()
        .map(|(&building, spec)| spec.regional_group_of(building))
        .collect();
    let rows = regional().map(|(&building, spec)| {
        let family = spec.district.map(|at| rules.district_family_of(at));
        let industrial = family == Some(names.industrial_zone);
        let entertains = [names.entertainment_complex, names.water_park];
        let mut powered_yields = spec.yields;
        Game::add_powered_building_yields(spec, &mut powered_yields);
        let powered_amenity = spec.amenity + worth(&spec.effects, names.powered_amenity);
        let row = RegionalBuilding {
            district: spec.district,
            range: spec.regional_range,
            mexico_city_range: if industrial || family.is_some_and(|it| entertains.contains(&it)) {
                3
            } else {
                0
            },
            group: groups.range(..spec.regional_group_of(building)).count(),
            industrial,
            yields: spec.yields,
            amenity: spec.amenity,
            powered_yields,
            powered_amenity,
            uses_power: powered_yields != spec.yields || powered_amenity != spec.amenity,
        };
        (building, row)
    });
    rows.collect()
}

fn luxury_buildings(rules: &Rules) -> SpecMap<()> {
    let bears_on_amenities = |effect: &String| {
        ["amenit", "regional", "power", "luxury"]
            .iter()
            .any(|part| effect.contains(part))
    };
    let rows = rules.buildings.iter().filter(|(&building, spec)| {
        spec.amenity != 0.0
            || spec.regional_range > 0
            || !spec.regional_group.is_empty()
            || spec.power != 0.0
            || spec.worship_belief.is_some()
            || spec.district == Some(crate::name!("government_plaza"))
            || building == AmenityNames::get().stadium
            || spec.effects.keys().any(bears_on_amenities)
    });
    rows.map(|(&building, _)| (building, ())).collect()
}

fn resources(rules: &Rules) -> SpecMap<ResourceEntry> {
    let rows = rules.resources.iter().map(|(&resource, spec)| {
        let own = (!spec.improvement.is_empty()).then(|| Name::new(&spec.improvement));
        let others = (rules.improvements.iter())
            .filter(|(&improvement, _)| own != Some(improvement))
            .filter(|(_, at)| at.resources.contains(&resource))
            .map(|(&improvement, _)| improvement);
        let row = ResourceEntry {
            class: match spec.class.as_str() {
                "luxury" => ResourceClass::Luxury,
                "bonus" => ResourceClass::Bonus,
                _ => ResourceClass::Other,
            },
            needs_unlock: spec.tech.is_some() || spec.civic.is_some(),
            connected_by: own.into_iter().chain(others).collect(),
        };
        (resource, row)
    });
    rows.collect()
}

fn districts(rules: &Rules) -> SpecMap<DistrictEntry> {
    let rows = rules.districts.iter().map(|(&district, spec)| {
        let row = DistrictEntry {
            family: rules.district_family_of(district),
            specialty: spec.specialty,
            has_appeal_housing: spec.effects.contains_key("appeal_housing_max"),
            base_amenity: spec.amenity,
            geo_amenity: worth_of(&spec.effects, "geothermal_amenity"),
            base_housing: spec.housing,
        };
        (district, row)
    });
    rows.collect()
}

fn wonders(rules: &Rules) -> SpecMap<WonderEntry> {
    let names = AmenityNames::get();
    let rows = rules.wonders.iter().map(|(&wonder, spec)| {
        let regional = spec.regional_range > 0;
        let row = WonderEntry {
            local_amenity: if regional { 0.0 } else { spec.amenity },
            housing: spec.housing,
            lake_amenity: worth(&spec.effects, names.adjacent_lake_amenity),
            regional_range: spec.regional_range,
            regional_yields: spec.yields,
            regional_amenity: spec.amenity,
            regional_faith: worth(&spec.effects, names.regional_faith),
            regional_faith_range: worth(&spec.effects, names.regional_faith_range) as i32,
        };
        (wonder, row)
    });
    rows.collect()
}
