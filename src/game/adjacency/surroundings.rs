//! What stands around a plot, counted once for every rule that asks.
//!
//! The adjacency rules tell some forty kinds of neighbour apart: a Mountain, a
//! resource in sight, a district of one's own, a Government Plaza. One tile is
//! often several of them, so it is read as a set of [`Kinds`], a bit each, and
//! [`Surroundings`] holds how many neighbours are of each kind.

use super::tables::AdjacencyTables;
use super::PlanAssumption;
use crate::game::Game;
use crate::name::Name;
use crate::rules::{ResourceSpec, Rules};
use crate::specmap::SpecMap;
use crate::world::Tile;
use crate::Pos;
use std::ops::{BitOr, BitOrAssign};

/// Some of the kinds of neighbour that a rule may count, a bit each.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::game) struct Kinds(u64);

impl Kinds {
    pub(in crate::game) const NONE: Self = Self(0);
    /// The plot itself, always one.
    pub(in crate::game) const ITSELF: Self = Self(1);
    /// A river along the plot itself.
    pub(in crate::game) const RIVER: Self = Self(1 << 1);
    pub(in crate::game) const LAND: Self = Self(1 << 2);
    pub(in crate::game) const MOUNTAIN: Self = Self(1 << 3);
    /// A lake too: Civilization VI calls the two one terrain.
    pub(in crate::game) const COAST: Self = Self(1 << 4);
    pub(in crate::game) const DESERT: Self = Self(1 << 5);
    /// Without hills.
    pub(in crate::game) const TUNDRA: Self = Self(1 << 6);
    pub(in crate::game) const TUNDRA_HILLS: Self = Self(1 << 7);
    pub(in crate::game) const FOREST: Self = Self(1 << 8);
    pub(in crate::game) const JUNGLE: Self = Self(1 << 9);
    pub(in crate::game) const MARSH: Self = Self(1 << 10);
    /// The Great Barrier Reef too.
    const REEF: Self = Self(1 << 11);
    const GREAT_BARRIER_REEF: Self = Self(1 << 12);
    const GEOTHERMAL_FISSURE: Self = Self(1 << 13);
    const PAMUKKALE: Self = Self(1 << 14);
    const NATURAL_WONDER: Self = Self(1 << 15);
    const WONDER: Self = Self(1 << 16);
    /// A resource in sight.
    const RESOURCE: Self = Self(1 << 17);
    const STRATEGIC_RESOURCE: Self = Self(1 << 18);
    const LUXURY_RESOURCE: Self = Self(1 << 19);
    const SEA_RESOURCE: Self = Self(1 << 20);
    /// What the ordinary `district` rule counts. A pillaged district is not
    /// adjacent to anything: live Rome's Campus (run
    /// civvis-20260816T200454Z) read "+8 from Campus" beside a Government
    /// Plaza and a Holy Site, "+6" from the turn after the Holy Site was
    /// pillaged (t82) until it was repaired (t96), Natural Philosophy doubling
    /// a base that had lost its district pair.
    pub(in crate::game) const DISTRICT: Self = Self(1 << 21);
    /// The same districts and the pillaged ones, as the leaders' rules count
    /// them, Gaul's included.
    pub(in crate::game) const ANY_DISTRICT: Self = Self(1 << 22);
    /// The centre of the city that holds the tile.
    const CITY_CENTER: Self = Self(1 << 23);
    /// Any city's centre.
    pub(in crate::game) const CITY: Self = Self(1 << 24);
    const MINE: Self = Self(1 << 25);
    /// Whole or pillaged.
    pub(in crate::game) const ANY_MINE: Self = Self(1 << 26);
    const FARM: Self = Self(1 << 27);
    /// Whole or pillaged.
    pub(in crate::game) const ANY_FARM: Self = Self(1 << 28);
    const QUARRY: Self = Self(1 << 29);
    const LUMBER_MILL: Self = Self(1 << 30);
    const PLANTATION: Self = Self(1 << 31);
    const NUBIAN_PYRAMID: Self = Self(1 << 32);
    const OASIS: Self = Self(1 << 33);
    pub(in crate::game) const MBANZA: Self = Self(1 << 34);
    pub(in crate::game) const DOCKYARD: Self = Self(1 << 35);
    /// The first bit for a kind of district that the rules name.
    const FIRST_NAMED: usize = 36;

    /// The kind that `key`, one of `DistrictSpec::adjacency`, counts under any
    /// rules.
    fn of_key(key: &str) -> Option<Self> {
        Some(match key {
            "self" => Self::ITSELF,
            "river" => Self::RIVER,
            "mountain" => Self::MOUNTAIN,
            "forest" | "woods" => Self::FOREST,
            "rainforest" | "jungle" => Self::JUNGLE,
            "reef" => Self::REEF,
            "great_barrier_reef" => Self::GREAT_BARRIER_REEF,
            "geothermal_fissure" => Self::GEOTHERMAL_FISSURE,
            "pamukkale" => Self::PAMUKKALE,
            "natural_wonder" => Self::NATURAL_WONDER,
            "wonder" => Self::WONDER,
            "resource" => Self::RESOURCE,
            "strategic_resource" => Self::STRATEGIC_RESOURCE,
            "luxury_resource" => Self::LUXURY_RESOURCE,
            "coast_resource" | "sea_resource" => Self::SEA_RESOURCE,
            "district" => Self::DISTRICT,
            "city_center" => Self::CITY_CENTER,
            "mine" => Self::MINE,
            "farm" => Self::FARM,
            "quarry" => Self::QUARRY,
            "lumber_mill" => Self::LUMBER_MILL,
            "plantation" => Self::PLANTATION,
            "nubian_pyramid" => Self::NUBIAN_PYRAMID,
            "oasis" => Self::OASIS,
            _ => return None,
        })
    }

    /// Whether any of `kinds` is among them.
    #[inline]
    pub(in crate::game) fn has(self, kinds: Self) -> bool {
        self.0 & kinds.0 != 0
    }
}

impl BitOr for Kinds {
    type Output = Self;

    #[inline]
    fn bitor(self, more: Self) -> Self {
        Self(self.0 | more.0)
    }
}

impl BitOrAssign for Kinds {
    #[inline]
    fn bitor_assign(&mut self, more: Self) {
        self.0 |= more.0;
    }
}

/// What the rules' terrains, features, resources, improvements and districts
/// count as.
pub(in crate::game) struct NeighborKinds {
    /// Flat, and with hills.
    terrains: SpecMap<[Kinds; 2]>,
    features: SpecMap<Kinds>,
    /// Short codes for the individual natural wonders districts pay for.
    /// There are more of these than spare bits in the common counts.
    pub(super) named_wonders: SpecMap<u8>,
    resources: SpecMap<Deposit>,
    /// Whole, and pillaged.
    improvements: SpecMap<[Kinds; 2]>,
    /// Those of a kind that some district's rules name.
    districts: SpecMap<Kinds>,
    /// The kinds that are one district each, without those that stand in its place.
    alone: SpecMap<Kinds>,
}

struct Deposit {
    kinds: Kinds,
    /// Out of sight until its technology or civic.
    hidden: bool,
}

impl Deposit {
    /// An Antiquity Site or a Shipwreck pays no neighbour, even in sight.
    fn of(spec: &ResourceSpec) -> Option<Self> {
        let class = match spec.class.as_str() {
            "artifact" => return None,
            "strategic" => Kinds::STRATEGIC_RESOURCE,
            "luxury" => Kinds::LUXURY_RESOURCE,
            _ => Kinds::NONE,
        };
        Some(Self {
            kinds: Kinds::RESOURCE | class,
            hidden: spec.tech.is_some() || spec.civic.is_some(),
        })
    }
}

impl NeighborKinds {
    pub(super) fn of(rules: &Rules) -> Self {
        let terrains = rules.terrains.iter().map(|(&terrain, spec)| {
            let land = if spec.water { Kinds::NONE } else { Kinds::LAND };
            let [flat, hills] = match terrain.as_str() {
                "mountain" => [Kinds::MOUNTAIN; 2],
                "coast" | "lake" => [Kinds::COAST; 2],
                "desert" => [Kinds::DESERT; 2],
                "tundra" => [Kinds::TUNDRA, Kinds::TUNDRA_HILLS],
                _ => [Kinds::NONE; 2],
            };
            (terrain, [land | flat, land | hills])
        });
        let features = rules.features.iter().map(|(&feature, spec)| {
            let named = match feature.as_str() {
                "forest" => Kinds::FOREST,
                "jungle" => Kinds::JUNGLE,
                "marsh" => Kinds::MARSH,
                "oasis" => Kinds::OASIS,
                "reef" => Kinds::REEF,
                "great_barrier_reef" => Kinds::REEF | Kinds::GREAT_BARRIER_REEF,
                "geothermal_fissure" => Kinds::GEOTHERMAL_FISSURE,
                "pamukkale" => Kinds::PAMUKKALE,
                _ => Kinds::NONE,
            };
            let wonder = if spec.natural_wonder {
                Kinds::NATURAL_WONDER
            } else {
                Kinds::NONE
            };
            (feature, named | wonder)
        });
        let resources = rules.resources.iter();
        let named_wonders = rules
            .features
            .iter()
            .filter(|(name, spec)| {
                spec.natural_wonder
                    && Kinds::of_key(name.as_str()).is_none()
                    && rules
                        .districts
                        .values()
                        .any(|d| d.adjacency.contains_key(name.as_str()))
            })
            .enumerate()
            .map(|(index, (&name, _))| {
                (
                    name,
                    u8::try_from(index + 1).expect("too many named wonders"),
                )
            })
            .collect();
        let resources =
            resources.filter_map(|(&resource, spec)| Some((resource, Deposit::of(spec)?)));
        let improvements = rules.improvements.keys().filter_map(|&improvement| {
            let kinds = match improvement.as_str() {
                "mine" => [Kinds::MINE | Kinds::ANY_MINE, Kinds::ANY_MINE],
                "farm" => [Kinds::FARM | Kinds::ANY_FARM, Kinds::ANY_FARM],
                "quarry" => [Kinds::QUARRY, Kinds::NONE],
                "lumber_mill" => [Kinds::LUMBER_MILL, Kinds::NONE],
                "plantation" => [Kinds::PLANTATION, Kinds::NONE],
                "nubian_pyramid" => [Kinds::NUBIAN_PYRAMID, Kinds::NONE],
                _ => return None,
            };
            Some((improvement, kinds))
        });
        let (districts, alone) = Self::named_districts(rules);
        Self {
            terrains: terrains.collect(),
            features: features.collect(),
            named_wonders,
            resources: resources.collect(),
            improvements: improvements.collect(),
            districts,
            alone,
        }
    }

    /// A kind of its own for each family that a district's rules name, and for
    /// each district that some rules name without its replacements.
    fn named_districts(rules: &Rules) -> (SpecMap<Kinds>, SpecMap<Kinds>) {
        let mut families: Vec<Name> = Vec::new();
        let mut alone: Vec<Name> = Vec::new();
        for spec in rules.districts.values() {
            for key in spec.adjacency.keys() {
                if Kinds::of_key(key).is_some() || !rules.districts.contains_key(key.as_str()) {
                    continue;
                }
                let district = Name::new(key);
                let (named, name) = if spec.adjacency_to_originals {
                    (&mut alone, district)
                } else {
                    (&mut families, rules.district_family_of(district))
                };
                if !named.contains(&name) {
                    named.push(name);
                }
            }
        }
        let count = families.len() + alone.len();
        assert!(
            Kinds::FIRST_NAMED + count <= u64::BITS as usize,
            "the districts' rules name {count} kinds of district",
        );
        let bit = |at: usize| Kinds(1 << (Kinds::FIRST_NAMED + at));
        let by_itself = |district: &Name| {
            let at = alone.iter().position(|named| named == district)?;
            Some(bit(families.len() + at))
        };
        let kind = |&district: &Name| {
            let family = rules.district_family_of(district);
            let in_family = families.iter().position(|named| *named == family).map(bit);
            let mut kinds =
                in_family.unwrap_or_default() | by_itself(&district).unwrap_or_default();
            if district == crate::name!("mbanza") {
                kinds |= Kinds::MBANZA;
            }
            if district == crate::name!("royal_navy_dockyard") {
                kinds |= Kinds::DOCKYARD;
            }
            (kinds != Kinds::NONE).then_some((district, kinds))
        };
        (
            rules.districts.keys().filter_map(kind).collect(),
            alone
                .iter()
                .filter_map(|district| Some((*district, by_itself(district)?)))
                .collect(),
        )
    }

    /// The kind that `key`, one of `DistrictSpec::adjacency`, counts. A
    /// district's name counts all the standing districts of its family, or with
    /// `originals` that one alone. A key the engine does not know counts nothing.
    pub(super) fn counted_by(&self, key: &str, originals: bool) -> Kinds {
        let district = || {
            if originals {
                return self.alone.get(key).copied();
            }
            // Its family's bit is the lowest: the ones for a district alone follow.
            let kinds = self.districts.get(key)?;
            Some(Kinds(kinds.0 & kinds.0.wrapping_neg()))
        };
        Kinds::of_key(key).or_else(district).unwrap_or_default()
    }

    /// Whether `resource` pays its neighbours, and only those who have found it.
    pub(super) fn may_be_unseen(&self, resource: Name) -> bool {
        (self.resources.get_interned(resource)).is_some_and(|deposit| deposit.hidden)
    }

    /// What `tile` is by its terrain and its feature.
    #[inline]
    pub(in crate::game) fn ground(&self, tile: &Tile) -> Kinds {
        let terrain = self.terrains.get_interned(tile.terrain);
        let mut kinds = terrain.map_or(Kinds::NONE, |kinds| kinds[usize::from(tile.hills)]);
        if let Some(feature) = tile.feature.and_then(|it| self.features.get_interned(it)) {
            kinds |= *feature;
        }
        kinds
    }
}

/// How many neighbours of a plot are of each kind.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(in crate::game) struct Surroundings {
    /// The binary digits of every kind's count, the ones first. Six neighbours
    /// need three.
    digits: [u64; 3],
    /// One code per adjacent wonder tile, packed at the front. Zero ends
    /// the list. This keeps the common counters at 64 bits and means we
    /// never scan the long Campus feature list on ordinary ground.
    pub(super) named_wonders: [u8; 6],
}

impl Surroundings {
    #[inline]
    fn add(&mut self, kinds: Kinds) {
        let [ones, twos, fours] = &mut self.digits;
        let second = *ones & kinds.0;
        *ones ^= kinds.0;
        let fourth = *twos & second;
        *twos ^= second;
        *fours |= fourth;
    }

    /// How many neighbours are of `kind`, one kind; of no kind, none.
    #[inline]
    pub(in crate::game) fn count(&self, kind: Kinds) -> usize {
        let digit = |at: usize| usize::from(self.digits[at] & kind.0 != 0);
        digit(0) + 2 * digit(1) + 4 * digit(2)
    }

    #[inline]
    pub(in crate::game) fn has(&self, kind: Kinds) -> bool {
        let [ones, twos, fours] = self.digits;
        Kinds(ones | twos | fours).has(kind)
    }
}

/// Who asks what stands around a plot.
#[derive(Clone, Copy)]
pub(in crate::game) struct Look<'a> {
    pub(super) game: &'a Game,
    pub(super) kinds: &'a NeighborKinds,
    /// Who is paid. With nobody, every resource is in sight and every
    /// district counts, whoever built it.
    pid: Option<usize>,
    /// What a district of their own counts as.
    own_district: Kinds,
    plan: PlanAssumption,
}

impl<'a> Look<'a> {
    #[inline]
    pub(in crate::game) fn new(
        game: &'a Game,
        kinds: &'a NeighborKinds,
        pid: Option<usize>,
        plan: PlanAssumption,
    ) -> Self {
        // Gaul's districts do not pay one another as districts.
        let gaul = pid.is_some_and(|pid| game.players[pid].civ == "Gaul");
        let own_district = if gaul {
            Kinds::ANY_DISTRICT
        } else {
            Kinds::DISTRICT | Kinds::ANY_DISTRICT
        };
        Self {
            game,
            kinds,
            pid,
            own_district,
            plan,
        }
    }

    /// What stands around `plot`, given its neighbours and the city whose
    /// centre each one is.
    #[inline]
    pub(in crate::game) fn around<'t>(
        &self,
        plot: &Tile,
        neighbors: impl Iterator<Item = (&'t Tile, Option<u32>)>,
    ) -> Surroundings {
        let mut around = Surroundings::default();
        around.add(if plot.has_river() {
            Kinds::ITSELF | Kinds::RIVER
        } else {
            Kinds::ITSELF
        });
        let mut wonders = 0;
        for (tile, city) in neighbors {
            let kinds = self.kinds_of(tile, city);
            around.add(kinds);
            if kinds.has(Kinds::NATURAL_WONDER) {
                if let Some(code) = tile
                    .feature
                    .and_then(|f| self.kinds.named_wonders.get_interned(f))
                {
                    around.named_wonders[wonders] = *code;
                    wonders += 1;
                }
            }
        }
        around
    }

    #[inline]
    fn kinds_of(&self, tile: &Tile, city: Option<u32>) -> Kinds {
        let mut kinds = self.kinds.ground(tile);
        if tile.wonder.is_some() {
            kinds |= Kinds::WONDER;
        }
        if let Some(deposit) = tile.resource.and_then(|it| self.in_sight(it)) {
            kinds |= deposit;
            if !kinds.has(Kinds::LAND) {
                kinds |= Kinds::SEA_RESOURCE;
            }
        }
        if let Some(improvement) =
            (tile.improvement).and_then(|it| self.kinds.improvements.get_interned(it))
        {
            kinds |= improvement[usize::from(tile.pillaged)];
        }
        let center = self.plan.city_center == Some(tile.pos);
        if tile.district.is_some() || tile.district_foundation.is_some() || city.is_some() || center
        {
            kinds |= self.district_kinds(tile, city, center);
        }
        kinds
    }

    /// What the district or the City Center on `tile` counts as. A city's
    /// centre is a district that no tile records as one.
    fn district_kinds(&self, tile: &Tile, city: Option<u32>, planned_center: bool) -> Kinds {
        let mut kinds = Kinds::NONE;
        if city.is_some() {
            kinds |= Kinds::CITY;
        }
        // A nuclear strike leaves a City Center pillaged: one more pillaged district.
        let center = city.and_then(|city| self.game.cities.get(&city));
        let ruined = !planned_center && center.is_some_and(|city| city.center_pillaged);
        if planned_center || (city.is_some() && city == tile.owner_city && !ruined) {
            kinds |= Kinds::CITY_CENTER;
        }
        let whole = tile.district.filter(|_| !tile.pillaged);
        let planned = tile.district_foundation.as_ref();
        let planned = (planned.filter(|_| self.plan.foundations)).map(|it| it.district);
        for district in [whole, planned].into_iter().flatten() {
            // A named district pays across a border.
            if let Some(kind) = self.kinds.districts.get_interned(district) {
                kinds |= *kind;
            }
        }
        // Nobody else's district counts; one whose city is unknown does.
        let own = |city: Option<u32>| {
            let owner = city.and_then(|city| self.game.cities.owner_of(city));
            (self.pid).is_none_or(|pid| owner.is_none_or(|owner| owner == pid))
        };
        let counts = if whole.is_some() || planned.is_some() {
            own(tile.owner_city)
        } else {
            city.is_some() && own(city) && !ruined
        };
        let pillaged = tile.pillaged && tile.district.is_some();
        if planned_center || counts {
            kinds |= self.own_district;
        } else if (pillaged && own(tile.owner_city)) || (ruined && own(city)) {
            kinds |= Kinds::ANY_DISTRICT;
        }
        kinds
    }

    /// What `resource` counts as, if it pays what stands beside it. The host
    /// asks for a neighbour's resource as the plot's owner sees it, so Coal pays
    /// an Industrial Zone from Industrialization on, not before.
    #[inline]
    fn in_sight(&self, resource: Name) -> Option<Kinds> {
        let deposit = self.kinds.resources.get_interned(resource)?;
        let seen = |pid| self.game.resource_visible_to(pid, resource);
        (!deposit.hidden || self.pid.is_none_or(seen)).then_some(deposit.kinds)
    }
}

impl Game {
    /// The neighbours of the tile at `index`, each with the city whose centre
    /// it is.
    #[inline]
    pub(in crate::game) fn neighbors_at(
        &self,
        index: usize,
    ) -> impl Iterator<Item = (&Tile, Option<u32>)> {
        let tiles = self.map.tiles.values().as_slice();
        let ring = self.map.neighbor_indices(index);
        (0..ring.as_slice().len()).map(move |at| {
            let index = ring.as_slice()[at] as usize;
            (&tiles[index], self.city_by_pos.get_index(index))
        })
    }

    /// What stands around `pos`, as it pays `pid`.
    pub(in crate::game) fn surroundings(&self, pid: usize, pos: Pos) -> Surroundings {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return Surroundings::default();
        };
        let kinds = &AdjacencyTables::get(&self.rules).kinds;
        let look = Look::new(self, kinds, Some(pid), PlanAssumption::default());
        let plot = &self.map.tiles.values().as_slice()[index];
        look.around(plot, self.neighbors_at(index))
    }

    /// Whether `resource` on a neighbouring tile pays `pid`: a Fishery asks
    /// what a district does.
    pub(in crate::game) fn resource_pays_beside(&self, pid: usize, resource: Name) -> bool {
        let kinds = &AdjacencyTables::get(&self.rules).kinds;
        let look = Look::new(self, kinds, Some(pid), PlanAssumption::default());
        look.in_sight(resource).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every count from none to six, each kind on its own.
    #[test]
    fn each_kind_is_counted_apart_from_the_others() {
        let kinds: Vec<Kinds> = (0..u64::BITS).map(|bit| Kinds(1 << bit)).collect();
        // Kind `k` is `k % 7` of the six neighbours, from a different one on.
        let is_of = |neighbor: usize, k: usize| (neighbor + k) % 6 < k % 7;
        let mut around = Surroundings::default();
        for neighbor in 0..6 {
            let mut tile = Kinds::NONE;
            for (k, &kind) in kinds.iter().enumerate() {
                if is_of(neighbor, k) {
                    tile |= kind;
                }
            }
            around.add(tile);
        }
        for (k, &kind) in kinds.iter().enumerate() {
            assert_eq!(around.count(kind), k % 7, "kind {k}");
            assert_eq!(around.has(kind), k % 7 > 0, "kind {k}");
        }
        assert_eq!(around.count(Kinds::NONE), 0);
    }
}
