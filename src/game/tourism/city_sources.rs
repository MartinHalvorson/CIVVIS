//! What each source of a city's Tourism pays.
//!
//! Ordinary city Culture goes towards domestic tourists. Only specific effects turn Culture into
//! Tourism, such as Flight on improvements. Each is counted at its source, once.

use super::*;
use std::cell::OnceCell;

/// An empire as its cities' Tourism is worked out: what its technologies, leader, Great People
/// and Age say about every one of them. What few cities ask for is read when one does.
pub(super) struct Attractions<'a> {
    game: &'a Game,
    pid: usize,
    player: &'a Player,
    names: &'static TourismNames,
    tables: &'a TourismRuleTables,
    empire_pct: f64,
    /// What matches a simulated rival to the live ones. It is no rule of the game's, so it scales
    /// the whole number.
    field: f64,
    works: Arc<GreatWorksByCity>,
    pieces: Option<Arc<GreatWorkPiecesByCity>>,
    leader_sites: Vec<(u32, Pos, f64)>,
    per_campus: i64,
    per_industrial_zone: i64,
    per_games_venue: i64,
    /// What the government pays for every district but the City Center.
    per_district: f64,
    /// Flight's: Tourism from the Culture of improvements and districts.
    culture_draws: bool,
    walls_draw: bool,
    has_flight: bool,
    in_a_bright_age: bool,
    /// Wish You Were Here in a Golden or Heroic Age.
    travel_age: bool,
    is_gaul: bool,
    /// Tourism for each unit of renewable Power, and what multiplies the Power first.
    per_renewable_power: f64,
    renewable_power_multiplier: f64,
    era: OnceCell<usize>,
    wonder_factor: OnceCell<f64>,
    seaside_resort_multiplier: OnceCell<f64>,
    parks: OnceCell<Vec<(u32, [Pos; 4])>>,
}

/// One city's Tourism as its sources are added, and the plots they stand on if anybody asks.
#[derive(Default)]
struct Draw {
    secular: f64,
    religious: f64,
    by_plot: Option<BTreeMap<Pos, f64>>,
    by_source: Option<Paid>,
}

impl Draw {
    fn add(&mut self, plot: Pos, amount: f64) {
        self.secular += amount;
        self.show(plot, amount);
    }

    fn add_religious(&mut self, plot: Pos, amount: f64) {
        self.religious += amount;
        self.show(plot, amount);
    }

    /// What was added since the last of these came from `by`.
    fn note(&mut self, by: PaidBy) {
        let so_far = self.secular + self.religious;
        if let Some(sources) = self.by_source.as_mut() {
            sources.reach(by, so_far);
        }
    }

    fn show(&mut self, plot: Pos, amount: f64) {
        if let Some(plots) = self.by_plot.as_mut().filter(|_| amount != 0.0) {
            *plots.entry(plot).or_default() += amount;
        }
    }
}

impl<'a> Attractions<'a> {
    pub(super) fn of(game: &'a Game, pid: usize, tables: &'a TourismRuleTables) -> Self {
        let names = TourismNames::get();
        let player = &game.players[pid];
        let gift = |key: &str| player.counters.get(key).copied().unwrap_or(0);
        let (games_campus, per_games_venue) = game.world_games_tourism(pid);
        let in_a_bright_age = matches!(player.age.as_str(), "golden" | "heroic");
        let mut leader_sites = game.swan_king_tourism(pid);
        let bakuhan = game.bakuhan_tourism_sites(pid).into_iter();
        leader_sites.extend(bakuhan.map(|(city, site)| (city, site, 1.0)));
        Self {
            game,
            pid,
            player,
            names,
            tables,
            empire_pct: (game.tree_effect(pid, names.tourism_pct)
                + game.monopoly_bonuses(pid).1
                + game.gov_effects(pid).tourism_pct)
                .max(-100.0),
            field: game.live_tourism_factor(pid),
            works: game.housed_great_works(pid),
            pieces: (!player.great_work_pieces.is_empty())
                .then(|| game.housed_great_work_pieces(pid)),
            leader_sites,
            per_campus: gift("great_person:campus_tourism") + games_campus,
            per_industrial_zone: gift("great_person:industrial_zone_tourism"),
            per_games_venue,
            per_district: game.government_sum(pid, |effects| effects.tourism_per_district),
            culture_draws: game.tree_effect(pid, names.improvement_culture_tourism) > 0.0,
            walls_draw: game.tree_effect(pid, names.wall_tourism) > 0.0,
            has_flight: player.techs.contains(&names.flight),
            in_a_bright_age,
            travel_age: in_a_bright_age && player.dedications.contains("wish_you_were_here"),
            is_gaul: game.owns_civ_unique(pid, "Gaul"),
            per_renewable_power: game.empire_wonder_effect(pid, names.renewable_power_tourism),
            renewable_power_multiplier: 1.0
                + game.empire_wonder_effect(pid, names.renewable_power_pct) / 100.0,
            era: OnceCell::new(),
            wonder_factor: OnceCell::new(),
            seaside_resort_multiplier: OnceCell::new(),
            parks: OnceCell::new(),
        }
    }

    /// What `city` draws. Each plot's share of it is added to `plots`, and what
    /// each source pays before the empire's percentages to `sources`.
    pub(super) fn draw_of(
        &self,
        city: &City,
        plots: Option<&mut BTreeMap<Pos, f64>>,
        sources: Option<&mut Vec<(PaidBy, f64)>>,
    ) -> CityTourism {
        let mut draw = Draw {
            by_plot: plots.is_some().then(BTreeMap::new),
            by_source: sources.is_some().then(Paid::default),
            ..Draw::default()
        };
        self.leader_sites(city, &mut draw);
        draw.note(PaidBy::Civilization);
        self.wonders(city, &mut draw);
        draw.note(PaidBy::Wonders);
        self.products(city, &mut draw);
        draw.note(PaidBy::Products);
        self.gifted_districts(city, &mut draw);
        draw.note(PaidBy::GreatPeople);
        self.governed_districts(city, &mut draw);
        draw.note(PaidBy::Government);
        self.district_adjacency(city, &mut draw);
        draw.note(PaidBy::GreatPeople);
        self.great_works(city, &mut draw);
        draw.note(PaidBy::GreatWorks);
        self.holy_city(city, &mut draw);
        draw.note(PaidBy::HolyCity);
        self.district_culture(city, &mut draw);
        draw.note(PaidBy::Districts);
        self.buildings(city, &mut draw);
        draw.note(PaidBy::Buildings);
        self.improvements(city, &mut draw);
        self.power_plants(city, &mut draw);
        draw.note(PaidBy::Buildings);
        let whole = |raw: f64| (raw * (100.0 + self.empire_pct) / 100.0).trunc() * self.field;
        let paid = CityTourism {
            secular: whole(draw.secular),
            religious: whole(draw.religious),
            modern_pct: self.modern_pct(city),
        };
        if let (Some(plots), Some(by_plot)) = (plots, draw.by_plot) {
            // Each plot is shown its share of what the city pays.
            let raw = draw.secular + draw.religious;
            let share = if raw == 0.0 { 0.0 } else { paid.total() / raw };
            for (plot, amount) in by_plot {
                *plots.entry(plot).or_default() += amount * share;
            }
        }
        if let (Some(sources), Some(by_source)) = (sources, draw.by_source) {
            sources.extend(by_source.lines);
        }
        paid
    }

    /// The Film Studio's percentage, against civilizations in the Modern era or later.
    fn modern_pct(&self, city: &City) -> f64 {
        let is_one =
            |building: &Name| self.tables.building_flags(*building) & BT_MODERN_TOURISM != 0;
        if city.buildings.iter().any(is_one) {
            self.game
                .city_building_effect(city, self.names.modern_civ_tourism_pct)
        } else {
            0.0
        }
    }

    fn leader_sites(&self, city: &City, draw: &mut Draw) {
        for &(of, site, paid) in &self.leader_sites {
            if of == city.id {
                draw.add(site, paid.trunc());
            }
        }
    }

    /// TOURISM_BASE_FROM_WONDER plus TOURISM_ADVANCED_ERA_WONDER for each personal era past the
    /// Wonder's unlock, and what its own row says. A capture can give a player a Wonder ahead of
    /// their own progress. One in ruins pays nothing (0x2a28cc).
    fn wonders(&self, city: &City, draw: &mut Draw) {
        if city.wonders.is_empty() {
            return;
        }
        let era = *self.era.get_or_init(|| self.game.player_era(self.pid));
        // France's 200 and the 150 of Wish You Were Here are factors of one effect. Their
        // percentages are added; no logged game has both. `COMMEMORATION_TOURISM_GA_WONDERS`
        // asks for an established Governor (`REQUIRES_CITY_HAS_GOVERNOR`).
        let mut factor = *self
            .wonder_factor
            .get_or_init(|| self.game.wonder_tourism_factor(self.pid));
        if self.travel_age && self.game.city_has_established_governor(self.pid, city.id) {
            factor += 0.5;
        }
        for (wonder, plot) in city.working_wonders() {
            let age = era.saturating_sub(self.game.wonder_era(wonder.as_str()));
            draw.add(
                *plot,
                ((self.game.rules.parameters.tourism_base_from_wonder + age as f64) * factor)
                    .trunc(),
            );
            draw.add(*plot, self.tables.wonder_base(*wonder));
        }
    }

    fn products(&self, city: &City, draw: &mut Draw) {
        draw.add(city.pos, self.game.housed_products(city).len() as f64);
    }

    /// Tata and Ibuka grant permanent player modifiers. Their district type tests track completed
    /// holdings, including later builds, replacements and pillaged districts. World Games also
    /// checks the building in the district's city.
    fn gifted_districts(&self, city: &City, draw: &mut Draw) {
        if (
            self.per_campus,
            self.per_industrial_zone,
            self.per_games_venue,
        ) == (0, 0, 0)
        {
            return;
        }
        for (district, &plot) in &city.districts {
            let family = self.game.district_family(*district);
            let amount = if family == self.names.campus {
                self.per_campus
            } else if family == self.names.industrial_zone {
                self.per_industrial_zone
            } else if self.is_games_venue(city, family) {
                self.per_games_venue
            } else {
                0
            };
            draw.add(plot, amount as f64);
        }
    }

    fn is_games_venue(&self, city: &City, family: Name) -> bool {
        let building = if family == crate::name!("entertainment_complex") {
            crate::name!("stadium")
        } else if family == crate::name!("water_park") {
            crate::name!("aquatics_center")
        } else {
            return false;
        };
        self.game.city_has_active_building_family(city, building)
    }

    fn governed_districts(&self, city: &City, draw: &mut Draw) {
        if self.per_district == 0.0 {
            return;
        }
        for (district, &plot) in &city.districts {
            if self.game.district_family(*district) != crate::name!("city_center") {
                draw.add(plot, self.per_district);
            }
        }
    }

    /// Kenzo Tange's, for the districts that were finished when he acted.
    fn district_adjacency(&self, city: &City, draw: &mut Draw) {
        if city.keepsakes.adjacency_tourism == 0 {
            return;
        }
        for (district, &plot) in &city.districts {
            let uses = city.tourism_charges_at(plot);
            if uses != 0 {
                let game = self.game;
                let beside = game.district_adjacency_tourism(city, *district, plot, uses);
                draw.add(plot, beside);
            }
        }
    }

    fn great_works(&self, city: &City, draw: &mut Draw) {
        let game = self.game;
        let pieces = self.pieces.as_ref().and_then(|housed| housed.get(&city.id));
        let works = self.works.get(&city.id);
        if pieces.is_none() && works.is_none() {
            return;
        }
        let governor_pct =
            game.governor_effect(self.pid, city.id, self.names.great_work_tourism_pct);
        if let Some(pieces) = pieces {
            let extras = game.great_work_extras_in(self.pid, city.id, pieces, governor_pct);
            draw.add(city.pos, extras.tourism);
            let heritage = game.heritage_art_tourism(self.pid, city.id, pieces, governor_pct);
            draw.add(city.pos, heritage);
        }
        for (kind, &count) in works.into_iter().flatten() {
            let local_pct = match kind.as_str() {
                "writing" | "art" | "religious_art" | "music" | "any" => governor_pct,
                "relic" => game.relic_tourism_pct(city),
                _ => 0.0,
            };
            let paid = game.great_work_tourism_with(self.pid, kind, local_pct) * count as f64;
            if kind == "relic" {
                draw.add_religious(city.pos, paid);
            } else {
                draw.add(city.pos, paid);
            }
        }
    }

    /// `TOURISM_FROM_HOLY_CITY`, for the Holy City of one's own religion. Another founder's pays
    /// its captor nothing.
    fn holy_city(&self, city: &City, draw: &mut Draw) {
        if self.player.holy_city == Some(city.id) {
            let pct = self.game.religious_tourism_pct(city);
            draw.add_religious(city.pos, (8.0 * (1.0 + pct / 100.0)).trunc());
        }
    }

    fn district_culture(&self, city: &City, draw: &mut Draw) {
        if !self.culture_draws {
            return;
        }
        for (district, &plot) in &city.districts {
            let share = self.tables.district_flight(*district);
            if share > 0.0 && self.game.district_is_active(city, district, plot) {
                let culture = self.game.district_yields(district, plot).culture;
                draw.add(plot, (culture * share).trunc());
            }
        }
    }

    fn buildings(&self, city: &City, draw: &mut Draw) {
        for building in &city.buildings {
            if self.tables.building_flags(*building) & BT_ANY_DIRECT_TOURISM == 0 {
                continue;
            }
            let Some(row) = self.tables.building_row(*building) else {
                continue;
            };
            if !self.building_works(city, building) {
                continue;
            }
            if self.has_flight && row.feature_after_flight != 0.0 {
                for &plot in &city.owned_tiles {
                    // 0x2dc9f0 asks for no passable ground.
                    if self.game.map.tiles[&plot].feature.is_some()
                        && self.game.city_works_at(city, plot)
                    {
                        draw.add(plot, row.feature_after_flight);
                    }
                }
            }
            draw.add(city.pos, self.building(city, row));
        }
    }

    fn building_works(&self, city: &City, building: &Name) -> bool {
        !city.pillaged_buildings.contains(building)
            && self.game.building_district_is_active(city, building)
    }

    fn building(&self, city: &City, row: &BuildingTourismRow) -> f64 {
        let mut tourism = row.tourism;
        if self.walls_draw {
            tourism += row.after_conservation;
        }
        if self.has_flight {
            tourism += at_population(city.pop, row.pop10_after_flight, row.pop20_after_flight);
        }
        tourism += at_population(city.pop, row.pop10, row.pop20);
        if row.coastal_wonder != 0.0 {
            tourism += row.coastal_wonder * self.wonders_by_the_sea(city) as f64;
        }
        // Once, however many fissures there are.
        let fissure = Some(self.names.geothermal_fissure);
        if row.geothermal != 0.0
            && self
                .game
                .held_plots_about(city, |tile| tile.feature == fissure)
                > 0
        {
            tourism += row.geothermal;
        }
        if self.in_a_bright_age && row.golden_age_faith_pct != 0.0 {
            tourism *= 1.0 + row.golden_age_faith_pct / 100.0;
        }
        tourism
    }

    /// The Aquatics Center pays through the Wonder's district, whose sum knows no ruins
    /// (0x2dc598).
    fn wonders_by_the_sea(&self, city: &City) -> usize {
        let is_sea = |plot: Pos| {
            let terrain = self.game.map.tiles[&plot].terrain;
            terrain == self.names.coast || terrain == self.names.lake
        };
        city.wonders
            .values()
            .filter(|&&plot| {
                is_sea(plot) || self.game.nbrs(plot).iter().any(|&beside| is_sea(beside))
            })
            .count()
    }

    fn improvements(&self, city: &City, draw: &mut Draw) {
        let golden_gate = city
            .wonder_works(&self.names.golden_gate_bridge)
            .then_some(1.0 + self.tables.golden_gate_pct / 100.0);
        for &plot in &city.owned_tiles {
            let tile = &self.game.map.tiles[&plot];
            let Some(improvement) = tile.improvement else {
                continue;
            };
            let Some(row) = self.tables.improvement_row(improvement) else {
                continue;
            };
            // Pillaged, it has no yields left to pay from. Its Appeal it has still, and a Seaside
            // Resort that pays from Appeal goes on paying it.
            if tile.pillaged && row.appeal_tourism == 0.0 {
                continue;
            }
            if row.is_national_park && self.is_park_without_appeal(plot) {
                continue;
            }
            // A park is counted by itself. The rest are looked for three tiles about the City
            // Center (0x2dc7b8).
            let near = row.is_national_park || self.game.city_works_at(city, plot);
            let improved = Improved::new(self, plot, tile);
            if near && row.any_direct_tourism {
                draw.add(plot, self.improvement(row, &improved, golden_gate));
            }
            if tile.pillaged {
                continue;
            }
            if self.per_renewable_power != 0.0 && (row.power != 0.0 || row.is_renewable_gen) {
                let mut power = self.game.improvement_power(self.pid, improvement);
                if row.is_renewable_gen {
                    power += self.governor_power(city);
                }
                draw.add(plot, self.renewable_power(power));
            }
            let after_flight = row.culture_after_flight || (self.is_gaul && row.is_mine);
            if near && (row.culture_at_once || (self.culture_draws && after_flight)) {
                let culture = improved.gain(|yields| yields.culture);
                draw.add(plot, culture * golden_gate.unwrap_or(1.0));
            }
            draw.note(PaidBy::Improvement(improvement));
        }
    }

    /// A park of no Appeal in all pays nothing (0x63cbb8).
    fn is_park_without_appeal(&self, plot: Pos) -> bool {
        let parks = self
            .parks
            .get_or_init(|| self.game.established_national_parks(self.pid));
        let park = parks.iter().find(|(_, park)| park.contains(&plot));
        park.is_some_and(|(_, park)| {
            let appeal: i32 = park.iter().map(|at| self.game.tile_appeal(*at)).sum();
            appeal <= 0
        })
    }

    /// What an improvement draws by itself, not through its Culture or its Power.
    fn improvement(
        &self,
        row: &ImpTourismRow,
        improved: &Improved,
        golden_gate: Option<f64>,
    ) -> f64 {
        let mut tourism = 0.0;
        // Appeal is a walk over the plot's neighbours, so it is only read where it is paid for:
        // that of today, below zero as well if later surroundings have dragged it there.
        if row.appeal_tourism != 0.0 {
            tourism += row.appeal_tourism * self.game.tile_appeal(improved.plot) as f64;
        }
        if !improved.tile.pillaged {
            tourism += row.tourism;
            // BBG Seaside Resorts draw from their Gold without a Flight requirement.
            if row.gold_tourism != 0.0 {
                tourism += improved.gain(|yields| yields.gold) * row.gold_tourism;
            }
            if self.has_flight {
                tourism += row.after_flight;
                if row.faith_after_flight != 0.0 || row.food_after_flight != 0.0 {
                    tourism += improved.gain(|yields| yields.faith) * row.faith_after_flight
                        + improved.gain(|yields| yields.food) * row.food_after_flight;
                }
            }
        }
        if row.is_seaside_resort {
            tourism = (tourism * self.seaside_resort_multiplier()).trunc();
        }
        // The Commemoration (`COMMEMORATION_TOURISM_GA_NATIONAL_PARKS` 100) is a percentage of
        // the player's and the bridge's one of the city's: one is taken of the other.
        if self.travel_age && row.is_national_park {
            tourism *= 2.0;
        }
        match golden_gate {
            Some(multiplier) => (tourism * multiplier).trunc(),
            None => tourism,
        }
    }

    fn seaside_resort_multiplier(&self) -> f64 {
        *self.seaside_resort_multiplier.get_or_init(|| {
            let pct = self
                .game
                .empire_wonder_effect(self.pid, self.names.seaside_resort_tourism_pct);
            1.0 + pct / 100.0
        })
    }

    fn power_plants(&self, city: &City, draw: &mut Draw) {
        if self.per_renewable_power == 0.0 {
            return;
        }
        let mut power = 0.0;
        for building in &city.buildings {
            if self.tables.building_flags(*building) & BT_RENEWABLE_POWER != 0
                && self.building_works(city, building)
            {
                let row = self.tables.building_row(*building);
                power += row.map_or(0.0, |row| row.renewable_power_generated);
            }
        }
        if self
            .game
            .city_has_active_building_family(city, self.names.hydroelectric_dam)
        {
            power += self.governor_power(city);
        }
        draw.add(city.pos, self.renewable_power(power));
    }

    /// What the Governor of `city` adds to each of its sources of renewable Power.
    fn governor_power(&self, city: &City) -> f64 {
        self.game
            .governor_effect(self.pid, city.id, self.names.renewable_power_bonus)
    }

    fn renewable_power(&self, power: f64) -> f64 {
        power * self.renewable_power_multiplier * self.per_renewable_power
    }
}

/// An improvement, and what its plot yields beyond the bare ground once that is
/// asked for.
struct Improved<'a> {
    empire: &'a Attractions<'a>,
    plot: Pos,
    tile: &'a Tile,
    yields: OnceCell<(Yields, Yields)>,
}

impl<'a> Improved<'a> {
    fn new(empire: &'a Attractions<'a>, plot: Pos, tile: &'a Tile) -> Self {
        Self {
            empire,
            plot,
            tile,
            yields: OnceCell::new(),
        }
    }

    /// The library's second reading (`2de630`) leaves out the improvement and with
    /// it every modifier: a Wonder's Culture on Rainforest or a Lighthouse's Food
    /// on Coast is drawn by whatever improvement stands there. What it keeps is
    /// terrain, feature, resource, a disaster's soil and a Natural Wonder beside.
    fn gain(&self, of: impl Fn(&Yields) -> f64) -> f64 {
        let (with, without) = self.yields.get_or_init(|| {
            let Attractions { game, pid, .. } = *self.empire;
            let mut bare = *self.tile;
            bare.improvement = None;
            bare.resource = bare
                .resource
                .filter(|resource| game.resource_visible_to(pid, *resource));
            (
                game.player_tile_yields(pid, self.plot, self.tile),
                game.ground_tile_yields(self.plot, &bare),
            )
        });
        whole_gain(of(with), of(without))
    }
}
