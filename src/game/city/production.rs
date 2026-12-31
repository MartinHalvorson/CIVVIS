//! The production catalogue: what a city may produce, what it costs, and
//! what blocks it.
//!
//! Whether a city can produce an item or a unit (`can_produce`,
//! `can_produce_unit`) and the full list it may (`producible_items`); an
//! item's cost, base and in a given city (`item_cost`, `base_item_cost`,
//! `item_cost_for`, `item_cost_for_city`), what is already invested and
//! what remains, a unit's strategic-resource cost, and a building's
//! purchase price; the keys a queued item is tracked by; pausing a city's
//! production and dropping obsolete items; and what the live host says:
//! its production menu gates, production turns and purchase prices, the
//! production and purchases it blocks, and the resource prices it charges.
//! The menu itself is in `menu`, and what it reads of the ruleset in `tables`.

use super::*;
use crate::shared_sort::SharedSort;
use std::ops::Bound;

/// `Districts.Cost` of `DISTRICT_CITY_CENTER`, before the game speed.
const CITY_CENTER_REPAIR: f64 = 54.0;

mod menu;
pub(in crate::game) use menu::Menu;
mod standing_wonders;
mod tables;

#[cfg(test)]
mod dam_river_tests;
#[cfg(test)]
mod progress_cost_tests;
#[cfg(test)]
mod urban_defense_tests;

impl Game {
    pub fn item_cost(&self, item: &Item) -> f64 {
        // `AdjustForGameSpeed` hands back a whole number, cut off: a Granary
        // is 32 at Online and a Workshop 97.
        let price = self.game_speed.scale(self.base_item_cost(item)).floor();
        self.price_after_a_late_start(item, price)
    }

    /// What repairing something of this price takes. The game puts it on the menu at
    /// its price with three quarters of that done, in whole numbers
    /// (`PILLAGE_BUILDING_REPAIR_PERCENT`).
    fn left_to_repair(price: f64) -> f64 {
        price - (price * 0.75).floor()
    }

    pub(crate) fn base_item_cost(&self, item: &Item) -> f64 {
        match item {
            Item::Formation { unit, formation } => {
                // UNIT_CORPS_COST_MODIFIER 1.5 and UNIT_ARMY_COST_MODIFIER 2.0.
                // These are nominal values without a city. The actual queue
                // charges by member and training site in item_cost_for_city.
                self.rules.units[unit].cost * if *formation >= 2 { 2.0 } else { 1.5 }
            }
            Item::Unit { unit } => self.rules.units[unit].cost,
            Item::Building { building } => self.rules.buildings[building].cost,
            Item::District { district, .. } => self.rules.districts[district].cost,
            Item::Wonder { wonder, .. } => self.rules.wonders[wonder].cost,
            Item::Repair { repair, pos } => {
                if repair == "district" {
                    self.map
                        .get(*pos)
                        .and_then(|tile| tile.district.as_ref())
                        .and_then(|district| self.rules.districts.get(district))
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                } else if let Some(wonder) = self.rules.wonders.get(repair) {
                    // A ruined Wonder is paid for in full a second time.
                    wonder.cost
                } else {
                    self.rules
                        .buildings
                        .get(repair)
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                }
            }
            Item::Project { project } => self.rules.projects[project].cost,
            Item::Product { .. } => 500.0,
        }
    }

    /// Number of prior copies counted by `COST_PROGRESSION_PREVIOUS_COPIES`
    /// for `unit`: those a city trained or sold, and those given to a city by a
    /// village, a wonder, a building or a belief. Spies use `previous_spies` (covering the Intelligence
    /// Agency grant and older saves); Naturalists and Rock Bands also check
    /// their legacy `purchased:*` counters for save/test compatibility.
    pub(in crate::game) fn previous_unit_copies(&self, pid: usize, unit: &str) -> i64 {
        if unit == "spy" {
            return self.previous_spies(pid);
        }
        let counters = &self.players[pid].counters;
        let copies = match unit {
            "settler" => counters.get("trained:settler").copied().unwrap_or(0),
            "builder" => counters.get("trained:builder").copied().unwrap_or(0),
            "missionary" => counters.get("trained:missionary").copied().unwrap_or(0),
            "apostle" => counters.get("trained:apostle").copied().unwrap_or(0),
            "inquisitor" => counters.get("trained:inquisitor").copied().unwrap_or(0),
            "guru" => counters.get("trained:guru").copied().unwrap_or(0),
            "naturalist" => counters
                .get("trained:naturalist")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:naturalist").copied().unwrap_or(0)),
            "rock_band" => counters
                .get("trained:rock_band")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:rock_band").copied().unwrap_or(0)),
            other => {
                with_joined(["trained:", other], |key| counters.get(key).copied()).unwrap_or(0)
            }
        };
        // The game counts a unit given to a city with those trained and bought.
        let given = with_joined(["given:", unit], |key| counters.get(key).copied()).unwrap_or(0);
        copies.max(0) + given
    }

    pub fn item_cost_for(&self, pid: usize, item: &Item) -> f64 {
        let standard = self.base_item_cost(item);
        match item {
            Item::Unit { unit } => {
                let spec = &self.rules.units[unit];
                if spec.cost_progression_max_pct > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_GAME_PROGRESS,
                    // Param1 = 400 for UNIT_TRADER and UNIT_LAHORE_NIHANG. Their
                    // price runs from 1x to 4x as the leading tree advances.
                    let percent = self.game_progress_percent(pid);
                    let progressed = (standard
                        * (100.0 + (spec.cost_progression_max_pct / 100.0 - 1.0) * percent)
                        / 100.0)
                        .floor();
                    self.game_speed.scale(progressed).floor()
                } else if spec.cost_per_copy > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_PREVIOUS_COPIES:
                    // Settler (+30), Builder (+4), Spy (+75), Missionary (+6),
                    // Apostle (+15), Inquisitor (+6), Guru (+12), Naturalist (+50),
                    // Rock Band (+50).
                    let copies = self.previous_unit_copies(pid, unit.as_str());
                    self.game_speed
                        .scale(standard + spec.cost_per_copy * copies as f64)
                        .floor()
                } else {
                    self.game_speed.scale(standard).floor()
                }
            }
            Item::Project { project } => {
                // `GameOptions::ai_space_project_cost_pct`: 1 unless set.
                let standard = standard * self.space_project_cost_scale(pid, project.as_str());
                let maximum = self.rules.projects[project].cost_progression_max_pct;
                let price = if maximum <= 0.0 {
                    self.game_speed.scale(standard).floor()
                } else {
                    // GAME_PROGRESS linearly interpolates from the base to
                    // Param1 percent of base; 1500 therefore caps at 15x.
                    let percent = self.game_progress_percent(pid);
                    let progressed = standard * (100.0 + (maximum / 100.0 - 1.0) * percent) / 100.0;
                    self.game_speed.scale(progressed).floor()
                };
                self.price_after_a_late_start(item, price)
            }
            _ => self.item_cost(item),
        }
    }

    /// Return the treasury cost of purchasing an ordinary city building.
    /// Gold follows Civ VI's four-times-Production rate; the narrower Faith
    /// purchase paths use the existing two-times rate. District purchase
    /// discounts apply to either currency.
    pub fn building_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
        currency: &str,
    ) -> Option<f64> {
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        if city
            .queue
            .iter()
            .any(|item| matches!(item, Item::Building { building: queued } if queued == building))
        {
            return None;
        }
        match currency {
            "gold" => self.building_gold_purchase_cost(pid, cid, building),
            "faith" => self.building_faith_purchase_cost(pid, cid, building),
            _ => None,
        }
    }

    /// Whether Mercenary Companies prices `spec`: every combat and support
    /// unit. While the resolution halved Production, the menus of the logged
    /// games asked 16 for a Battering Ram, 25 for a Siege Tower and 60 for an
    /// Observation Balloon (2026-12-24, 40 games), and the full price for a
    /// Builder, a Settler, a Trader and a Spy.
    pub(in crate::game) fn mercenary_companies_price(spec: &crate::rules::UnitSpec) -> bool {
        matches!(spec.class.as_str(), "military" | "support")
    }

    /// What the `district` that `city` has was placed at: the price of its repair, and
    /// of the city's next one of the kind. Once the sea has the last of them the city
    /// pays today's price again.
    fn standing_district_price(&self, city: &City, district: Name) -> Option<f64> {
        let (_, price) = (city.district_prices.iter()).find(|(name, _)| *name == district)?;
        city.districts.contains_key(district).then_some(*price)
    }

    /// City-sensitive production cost. Flood Barriers scale with the number
    /// of Coastal Lowland tiles they must protect; all other items retain the
    /// civilization-wide cost rules above.
    pub fn item_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        // A foundation keeps its own quote through research, menu changes
        // and pauses. A menu entry identifies a type, not a particular site.
        if let Item::District { district, pos } = item {
            if let Some(foundation) = self
                .map
                .get(*pos)
                .and_then(|tile| tile.district_foundation.as_ref())
            {
                if foundation.district == *district {
                    return foundation.cost;
                }
            }
        }
        // For a new build take the city's GetXCost, already adjusted by
        // the host for game speed and any applicable modifiers.
        if !self.host_buildable.is_empty() {
            if let Some(cost) = self
                .host_buildable
                .get(&cid)
                .and_then(|menu| menu.get(&Self::production_block_key(item)))
                .and_then(|entry| entry.cost)
                .filter(|cost| cost.is_finite() && *cost > 0.0)
            {
                return cost;
            }
        }
        if let Item::District { district, .. } = item {
            // The next Neighborhood, Mbanza, Dam or Canal of a city costs what the
            // one it has did.
            if let Some(price) = self.standing_district_price(&self.cities[&cid], *district) {
                return price;
            }
            let price = self.district_cost_for_placement(pid, district);
            return self.price_after_a_late_start(item, self.game_speed.scale(price).floor());
        }
        // Nothing was ever paid for a City Center, so its repair is the whole
        // price of one: 27 on Online, on all 392 logged offers.
        if let Item::Repair { repair, pos } = item {
            let city = &self.cities[&cid];
            if *repair == "district" {
                if *pos == city.pos {
                    return self.game_speed.scale(CITY_CENTER_REPAIR).floor();
                }
                // Every other district is on the menu at the price it was placed
                // at, with three quarters of it done.
                let Some(district) = self.map.get(*pos).and_then(|tile| tile.district) else {
                    return self.item_cost(item);
                };
                let paid = self.standing_district_price(city, district);
                let bare = || {
                    self.item_cost(&Item::District {
                        district,
                        pos: *pos,
                    })
                };
                return Self::left_to_repair(paid.unwrap_or_else(bare));
            }
            if self.rules.buildings.contains_key(repair) {
                let building = Item::Building { building: *repair };
                let mut whole = self.item_cost_for_city(pid, cid, &building);
                if !whole.is_finite() {
                    // Congress forbids new ones.
                    whole = self.item_cost(&building);
                }
                return if city.repaid_buildings.contains(repair) {
                    whole
                } else {
                    Self::left_to_repair(whole)
                };
            }
        }
        // The Production the whole wall takes. The host's menu asks for half
        // of it on Online (the price is scaled, the mending is not), which is
        // the quote read above in a live game.
        if let Item::Project { project } = item {
            if *project == crate::name!("repair_outer_defenses") {
                return self.wall_repair_production(&self.cities[&cid]);
            }
        }
        if let Item::Building { building } = item {
            let spec = &self.rules.buildings[building];
            if self.congress_forbids_building(*building) {
                return f64::INFINITY;
            }
            let per_lowland = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get_name(crate::name!("cost_per_coastal_lowland"))
                    .unwrap_or(0.0)
            };
            if per_lowland > 0.0 {
                let units = self.flood_barrier_units(&self.cities[&cid]).max(1.0);
                let price = self.game_speed.scale(per_lowland * units).floor();
                return self.price_after_a_late_start(item, price);
            }
        }
        let mut cost = match item {
            Item::Formation { unit, formation } => {
                // GetUnitCorpsCost and GetUnitArmyCost in
                // civvis-t11-20261207T003440Z turn 169 put an Online
                // Skirmisher at 75, a Corps at 113 and an Army at 169.
                // Take the site discount once across the full formation.
                let naval = self.rules.units[unit].domain.as_deref() == Some("sea");
                let discount = self.formation_discount_pct(&self.cities[&cid], naval);
                let single = self.item_cost_for(pid, &Item::Unit { unit: *unit }).floor();
                let members = if *formation >= 2 { 3.0 } else { 2.0 };
                (single * members * (100.0 - discount) / 100.0).ceil()
            }
            _ => self.item_cost_for(pid, item),
        };
        let for_hire = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                Self::mercenary_companies_price(&self.rules.units[unit])
            }
            _ => false,
        };
        if for_hire {
            if let Some(side) = self.congress_side("mercenary_companies", "production") {
                cost *= 1.0 + side.soldier_cost_pct / 100.0;
                if side.soldier_cost_pct % 100.0 != 0.0 {
                    // A half is rounded up: 15 becomes 8, 45 becomes 23.
                    cost = cost.round();
                }
            }
        }
        cost
    }

    /// The cost a building's purchase price is worked out from, before the cut
    /// to a whole number. At Online a Granary takes 32 Production and sells for
    /// 130 Gold, four times 32.5; a Workshop takes 97 and sells for 390. A unit
    /// is priced from its whole cost: a Spearman takes 32 and sells for 125.
    pub(in crate::game) fn building_price_basis(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        let whole = self.item_cost_for_city(pid, cid, item);
        let uncut = self.game_speed.scale(self.base_item_cost(item));
        if whole == uncut.floor() {
            uncut
        } else {
            whole
        }
    }

    /// Work already assigned to this exact item, including a paused build.
    /// An idle city's unassigned overflow is not an investment in every menu item.
    /// A wonder's work is the city's for that wonder on whatever plot it was
    /// placed (see [`Game::saved_item_progress`]).
    pub(crate) fn item_invested_production(&self, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        Self::saved_item_progress(city, item)
            + if city
                .queue
                .first()
                .is_some_and(|head| Self::same_item_work(head, item))
            {
                city.production
            } else {
                0.0
            }
    }

    /// Whether work paid into `head` is work on `item`: the same item, or the
    /// same wonder on another plot.
    pub(crate) fn same_item_work(head: &Item, item: &Item) -> bool {
        head == item
            || matches!((head, item),
                (Item::Wonder { wonder: a, .. }, Item::Wonder { wonder: b, .. }) if a == b)
    }

    /// The work `city` holds for `item` off its queue head. A wonder's work
    /// belongs to the city and the wonder, not to the plot it was placed on:
    /// the host's production menu reports one progress per wonder type (live
    /// T11 Deity, 2026-12-15/16: Statue of Liberty rows carrying 41-99
    /// Production in cities whose queue held something else), so work saved
    /// under any plot counts. Every other item's work is keyed exactly.
    pub(crate) fn saved_item_progress(city: &City, item: &Item) -> f64 {
        match item {
            Item::Wonder { wonder, .. } => Self::saved_wonder_rows(city, *wonder).sum(),
            _ if city.production_progress.is_empty() => 0.0,
            _ => {
                let saved = |key: &str| city.production_progress.get(key).copied();
                Self::with_item_progress_key(item, saved).unwrap_or(0.0)
            }
        }
    }

    /// The work saved for `wonder` on each plot it was begun on, in the order of the rows. A
    /// city keeps a few rows at most and seldom one of a Wonder, so they are looked through
    /// before any row's name is written out.
    pub(in crate::game) fn saved_wonder_rows(
        city: &City,
        wonder: Name,
    ) -> impl Iterator<Item = f64> + '_ {
        let from = (Bound::Included("wonder:"), Bound::Unbounded);
        let rows = city.production_progress.range::<str, _>(from);
        rows.map_while(|(row, work)| Some((row.strip_prefix("wonder:")?, *work)))
            .filter(move |(row, _)| {
                let plot = row.strip_prefix(wonder.as_str());
                plot.is_some_and(|plot| plot.starts_with(':'))
            })
            .map(|(_, work)| work)
    }

    /// Remove and return [`Game::saved_item_progress`]: the work `item`
    /// resumes with when it takes the head.
    pub(crate) fn take_saved_item_progress(city: &mut City, item: &Item) -> f64 {
        match item {
            Item::Wonder { wonder, .. } => {
                let prefix = format!("wonder:{wonder}:");
                let keys: Vec<String> = city
                    .production_progress
                    .range(prefix.clone()..)
                    .take_while(|(key, _)| key.starts_with(&prefix))
                    .map(|(key, _)| key.clone())
                    .collect();
                keys.iter()
                    .filter_map(|key| city.production_progress.remove(key))
                    .sum()
            }
            _ => city
                .production_progress
                .remove(&Self::item_progress_key(item))
                .unwrap_or(0.0),
        }
    }

    /// What the last build left over and no turn has used yet.
    pub(crate) fn leftover_production(city: &City) -> f64 {
        city.leftover_production.min(city.production)
    }

    /// What finishing a build leaves for the next one: the work paid into it
    /// before this turn and the city's plain Production, less its cost. What
    /// the build before left over and the Production that only this kind of
    /// build gets both help to finish it, and are lost when it needs neither.
    /// Two live Online games, 3,408 builds finished by cities of ours: 2,962
    /// as logged, 85,559 Production in all where the host logged 85,660
    /// (docs/FIDELITY.md, "What a finished build leaves over").
    pub(crate) fn production_left_over(paid: f64, plain: f64, cost: f64) -> f64 {
        (paid + plain - cost).max(0.0)
    }

    /// Take a Wonder that now stands elsewhere off the head of `cid`'s queue.
    /// Half of the work in it is left over for the next build: 13 of 14 lost in
    /// two live Online games (docs/FIDELITY.md, "What a finished build leaves
    /// over").
    pub(in crate::game) fn give_up_a_lost_wonder(&mut self, cid: u32) {
        let head = self.cities[&cid].queue.first();
        if !matches!(head, Some(Item::Wonder { wonder, .. }) if self.wonder_built(wonder)) {
            return;
        }
        let city = self.cities.get_mut(&cid).unwrap();
        let leftover = Self::leftover_production(city);
        city.queue.remove(0);
        city.leftover_production = leftover + (city.production - leftover) / 2.0;
        city.production = city.leftover_production;
        if let Some(next) = city.queue.first().cloned() {
            city.production += Self::take_saved_item_progress(city, &next);
        }
    }

    /// Whether a pillage leaves `item` what it needs in `city`: the district it is
    /// built, run or placed beside, and the buildings it stands on. A one-off project
    /// another city has finished has nothing left to do either.
    fn order_survives_the_pillage(&self, city: &City, item: &Item) -> bool {
        let stands = |needed: &Name| self.city_has_whole_building(city, *needed);
        let has = |all: &[Name], any: &[Name]| {
            city.pillaged_buildings.is_empty()
                || all.iter().all(stands) && (any.is_empty() || any.iter().any(stands))
        };
        let works = |family: Name| {
            if family == crate::name!("city_center") {
                !city.center_pillaged
            } else {
                self.city_has_active_district_family(city, family)
            }
        };
        match item {
            Item::Building { building } => {
                let spec = &self.rules.buildings[building];
                spec.district.is_none_or(works) && has(&spec.requires, &spec.requires_any)
            }
            Item::Wonder { wonder, pos } => {
                let spec = &self.rules.wonders[wonder];
                self.wonder_keeps_its_neighbour(*wonder, *pos)
                    && has(&spec.requires_buildings, &spec.requires_any_buildings)
            }
            Item::Unit { unit } => {
                let spec = &self.rules.units[unit];
                spec.requires_district.is_none_or(works)
                    && has(
                        spec.requires_building.as_slice(),
                        &spec.requires_any_buildings,
                    )
            }
            Item::Project { project } => {
                let spec = &self.rules.projects[project];
                let done = &self.players[city.owner].science_projects;
                self.project_has_active_district(city, spec)
                    && (spec.repeatable || !done.contains(project.as_str()))
            }
            _ => true,
        }
    }

    /// Stop the order at the head of `cid`'s queue once a pillage has taken what it
    /// needs, or an enemy stands on it ([`Game::enemy_stops`]). The host drops such an order at once, keeps the work paid into it and
    /// lists it again after the repair: 349 of 350 in 400 logged games
    /// (docs/FIDELITY.md, "Nothing new on a pillaged building").
    pub(in crate::game) fn stop_work_on_pillaged_ground(&mut self, cid: u32) {
        loop {
            let city = &self.cities[&cid];
            let head = city.queue.first();
            if head.is_none_or(|item| {
                self.order_survives_the_pillage(city, item)
                    && (matches!(item, Item::District { .. }) || !self.enemy_stops(city, item))
            }) {
                return;
            }
            self.go_on_to_the_next_order(cid);
        }
    }

    /// Set the order at the head of `cid`'s queue aside with the work paid into it, and
    /// take up the next with its own.
    pub(in crate::game) fn go_on_to_the_next_order(&mut self, cid: u32) {
        self.set_the_head_aside(cid);
        let city = self.cities.get_mut(&cid).unwrap();
        if let Some(next) = city.queue.first().cloned() {
            city.production += Self::take_saved_item_progress(city, &next);
        }
    }

    /// Take the head off `cid`'s queue and bank the work paid into it. What the
    /// last build left over stays with the city. False when the queue is empty.
    fn set_the_head_aside(&mut self, cid: u32) -> bool {
        let Some(city) = self.cities.get(&cid).filter(|city| !city.queue.is_empty()) else {
            return false;
        };
        let item = city.queue[0].clone();
        let key = Self::item_progress_key(&item);
        let city = self.cities.get_mut(&cid).unwrap();
        let leftover = Self::leftover_production(city);
        let paid = Self::take_saved_item_progress(city, &item) + city.production - leftover;
        if paid > 0.0 {
            city.production_progress.insert(key, paid);
        }
        city.production = leftover;
        city.queue.remove(0);
        true
    }

    /// Pause a city's queue while keeping its paid work on the current item.
    /// A replacement may resume its own saved work, but cannot spend this
    /// item's progress as overflow. An already empty queue keeps its overflow.
    pub fn pause_city_production(&mut self, cid: u32) -> bool {
        let paused = self.set_the_head_aside(cid);
        if paused {
            self.cities.get_mut(&cid).unwrap().queue.clear();
        }
        paused
    }

    /// Production still required after active progress, item-specific paused
    /// progress, and unassigned overflow are applied. Search agents use this
    /// instead of treating a nearly complete build like a fresh one.
    pub(crate) fn item_remaining_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let mut invested = self.item_invested_production(cid, item);
        if city.queue.is_empty() {
            invested += city.production;
        }
        (self.item_cost_for_city(pid, cid, item) - invested).max(0.0)
    }

    /// Units_XP2.ResourceCost is the Standard bill for one unit. Online
    /// halves 20 to 10 and 5 to 2, but even a one-resource bill stays one.
    /// ResourceMaintenanceAmount is a separate per-turn expense.
    pub fn unit_resource_base_cost(&self, spec: &crate::rules::UnitSpec) -> f64 {
        self.starting_resource_cost(spec.resource_cost)
    }

    /// A one-time strategic bill at this game's speed, from its Standard one.
    #[inline]
    fn starting_resource_cost(&self, standard: f64) -> f64 {
        if standard <= 0.0 {
            return 0.0;
        }
        self.game_speed.scale(standard).floor().max(1.0)
    }

    /// Whether the empire can open a project that has a
    /// `Project_ResourceCosts` row: the resource is already committed to it
    /// here, or the stockpile covers it. Where the host sent the city's menu,
    /// the menu has answered that (`HostGate`), and it still
    /// lists a project whose resource it has taken.
    fn project_resource_ready(&self, pid: usize, cid: u32, project: Name) -> bool {
        let Some(resource) = self.rules.projects[project].requires_resource else {
            return true;
        };
        let item = Item::Project { project };
        self.strategic_stockpile(pid, resource) + f64::EPSILON
            >= self.unit_resource_cost(cid, &item)
            || self.unit_resource_is_committed(cid, &item)
            || self.host_buildable.contains_key(&cid)
    }

    /// The league's Ikanda takes off more with each of four civics.
    fn league_corps_discount(&self, city: &City) -> f64 {
        let each = self.city_district_effect(city, "corps_army_discount_civic_pct");
        if each == 0.0 {
            return 0.0;
        }
        let civics = &self.players[city.owner].civics;
        let named = [
            crate::name!("mercenaries"),
            crate::name!("nationalism"),
            crate::name!("mobilization"),
            crate::name!("ideology"),
        ];
        let known = named.iter().filter(|civic| civics.contains(*civic)).count();
        each * known as f64
    }

    pub(in crate::game) fn formation_discount_pct(&self, city: &City, naval: bool) -> f64 {
        // MODIFIER_CITY_CORPS_ARMY_ADJUST_DISCOUNT applies by domain.
        if naval {
            self.city_building_effect(city, crate::name!("fleet_armada_production_pct"))
        } else {
            self.city_building_effect(city, crate::name!("corps_army_production_pct"))
                + self.city_district_effect(city, "corps_army_discount_pct")
                + self.league_corps_discount(city)
                // RHAI v5's AI-only Corps/Army discount, a player attachment.
                + self.policy_effect(city.owner, crate::name!("player_corps_army_discount_pct"))
        }
        .clamp(0.0, 100.0)
    }

    /// The strategic resource that starting `item` takes from the stockpile:
    /// `Units_XP2.ResourceCost` for a unit, and for a project
    /// `Project_ResourceCosts.StartProductionCost`, which no discount names.
    pub(crate) fn unit_resource_cost(&self, cid: u32, item: &Item) -> f64 {
        // The host prices the exact city/tier after all modifiers. Preserve
        // explicit zero prices and do not discount or multiply them again.
        // Empty on ordinary boards, avoiding a key allocation there.
        if !self.host_unit_resource_prices.is_empty() {
            if let Some(cost) = self
                .host_unit_resource_prices
                .get(&cid)
                .and_then(|prices| prices.get(&Self::production_block_key(item)))
                .filter(|cost| cost.is_finite() && **cost >= 0.0)
            {
                return *cost;
            }
        }
        let (unit, multiplier) = match item {
            Item::Unit { unit } => (unit, 1.0),
            // A source serves a whole Army.
            Item::Formation { unit, .. }
                if self.rules.parameters.strategic_resources_are_sources =>
            {
                (unit, 1.0)
            }
            Item::Formation {
                unit, formation, ..
            } => (unit, if *formation >= 2 { 3.0 } else { 2.0 }),
            Item::Project { project } => {
                return self
                    .rules
                    .projects
                    .get(project)
                    .map_or(0.0, |spec| self.starting_resource_cost(spec.resource_cost));
            }
            _ => return 0.0,
        };
        let Some(spec) = self.rules.units.get(unit) else {
            return 0.0;
        };
        let base = self.unit_resource_base_cost(spec);
        let city = &self.cities[&cid];
        if base == 0.0 || self.units_need_no_resource(city.owner) {
            return 0.0;
        }
        if self.rules.parameters.strategic_resources_are_sources {
            return self.sources_a_unit_needs(city, spec);
        }
        // GetUnitResourceCost in civvis-t11-20261213T124203Z, turn 181:
        // the new Seaport took 20/30 to 15/23. Round up once at the end.
        let formation_discount = if multiplier > 1.0 {
            self.formation_discount_pct(city, spec.domain.as_deref() == Some("sea"))
        } else {
            0.0
        };
        // A runtime player attachment can cut the bill too: RHAI v5's
        // AI-only "-20% strategic unit cost" (`data/modifiers.json`, `rhai5`).
        let discount = (self.governor_effect(
            city.owner,
            cid,
            crate::name!("strategic_resource_discount_pct"),
        ) + self
            .policy_effect(city.owner, crate::name!("strategic_unit_cost_discount_pct")))
        .clamp(0.0, 100.0);
        (base * multiplier * (100.0 - formation_discount) * (100.0 - discount) / 10_000.0).ceil()
    }

    /// One source where the city has the district for units of this domain, two
    /// without it (`STRATEGIC_RESOURCE_MINIMUM_FOR_PRODUCTION_WITH_DISTRICT` and
    /// `_ANYWHERE`; the text of the Civilopedia names the districts). Resource
    /// Management makes one enough everywhere, the Black Marketeer none in his
    /// city.
    fn sources_a_unit_needs(&self, city: &City, spec: &crate::rules::UnitSpec) -> f64 {
        let district = match spec.domain.as_deref() {
            Some("sea") => crate::name!("harbor"),
            Some("air") => crate::name!("aerodrome"),
            _ => crate::name!("encampment"),
        };
        if self.governor_effect(
            city.owner,
            city.id,
            crate::name!("strategic_resource_discount_pct"),
        ) >= 100.0
        {
            0.0
        } else if self.city_has_active_district_family(city, district)
            || self.policy_effect(city.owner, crate::name!("one_strategic_source_is_enough")) > 0.0
        {
            1.0
        } else {
            2.0
        }
    }

    /// Whether the empire holds what `cid` pays in `resource` to train `unit`.
    ///
    /// ⚠ This, not "holds any", is when Civilization VI takes the unit it replaces
    /// off the menu. In 26 live Online games (2026-12-20 to 12-24) the Trebuchet
    /// was on offer beside 9 Niter and never beside 10, a Bombard's price; Warrior,
    /// Man-at-Arms, Heavy Chariot and Quadrireme alike, over 6,084 city turns with
    /// 1 to 9 held. A city whose Governor cuts the price to 2 changes over at 2.
    /// Between the two our board could train neither.
    pub(in crate::game) fn city_affords_unit(&self, cid: u32, unit: Name, resource: Name) -> bool {
        let owner = self.cities[&cid].owner;
        if self.units_need_no_resource(owner) {
            return true;
        }
        let held = self.strategic_stockpile(owner, resource);
        // A discount only lowers the full price, so most calls stop here.
        self.stock_pays_full_price(held, unit)
            || ((held > 0.0 || self.rules.parameters.strategic_resources_are_sources)
                && held + f64::EPSILON >= self.unit_resource_cost(cid, &Item::Unit { unit }))
    }

    /// `CivilizationLevels.IgnoresUnitStrategicResourceRequirements`, true for
    /// a city-state and false for a major and the Free Cities
    /// (`Civilizations.xml:189`, `Expansion1_Civilizations.xml:17`): it trains,
    /// upgrades and fuels its units without the resource. Without this a
    /// city-state that knew Iron Working still raised Warriors.
    pub(in crate::game) fn units_need_no_resource(&self, pid: usize) -> bool {
        self.players[pid].is_city_state()
    }

    /// Whether `pid`'s stockpile of `resource` pays the full price of `unit`.
    pub(in crate::game) fn player_affords_unit(
        &self,
        pid: usize,
        unit: Name,
        resource: Name,
    ) -> bool {
        self.units_need_no_resource(pid)
            || self.stock_pays_full_price(self.strategic_stockpile(pid, resource), unit)
    }

    /// Whether `held` of its resource pays for `unit` where nothing cuts the price.
    pub(in crate::game) fn stock_pays_full_price(&self, held: f64, unit: Name) -> bool {
        let spec = self.rules.units.get_interned(unit);
        // Two sources are enough in every city.
        let cities = if self.rules.parameters.strategic_resources_are_sources {
            2.0
        } else {
            1.0
        };
        held > 0.0
            && spec.is_none_or(|spec| {
                held + f64::EPSILON >= self.unit_resource_base_cost(spec) * cities
            })
    }

    /// Drop queued units the owner has just retired. Without this a city that
    /// started a Slinger keeps finishing it long after Machinery, so the very
    /// technology that should have modernized the army delivers one more copy
    /// of the unit it replaced.
    pub(in crate::game) fn drop_obsolete_production(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            let doomed: Vec<Item> = self.cities[&cid]
                .queue
                .iter()
                .filter(|item| match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        self.unit_is_obsolete(pid, unit)
                    }
                    _ => false,
                })
                .cloned()
                .collect();
            if doomed.is_empty() {
                continue;
            }
            // Strategic material already committed to the abandoned order goes
            // back to the stockpile rather than evaporating with the item.
            for item in &doomed {
                let key = Self::item_progress_key(item);
                let Some(unit) = (match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => Some(*unit),
                    _ => None,
                }) else {
                    continue;
                };
                let refund = self.cities[&cid]
                    .strategic_resource_commitments
                    .get(&key)
                    .copied()
                    .unwrap_or(0.0);
                let city = self.cities.get_mut(&cid).unwrap();
                city.strategic_resource_commitments.remove(&key);
                city.production_progress.remove(&key);
                if refund > 0.0 {
                    if let Some(resource) = self.rules.units[unit].requires_resource {
                        let held = self.strategic_stockpile(pid, resource);
                        self.players[pid]
                            .strategic_resources
                            .insert(Name::new(&resource), held + refund);
                    }
                }
            }
            let city = self.cities.get_mut(&cid).unwrap();
            let head_dropped = city.queue.first().is_some_and(|item| doomed.contains(item));
            city.queue.retain(|item| !doomed.contains(item));
            if head_dropped {
                city.production = 0.0;
            }
        }
    }

    /// How many plots `wanted` accepts among those within three tiles of the
    /// City Center that the city's owner holds, whichever of its cities they
    /// belong to: `CITY_HAS_X_TERRAIN_TYPE` and `CITY_HAS_X_FEATURE_TYPE`
    /// (docs/FIDELITY.md, "What a city has about it"). A plot the city holds
    /// further out does not count.
    pub(in crate::game) fn held_plots_about(
        &self,
        city: &City,
        wanted: impl Fn(&crate::world::Tile) -> bool,
    ) -> usize {
        self.map.disk_count(city.pos, 3, |position| {
            self.map.get(position).is_some_and(|tile| {
                wanted(tile)
                    && tile.owner_city.is_some_and(|holder| {
                        holder == city.id || self.cities.owner_of(holder) == Some(city.owner)
                    })
            })
        })
    }

    /// `REQUIREMENT_PLOT_ADJACENT_TO_COAST` of the City Center: water beside it, a
    /// lake's or the sea's under Ice too.
    #[inline]
    pub(in crate::game) fn city_is_coastal(&self, city: &City) -> bool {
        let mtables = crate::game::movement::movement_tables(&self.rules);
        self.plot_borders(city.pos, |tile| mtables.is_water(tile))
    }

    /// Whether the City Center launches ships: water they can enter beside it, a
    /// lake's too, and not under Ice. It had to be there when the city came to its
    /// owner (`docs/FIDELITY.md`, "A coast that comes late").
    #[inline]
    pub(in crate::game) fn city_center_is_a_port(&self, city: &City) -> bool {
        city.keepsakes.port_came_late == 0
            && self.plot_borders(city.pos, |tile| self.is_open_water(tile))
    }

    #[inline]
    fn building_required_society(spec: &crate::rules::BuildingSpec) -> Option<&'static str> {
        if spec.effects.is_empty() {
            return None;
        }
        for (effect, society) in [
            (crate::name!("requires_hermetic_order"), "hermetic_order"),
            (crate::name!("requires_owls_of_minerva"), "owls_of_minerva"),
            (crate::name!("requires_voidsingers"), "voidsingers"),
        ] {
            if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0 {
                return Some(society);
            }
        }
        None
    }

    /// Non-allocating twin of [`Game::production_block_key`], for callers
    /// that only ever compare or hash the key — never look it up in a
    /// `String`-keyed map fed by the live mirror (`blocked_production`,
    /// `blocked_purchases`, `host_buildable`, `host_purchasable`; those stay
    /// `String`-keyed because they cross the bridge's serde boundary).
    /// `Name` is already an interned, `Copy` id, so building this key touches
    /// no allocator.
    pub(crate) fn production_key(item: &Item) -> ProductionKey {
        match item {
            Item::Formation { unit, formation } => ProductionKey::Formation(*unit, *formation),
            Item::Unit { unit } => ProductionKey::Unit(*unit),
            Item::Building { building } => ProductionKey::Building(*building),
            Item::District { district, .. } => ProductionKey::District(*district),
            Item::Wonder { wonder, .. } => ProductionKey::Wonder(*wonder),
            Item::Repair { repair, .. } => ProductionKey::Repair(*repair),
            Item::Project { project } => ProductionKey::Project(*project),
            Item::Product { product } => ProductionKey::Product(*product),
        }
    }

    pub(crate) fn production_block_key(item: &Item) -> String {
        Self::production_key(item).to_block_string()
    }

    pub(crate) fn replace_blocked_production(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_production = Arc::new(blocked);
        // This field is mirror input rather than an Action, so it does not cross the
        // ordinary successful-apply invalidation below. A menu derived before sync
        // must not survive after the host has rejected one of its entries.
        self.query_memo.producible.borrow_mut().clear();
    }

    pub(crate) fn replace_blocked_purchases(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_purchases = Arc::new(blocked);
    }

    pub(crate) fn replace_host_unit_resource_prices(
        &mut self,
        prices: BTreeMap<u32, BTreeMap<String, f64>>,
    ) {
        self.host_unit_resource_prices = Arc::new(prices);
        self.query_memo.producible.borrow_mut().clear();
    }

    /// The host's own turns-to-complete for an item in this city
    /// (`BuildQueue:GetTurnsLeft`), when the export carried it.
    pub fn host_production_turns(&self, cid: u32, item: &Item) -> Option<f64> {
        if self.host_buildable.is_empty() {
            return None;
        }
        self.host_buildable
            .get(&cid)?
            .get(&Self::production_block_key(item))?
            .turns
    }

    /// Repairs have no separate menu row. Corporation Products appear as
    /// projects, so a missing Product on a known menu is a real denial.
    pub(in crate::game) fn host_menu_gates(item: &Item) -> bool {
        !matches!(item, Item::Repair { .. })
    }

    /// The host's purchase price for an item in this city in a currency, when
    /// the export carried this city's purchase menu: `Some(None)` is the host
    /// declining to sell, `None` is no menu — ask the model.
    pub(in crate::game) fn host_purchase_price(
        &self,
        cid: u32,
        item: &Item,
        currency: &str,
    ) -> Option<Option<f64>> {
        if self.host_purchasable.is_empty() {
            return None;
        }
        let menu = self.host_purchasable.get(&cid)?;
        let entry = menu.get(&Self::production_block_key(item));
        Some(match currency {
            "gold" => entry.and_then(|entry| entry.gold),
            "faith" => entry.and_then(|entry| entry.faith),
            _ => None,
        })
    }

    /// Whether the host recently refused to let this city BUY this item.
    ///
    /// ⚠ `pub(crate)` because the legal-action enumeration is not the only way a
    /// purchase happens. `buy_gold_infrastructure`, `buy_gold_unit`,
    /// `buy_gold_military` and the missionary buyer all build an `Action::Buy*`
    /// themselves and call `apply` directly, so a gate that lives only in the
    /// enumeration never runs for them — which is exactly how the same Granary
    /// was re-bought in the same city on turns 114, 117, 121, 122, 123 and 128 of
    /// live run `civvis-20260804T091315Z`, 8 of that game's 9 purchases refused.
    pub(crate) fn purchase_is_blocked(&self, cid: u32, item: &Item) -> bool {
        if self.cities.get(&cid).is_some_and(|city| {
            (self.city_has_fallout(city) && self.contamination_stops(city, item))
                || self.enemy_stops(city, item)
        }) {
            return true;
        }
        if self.blocked_purchases.is_empty() {
            return false;
        }
        let Some(blocked) = self.blocked_purchases.get(&cid) else {
            return false;
        };
        let key = Self::production_block_key(item);
        if blocked.contains(&key) {
            return true;
        }
        // The host purchase event names the unit type, not the Corps/Army wrapper.
        // One refusal therefore cools down every formation of that unit in this city.
        matches!(item, Item::Formation { unit, .. } if blocked.contains(&format!("unit:{unit}")))
    }

    /// Whether one more Trader would have a Trade Route to run: the Traders an
    /// empire has, on a route or waiting for one, and those its other cities are
    /// training stay below its Trade Route capacity. To buy one asks the same. A
    /// live board keeps a routed Trader on the map as well, so there the game's
    /// own menu answers.
    fn has_trader_slot(&self, pid: usize, cid: u32) -> bool {
        if self.host_buildable.contains_key(&cid) {
            return true;
        }
        let trader = crate::name!("trader");
        let waiting = self
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| self.units[unit].kind == trader)
            .count();
        let room = self.trade_capacity(pid) - self.active_routes(pid) - waiting as i64;
        if room <= 0 {
            return false;
        }
        let training = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .filter(|&&other| other != cid)
                .filter(|&other| {
                    self.cities[other]
                        .queue
                        .iter()
                        .any(|item| matches!(item, Item::Unit { unit } if *unit == trader))
                })
                .count()
        });
        (training as i64) < room
    }

    /// Whether the Archaeological Museum of `cid` supports one more Archaeologist:
    /// it is in working order, has a slot free, and the last one it trained is gone
    /// (`Unit_BuildingPrereqs.NumSupported` 1). On a live board the game's own menu
    /// answers.
    fn museum_wants_an_archaeologist(&self, pid: usize, cid: u32) -> bool {
        let museum = crate::name!("archaeological_museum");
        let city = &self.cities[&cid];
        if self.host_buildable.contains_key(&cid) {
            return true;
        }
        if !city.buildings.contains(&museum) || city.pillaged_buildings.contains(&museum) {
            return false;
        }
        let slots = self.rules.buildings[museum].great_work_slots["artifact"] as usize;
        let held = |works: &BTreeMap<String, usize>| works.get("artifact").copied().unwrap_or(0);
        self.housed_great_works(pid).get(&cid).map_or(0, held) < slots
            && self.player_unit_ids(pid).into_iter().all(|unit| {
                let unit = &self.units[&unit];
                unit.kind != crate::name!("archaeologist") || unit.home_museum != Some(cid)
            })
    }

    #[cold]
    #[inline(never)]
    fn can_produce_spy_unit(&self, pid: usize, cid: u32, spy_name: Name) -> bool {
        let capacity = self.spy_capacity(pid).max(0) as usize;
        if capacity == 0 {
            return false;
        }
        // Counts mirrored `UNIT_SPY` units too — see `spy_agents`.
        let existing = self.spy_agents(pid);
        if existing >= capacity {
            return false;
        }
        // Spies queued in the empire's OTHER cities. A `Produce` order
        // replaces the asking city's whole queue, so a Spy already at the
        // head of this city's queue is the claim being asked about, not a
        // second one: counting it made a queued Spy illegal the moment the
        // empire had exactly one free slot, and the AI then replaced it and
        // queued it again every turn without ever finishing it.
        let mut queued = 0usize;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &other_cid in cids {
                if other_cid != cid
                    && self.cities[&other_cid]
                        .queue
                        .iter()
                        .any(|q| matches!(q, Item::Unit { unit } if *unit == spy_name))
                {
                    queued += 1;
                }
            }
        });
        existing + queued < capacity
    }

    /// Whether `needed`, or the unique building in its place, stands whole in `city`.
    /// Nothing new begins on a pillaged one: over 240 logged games the host's menu
    /// left out every building, Wonder and unit whose building was pillaged, 10,002
    /// readings to 2. Projects do not ask (`docs/FIDELITY.md`, "Nothing new on a
    /// pillaged building").
    pub(in crate::game) fn city_has_whole_building(&self, city: &City, needed: Name) -> bool {
        city.buildings.iter().any(|built| {
            self.building_is_family(built, needed) && !city.pillaged_buildings.contains(built)
        })
    }

    /// Whether a building that `building` needs lies pillaged in `city`.
    fn stands_on_a_broken_building(&self, city: &City, building: Name) -> bool {
        let Some(spec) = self.rules.buildings.get_interned(building) else {
            return false;
        };
        let broken = |needed: &Name| {
            city.pillaged_buildings
                .iter()
                .any(|built| self.building_is_family(built, *needed))
        };
        spec.requires.iter().any(broken) || spec.requires_any.iter().any(broken)
    }

    #[inline(never)]
    fn can_produce_repair(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        item: &Item,
        repair: Name,
        pos: Pos,
    ) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let is_district = repair == crate::name!("district");
        // The City Center is no `tile.district`: the city itself remembers it.
        // Its buildings wait for it, as the host offers none of them before.
        let is_center = pos == city.pos;
        let is_wonder = Self::is_ruined_wonder(city, repair, pos);
        let broken = match (is_district, is_center) {
            _ if is_wonder => self.wonder_repair_is_open(city, repair),
            (true, true) => city.center_pillaged,
            (true, false) => tile.pillaged,
            (false, true) => {
                !city.center_pillaged
                    && city.pillaged_buildings.contains(&repair)
                    && !self.stands_on_a_broken_building(city, repair)
            }
            // Any other building waits for its district, then for the buildings
            // it stands on.
            (false, false) => {
                !tile.pillaged
                    && city.pillaged_buildings.contains(&repair)
                    && !self.stands_elsewhere(city, repair, pos)
                    && !self.stands_on_a_broken_building(city, repair)
            }
        };
        if !broken
            || tile.owner_city != Some(cid)
            || (tile.district.is_none() && !is_center && !is_wonder)
            // Expansion2_InGameText: LOC_DISTRICT_REPAIR_LOCATION_FLOODED.
            // A Flood Barrier must clear flooding before repairs can start.
            || tile.flooded
            || tile.submerged
            || self.enemy_holds(pid, pos)
            // A live game's own menu, read below, has asked this already.
            || !(self.host_buildable.contains_key(&cid)
                || self.may_mend(pid, repair, tile.district))
        {
            return false;
        }
        // Civ VI exports repairable districts and buildings in the city's
        // `buildable` menu under `district:<name>` / `building:<name>`.
        // When the host omits a pillaged item from that menu (e.g., a
        // worship building whose faith changed, fallout-contaminated
        // districts, or a building inside a pillaged district), ordering
        // it leaves the city idle on `producing=None`.
        if !self.host_buildable.is_empty() {
            if let Some(menu) = self.host_buildable.get(&cid) {
                let key = if is_district && is_center {
                    ProductionKey::District(crate::name!("city_center"))
                } else if is_wonder {
                    ProductionKey::Wonder(repair)
                } else if is_district {
                    let Some(district) = tile.district else {
                        return false;
                    };
                    ProductionKey::District(district)
                } else {
                    ProductionKey::Building(repair)
                };
                if !menu.contains_key(key.to_block_string().as_str())
                    && !city
                        .queue
                        .iter()
                        .any(|queued| Self::production_key(queued) == key || queued == item)
                {
                    return false;
                }
            }
        }
        if is_district || is_wonder {
            true
        } else {
            // ★★★ A PILLAGED PREREQUISITE IS REPAIRED FIRST. The host
            // refuses a Coal Power Plant repair while the Factory it
            // requires is still pillaged ("This building requires a
            // Factory building."). Live King 20261004T083931Z: Caracas
            // lost its Workshop, Factory and Coal Power Plant at turn
            // 144; the plant was the cheapest repair, so the city chose
            // it and the host refused it every turn from 147 to 205,
            // 59 turns with an empty queue.
            self.rules.buildings.get(repair).is_some_and(|building| {
                building.district.as_ref().is_some_and(|family| {
                    if is_center {
                        return *family == crate::name!("city_center");
                    }
                    tile.district
                        .is_some_and(|district| self.district_is_family(district, family))
                }) && !building
                    .requires
                    .iter()
                    .any(|required| city.pillaged_buildings.contains(required))
            })
        }
    }

    /// Whether the city may build `item` now, in the place it names. Every queue, every
    /// AI production choice and every client menu asks this.
    pub fn can_produce(&self, pid: usize, cid: u32, item: &Item) -> bool {
        !(self.is_arena() && self.tactics.production == 0) && Menu::of(self, pid, cid).offers(item)
    }

    /// Whether an active live-host strategic-resource unit (or formation) head
    /// may continue after Civ VI deducted its upfront resource at queue start
    /// and omitted it from `host_buildable`. Always false outside live mirrored
    /// boards (`host_observed` empty).
    pub fn can_continue_live_paid_unit(&self, pid: usize, cid: u32, item: &Item) -> bool {
        !(self.is_arena() && self.tactics.production == 0)
            && Menu::of(self, pid, cid).offers_live_paid_unit(item)
    }

    /// [`Self::can_produce`] for one unit after another, asked of one menu.
    pub(crate) fn can_train(&self, pid: usize, cid: u32) -> impl Fn(Name) -> bool + '_ {
        let may_build = !(self.is_arena() && self.tactics.production == 0);
        let menu = may_build.then(|| Menu::of(self, pid, cid));
        move |unit| {
            menu.as_ref()
                .is_some_and(|menu| menu.offers(&Item::Unit { unit }))
        }
    }

    /// Units the city can train on their own that match a comparison, in catalogue
    /// order. The complete production menu, when already read on this board,
    /// has checked each order. A purchase or a single quote can come first, so
    /// keep the cheaper individual checks there instead of pricing every district.
    pub(crate) fn matching_trainable_units(
        &self,
        pid: usize,
        cid: u32,
        matches: impl Fn(&crate::rules::UnitSpec) -> bool,
    ) -> Vec<(Name, &crate::rules::UnitSpec)> {
        if let Some(items) = self.query_memo.producible.borrow().get(&(pid, cid)) {
            return items
                .iter()
                .filter_map(|item| {
                    let Item::Unit { unit } = item else {
                        return None;
                    };
                    let spec = &self.rules.units[unit];
                    matches(spec).then_some((*unit, spec))
                })
                .collect();
        }
        let can_train = self.can_train(pid, cid);
        self.rules
            .units
            .iter()
            .filter_map(|(&unit, spec)| (matches(spec) && can_train(unit)).then_some((unit, spec)))
            .collect()
    }

    /// [`Menu::may_have_one_of`].
    pub(crate) fn player_may_have_district_of(&self, pid: usize, cid: u32, family: Name) -> bool {
        Menu::of(self, pid, cid).may_have_one_of(family)
    }

    /// [`Menu::units_but_for_resources`].
    pub(in crate::game) fn units_a_city_could_train(&self, pid: usize, cid: u32) -> Vec<Name> {
        Menu::of(self, pid, cid).units_but_for_resources()
    }

    /// The wall the city could build now: none while the one it has is damaged. Each tier
    /// stands on the one below it, so there is never a choice of two.
    pub(crate) fn next_wall(&self, pid: usize, cid: u32) -> Option<Item> {
        let walls = self
            .rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.is_wall());
        walls
            .map(|(&building, _)| Item::Building { building })
            .find(|wall| self.can_produce(pid, cid, wall))
    }

    /// Whether an order for `unit` may take over the city's order for the older unit it
    /// succeeds, with `refund` of its resource coming back from that order.
    pub(in crate::game) fn can_take_over_order(
        &self,
        pid: usize,
        cid: u32,
        unit: Name,
        refund: f64,
    ) -> bool {
        Menu::of(self, pid, cid).may_take_over(unit, refund)
    }

    /// Whether the city may run `project` as soon as the city now at work on it stops.
    pub(crate) fn could_run_in_its_place(&self, pid: usize, cid: u32, project: Name) -> bool {
        Menu::of(self, pid, cid).could_run_in_its_place(project)
    }

    /// The `Item::Repair`s of [`Game::producible_items`], in its order,
    /// without deciding the rest of the menu.
    ///
    /// ★ Every production pick (`BasicAi::pick_item`) opened by building
    /// the whole menu (every unit and formation, every wonder's sites, every
    /// district's ranked sites) only to look for a repair in it. The repairs
    /// are the menu's one part read from the city's own districts, and this
    /// is the very loop the menu adds them with.
    ///
    /// The repair of a ruined Wonder is not among them: it costs as much as the
    /// Wonder did, so it is weighed like one and does not go first
    /// ([`Self::producible_wonder_repairs`]).
    pub fn producible_repairs(&self, pid: usize, cid: u32) -> Vec<Item> {
        let mut repairs = Vec::new();
        self.push_producible_repairs(pid, cid, &mut repairs);
        repairs
    }

    /// The ruined Wonders this city may repair now.
    pub fn producible_wonder_repairs(&self, pid: usize, cid: u32) -> Vec<Item> {
        let city = &self.cities[&cid];
        city.ruined
            .iter()
            .filter_map(|ruin| Some((*ruin, *city.wonders.get(ruin)?)))
            .map(|(repair, pos)| Item::Repair { repair, pos })
            .filter(|item| self.can_produce(pid, cid, item))
            .collect()
    }

    fn push_producible_repairs(&self, pid: usize, cid: u32, items: &mut Vec<Item>) {
        if self.is_arena() {
            return;
        }
        let city = &self.cities[&cid];
        let has_pillaged_buildings = !city.pillaged_buildings.is_empty();
        if city.center_pillaged {
            let ruin = Item::Repair {
                repair: crate::name!("district"),
                pos: city.pos,
            };
            if self.can_produce(pid, cid, &ruin) {
                items.push(ruin);
            }
        }
        // Conquest breaks every City Center building the city keeps.
        for building in &city.pillaged_buildings {
            let repair = Item::Repair {
                repair: *building,
                pos: city.pos,
            };
            if self.can_produce(pid, cid, &repair) {
                items.push(repair);
            }
        }
        for (_, positions) in &city.districts.0 {
            for pos in positions {
                let tile = &self.map.tiles[pos];
                if !tile.pillaged && !has_pillaged_buildings {
                    continue;
                }
                if tile.pillaged {
                    let district_repair = Item::Repair {
                        repair: crate::name!("district"),
                        pos: *pos,
                    };
                    if self.can_produce(pid, cid, &district_repair) {
                        items.push(district_repair);
                    }
                }
                if has_pillaged_buildings {
                    let district = tile.district.unwrap_or(crate::name!(""));
                    for building in &city.pillaged_buildings {
                        let matches_district =
                            self.rules.buildings.get(building).is_some_and(|spec| {
                                spec.district
                                    .as_ref()
                                    .is_some_and(|family| self.district_is_family(district, family))
                            });
                        if matches_district {
                            let repair = Item::Repair {
                                repair: *building,
                                pos: *pos,
                            };
                            if self.can_produce(pid, cid, &repair) {
                                items.push(repair);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Everything `cid` may make now. The answer is kept until the next action.
    pub fn producible_items(&self, pid: usize, cid: u32) -> Vec<Item> {
        let kept = self
            .query_memo
            .producible
            .borrow()
            .get(&(pid, cid))
            .cloned();
        kept.unwrap_or_else(|| {
            let items = self.fresh_producible_items(pid, cid);
            let mut memo = self.query_memo.producible.borrow_mut();
            memo.insert((pid, cid), items.clone());
            items
        })
    }
}

#[cfg(test)]
#[path = "production_menu_tests.rs"]
mod production_menu_tests;

#[cfg(test)]
#[path = "producible_repairs_tests.rs"]
mod producible_repairs_tests;

#[cfg(test)]
#[path = "center_repair_tests.rs"]
mod center_repair_tests;

#[cfg(test)]
mod whole_menu_tests {
    use super::*;
    use crate::game::install_test_district;

    /// Every non-district item offered by `producible_items` must match calling
    /// `can_produce` exhaustively across the entire catalogue, in catalogue order.
    fn assert_full_menu_parity(game: &Game, pid: usize, cid: u32, label: &str) {
        let g = game.clone();
        let mut expected = Vec::new();
        for &unit in g.rules.units.keys() {
            for item in [
                Item::Unit { unit },
                Item::Formation { unit, formation: 1 },
                Item::Formation { unit, formation: 2 },
            ] {
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        for &building in g.rules.buildings.keys() {
            let item = Item::Building { building };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        for &wonder in g.rules.wonders.keys() {
            let mut sites = g.wonder_sites(cid, wonder.as_str());
            sites.sort();
            for pos in sites.into_iter().take(2) {
                let item = Item::Wonder { wonder, pos };
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        expected.extend(g.producible_repairs(pid, cid));
        for &project in g.rules.projects.keys() {
            let item = Item::Project { project };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let city = &g.cities[&cid];
        if let Some((resource, true)) = g.city_active_economic_improvement(city) {
            let item = Item::Product { product: resource };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let actual: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| !matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(actual, expected, "{label}: seat {pid} city {cid}");

        // Also assert exact district menu parity (including ranking order,
        // foundations first, top-2 fresh sites, and dry Spaceport extra option).
        let city = &g.cities[&cid];
        let mut expected_districts = Vec::new();
        let barrier = crate::name!("flood_barrier");
        let spaceport = crate::name!("spaceport");
        let spaceport_wants_dry = g.host_observed.is_empty()
            && g.victory_conditions.science
            && !(city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier));
        let mut replaced_districts = Vec::new();
        if g.players[pid].is_major() {
            for candidate in g.rules.districts.values() {
                if let Some(base) = candidate.replaces {
                    if candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| g.owns_civ_unique(pid, civ))
                    {
                        replaced_districts.push(base);
                    }
                }
            }
        }
        for (name, spec) in &g.rules.districts {
            if !spec.buildable
                || !(g.unlocked(pid, &spec.tech, &spec.civic) || g.digs_early(pid, *name))
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| !g.owns_civ_unique(pid, civ))
                || replaced_districts.contains(name)
            {
                continue;
            }
            let sites = g.district_sites(cid, *name);
            if sites.is_empty() {
                continue;
            }
            if sites.len() == 1 {
                expected_districts.push(Item::District {
                    district: *name,
                    pos: sites[0],
                });
                continue;
            }
            let mut ranked: Vec<(bool, f64, Pos)> = sites
                .into_iter()
                .map(|site| {
                    (
                        g.map.tiles[&site].district_foundation.is_some(),
                        g.district_yields(name, site).total(),
                        site,
                    )
                })
                .collect();
            ranked.sort_by_shared(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                    .then(a.2.cmp(&b.2))
            });
            let extra_dry_pad = if *name == spaceport && spaceport_wants_dry {
                ranked.iter().find_map(|&(foundation, _, pos)| {
                    let tile = &g.map.tiles[&pos];
                    (!foundation && tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged)
                        .then_some(pos)
                })
            } else {
                None
            };
            let mut fresh = 0usize;
            for (foundation, _, pos) in ranked {
                if !foundation && fresh >= 2 && Some(pos) != extra_dry_pad {
                    continue;
                }
                expected_districts.push(Item::District {
                    district: *name,
                    pos,
                });
                fresh += usize::from(!foundation);
            }
        }
        let actual_districts: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(
            actual_districts, expected_districts,
            "{label} districts: seat {pid} city {cid}"
        );
    }

    #[test]
    fn the_menu_lists_exactly_what_can_be_produced() {
        let mut g = Game::new_full(2, 28, 18, 71_329, 300, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| g.units[id].kind == "settler")
                .unwrap();
            g.found_city_for(pid, g.units[&settler].pos, None);
            g.remove_unit(settler);
        }
        let c0 = g.player_city_ids(0)[0];
        let c1 = g.player_city_ids(1)[0];
        g.players[0].civ = "Zulu".to_string();
        g.players[1].is_minor = true;
        assert_full_menu_parity(&g, 0, c0, "turn 0 major");
        assert_full_menu_parity(&g, 1, c1, "turn 0 minor");

        let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
        for pid in 0..2 {
            g.players[pid].techs.extend(techs.iter().copied());
            g.players[pid].civics.extend(civics.iter().copied());
        }
        g.cities.get_mut(&c0).unwrap().pop = 15;
        g.cities.get_mut(&c1).unwrap().pop = 10;
        install_test_district(&mut g, c0, "campus");
        install_test_district(&mut g, c0, "ikanda");
        install_test_district(&mut g, c0, "industrial_zone");
        g.cities
            .get_mut(&c0)
            .unwrap()
            .buildings
            .extend([crate::name!("library"), crate::name!("workshop")]);
        g.game_modes.insert("secret_societies".to_string());
        g.players[0].secret_society = Some("hermetic_order".to_string());
        assert_full_menu_parity(&g, 0, c0, "late major with society");
        assert_full_menu_parity(&g, 1, c1, "late minor");

        // Verify host blocked_production gate still filters wonders & buildings.
        let mut blocked = BTreeMap::new();
        let mut set = BTreeSet::new();
        set.insert("wonder:pyramids".to_string());
        set.insert("building:monument".to_string());
        blocked.insert(c0, set);
        g.replace_blocked_production(blocked);
        assert_full_menu_parity(&g, 0, c0, "host blocked");

        // Verify civ-specific district placement rules (Vietnam & Gaul) and
        // coastal-lowland Spaceport extra_dry_pad parity.
        g.players[0].civ = "Vietnam".to_string();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(&g, 0, c0, "vietnam districts and wonders");

        g.players[0].civ = "Gaul".to_string();
        g.cities.get_mut(&c0).unwrap().owned_tiles.reverse();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(
            &g,
            0,
            c0,
            "gaul districts and wonders (unsorted owned_tiles)",
        );
    }
}
