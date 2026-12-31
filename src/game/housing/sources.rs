//! Where a city's Housing comes from: one function for each source.

use super::*;
use crate::game::amenities::tables::{
    amenity_rule_tables, AmenityRuleTables, ImprovementHousing, LATER_HOUSING,
};
use crate::game::city::placed_districts::{PlacedDistricts, Seat};
use crate::rules::GovEffects;
use std::borrow::Cow;
use std::cell::OnceCell;

/// One city, and what several sources of its Housing ask about it.
struct CityHousing<'g> {
    game: &'g Game,
    city: &'g City,
    tables: &'g AmenityRuleTables,
    government: Cow<'g, GovEffects>,
    districts: &'g PlacedDistricts,
    /// Its specialty districts that work.
    specialties: usize,
    has_aqueduct: bool,
    /// The titles of the Governor established here.
    titles: usize,
}

/// What the buildings that work bring, themselves or through something else.
#[derive(Default)]
struct WorkingBuildings {
    housing: f64,
    wall_levels: usize,
    shrine: bool,
    temple: bool,
}

impl Game {
    pub(in crate::game) fn city_housing_sources_uncached(&self, city: &City) -> HousingSources {
        CityHousing::of(self, city, &self.placed_districts(city)).sources()
    }
}

impl<'g> CityHousing<'g> {
    fn of(game: &'g Game, city: &'g City, districts: &'g PlacedDistricts) -> Self {
        let tables = amenity_rule_tables(&game.rules);
        Self {
            game,
            city,
            tables,
            government: game.gov_effects(city.owner),
            specialties: districts.working_specialties(),
            has_aqueduct: districts.seat_works(Seat::District(crate::name!("aqueduct"))),
            districts,
            titles: game.city_governor_titles(city),
        }
    }

    fn sources(&self) -> HousingSources {
        let (game, city) = (self.game, self.city);
        let (fresh, coastal) = game.city_water(city);
        let buildings = self.working_buildings();
        let mut sources = HousingSources {
            water: Game::city_housing_floor(fresh, coastal, self.has_aqueduct),
            buildings: self.in_the_center()
                + buildings.housing
                + self.for_the_faithful(&buildings)
                + self.in_wonders(),
            districts: self.in_districts(),
            improvements: self.in_improvements(),
            civics: self.by_cards() + self.by_government(),
            great_people: f64::from(city.keepsakes.housing),
            other: game.city_resource_industry_effects(city).housing
                + game.start_housing(city)
                + self.government.wall_level_housing * buildings.wall_levels as f64,
            ..HousingSources::default()
        };
        game.add_leader_housing(city, self.has_aqueduct, &mut sources);
        sources
    }

    /// The Palace, and what a pantheon gives a City Center without water.
    fn in_the_center(&self) -> f64 {
        let mut housing = self.game.pantheon_dry_city_housing(self.city);
        if self.titles > 0 && self.game.base_ruleset.uses_bbg() {
            housing += self.game.governor_effect(
                self.city.owner,
                self.city.id,
                crate::name!("city_center_housing"),
            );
        }
        if self.game.palace_works(self.city) {
            housing += self.tables.palace_housing;
        }
        housing
    }

    fn in_districts(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let governed = [crate::name!("neighborhood"), crate::name!("aqueduct")];
        let mut housing = game.housing_boom(city, crate::name!("district_housing"));
        for it in self.districts.working() {
            housing += game.district_housing(it.name, it.pos);
            housing += game.theresian_housing(city, it.family);
            if governed.contains(&it.family) {
                let effect = crate::name!("neighborhood_aqueduct_housing");
                housing += game.governor_effect(city.owner, city.id, effect);
            }
        }
        housing
    }

    /// An improvement's own Housing counts within three tiles, as far as the
    /// citizens work. What it gains later is a modifier of the city that has the
    /// plot, at any distance, and of the builder's Capital if the plot is not the
    /// builder's.
    fn in_improvements(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let known = OnceCell::new();
        let later = |row: &ImprovementHousing| -> f64 {
            let known = known.get_or_init(|| self.later_housing_known());
            let later = row.later.iter().zip(known).filter(|(_, known)| **known);
            later.map(|(more, _)| more).sum()
        };
        let row_of = |tile: &Tile| {
            let improvement = tile.improvement.filter(|_| !tile.pillaged)?;
            self.tables.improvement_housing.get_interned(improvement)
        };
        let mut housing = 0.0;
        for &at in &city.owned_tiles {
            let Some((tile, row)) = game
                .map
                .get(at)
                .and_then(|tile| Some((tile, row_of(tile)?)))
            else {
                continue;
            };
            if game.wdist_capped(city.pos, at, 3) <= 3 {
                housing += row.base;
            }
            if row.has_later && !game.pays_its_builder_abroad(tile) {
                housing += later(row);
            }
        }
        let abroad = !game.players[city.owner].improved_abroad.is_empty();
        if abroad && game.city_has_palace(city) {
            let rows = game.works_abroad(city.owner).filter_map(row_of);
            housing += rows.filter(|row| row.has_later).map(later).sum::<f64>();
        }
        housing
    }

    /// Which of [`LATER_HOUSING`]'s technologies and civics its owner has.
    fn later_housing_known(&self) -> [bool; LATER_HOUSING.len()] {
        let player = &self.game.players[self.city.owner];
        self.tables.later_housing_by.map(|(by, is_technology)| {
            let known = if is_technology {
                &player.techs
            } else {
                &player.civics
            };
            known.contains(&by)
        })
    }

    fn working_buildings(&self) -> WorkingBuildings {
        let (game, city) = (self.game, self.city);
        let mut working = WorkingBuildings::default();
        for building in &city.buildings {
            let Some(row) = self.tables.building_housing.get_interned(*building) else {
                continue;
            };
            if city.pillaged_buildings.contains(building) || !self.districts.has(row.seat) {
                continue;
            }
            working.housing += row.base;
            // A Lighthouse's 2 more asks for a coast tile beside the city, and
            // a lake is one. The housing a city has from its site asks for the
            // sea.
            if row.coastal != 0.0
                && city.keepsakes.lighthouse_came_first == 0
                && game.city_is_coastal(city)
            {
                working.housing += row.coastal;
            }
            working.wall_levels += usize::from(row.wall);
            working.shrine |= row.shrine;
            working.temple |= row.temple;
        }
        // The Audience Chamber asks for an established Governor, and Civil
        // Prestige for one with two titles: 19 of 19 live postings with two
        // or more were paid on the turn established, 0 of 12 with one.
        working.housing +=
            game.paid_to_a_governed_city(city, crate::name!("governor_city_housing"));
        working
    }

    /// A follower belief pays the city for its Shrine or its Temple.
    fn for_the_faithful(&self, buildings: &WorkingBuildings) -> f64 {
        let paid = |effect| self.game.city_religion_belief_effect(self.city, effect);
        let mut housing = 0.0;
        if buildings.shrine {
            housing += paid(crate::name!("shrine_housing"));
        }
        if buildings.temple {
            housing += paid(crate::name!("temple_housing"));
        }
        housing
    }

    /// Its own Wonders, and the empire's that house every city.
    fn in_wonders(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let own = city.working_wonders();
        let own = own.map(|(wonder, _)| self.tables.wonders[*wonder].housing);
        own.sum::<f64>()
            + game.empire_wonder_effect(city.owner, crate::name!("empire_housing"))
            + self.in_wonders_near()
    }

    /// The league's Hanging Gardens house each city of their owner within six tiles.
    fn in_wonders_near(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        if game.empire_wonder_effect(city.owner, crate::name!("regional_housing")) == 0.0 {
            return 0.0;
        }
        game.cities.with_ids_for_owner(city.owner, |cids| {
            let wonders = cids
                .iter()
                .flat_map(|cid| game.cities[cid].working_wonders());
            let rows = wonders.map(|(&wonder, &at)| (at, &self.tables.wonders[wonder]));
            let near = rows.filter(|(at, row)| {
                row.regional_housing != 0.0
                    && game.wdist(*at, city.pos) <= row.regional_housing_range
            });
            near.map(|(_, row)| row.regional_housing).sum()
        })
    }

    fn by_cards(&self) -> f64 {
        let cards = (self.game).card_effects(self.city.owner, &self.tables.card_housing);
        let each = cards.of(crate::name!("housing_per_specialty_district"));
        let mut housing = cards.of(crate::name!("city_housing")) + each * self.specialties as f64;
        for (least, card) in [
            (1, crate::name!("housing_at_1_district")),
            (2, crate::name!("housing_at_2_districts")),
            (3, crate::name!("housing_at_3_districts")),
        ] {
            if self.specialties >= least {
                housing += cards.of(card);
            }
        }
        if self.titles >= 2 {
            housing += cards.of(crate::name!("governor_housing"));
        }
        housing
    }

    fn by_government(&self) -> f64 {
        let mut housing = self.government.housing;
        if self.specialties >= 1 {
            housing += self.government.district_city_housing;
        }
        housing
    }
}
