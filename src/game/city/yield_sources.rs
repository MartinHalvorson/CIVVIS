//! The longest sources of a city's yields: its buildings and its trade routes.
//!
//! `city_yields_inner` adds up everything a city makes, one source after the
//! next. Its buildings are read here, by what `tables.rs` holds about each,
//! the routes it sends in `route_sender.rs`, and those that reach it in
//! `route_arrivals.rs`.

use super::placed_districts::Seat;
use super::*;

mod route_arrivals;
pub(in crate::game) use route_arrivals::BeforeRoutes;
pub(in crate::game::city) use route_arrivals::UpToRoutes;
mod route_sender;
mod tables;
pub(crate) use tables::BuildingYieldTables;
use tables::{BuildingCard, FromAdjacency, Gift};

impl Game {
    /// Gathering Storm pays a building multiplier once for population and
    /// once for the district's own adjacency.
    pub(crate) fn building_policy_halves(&self, city: &City, family: Name) -> u8 {
        let Some(card) = BuildingCard::that_multiplies(family) else {
            return 0;
        };
        let many = self.rules.abilities.requires_city_has_high_population;
        u8::from(f64::from(city.pop) >= many) + u8::from(self.earns_the_card(city, card, family))
    }

    /// Whether the district of `family` in `city` has the adjacency `card` asks for. Use the
    /// placed district (e.g. Seowon) and exclude the doubling granted by Natural Philosophy.
    fn earns_the_card(&self, city: &City, card: BuildingCard, family: Name) -> bool {
        let Some(position) = self.city_district_family_position(city, family) else {
            return false;
        };
        let tile = &self.map.tiles[&position];
        if tile.pillaged {
            return false;
        }
        let placed = tile.district.unwrap_or(family);
        let adjacency = self.district_base_adjacency(placed, position);
        let least = &self.rules.abilities;
        match card {
            BuildingCard::CampusScience => {
                adjacency.science >= least.requires_campus_has_high_adjacency
            }
            BuildingCard::CommercialHubGold => {
                adjacency.gold >= least.requires_commercial_hub_has_high_adjacency
            }
            BuildingCard::TheaterSquareCulture => {
                adjacency.culture >= least.requires_theater_square_has_high_adjacency
            }
            _ => adjacency.faith >= least.requires_holy_site_has_high_adjacency,
        }
    }

    /// City `cid` has just come to a player. What a card in place gives its buildings for the
    /// adjacency of their district, the game adds, forgets, and takes away again with the
    /// card: such a city is short of it for as long as they hold it (`docs/FIDELITY.md`, "A
    /// card in place when a city is taken").
    pub(in crate::game) fn forget_the_cards_in_place(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let tables = BuildingYieldTables::get(&self.rules);
        let cards = self.card_effects(city.owner, &tables.building_cards);
        let forgotten = BuildingCard::MULTIPLIERS.map(|(card, family)| {
            let half = cards.at(card as usize) / 2.0;
            if half != 0.0 && self.earns_the_card(city, card, Name::new(family)) {
                half as i16
            } else {
                0
            }
        });
        let kept = &mut self.cities.get_mut(&cid).unwrap().keepsakes;
        kept.cards_forgotten = forgotten;
    }

    /// A Campus by itself has no building yield for Rationalism to multiply.
    pub(crate) fn city_qualifies_for_rationalism(&self, city: &City) -> bool {
        let campus = crate::name!("campus");
        city.buildings.iter().any(|building| {
            self.rules.buildings[building].district == Some(campus)
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building)
        }) && self.building_policy_halves(city, campus) > 0
    }

    /// What `city`'s buildings pay it. One that is pillaged pays nothing.
    #[cfg(test)]
    pub(super) fn add_building_yields(&self, city: &City, ys: &mut Yields) {
        self.add_building_yields_noted(city, ys, &mut NoNotes);
    }

    /// The same, telling `notes` what each building pays and what the policy
    /// cards add to it.
    pub(super) fn add_building_yields_noted<N: Notes>(
        &self,
        city: &City,
        ys: &mut Yields,
        notes: &mut N,
    ) {
        if city.buildings.is_empty() {
            return;
        }
        let tables = BuildingYieldTables::get(&self.rules);
        let owner = &self.players[city.owner];
        let districts = self.placed_districts(city);
        let cards = self.card_effects(city.owner, &tables.building_cards);
        let has_gifts = owner.counters.has_gp_building_yield_rules();
        let attached = !owner.attached_modifiers.is_empty();
        let is_vietnam = owner.civ == "Vietnam";
        let is_golden = matches!(owner.age.as_str(), "golden" | "heroic");
        let is_loyal = city.loyalty >= 100.0 - f64::EPSILON;
        let mut is_powered = None;
        let mut cardiff = None;
        let mut gifts = None;
        let mut hwarang = None;
        let mut halves = [None; BuildingCard::COUNT];
        for building in &city.buildings {
            if city.pillaged_buildings.contains(building) {
                continue;
            }
            let row = &tables.buildings[building];
            if !districts.has(row.seat) {
                continue;
            }
            let district = districts.first(row.seat);
            let mut yields = row.own;
            if self.base_ruleset.uses_bbg()
                && self.building_is_family(*building, crate::name!("shrine"))
            {
                yields.science +=
                    self.empire_wonder_effect(city.owner, crate::name!("empire_shrine_science"));
            }
            // The league's Nuclear Program.
            if *building == crate::name!("research_lab") {
                yields.science +=
                    self.tree_effect(city.owner, crate::name!("research_lab_science"));
            }
            // BBG adds two building yield rows per Harbor tier. The
            // separate two Power per active building stays in power.rs.
            if self.base_ruleset.uses_bbg()
                && matches!(building.as_str(), "lighthouse" | "shipyard" | "seaport")
                && *cardiff.get_or_insert_with(|| {
                    self.grants_city_state_unique_bonus(city.owner, "Cardiff")
                })
            {
                yields.production += 1.0;
                yields.gold += 1.0;
            }
            if self.base_ruleset == BaseRuleset::CplPractice {
                self.premier_building_yields(city, *building, &districts, &mut yields);
            }
            if row.faith_per_era != 0.0 {
                let built = city.building_eras.get(building).copied();
                let eras = (self.world_era).saturating_sub(built.unwrap_or(self.world_era));
                yields.faith += row.faith_per_era * eras as f64;
            }
            if is_loyal {
                yields.culture += row.full_loyalty_culture;
            }
            if is_golden && row.golden_age_faith_pct != 0.0 {
                yields.faith *= 1.0 + row.golden_age_faith_pct / 100.0;
            }
            if let Some(district) = district.filter(|district| district.works) {
                if let Some(more) = tables.district_buildings.get_interned(district.name) {
                    yields.add(*more);
                }
            }
            if let Some(more) = row.powered {
                if *is_powered.get_or_insert_with(|| self.city_is_powered(city)) {
                    yields.add(self.with_england_power(city.owner, Yields::default(), more));
                }
            }
            if let Some(gift) = row.gift.filter(|_| has_gifts) {
                let gifts =
                    gifts.get_or_insert_with(|| self.great_person_building_yields(city.owner));
                // A city taken or founded since then has missed the earlier ones.
                let more = f64::from(gift.of(gifts) - gift.of(&city.keepsakes.missed));
                match gift {
                    Gift::Workshop => yields.culture += more,
                    _ => yields.science += more,
                }
            }
            if let (Some(card), Seat::District(family)) = (row.multiplied_by, row.seat) {
                // Each pays in two halves in Gathering Storm rather than one
                // flat double: half where the city has 15 Population, half
                // where the district already earns 4 of that yield from
                // adjacency (`Abilities` has both figures), read on the
                // district's OWN adjacency, before Natural Philosophy and its
                // kin double it. Live Ostia's Campus showed "+6" (3 doubled)
                // and Antium's "+4" (2 doubled) with Rationalism slotted, and
                // neither city's Library or University earned a point from it
                // (run civvis-20260816T233226Z t153-169).
                let half = cards.at(card as usize) / 2.0;
                let forgotten = city.keepsakes.cards_forgotten[card as usize];
                let mut more = if matches!(card, BuildingCard::CampusScience)
                    && self.league_seondeok(city.owner)
                {
                    *hwarang
                        .get_or_insert_with(|| 30.0 * self.city_governor_titles(city).min(6) as f64)
                } else {
                    0.0
                };
                if half != 0.0 || forgotten != 0 {
                    let halves = *halves[card as usize]
                        .get_or_insert_with(|| self.building_policy_halves(city, family));
                    more += half * f64::from(halves) - f64::from(forgotten);
                }
                if more != 0.0 {
                    let paid = match card {
                        BuildingCard::CampusScience => &mut yields.science,
                        BuildingCard::CommercialHubGold => &mut yields.gold,
                        BuildingCard::TheaterSquareCulture => &mut yields.culture,
                        _ => &mut yields.faith,
                    };
                    let printed = *paid;
                    *paid *= 1.0 + more / 100.0;
                    if N::KEPT {
                        let gained = *paid - printed;
                        notes.part(PaidBy::Policies, card.pays(gained));
                    }
                }
            }
            if let (Some(paid), Some(district)) = (&row.from_adjacency, district) {
                self.add_district_adjacency(paid, district.family, district.pos, &mut yields);
            }
            if is_vietnam && row.in_specialty_district {
                match district.and_then(|it| self.map.tiles[&it.pos].feature) {
                    Some(feature) if feature == crate::name!("forest") => yields.culture += 1.0,
                    Some(feature) if feature == crate::name!("jungle") => yields.science += 1.0,
                    Some(feature) if feature == crate::name!("marsh") => yields.production += 1.0,
                    _ => {}
                }
            }
            if row.late_science_card {
                yields.science += cards.at(BuildingCard::LateMilitaryScience as usize);
            }
            if row.late_culture_and_gold_card {
                yields.culture += cards.at(BuildingCard::LateCulture as usize);
                yields.gold += cards.at(BuildingCard::LateGold as usize);
            }
            if row.coast_or_lake_science != 0.0 {
                let shore = self.count_tiles_in_reach(city, |tile| {
                    tile.terrain == crate::name!("coast") || tile.terrain == crate::name!("lake")
                });
                // One for every two: an odd tile over adds nothing.
                yields.science += (row.coast_or_lake_science * shore).floor();
            }
            yields.culture += row.culture_per_population * city.pop as f64;
            if row.electricity_culture != 0.0
                && self.players[city.owner]
                    .techs
                    .contains(&crate::name!("electricity"))
            {
                let paid = 1 + city.keepsakes.electronics_left;
                yields.culture += row.electricity_culture * f64::from(paid);
            }
            if attached || row.modified {
                yields.add(self.building_modifier_yields(city, building));
            }
            ys.add(yields);
            notes.flat(PaidBy::Building(*building), ys);
        }
    }

    /// Adds what `building` pays of what the neighbours of its district give it.
    pub(in crate::game) fn add_building_adjacency(
        &self,
        city: &City,
        building: &crate::rules::BuildingSpec,
        yields: &mut Yields,
    ) {
        // The effects first: few buildings have one, and the district takes looking up.
        let Some(paid) = FromAdjacency::of(&building.effects) else {
            return;
        };
        let Some(district) = building.district else {
            return;
        };
        if let Some(position) = self.city_district_family_position(city, district) {
            self.add_district_adjacency(&paid, district, position, yields);
        }
    }

    /// What the placed district earns above its own base, which a unique one
    /// may have where the usual one has none.
    fn add_district_adjacency(
        &self,
        paid: &FromAdjacency,
        district: Name,
        position: Pos,
        yields: &mut Yields,
    ) {
        let placed = self.map.tiles[&position].district.unwrap_or(district);
        let earns = self.district_yields(placed, position);
        let base = self.rules.districts[placed].yields;
        let earned = Yields {
            production: earns.production - base.production,
            gold: earns.gold - base.gold,
            science: earns.science - base.science,
            ..Yields::default()
        };
        paid.add(earned, yields);
    }
}

#[cfg(test)]
mod tests;
