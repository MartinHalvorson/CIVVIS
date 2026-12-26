//! Where a city's Housing comes from: one function for each source.

use super::*;
use crate::game::amenities::tables::{amenity_rule_tables, AmenityRuleTables, LATER_HOUSING};
use crate::game::city::placed_districts::{PlacedDistricts, Seat};
use crate::rules::GovEffects;
use std::cell::OnceCell;

/// One city, and what several sources of its Housing ask about it.
struct CityHousing<'g> {
    game: &'g Game,
    city: &'g City,
    tables: &'g AmenityRuleTables,
    government: GovEffects,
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
                + self.government.wall_level_housing * buildings.wall_levels as f64,
            ..HousingSources::default()
        };
        game.add_leader_housing(city, self.has_aqueduct, &mut sources);
        sources
    }

    /// The Palace, and what a pantheon gives a City Center without water.
    fn in_the_center(&self) -> f64 {
        let mut housing = self.game.pantheon_dry_city_housing(self.city);
        if self.game.palace_works(self.city) {
            housing += self.tables.palace_housing;
        }
        housing
    }

    fn in_districts(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let governed = [crate::name!("neighborhood"), crate::name!("aqueduct")];
        let mut housing = 0.0;
        for it in self.districts.working() {
            housing += game.district_housing(it.name, it.pos);
            if governed.contains(&it.family) {
                let effect = crate::name!("neighborhood_aqueduct_housing");
                housing += game.governor_effect(city.owner, city.id, effect);
            }
        }
        housing
    }

    /// Those within three tiles, which is as far as its citizens work.
    fn in_improvements(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let known = OnceCell::new();
        let mut housing = 0.0;
        for &at in &city.owned_tiles {
            let tile = game.map.get(at).filter(|tile| !tile.pillaged);
            let improvement = tile.and_then(|tile| tile.improvement);
            let row = improvement.and_then(|it| self.tables.improvement_housing.get_interned(it));
            let Some(row) = row.filter(|_| game.wdist_capped(city.pos, at, 3) <= 3) else {
                continue;
            };
            housing += row.base;
            if row.has_later {
                let known = known.get_or_init(|| self.later_housing_known());
                let later = row.later.iter().zip(known).filter(|(_, known)| **known);
                housing += later.map(|(more, _)| more).sum::<f64>();
            }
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
            if city.pillaged_buildings.contains(building) || !self.districts.seat_works(row.seat) {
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
            // The Audience Chamber asks for an established Governor, and Civil
            // Prestige for one with two titles: 19 of 19 live postings with two
            // or more were paid on the turn established, 0 of 12 with one.
            if self.titles >= 1 {
                working.housing += row.governor;
            }
            working.wall_levels += usize::from(row.wall);
            working.shrine |= row.shrine;
            working.temple |= row.temple;
        }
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
        own.sum::<f64>() + game.empire_wonder_effect(city.owner, crate::name!("empire_housing"))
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
