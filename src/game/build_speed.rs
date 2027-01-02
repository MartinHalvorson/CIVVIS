//! What speeds a build: the percentages that raise the Production a city puts into it.
//!
//! [`Game::item_prod_mult`] is the one sum of them. What the trait of a civilization or
//! leader adds comes from `game/leader_production.rs` where it asks for more than a kind of
//! build, and from `data/civs.json` where it does not. The few that name every unit, every
//! building or every district are part of the city's own Production instead
//! ([`Game::order_production_pct`]).
//!
//! Training a Corps or an Army takes from its cost instead (`item_cost_for_city`), as the
//! quote on a live menu does.

use super::notes::{NoNotes, PaidBy, Tally};
use super::*;

#[cfg(test)]
mod tests;

/// The kinds of order the game keeps a percentage for beside the city's own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderKind {
    /// Units, and the Corps and Armies trained whole.
    Unit,
    /// Buildings and wonders.
    Building,
    District,
    /// Projects, repairs, and no order at all.
    Other,
}

impl OrderKind {
    pub(super) fn of(item: Option<&Item>) -> Self {
        match item {
            Some(Item::Unit { .. } | Item::Formation { .. }) => Self::Unit,
            Some(Item::Building { .. } | Item::Wonder { .. }) => Self::Building,
            Some(Item::District { .. }) => Self::District,
            Some(Item::Project { .. } | Item::Product { .. } | Item::Repair { .. }) | None => {
                Self::Other
            }
        }
    }
}

/// The sum for one build in one city.
///
/// Every percentage is added by itself, in a fixed order: the same game played again has to
/// come out the same to the last bit.
struct BuildSpeed<'a, T> {
    game: &'a Game,
    pid: usize,
    cid: u32,
    city: &'a City,
    player: &'a Player,
    /// As a share of the city's Production, 0.5 for +50%.
    bonus: f64,
    /// Who adds what, for the standings' breakdown.
    tally: &'a mut T,
}

impl Game {
    /// What a Plaza building of the league pays beyond the Plaza's city: the Warlord's
    /// Throne and the Intelligence Agency.
    pub(super) fn league_throne_effect(&self, pid: usize, effect: Name) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 0.0;
        }
        self.cities.with_ids_for_owner(pid, |ids| {
            ids.iter()
                .map(|id| self.city_building_effect(&self.cities[id], effect))
                .sum()
        })
    }

    /// How many times its Production `cid` puts into `item`. Zero for a building that the
    /// World Congress forbids.
    pub fn item_prod_mult(&self, pid: usize, cid: u32, item: Option<&Item>) -> f64 {
        self.item_prod_mult_noted(pid, cid, item, &mut NoNotes) * self.exp_space_speed(pid, item)
    }

    /// The same, telling `tally` how many per cent each source adds.
    pub(super) fn item_prod_mult_noted<T: Tally>(
        &self,
        pid: usize,
        cid: u32,
        item: Option<&Item>,
        tally: &mut T,
    ) -> f64 {
        let Some(item) = item else {
            return 1.0;
        };
        if matches!(item, Item::Building { building } if self.congress_forbids_building(*building))
        {
            tally.times(PaidBy::Congress, -100.0);
            return 0.0;
        }
        let city = &self.cities[&cid];
        let mut speed = BuildSpeed {
            game: self,
            pid,
            cid,
            city,
            player: &self.players[pid],
            bonus: 0.0,
            tally,
        };
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => speed.add_unit(*unit),
            Item::Building { building } => speed.add_building(*building),
            Item::District { district, pos } => speed.add_district(*district, *pos),
            Item::Wonder { wonder, pos } => speed.add_wonder(*wonder, *pos),
            Item::Project { project } => speed.add_project(*project),
            // Create New Product is a city project, so project modifiers
            // apply even though its resource identity is dynamic.
            Item::Product { .. } => {
                let more = self.gov_effects(pid).project_production_pct;
                speed.add(PaidBy::Government, more);
            }
            Item::Repair { .. } => {}
        }
        speed.add(
            PaidBy::Civilization,
            self.leader_production_pct(pid, city, item),
        );
        // Mali's TRAIT_LESS_BUILDING_PRODUCTION scales the rate with item bonuses.
        // Under Limes a Castle at 12 Production earned 17 progress at t140
        // of civvis-t11-20261208T215049Z (12 x 2 x 0.7, rounded).
        let civilization = self.civilization_production_pct(pid, item);
        let mut rate = 1.0;
        if matches!(item, Item::Building { .. })
            && civilization != 0.0
            && self.owns_civ_unique(pid, "Mali")
        {
            rate += civilization / 100.0;
            speed.tally.times(PaidBy::Civilization, civilization);
        } else {
            speed.add(PaidBy::Civilization, civilization);
        }
        // BBG limits the Governor's building rate to IsWonder=0. Apply
        // the same non-wonder rule as the building rate above.
        if self.base_ruleset.uses_bbg() && matches!(item, Item::Building { .. }) {
            let more = self.governor_effect(pid, cid, crate::name!("building_production_pct"));
            rate += more / 100.0;
            speed.tally.times(PaidBy::Governors, more);
        }
        (1.0 + speed.bonus) * rate
    }

    /// The percentage a kind of order adds to the city's own Production while it is
    /// being made, in one sum with its Amenities and Loyalty. A row that names any unit,
    /// any building or any district goes here (`EFFECT_ADJUST_ALL_UNIT_…`,
    /// `…_BUILDING_…` and `…_DISTRICT_PRODUCTION_MODIFIER`, read by `2f8b28`), except
    /// Mali's for buildings that are not wonders: see [`Game::item_prod_mult`].
    pub(super) fn order_production_pct(&self, city: &City, order: OrderKind) -> f64 {
        self.order_production_pct_noted(city, order, &mut NoNotes)
    }

    /// The same, telling `tally` how many per cent each source adds.
    pub(super) fn order_production_pct_noted<T: Tally>(
        &self,
        city: &City,
        order: OrderKind,
        tally: &mut T,
    ) -> f64 {
        let pid = city.owner;
        let kilwa = PaidBy::Wonder(crate::name!("kilwa_kisiwani"));
        // Only the BBG trees have a general unit or district rate.
        // Keep the stock path free of governor lookups.
        let league_rate = |base, effect: Name, tally: &mut T| {
            if self.base_ruleset.uses_bbg() {
                let more = self.governor_effect(pid, city.id, effect);
                tally.part(PaidBy::Order, more);
                base + more
            } else {
                base
            }
        };
        match order {
            OrderKind::Other => 0.0,
            // TRAIT_LESS_UNIT_PRODUCTION. At t44 of civvis-t11-20261208T215049Z a
            // Settler earned 11 base with -10% Amenities and -30% here, giving 6.6.
            // Colonization then applied to that rate, for 10 progress.
            OrderKind::Unit => {
                // BBG removed the penalty on 2026-07-15.
                let less = if !self.base_ruleset.uses_bbg()
                    && self.players[pid].is_major()
                    && self.owns_civ_unique(pid, "Mali")
                {
                    -30.0
                } else {
                    0.0
                };
                let suzerain = self.kilwa_type_bonus_pct(pid, city, "militaristic");
                tally.part(PaidBy::Civilization, less);
                tally.part(kilwa, suzerain);
                league_rate(less + suzerain, crate::name!("unit_production_pct"), tally)
            }
            OrderKind::Building => {
                let suzerain = self.kilwa_type_bonus_pct(pid, city, "industrial");
                tally.part(kilwa, suzerain);
                suzerain
            }
            OrderKind::District => {
                let suzerain = self.kilwa_type_bonus_pct(pid, city, "industrial");
                let first = self.first_district_pct(city);
                let plaza = self.government_plaza_district_pct(city);
                tally.part(kilwa, suzerain);
                tally.part(PaidBy::Beliefs, first);
                tally.part(PaidBy::Civilization, plaza);
                league_rate(
                    suzerain + first + plaza,
                    crate::name!("all_district_production_pct"),
                    tally,
                )
            }
        }
    }

    /// City Patron Goddess: `CITY_PATRON_GODDESS_DISTRICT_PRODUCTION_MODIFIER`, Amount
    /// 25, for a city that has no specialty district
    /// (`REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS` Amount 1 with Inverse set).
    /// `MustBeFunctioning 0`, so a district that stands but is pillaged still ends the
    /// bonus; one still under construction has not been placed yet and does not.
    fn first_district_pct(&self, city: &City) -> f64 {
        let first = self.pantheon_effect(city.owner, crate::name!("first_district_production_pct"));
        if first != 0.0 && self.city_specialty_district_count(city) == 0 {
            first
        } else {
            0.0
        }
    }

    /// What `data/civs.json` has the player's civilization add toward a kind of build.
    fn civilization_production_pct(&self, pid: usize, item: &Item) -> f64 {
        let of = |effect: Name| self.civ_effect(pid, effect);
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                of(crate::name!("unit_production_pct"))
                    + match unit.as_str() {
                        "settler" => of(crate::name!("settler_production_pct")),
                        "military_engineer" => of(crate::name!("military_engineer_production_pct")),
                        _ => 0.0,
                    }
            }
            Item::Building { building } => {
                let mut pct = of(crate::name!("building_production_pct"));
                if self.district_family_of_building(*building) == "industrial_zone" {
                    pct += of(crate::name!("industrial_zone_building_production_pct"));
                    if self.league_age_of_steam(pid) {
                        pct += 20.0;
                    }
                }
                pct
            }
            Item::District { .. } => of(crate::name!("district_production_pct")),
            Item::Wonder { .. } => of(crate::name!("wonder_production_pct")),
            Item::Project { .. } | Item::Product { .. } | Item::Repair { .. } => 0.0,
        }
    }
}

impl<T: Tally> BuildSpeed<'_, T> {
    fn add(&mut self, by: PaidBy, pct: f64) {
        self.bonus += pct / 100.0;
        self.tally.part(by, pct);
    }

    /// The same for what is already a share, 0.5 for +50%.
    fn add_share(&mut self, by: PaidBy, share: f64) {
        self.bonus += share;
        self.tally.part(by, share * 100.0);
    }

    fn add_cards(&mut self, effect: Name) {
        self.add(PaidBy::Policies, self.game.policy_effect(self.pid, effect));
    }

    /// Cards that speed a kind of unit, some of them only up to an era.
    fn add_unit_cards(&mut self, effect: &str, unit: Name) {
        self.add(
            PaidBy::Policies,
            self.game.policy_effect_for_unit(self.pid, effect, &unit),
        );
    }

    fn add_governor(&mut self, effect: Name) {
        self.add(
            PaidBy::Governors,
            self.game.governor_effect(self.pid, self.cid, effect),
        );
    }

    fn add_buildings_here(&mut self, effect: Name) {
        if !self.city.buildings.is_empty() {
            let more = self.game.city_building_effect(self.city, effect);
            self.add(PaidBy::Buildings, more);
        }
    }

    /// What Great People have left with the player.
    fn add_great_people(&mut self, name: &str) {
        self.add(
            PaidBy::GreatPeople,
            self.game.great_person_bonus(self.pid, name),
        );
    }

    /// The city's Industry, Corporation and Products.
    fn industry(&self) -> Option<ResourceIndustryEffects> {
        (!self.city.products.is_empty() || self.game.game_mode("monopolies"))
            .then(|| self.game.city_resource_industry_effects(self.city))
    }

    fn add_unit(&mut self, unit: Name) {
        let (game, pid) = (self.game, self.pid);
        let spec = &game.rules.units[unit];
        let class = spec.promotion_class.as_str();
        let is_military = spec.class == "military";
        let is_naval = spec.domain.as_deref() == Some("sea");
        let government = game.gov_effects(pid);
        self.add(PaidBy::Government, government.unit_production_pct);
        if is_military && government.armed_city_unit_production_pct != 0.0 && self.is_armed_city() {
            self.add(
                PaidBy::Government,
                government.armed_city_unit_production_pct,
            );
        }
        // Flower Power's ADJUST_UNIT_PRODUCTION_MODIFIER (-100).
        self.add_cards(crate::name!("unit_production_pct"));
        if is_military {
            let more = self
                .industry()
                .map_or(0.0, |made| made.military_unit_production_pct);
            self.add(PaidBy::Products, more);
        } else if matches!(unit.as_str(), "builder" | "settler" | "trader") {
            let more = self
                .industry()
                .map_or(0.0, |made| made.civilian_unit_production_pct);
            self.add(PaidBy::Products, more);
        }
        // `MINOR_CIV_DEFAULT_TRAIT`: a city-state trains Builders 200% faster,
        // and military units too while it holds few of them.
        if self.player.is_city_state()
            && (unit == "builder" || (is_military && self.has_small_military()))
        {
            self.add(PaidBy::Civilization, 200.0);
        }
        if is_military && self.allies_at_war() {
            self.add(PaidBy::Alliances, 15.0);
        }
        // COMMEMORATION_MILITARY_GA_PRODUCTION: 15, support units too.
        // (POLICY_TO_ARMS_GA_PRODUCTION's 25 is Dramatic Ages' card.)
        if is_military || spec.class == "support" {
            if game.dedication_active(pid, "to_arms") {
                self.add(PaidBy::Dedications, 15.0);
            }
            // BBG Drums uses the same modifier with an explicit EndEra.
            if game.drums_of_war(pid) && game.unit_era(unit.as_str()) <= 7 {
                self.add(PaidBy::Dedications, 15.0);
            }
        }
        if unit == "settler" {
            self.add_cards(crate::name!("settler_production_pct"));
            self.add_buildings_here(crate::name!("settler_production_pct"));
            self.add(
                PaidBy::Beliefs,
                game.pantheon_effect(pid, crate::name!("settler_production_pct")),
            );
        }
        if is_naval {
            // The naval cards' rows name three classes, not the Carrier's.
            if class != "naval_carrier" {
                self.add_unit_cards("naval_production_pct", unit);
            }
            if class == "naval_raider" {
                self.add_cards(crate::name!("naval_raider_production_pct"));
            }
            self.add_buildings_here(crate::name!("naval_unit_production_pct"));
            // The league's Venetian Arsenal, for every class of ship.
            self.add(
                PaidBy::FarWonders,
                game.empire_wonder_effect(pid, crate::name!("empire_naval_unit_production_pct")),
            );
        }
        if is_military {
            self.add(
                PaidBy::GreatPeople,
                f64::from(self.city.keepsakes.military_unit_production_pct),
            );
            self.add_governor(crate::name!("military_unit_production_pct"));
            // GOV_CONQUEST_PRODUCTION_BONUS ends with Information Era units.
            if game.base_ruleset.uses_bbg() && game.unit_era(unit.as_str()) <= 7 {
                self.add(
                    PaidBy::Buildings,
                    game.league_throne_effect(pid, crate::name!("military_unit_production_pct")),
                );
            }
            match class {
                "naval_ranged" => self.add_great_people("great_person:naval_ranged_production_pct"),
                "naval_raider" => self.add_great_people("great_person:naval_raider_production_pct"),
                _ => {}
            }
        }
        if is_naval || unit == "settler" {
            self.add(
                PaidBy::Districts,
                game.city_district_effect(self.city, "naval_settler_production_pct"),
            );
        }
        for (is_one, cards) in [
            (spec.domain.as_deref() == Some("air"), "air_production_pct"),
            (spec.cavalry, "cavalry_production_pct"),
            (spec.class == "support", "support_production_pct"),
            (
                matches!(class, "melee" | "anti_cavalry" | "ranged"),
                "infantry_production_pct",
            ),
            (class == "recon", "recon_production_pct"),
            (class == "siege", "siege_production_pct"),
        ] {
            if is_one {
                self.add_unit_cards(cards, unit);
            }
        }
        if class == "anti_cavalry" {
            self.add(
                PaidBy::FarWonders,
                game.empire_wonder_effect(pid, crate::name!("anti_cavalry_production_pct")),
            );
        }
        match unit.as_str() {
            "builder" => self.add_cards(crate::name!("builder_production_pct")),
            "giant_death_robot" => self.add_cards(crate::name!("gdr_production_pct")),
            "aircraft_carrier" => self.add_cards(crate::name!("carrier_production_pct")),
            "spy" => {
                let effect = crate::name!("spy_production_pct");
                self.add_cards(effect);
                // The league's Intelligence Agency, for every city.
                self.add(PaidBy::FarBuildings, game.league_throne_effect(pid, effect));
            }
            _ => {}
        }
        if is_military {
            let early = game.pantheon_effect(pid, crate::name!("early_military_production_pct"));
            if early != 0.0 && game.unit_era(&unit) <= 1 {
                self.add(PaidBy::Beliefs, early);
            }
        }
    }

    /// A Harbor, an Encampment or an Aerodrome, for Corporate Libertarianism
    /// in a league game.
    fn is_armed_city(&self) -> bool {
        [
            crate::name!("harbor"),
            crate::name!("encampment"),
            crate::name!("aerodrome"),
        ]
        .into_iter()
        .any(|family| self.game.city_has_active_district_family(self.city, family))
    }

    /// The districts the league's Synthetic Technocracy hurries, and what
    /// stands in them.
    fn add_government_works(&mut self, family: Name) {
        if matches!(
            family.as_str(),
            "campus" | "harbor" | "industrial_zone" | "spaceport"
        ) {
            let read = |effects: &crate::rules::GovEffects| effects.works_production_pct;
            self.add(PaidBy::Government, self.game.government_sum(self.pid, read));
        }
    }

    /// `PLAYER_HAS_SMALL_MILITARY`: fewer than 10 military units.
    fn has_small_military(&self) -> bool {
        let units = &self.game.units;
        let by_owner = units.by_owner_arc();
        let soldiers = by_owner.get(self.pid).into_iter().flatten().filter(|id| {
            units
                .get(id)
                .is_some_and(|unit| self.game.rules.units[unit.kind].class == "military")
        });
        soldiers.take(10).count() < 10
    }

    /// A Military Alliance of level 2 with either side at war with a major civilization.
    fn allies_at_war(&self) -> bool {
        let (game, pid) = (self.game, self.pid);
        !self.player.alliances.is_empty()
            && game
                .alliance_partner(pid, "military", 2)
                .is_some_and(|ally| game.at_war_with_a_major(pid) || game.at_war_with_a_major(ally))
    }

    fn add_building(&mut self, building: Name) {
        let game = self.game;
        let family = game.district_family_of_building(building);
        self.add(
            PaidBy::Governors,
            game.emissary_production(self.city, family, true),
        );
        let is_wall = game.rules.is_wall(building);
        if building == crate::name!("research_lab") {
            self.add_great_people("great_person:research_lab_production_pct");
        }
        let more = self
            .industry()
            .map_or(0.0, |made| made.building_production_pct);
        self.add(PaidBy::Products, more);
        // `MINOR_CIV_PRODUCTION_WALLS`: 200% on all three tiers.
        if is_wall && self.player.is_city_state() {
            self.add(PaidBy::Civilization, 200.0);
        }
        if let Some(side) = game.congress_side("urban_development_treaty", family.as_str()) {
            self.add(PaidBy::Congress, side.district_building_production_pct);
        }
        // `WC_RES_BUILDING_PRODUCTION_BUFF`: faster work, at the old price on the menu
        // and in Gold.
        if game.congress_effect_active("global_energy_treaty", "B", &building) {
            self.add(PaidBy::Congress, 100.0);
        }
        if is_wall {
            self.add_cards(crate::name!("wall_production_pct"));
        }
        self.add_government_works(family);
        self.add_cards_of_a_base(family);
        self.add_governor_of_a_district(family, building);
    }

    /// The titles of Rise and Fall's Governors that hurry what stands in one kind of
    /// district, and Infrastructure, which names four buildings of a City Center too.
    fn add_governor_of_a_district(&mut self, family: Name, building: Name) {
        let effect = match (family.as_str(), building.as_str()) {
            ("campus", _) => crate::name!("campus_building_production_pct"),
            ("theater_square", _) => crate::name!("theater_square_building_production_pct"),
            ("holy_site", _) => crate::name!("holy_site_building_production_pct"),
            ("industrial_zone", _) => crate::name!("industrial_zone_building_production_pct"),
            ("entertainment_complex" | "water_park", _) => {
                crate::name!("entertainment_building_production_pct")
            }
            ("government_plaza", _) | (_, "granary" | "monument" | "sewer" | "water_mill") => {
                crate::name!("infrastructure_production_pct")
            }
            _ => return,
        };
        self.add_governor(effect);
    }

    /// The cards for an Encampment, a Harbor or an Aerodrome and what stands in it.
    fn add_cards_of_a_base(&mut self, family: Name) {
        match family.as_str() {
            "encampment" | "harbor" => {
                self.add_cards(crate::name!("military_port_production_pct"));
            }
            "aerodrome" => self.add_cards(crate::name!("aerodrome_production_pct")),
            _ => {}
        }
    }

    fn add_district(&mut self, district: Name, pos: Pos) {
        let (game, pid) = (self.game, self.pid);
        let family = game.district_family(district);
        self.add_share(PaidBy::NaturalWonders, game.ik_kil_production(pos));
        self.add_governor(crate::name!("district_production_pct"));
        self.add(
            PaidBy::Government,
            game.gov_effects(pid).district_production_pct,
        );
        self.add_government_works(family);
        self.add_cards_of_a_base(family);
        if family == "dam" {
            self.add(
                PaidBy::Civilization,
                game.civ_effect(pid, crate::name!("dam_district_production_pct")),
            );
        }
        self.add(
            PaidBy::Suzerain,
            game.city_state_district_production_pct(pid, family.as_str()),
        );
        self.add(
            PaidBy::Governors,
            game.emissary_production(self.city, family, false),
        );
    }

    fn add_wonder(&mut self, wonder: Name, pos: Pos) {
        let (game, pid) = (self.game, self.pid);
        let era = game.wonder_era(&wonder);
        self.add_share(PaidBy::NaturalWonders, game.ik_kil_production(pos));
        self.add_cards(crate::name!("wonder_production_pct"));
        self.add(
            PaidBy::Government,
            game.gov_effects(pid).wonder_production_pct,
        );
        // ADJUST_WONDER_ERA_PRODUCTION carries a StartEra/EndEra window,
        // and two of the three cards using it are named after a window
        // they do not have: GOTHICARCHITECTURE_MEDIEVALRENAISSANCEWONDER
        // starts at ANCIENT, and SKYSCRAPERS_INDUSTRIALINFORMATION runs
        // ANCIENT to FUTURE, which is every wonder in the game. Every
        // shipped row starts at ANCIENT, so only the end ever varies.
        if era <= 1 {
            self.add_cards(crate::name!("classical_wonder_production_pct"));
        }
        // Monument to the Gods rides the same window:
        // MONUMENT_TO_THE_GODS_ANCIENTCLASSICALWONDER_MODIFIER is
        // `MODIFIER_PLAYER_CITIES_ADJUST_WONDER_ERA_PRODUCTION`,
        // Amount 15, StartEra ANCIENT, EndEra CLASSICAL, IsWonder 1.
        // Not in `Expansion2_RemoveData.xml`.
        if era as f64 <= game.rules.abilities.monument_to_the_gods_end_era {
            let effect = crate::name!("ancient_classical_wonder_production_pct");
            self.add(PaidBy::Beliefs, game.pantheon_effect(pid, effect));
        }
        if era <= 3 {
            self.add_cards(crate::name!("renaissance_wonder_production_pct"));
        }
        // COMMEMORATION_INDUSTRIAL_GA_INDUSTRIALINFORMATION.
        if (4..=7).contains(&era) && game.dedication_active(pid, "heartbeat_of_steam") {
            self.add(PaidBy::Dedications, 10.0);
        }
        // Egypt: Iteru (river cities)
        if game.has_ability(pid, "iteru") && game.map.tiles[&pos].has_river() {
            self.add(PaidBy::Civilization, 15.0);
        }
        if game.grants_city_state_unique_bonus(pid, "Brussels") {
            self.add(PaidBy::Suzerain, 15.0);
        }
    }

    fn add_project(&mut self, project: Name) {
        let (game, pid) = (self.game, self.pid);
        let is_device = matches!(
            project.as_str(),
            "build_nuclear_device" | "build_thermonuclear_device"
        );
        let is_nuclear =
            is_device || matches!(project.as_str(), "manhattan_project" | "operation_ivy");
        // ISS_TOP_TIER_SPACE_RACE_PRODUCTION and its bottom tier
        // check Projects.SpaceRace. Train Astronauts can earn a
        // Station medal, but it never receives this bonus.
        // A Spaceport alone grants no Production, at any speed.
        let is_space_race = Game::is_space_race_project(project.as_str());
        if is_space_race {
            self.add_share(PaidBy::Congress, game.station_production_bonus(pid));
        }
        let government = game.gov_effects(pid);
        self.add(PaidBy::Government, government.project_production_pct);
        if is_space_race {
            self.add(PaidBy::Government, government.space_project_production_pct);
        }
        if game.grants_city_state_unique_bonus(pid, "Hong Kong") {
            self.add(PaidBy::Suzerain, 20.0);
        }
        if is_device {
            self.add_governor(crate::name!("nuclear_armament_production_pct"));
        }
        // Rogue State: the four ROGUESTATE_*_PRODUCTION rows.
        if is_nuclear {
            self.add_cards(crate::name!("nuclear_project_production_pct"));
        }
        if is_device {
            self.add_cards(crate::name!("nuclear_device_production_pct"));
        }
        // Automated Workforce: ADJUST_ALL_PROJECTS_PRODUCTION.
        self.add_cards(crate::name!("project_production_pct"));
        if game.congress_effect_active("public_works_program", "A", &project) {
            self.add(PaidBy::Congress, 100.0);
        } else if game.congress_effect_active("public_works_program", "B", &project) {
            self.add(PaidBy::Congress, -50.0);
        }
        if is_space_race {
            self.add_great_people("great_person:space_race_production_pct");
            self.add_governor(crate::name!("space_project_production_pct"));
            if game.city_has_building_family(self.city, crate::name!("military_academy"))
                || game.city_has_building_family(self.city, crate::name!("seaport"))
            {
                self.add_cards(crate::name!("space_project_production_pct"));
            }
        }
        let completions = self.player.counters.get("tree_completions:future_tech");
        if let Some(&completions) = completions {
            let effects = &game.rules.techs["future_tech"].effects;
            let each = effects.get("project_production_pct_per_completion");
            self.add(
                PaidBy::Other,
                completions as f64 * each.copied().unwrap_or(0.0),
            );
        }
    }
}
