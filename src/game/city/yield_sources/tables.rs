//! What the rules say a building pays the city it stands in: worked out once
//! for a ruleset.

use super::route_sender::RouteCard;
use crate::effect_map::{EffectMap, EffectRows};
use crate::game::city::placed_districts::Seat;
use crate::game::Game;
use crate::name::Name;
use crate::rules::{BuildingSpec, GreatPersonBuildingYields, Rules, Yields};
use crate::specmap::SpecMap;

pub(crate) struct BuildingYieldTables {
    pub(super) buildings: SpecMap<BuildingYields>,
    /// What a district adds to each building in it.
    pub(super) district_buildings: SpecMap<Yields>,
    pub(super) building_cards: EffectRows<{ BuildingCard::COUNT }>,
    pub(super) route_cards: EffectRows<{ RouteCard::COUNT }>,
}

/// What a building pays the city it stands in.
pub(super) struct BuildingYields {
    pub(super) seat: Seat,
    /// Whether that is a specialty district.
    pub(super) in_specialty_district: bool,
    /// None for one that pays every city in its range.
    pub(super) own: Yields,
    pub(super) powered: Option<Yields>,
    /// For each era since the city built it.
    pub(super) faith_per_era: f64,
    pub(super) full_loyalty_culture: f64,
    pub(super) golden_age_faith_pct: f64,
    /// For each coast or lake tile the city owns.
    pub(super) coast_or_lake_science: f64,
    pub(super) culture_per_population: f64,
    /// Once the city's owner knows Electricity.
    pub(super) electricity_culture: f64,
    pub(super) from_adjacency: Option<FromAdjacency>,
    pub(super) gift: Option<Gift>,
    pub(super) multiplied_by: Option<BuildingCard>,
    pub(super) late_science_card: bool,
    pub(super) late_culture_and_gold_card: bool,
    /// Whether the rules have a modifier for it.
    pub(super) modified: bool,
}

/// What a building pays of what its district earns from its neighbours.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct FromAdjacency {
    production_of_gold: f64,
    production_of_production: f64,
    faith_of_science: f64,
    gold_of_science: f64,
    culture_of_gold: f64,
}

impl FromAdjacency {
    pub(super) fn of(effects: &EffectMap) -> Option<Self> {
        let effect = |key: Name| effects.get_name(key).unwrap_or(0.0);
        let row = Self {
            production_of_gold: effect(crate::name!("production_equal_harbor_adjacency")),
            production_of_production: effect(crate::name!("production_equal_industrial_adjacency")),
            faith_of_science: effect(crate::name!("faith_equal_campus_adjacency")),
            gold_of_science: effect(crate::name!("gold_equal_campus_adjacency")),
            culture_of_gold: effect(crate::name!("culture_equal_commercial_adjacency")),
        };
        let paid = [
            row.production_of_gold,
            row.production_of_production,
            row.faith_of_science,
            row.gold_of_science,
            row.culture_of_gold,
        ];
        paid.iter().any(|&paid| paid != 0.0).then_some(row)
    }

    /// Adds what is paid where the neighbours give the district `earned`.
    pub(super) fn add(&self, earned: Yields, yields: &mut Yields) {
        yields.production += self.production_of_gold * earned.gold;
        yields.production += self.production_of_production * earned.production;
        yields.faith += self.faith_of_science * earned.science;
        yields.gold += self.gold_of_science * earned.science;
        yields.culture += self.culture_of_gold * earned.gold;
    }
}

/// The buildings a Great Person may have made worth more to their player.
#[derive(Clone, Copy)]
pub(super) enum Gift {
    Library,
    University,
    ResearchLab,
    Workshop,
}

impl Gift {
    fn to(rules: &Rules, building: Name) -> Option<Self> {
        let mut family = building;
        while let Some(replaced) = (rules.buildings.get_interned(family)).and_then(|b| b.replaces) {
            family = replaced;
        }
        Some(match family.as_str() {
            "library" => Self::Library,
            "university" => Self::University,
            "research_lab" => Self::ResearchLab,
            "workshop" => Self::Workshop,
            _ => return None,
        })
    }

    /// How much of it is in `gifts`.
    pub(super) fn of(self, gifts: &GreatPersonBuildingYields) -> i16 {
        match self {
            Self::Library => gifts.library_science,
            Self::University => gifts.university_science,
            Self::ResearchLab => gifts.research_lab_science,
            Self::Workshop => gifts.workshop_culture,
        }
    }
}

/// What a policy card pays through a city's buildings. Each is one effect in
/// `data/policies.json`.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum BuildingCard {
    CampusScience,
    CommercialHubGold,
    TheaterSquareCulture,
    HolySiteFaith,
    LateMilitaryScience,
    LateCulture,
    LateGold,
}

impl BuildingCard {
    pub(super) const COUNT: usize = Self::LateGold as usize + 1;

    /// Every one, in the order they are declared in.
    const ALL: [Self; Self::COUNT] = [
        Self::CampusScience,
        Self::CommercialHubGold,
        Self::TheaterSquareCulture,
        Self::HolySiteFaith,
        Self::LateMilitaryScience,
        Self::LateCulture,
        Self::LateGold,
    ];

    /// The four that multiply, each with its district. `CityKeepsakes::cards_forgotten`
    /// keeps this order.
    pub(super) const MULTIPLIERS: [(Self, &'static str); 4] = [
        (Self::CampusScience, "campus"),
        (Self::CommercialHubGold, "commercial_hub"),
        (Self::TheaterSquareCulture, "theater_square"),
        (Self::HolySiteFaith, "holy_site"),
    ];

    fn effect(self) -> Name {
        match self {
            Self::CampusScience => crate::name!("campus_building_science_pct"),
            Self::CommercialHubGold => crate::name!("commercial_building_gold_pct"),
            Self::TheaterSquareCulture => crate::name!("theater_building_culture_pct"),
            Self::HolySiteFaith => crate::name!("holy_site_building_faith_pct"),
            Self::LateMilitaryScience => crate::name!("late_military_building_science"),
            Self::LateCulture => crate::name!("late_building_culture"),
            Self::LateGold => crate::name!("late_building_gold"),
        }
    }

    /// `amount` of the yield the card multiplies.
    pub(super) fn pays(self, amount: f64) -> Yields {
        let mut paid = Yields::default();
        match self {
            Self::CampusScience | Self::LateMilitaryScience => paid.science = amount,
            Self::CommercialHubGold | Self::LateGold => paid.gold = amount,
            Self::TheaterSquareCulture | Self::LateCulture => paid.culture = amount,
            Self::HolySiteFaith => paid.faith = amount,
        }
        paid
    }

    /// Rationalism, Free Market, Grand Opera or Simultaneum: the one that
    /// multiplies what the buildings of `district` pay.
    pub(super) fn that_multiplies(district: Name) -> Option<Self> {
        (Self::MULTIPLIERS.iter())
            .find(|(_, family)| *family == district.as_str())
            .map(|(card, _)| *card)
    }
}

const _: () = {
    let mut number = 0;
    while number < BuildingCard::COUNT {
        assert!(BuildingCard::ALL[number] as usize == number);
        number += 1;
    }
};

impl BuildingYieldTables {
    #[inline]
    pub(crate) fn get(rules: &Rules) -> &Self {
        rules
            .building_yield_table
            .get_or_init(|| BuildingYieldTables::build(rules))
    }

    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        let cards = || {
            let cards = rules.policies.iter();
            cards.map(|(card, spec)| (card, &spec.effects))
        };
        let district_buildings = rules.districts.iter().filter_map(|(&district, spec)| {
            let effect = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
            let row = Yields {
                food: effect("building_food"),
                production: effect("building_production"),
                gold: effect("building_gold"),
                science: effect("building_science"),
                culture: effect("building_culture"),
                faith: effect("building_faith"),
            };
            (row != Yields::default()).then_some((district, row))
        });
        let buildings = rules.buildings.iter();
        Self {
            buildings: buildings
                .map(|(&building, spec)| (building, building_yields(rules, building, spec)))
                .collect(),
            district_buildings: district_buildings.collect(),
            building_cards: EffectRows::of(BuildingCard::ALL.map(BuildingCard::effect), cards()),
            route_cards: EffectRows::of(RouteCard::ALL.map(RouteCard::effect), cards()),
        }
    }
}

fn building_yields(rules: &Rules, building: Name, spec: &BuildingSpec) -> BuildingYields {
    let effect = |key: Name| spec.effects.get_name(key).unwrap_or(0.0);
    let regional = spec.regional_range > 0;
    let seat = Seat::of(rules, spec);
    let powered = (!regional).then(|| {
        let mut powered = Yields::default();
        Game::add_powered_building_yields(spec, &mut powered);
        powered
    });
    let modified = |name: &str| rules.effect_index.modifies_building_yields(name);
    BuildingYields {
        seat,
        in_specialty_district: matches!(seat, Seat::District(family)
            if rules.districts.get_interned(family).is_some_and(|district| district.specialty)),
        own: if regional {
            Yields::default()
        } else {
            spec.yields
        },
        powered: powered.filter(|powered| *powered != Yields::default()),
        faith_per_era: effect(crate::name!("faith_per_era_since_built")),
        full_loyalty_culture: effect(crate::name!("full_loyalty_culture")),
        golden_age_faith_pct: effect(crate::name!("golden_age_faith_tourism_pct")),
        coast_or_lake_science: effect(crate::name!("coastal_or_lake_tile_science")),
        culture_per_population: effect(crate::name!("culture_per_population")),
        electricity_culture: effect(crate::name!("electricity_culture")),
        from_adjacency: FromAdjacency::of(&spec.effects),
        gift: Gift::to(rules, building),
        multiplied_by: spec.district.and_then(BuildingCard::that_multiplies),
        late_science_card: matches!(
            building.as_str(),
            "military_academy" | "seaport" | "renaissance_walls"
        ),
        late_culture_and_gold_card: matches!(
            building.as_str(),
            "military_academy"
                | "research_lab"
                | "coal_power_plant"
                | "oil_power_plant"
                | "nuclear_power_plant"
        ),
        modified: modified("*")
            || modified(building.as_str())
            || spec
                .replaces
                .is_some_and(|replaced| modified(replaced.as_str())),
    }
}
