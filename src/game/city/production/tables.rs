//! What a city's menu asks about everything a city can make, where the ruleset does
//! not say it outright: worked out once for a ruleset.

use crate::game::Game;
use crate::name;
use crate::name::Name;
use crate::rules::{BuildingSpec, DistrictSpec, ProjectSpec, Rules, UnitSpec};
use crate::specmap::SpecMap;

pub(in crate::game) struct ProductionTables {
    units: Rows<UnitRow>,
    buildings: Rows<BuildingRow>,
    districts: Rows<DistrictRow>,
    projects: Rows<ProjectRow>,
}

/// A row for each entry of one of the ruleset's tables, in its order.
type Rows<Row> = Box<[Row]>;

/// One thing a city can make: what the ruleset says of it, and its row here.
pub(super) struct Entry<'a, Spec, Row> {
    pub(super) name: Name,
    pub(super) spec: &'a Spec,
    pub(super) row: &'a Row,
}

pub(super) type Unit<'a> = Entry<'a, UnitSpec, UnitRow>;
pub(super) type Building<'a> = Entry<'a, BuildingSpec, BuildingRow>;
pub(super) type District<'a> = Entry<'a, DistrictSpec, DistrictRow>;
pub(super) type Project<'a> = Entry<'a, ProjectSpec, ProjectRow>;

pub(super) struct UnitRow {
    /// The civilization that keeps it to itself.
    pub(super) civ: Option<Name>,
    /// Whether a city trains it. The others are bought with Faith.
    pub(super) is_trained: bool,
    /// Whether a city can train it as a Corps or a Fleet.
    pub(super) joins_formations: bool,
    pub(super) is_ship: bool,
    pub(super) is_aircraft: bool,
    /// The family of the district the city needs.
    pub(super) district: Option<Name>,
}

pub(super) struct BuildingRow {
    /// The civilization that keeps it to itself.
    pub(super) civ: Option<Name>,
    /// The secret society whose members alone build it.
    pub(super) society: Option<&'static str>,
    /// The family of the district it stands in.
    pub(super) district: Name,
    /// What stands in its place: of a civilization, or of a secret society.
    pub(super) replaced_by: Box<[(Option<Name>, Option<&'static str>)]>,
}

pub(super) struct DistrictRow {
    /// The civilization that keeps it to itself.
    pub(super) civ: Option<Name>,
    pub(super) family: Name,
    /// The families that leave no room for it in a city.
    pub(super) excludes: Box<[Name]>,
    /// The civilizations that have a district of their own in its place.
    pub(super) replaced_by: Box<[Name]>,
}

pub(super) struct ProjectRow {
    /// The civilization whose own district it is worked on in.
    pub(super) civ: Option<Name>,
    /// The families of the districts it is worked on in, any one of them.
    pub(super) districts: Box<[Name]>,
    /// The buildings the city must have.
    pub(super) buildings: Box<[Name]>,
    /// The power plant the city's own is turned into.
    pub(super) makes_plant: Option<Name>,
}

impl ProductionTables {
    #[inline]
    pub(super) fn get(rules: &Rules) -> &Self {
        rules.production_tables.get_or_init(|| Self::build(rules))
    }

    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        Self {
            units: rows(&rules.units, |name, spec| UnitRow::of(rules, name, spec)),
            buildings: rows(&rules.buildings, |name, spec| {
                BuildingRow::of(rules, name, spec)
            }),
            districts: rows(&rules.districts, |name, spec| {
                DistrictRow::of(rules, name, spec)
            }),
            projects: rows(&rules.projects, |name, spec| {
                ProjectRow::of(rules, name, spec)
            }),
        }
    }

    pub(super) fn units<'a>(&'a self, rules: &'a Rules) -> impl Iterator<Item = Unit<'a>> {
        entries(&rules.units, &self.units)
    }

    pub(super) fn unit<'a>(&'a self, rules: &'a Rules, name: Name) -> Option<Unit<'a>> {
        entry(&rules.units, &self.units, name)
    }

    pub(super) fn buildings<'a>(&'a self, rules: &'a Rules) -> impl Iterator<Item = Building<'a>> {
        entries(&rules.buildings, &self.buildings)
    }

    pub(super) fn building<'a>(&'a self, rules: &'a Rules, name: Name) -> Option<Building<'a>> {
        entry(&rules.buildings, &self.buildings, name)
    }

    pub(super) fn districts<'a>(&'a self, rules: &'a Rules) -> impl Iterator<Item = District<'a>> {
        entries(&rules.districts, &self.districts)
    }

    pub(super) fn district<'a>(&'a self, rules: &'a Rules, name: Name) -> Option<District<'a>> {
        entry(&rules.districts, &self.districts, name)
    }

    pub(super) fn projects<'a>(&'a self, rules: &'a Rules) -> impl Iterator<Item = Project<'a>> {
        entries(&rules.projects, &self.projects)
    }

    pub(super) fn project<'a>(&'a self, rules: &'a Rules, name: Name) -> Option<Project<'a>> {
        entry(&rules.projects, &self.projects, name)
    }
}

fn rows<Spec, Row>(specs: &SpecMap<Spec>, row: impl Fn(Name, &Spec) -> Row) -> Rows<Row> {
    specs.iter().map(|(name, spec)| row(*name, spec)).collect()
}

#[inline]
fn entries<'a, Spec, Row>(
    specs: &'a SpecMap<Spec>,
    rows: &'a [Row],
) -> impl Iterator<Item = Entry<'a, Spec, Row>> {
    let entries = specs.iter().zip(rows);
    entries.map(|((&name, spec), row)| Entry { name, spec, row })
}

#[inline]
fn entry<'a, Spec, Row>(
    specs: &'a SpecMap<Spec>,
    rows: &'a [Row],
    name: Name,
) -> Option<Entry<'a, Spec, Row>> {
    let place = specs.position_of(name)?;
    let (spec, row) = (specs.value_at(place)?, rows.get(place)?);
    Some(Entry { name, spec, row })
}

fn civ(unique_to: &Option<String>) -> Option<Name> {
    unique_to.as_deref().map(Name::new)
}

impl UnitRow {
    fn of(rules: &Rules, name: Name, spec: &UnitSpec) -> Self {
        let domain = spec.domain.as_deref();
        let is_bought =
            spec.class == "religious" || name == name!("rock_band") || name == name!("naturalist");
        Self {
            civ: civ(&spec.unique_to),
            is_trained: spec.buildable && !is_bought,
            joins_formations: spec.buildable
                && spec.can_formations
                && spec.class == "military"
                && domain != Some("air"),
            is_ship: domain == Some("sea"),
            is_aircraft: domain == Some("air"),
            district: (spec.requires_district).map(|it| rules.district_family_of(it)),
        }
    }
}

impl BuildingRow {
    fn of(rules: &Rules, name: Name, spec: &BuildingSpec) -> Self {
        let replacers = rules.buildings.values();
        let replacers = replacers.filter(|other| other.replaces == Some(name));
        let whose = |it: &BuildingSpec| (civ(&it.unique_to), Game::building_required_society(it));
        Self {
            civ: civ(&spec.unique_to),
            society: Game::building_required_society(spec),
            district: spec.district.map_or(name!("city_center"), |district| {
                rules.district_family_of(district)
            }),
            replaced_by: replacers.map(whose).collect(),
        }
    }
}

impl DistrictRow {
    fn of(rules: &Rules, name: Name, spec: &DistrictSpec) -> Self {
        let family = |district: &Name| rules.district_family_of(*district);
        let replacers = rules.districts.values();
        let replacers = replacers.filter(|other| other.replaces == Some(name));
        Self {
            civ: civ(&spec.unique_to),
            family: family(&name),
            excludes: spec.excludes.iter().map(family).collect(),
            replaced_by: replacers.filter_map(|it| civ(&it.unique_to)).collect(),
        }
    }
}

impl ProjectRow {
    fn of(rules: &Rules, name: Name, spec: &ProjectSpec) -> Self {
        let family = |district: &Name| rules.district_family_of(*district);
        let own_district = spec.district.and_then(|it| rules.districts.get(it));
        let buildings = spec.requires_buildings.iter();
        let buildings = buildings.chain(&spec.consumes_buildings);
        Self {
            civ: own_district.and_then(|district| civ(&district.unique_to)),
            districts: match &spec.district {
                Some(district) => [district]
                    .into_iter()
                    .chain(&spec.alternate_districts)
                    .map(family)
                    .collect(),
                None => [name!("city_center")].into(),
            },
            buildings: buildings.map(|building| Name::new(building)).collect(),
            makes_plant: Game::converted_power_plant(name.as_str()).map(Name::new),
        }
    }
}
