//! EXPERIMENT, never merged: eight things the best league players have and our
//! seats lack, given away at a table of ten or more to price them. Each seat
//! gets each gift or not by its own bit of a hash of the seed and the seat.
//!
//! - bit 0, Amenities: three more in every city from turn 40.
//! - bit 1, Builders: one in every city on the turn Feudalism is known.
//! - bit 2, Envoys: one every six turns from turn 12 to turn 66, ten in all.
//! - bit 3, Governors: a title on turn 15 and one on turn 30.
//! - bit 4, Housing: three more in every city from turn 30.
//! - bit 5, Scouts: two on turn 2.
//! - bit 6, Culture: three a turn from turn 5 to turn 35.
//! - bit 7, Pantheon: the Faith for one on turn 8.
//! - bit 8, Library: from turn 58 a Eureka each time a rival recruits a Great
//!   Scientist, as the Great Library pays.
//! - bit 9, Hall: no gift. The seat's first Plaza building is the Audience Chamber.
//! - bit 10, Spread: no gift. Its titles seat a Governor in every city it can before
//!   they promote one a second time.
//!
//! - bit 11, Swaps: no gift. Every turn it swaps each spare luxury for one it lacks,
//!   where a seat otherwise makes one such deal every six turns.
//! - bit 12, Retainers: no gift. Retainers leads its cards once known, and an idle
//!   soldier garrisons each city below five Amenities.
//!
//! - bit 13, Duplicates: no gift. A Builder values one more copy of a luxury the seat
//!   holds as it values the first, to have something to swap.
//!
//! - bit 14, Scout: no gift. The capital builds a second Scout right after its first.
//!
//! - bit 15, Library claim: no gift. A Science seat builds the Great Library as soon
//!   as it can (`ai/advanced/great_library_claim.rs`).
//!
//! - bits 16 to 23: one Wonder each, with all it pays, in the capital on the turn a
//!   good seat could end it ([`WONDERS`]). The others may still build it.
//!
//! - bit 24, Liberalism: no gift. The card leads the deck once it is known, while three
//!   cities would stand below five Amenities without it.
//! - bit 25, Science: twelve a turn from turn 40 to turn 80, to price it.
//!
//! - bit 26, Arenas: no gift. A city builds the Complex and its Arena once nothing else
//!   pays for itself sooner (`ai/advanced/production_first/arenas.rs`).
//!
//! - bit 27, Points: every district that its neighbours pay earns two points more,
//!   which the doubling cards double too (`adjacency/earned.rs`).
//!
//! This version deals none of them. An earlier one
//! dealt bits 24 and 25, and the one before that bits 11, 13 and 15. A seat with bit 11 now has the league's
//! swap offers on every turn, and does not repeat a swap that was refused within
//! [`REFUSAL_LASTS`] turns; one with bit 15 takes Drama and Poetry right after its
//! first government.
use super::*;

const AMENITIES: &str = "exp_gift_amenities";
const BUILDERS: &str = "exp_gift_builders";
const HOUSING: &str = "exp_gift_housing";
const SCOUTS: &str = "exp_gift_scouts";

/// The Wonder of each bit from 16, and the turn it is given: the turn the median
/// Science seat of a league table can start it, and ten to build it.
const WONDERS: [(&str, u32); 8] = [
    ("colosseum", 58),
    ("oracle", 48),
    ("pyramids", 53),
    ("temple_artemis", 44),
    ("hanging_gardens", 40),
    ("mausoleum_at_halicarnassus", 62),
    ("angkor_wat", 82),
    ("kilwa_kisiwani", 105),
];

/// Turns before a seat asks again for a swap that was refused.
const REFUSAL_LASTS: i64 = 10;

fn refusal_key(partner: usize, offer: &DealItems, request: &DealItems) -> Option<String> {
    let send = offer.resources.keys().next()?;
    let receive = request.resources.keys().next()?;
    Some(format!("exp_no:{partner}:{send}:{receive}"))
}

impl Game {
    pub(in crate::game) fn exp_swaps_every_turn(&self, pid: usize) -> bool {
        self.players[pid].counters.contains_key("exp_swaps")
    }

    /// Whether `pid` asked for just this swap a short time ago and was refused.
    pub(in crate::game) fn exp_lately_refused(&self, pid: usize, deal: &QuickDeal) -> bool {
        self.exp_swaps_every_turn(pid)
            && deal.direction == "swap"
            && refusal_key(deal.partner, &deal.offer, &deal.request)
                .and_then(|key| self.players[pid].counters.get(&key).copied())
                .is_some_and(|turn| i64::from(self.turn) < turn + REFUSAL_LASTS)
    }

    /// Tally the league's luxury swaps, and remember a refusal where the coin says so.
    pub(in crate::game) fn exp_note_the_answer(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
        refused: bool,
    ) {
        if !self.simulated_cpl_ffa() || self.observed_by.is_some() {
            return;
        }
        let Some(key) = refusal_key(to, offer, request) else {
            return;
        };
        let turn = i64::from(self.turn);
        let coin = self.exp_swaps_every_turn(from);
        let counters = &mut self.players[from].counters;
        *counters.entry("exp_asked".to_string()).or_insert(0) += 1;
        if refused {
            *counters.entry("exp_refused".to_string()).or_insert(0) += 1;
            if coin {
                counters.insert(key, turn);
            }
        }
    }

    fn exp_gift_bits(&self, pid: usize) -> u64 {
        if self.planning_role != PlanningRole::Off
            || !self.players[pid].is_major()
            || self.players.iter().filter(|p| p.is_major()).count() < 10
        {
            return 0;
        }
        let mut x = self.seed.wrapping_mul(16).wrapping_add(pid as u64);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        // Bit 40 gives nothing: the hash deals no gift in this version.
        (x ^ (x >> 31)) & (1 << 40)
    }

    /// The seat's planning board copies its own counters, so it sees these too.
    pub(super) fn exp_gift_amenities(&self, pid: usize) -> i64 {
        if self.turn < 40 {
            return 0;
        }
        self.players[pid]
            .counters
            .get(AMENITIES)
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn exp_gift_housing(&self, pid: usize) -> f64 {
        if self.turn < 30 {
            return 0.0;
        }
        self.players[pid]
            .counters
            .get(HOUSING)
            .copied()
            .unwrap_or(0) as f64
    }

    /// The Great Library's Eureka for a rival's Great Scientist, without the Wonder.
    pub(super) fn exp_gift_library(&self, pid: usize) -> usize {
        usize::from(self.turn >= 58 && self.exp_gift_bits(pid) >> 8 & 1 == 1)
    }

    pub(super) fn exp_count(&mut self, pid: usize, name: &str, by: usize) {
        *self.players[pid]
            .counters
            .entry(name.to_string())
            .or_insert(0) += by as i64;
    }

    /// What a seat's Production (`made`) and Gold or Faith went into, by the last turn of
    /// a band: for the experiment's rows, and only where the table asks for it.
    pub(super) fn exp_ledger(&mut self, pid: usize, how: &str, item: Option<&Item>, paid: f64) {
        if self.players[pid].counters.get("exp_ledger").copied() != Some(1) {
            return;
        }
        let (kind, name) = match item {
            Some(Item::Formation { unit, .. }) => ("formation", unit.as_str()),
            Some(Item::Unit { unit }) => ("unit", unit.as_str()),
            Some(Item::Building { building }) => ("building", building.as_str()),
            Some(Item::District { district, .. }) => ("district", district.as_str()),
            Some(Item::Wonder { wonder, .. }) => ("wonder", wonder.as_str()),
            Some(Item::Repair { repair, .. }) => ("repair", repair.as_str()),
            Some(Item::Project { project }) => ("project", project.as_str()),
            Some(Item::Product { product }) => ("product", product.as_str()),
            None => ("nothing", "nothing"),
        };
        let band = [60, 80, 100, 120]
            .into_iter()
            .find(|&last| self.turn <= last);
        let key = format!("exp_led:{}:{how}:{kind}:{name}", band.unwrap_or(250));
        *self.players[pid].counters.entry(key).or_insert(0) += paid.round() as i64;
    }

    /// All of [`Self::exp_ledger`], for the seat's row.
    pub fn exp_ledger_lines(&self, pid: usize) -> Vec<(String, i64)> {
        let mut lines = Vec::new();
        self.players[pid]
            .counters
            .for_each_rule_in_range("exp_led:", "exp_led;", |key, paid| {
                lines.push((key.to_string(), paid));
            });
        lines
    }

    /// The Great Engineer and Scientist on offer, their price, and the seat's points and
    /// points a turn: for the experiment's rows.
    pub fn exp_people_report(&self, pid: usize) -> Vec<(String, f64)> {
        let income = self.great_person_points_per_turn(pid);
        let mut told = Vec::new();
        for kind in ["engineer", "scientist"] {
            if let Some((id, _)) = self.current_great_person(kind) {
                told.push((format!("{kind}:on:{id}"), self.gp_cost(pid, kind)));
            }
            let held = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
            told.push((format!("{kind}:held"), held));
            let more = income.get(kind).copied().unwrap_or(0.0);
            told.push((format!("{kind}:a_turn"), more));
        }
        told
    }

    /// Where the seat's Amenities come from, summed over its cities, and what it has
    /// that could bring more. For the experiment's rows.
    pub fn exp_amenity_report(&self, pid: usize) -> Vec<(String, f64)> {
        let mut told: BTreeMap<String, f64> = BTreeMap::new();
        // Its Governors with their titles, and what its Trade Routes bring and where they go.
        for (name, state) in &self.players[pid].governor_roster {
            told.insert(format!("gov:{name}"), 1.0 + state.promotions.len() as f64);
            for title in &state.promotions {
                told.insert(format!("title:{name}:{title}"), 1.0);
            }
        }
        let mut into: BTreeMap<u32, f64> = BTreeMap::new();
        let mut starts: BTreeMap<u32, f64> = BTreeMap::new();
        for route in &self.routes {
            let own = |id: u32| self.cities.get(&id).is_some_and(|city| city.owner == pid);
            if route.owner != pid
                || route.ends <= self.turn
                || !self.cities.contains_key(&route.dest)
            {
                continue;
            }
            let paid = self.whole_route_yields(route);
            for (name, more) in [
                ("food", paid.food),
                ("production", paid.production),
                ("science", paid.science),
                ("culture", paid.culture),
                ("gold", paid.gold),
            ] {
                *told.entry(format!("route:{name}")).or_insert(0.0) += more;
            }
            if self.exp_partner_route(pid, route.dest) {
                *told.entry("route:to_a_partner".to_string()).or_insert(0.0) += 1.0;
            }
            *starts.entry(route.origin).or_insert(0.0) += 1.0;
            *told.entry("route:n".to_string()).or_insert(0.0) += 1.0;
            if own(route.dest) {
                *told.entry("route:home".to_string()).or_insert(0.0) += 1.0;
                *into.entry(route.dest).or_insert(0.0) += 1.0;
            }
        }
        if let Some(government) = &self.players[pid].government {
            told.insert(format!("rule:{government}"), 1.0);
        }
        for alliance in self.players[pid].alliances.values() {
            if alliance.ends > self.turn {
                *told.entry(format!("ally:{}", alliance.kind)).or_insert(0.0) += 1.0;
            }
        }
        let hub = into.values().copied().fold(0.0, f64::max);
        told.insert("route:into_one_city".to_string(), hub);
        told.insert("route:starts".to_string(), starts.len() as f64);
        // Those that end where Pingala's title pays them.
        let titled = (into.iter())
            .filter(|(cid, _)| self.governor_effect(pid, **cid, "incoming_trade_science") > 0.0)
            .map(|(_, routes)| *routes);
        told.insert("route:to_the_title".to_string(), titled.sum());
        let park = Some(crate::name!("city_park"));
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            let mut plots = city.owned_tiles.iter().filter_map(|pos| self.map.get(*pos));
            if plots.any(|tile| tile.improvement == park) {
                *told.entry("parks".to_string()).or_insert(0.0) += 1.0;
            }
            for (by, paid) in self.city_amenity_sources(city) {
                *told.entry(format!("by:{by:?}")).or_insert(0.0) += paid;
            }
            let surplus = self.city_amenity_surplus(city);
            for (name, holds) in [
                ("cities", true),
                ("garrisoned", self.garrison_formation(city).is_some()),
                ("governed", self.city_governor_titles(city) > 0),
                ("at3", surplus >= 3),
                ("at5", surplus >= 5),
                ("tight", self.city_housing(city) - f64::from(city.pop) < 2.0),
                (
                    "complex",
                    self.city_has_district_family(city, crate::name!("entertainment_complex")),
                ),
                ("arena", city.buildings.contains(&crate::name!("arena"))),
                ("district", !city.districts.is_empty()),
                (
                    "chamber",
                    city.buildings.contains(&crate::name!("audience_chamber")),
                ),
                (
                    "ancestral",
                    city.buildings.contains(&crate::name!("ancestral_hall")),
                ),
            ] {
                *told.entry(name.to_string()).or_insert(0.0) += f64::from(u8::from(holds));
            }
        }
        // Luxury tiles of its own that no improvement works, seen by the seat, and those of
        // a kind it already has.
        let (mut idle, mut idle_dupes) = (0.0, 0.0);
        for id in self.player_city_ids(pid) {
            for pos in &self.cities[&id].owned_tiles {
                let Some(tile) = self.map.get(*pos) else {
                    continue;
                };
                let Some(resource) = tile.resource else {
                    continue;
                };
                if tile.improvement.is_none()
                    && *pos != self.cities[&id].pos
                    && tile.owner_city == Some(id)
                    && self.is_luxury(resource)
                    && self.resource_visible_to(pid, resource.as_str())
                {
                    idle += 1.0;
                    if self.resource_access_count(pid, resource.as_str()) > 0 {
                        idle_dupes += 1.0;
                    }
                }
            }
        }
        let scouts = self
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| self.units[unit].kind == "scout")
            .count();
        told.insert("scouts".to_string(), scouts as f64);
        let library = (self.player_city_ids(pid).iter()).any(|city| {
            self.cities[city]
                .wonders
                .contains_key(&crate::name!("great_library"))
        });
        told.insert("library".to_string(), f64::from(u8::from(library)));
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            for (wonder, pos) in &city.wonders {
                let whose = if *pos == city.pos { "given" } else { "built" };
                told.insert(format!("{whose}:{wonder}"), 1.0);
            }
        }
        // The league's Water Mills with their Farms, and its Banks.
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            let has = |name: Name| {
                (city.buildings.iter()).any(|held| self.building_is_family(*held, name))
            };
            let farms = (city.owned_tiles.iter())
                .filter(|at| {
                    (self.map.get(**at))
                        .is_some_and(|it| it.improvement == Some(crate::name!("farm")))
                })
                .count() as f64;
            *told.entry("mill:farms".to_string()).or_insert(0.0) += farms;
            for (name, building) in [
                ("mill:held", crate::name!("water_mill")),
                ("mill:banks", crate::name!("bank")),
                ("mill:exchanges", crate::name!("stock_exchange")),
            ] {
                if has(building) {
                    *told.entry(name.to_string()).or_insert(0.0) += 1.0;
                }
            }
        }
        // Each Industrial Zone's Aqueducts, Dams and Canals, and those it could still get.
        for id in self.player_city_ids(pid) {
            for (district, at) in self.cities[&id].districts.iter() {
                if self.district_family(*district) != crate::name!("industrial_zone") {
                    continue;
                }
                let beside = (self.nbrs(*at).into_iter()).filter(|plot| {
                    let stands = self.map.get(*plot).and_then(|tile| tile.district);
                    stands.is_some_and(|it| {
                        let family = self.district_family(it);
                        [
                            crate::name!("aqueduct"),
                            crate::name!("dam"),
                            crate::name!("canal"),
                        ]
                        .contains(&family)
                    })
                });
                *told.entry("zone:held".to_string()).or_insert(0.0) += beside.count() as f64;
                *told.entry("zone:open".to_string()).or_insert(0.0) +=
                    self.exp_supports_beside(pid, *at) as f64;
            }
        }
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            for (district, _) in city.districts.iter() {
                let family = self.district_family(*district);
                *told.entry(format!("n:{family}")).or_insert(0.0) += 1.0;
            }
            for building in &city.buildings {
                *told.entry(format!("n:{building}")).or_insert(0.0) += 1.0;
            }
        }
        told.insert("idle_luxuries".to_string(), idle);
        let sites = self.excavation_sites_ignoring_slots(pid).len();
        told.insert("dig_sites".to_string(), sites as f64);
        let housed = self.housed_great_works(pid);
        let dug = housed.values().filter_map(|works| works.get("artifact"));
        told.insert("artifacts".to_string(), dug.sum::<usize>() as f64);
        told.insert("idle_duplicates".to_string(), idle_dupes);
        // Luxuries it could swap away today, and the kinds it could get for them.
        let own = self.exportable_luxuries(pid);
        let spare = self
            .luxuries_of_their_own(pid)
            .into_iter()
            .map(|kind| f64::from(own.of(kind) - 1))
            .sum::<f64>();
        told.insert("spare".to_string(), spare);
        for (name, counter) in [("asked", "exp_asked"), ("refused", "exp_refused")] {
            let tally = self.players[pid].counters.get(counter).copied();
            told.insert(name.to_string(), tally.unwrap_or(0) as f64);
        }
        let open: BTreeSet<String> = self
            .quick_deals(pid)
            .into_iter()
            .filter(|deal| deal.direction == "swap")
            .map(|deal| deal.item)
            .collect();
        told.insert("swaps_open".to_string(), open.len() as f64);
        for card in self.players[pid].policies.iter() {
            told.insert(format!("card:{card}"), 1.0);
        }
        told.into_iter().collect()
    }

    /// What the seat puts into its ship this turn, for the experiment's rows: its pads,
    /// what the best of them makes, what is left of the launch, and what its other
    /// cities are at.
    pub fn exp_space_report(&self, pid: usize) -> Vec<(String, f64)> {
        let player = &self.players[pid];
        if !player.techs.contains(&crate::name!("rocketry")) {
            return Vec::new();
        }
        let mut told: BTreeMap<String, f64> = BTreeMap::new();
        let pad = crate::name!("spaceport");
        let mut add = |name: &str, more: f64| *told.entry(name.to_string()).or_insert(0.0) += more;
        let (mut best_pad, mut best_city) = (0.0_f64, 0.0_f64);
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            let made = self.city_yields(id).production;
            add("made", made);
            best_city = best_city.max(made);
            let has_pad = self.city_has_district_family(city, pad);
            if has_pad {
                add("pads", 1.0);
                add("pad_made", made);
                best_pad = best_pad.max(made);
                let woods = (city.owned_tiles.iter())
                    .filter_map(|pos| self.map.get(*pos))
                    .filter(|tile| {
                        let woods = [Some(crate::name!("forest")), Some(crate::name!("jungle"))];
                        tile.owner_city == Some(id) && woods.contains(&tile.feature)
                    })
                    .count();
                add("pad_woods", woods as f64);
                let under = (city.owned_tiles.iter())
                    .filter_map(|pos| self.map.get(*pos))
                    .filter(|tile| {
                        let woods = [Some(crate::name!("forest")), Some(crate::name!("jungle"))];
                        tile.owner_city == Some(id)
                            && woods.contains(&tile.feature)
                            && tile.improvement.is_some()
                    })
                    .count();
                add("pad_mills", under as f64);
                let from = self.routes.iter().filter(|route| route.origin == id);
                add("pad_routes", from.count() as f64);
            }
            if city.buildings.contains(&crate::name!("royal_society")) {
                add("royal", 1.0);
            }
            let fed = player.counters.get(&format!("royal_society_city:{id}"));
            if fed.is_some_and(|last| *last + 1 >= i64::from(self.turn)) {
                add("fed", 1.0);
            }
            let kind = match city.queue.first() {
                None => "idle",
                Some(Item::Project { project })
                    if Self::is_space_race_project(project.as_str()) =>
                {
                    add("at_ship", made);
                    let left = self.item_remaining_cost_for_city(pid, id, &city.queue[0]);
                    add(&format!("left:{project}"), left);
                    add("ship_cities", 1.0);
                    "ship"
                }
                Some(Item::Project { .. }) => "project",
                Some(Item::District { district, .. }) if *district == pad => "pad",
                Some(Item::District { .. }) => "district",
                Some(Item::Building { .. }) => "building",
                Some(Item::Wonder { .. }) => "wonder",
                Some(Item::Unit { unit }) if *unit == "builder" => "builder",
                Some(Item::Unit { .. }) => "unit",
                Some(_) => "other",
            };
            add(&format!("at:{kind}"), made);
        }
        add("best_pad", best_pad);
        add("best_city", best_city);
        for unit in self.player_unit_ids(pid) {
            let unit = &self.units[&unit];
            if unit.kind == "builder" {
                add("builders", 1.0);
                add("charges", f64::from(unit.charges));
            }
        }
        let count = |name: &str| player.counters.get(name).copied().unwrap_or(0) as f64;
        add("stations", count("project:terrestrial_laser_station"));
        add("lagrange", count("project:lagrange_laser_station"));
        add("light_years", player.exoplanet_distance);
        told.into_iter().collect()
    }

    /// The whole Wonder in the seat's capital, unless one of its cities has it. The
    /// others may still build it.
    fn exp_give_wonder(&mut self, pid: usize, wonder: &str) {
        let wonder = Name::new(wonder);
        let cities = self.player_city_ids(pid);
        let held = (cities.iter()).any(|id| self.cities[id].wonders.contains_key(&wonder));
        let Some(&city) = cities.first().filter(|_| !held) else {
            return;
        };
        let pos = self.cities[&city].pos;
        let spec = self.rules.wonders[wonder].clone();
        let place = self.cities.get_mut(&city).unwrap();
        place.wonders.insert(wonder, pos);
        self.apply_wonder_completion_effects(pid, city, &wonder, pos, &spec);
    }

    /// A City Park on open flat ground of the largest city that has none and has room.
    fn exp_give_park(&mut self, pid: usize) {
        let park = crate::name!("city_park");
        let grounds = &self.rules.improvements[park].terrain;
        let mut best: Option<(i32, std::cmp::Reverse<u32>, Pos)> = None;
        for cid in self.player_city_ids(pid) {
            let city = &self.cities[&cid];
            let tiles = || (city.owned_tiles.iter()).filter_map(|pos| self.map.get(*pos));
            if tiles().any(|tile| tile.improvement == Some(park)) {
                continue;
            }
            // Bare ground first, then a Farm's.
            let farm = Some(crate::name!("farm"));
            let place = tiles()
                .filter(|tile| {
                    !tile.hills
                        && grounds.contains(&tile.terrain)
                        && tile.feature.is_none()
                        && tile.resource.is_none()
                        && tile.district.is_none()
                        && tile.district_foundation.is_none()
                        && tile.wonder.is_none()
                        && (tile.improvement.is_none() || tile.improvement == farm)
                        && tile.pos != city.pos
                        && self.wdist(tile.pos, city.pos) <= 3
                })
                .min_by_key(|tile| {
                    let far = self.wdist(tile.pos, city.pos);
                    (tile.improvement.is_some(), far, tile.pos)
                });
            let Some(place) = place else { continue };
            let found = (city.pop, std::cmp::Reverse(cid), place.pos);
            if best.is_none_or(|held| (held.0, held.1) < (found.0, found.1)) {
                best = Some(found);
            }
        }
        if let Some((.., pos)) = best {
            let tile = self.map.tiles.get_mut(&pos).unwrap();
            tile.improvement = Some(park);
            tile.improvement_owner = Some(pid);
            tile.pillaged = false;
            self.exp_count(pid, "exp_parks_given", 1);
        }
    }

    /// What Liang waits for this turn on her round, for the experiment's rows.
    fn exp_park_wait(&self, pid: usize) -> Option<&'static str> {
        let park = crate::name!("city_park");
        let titled = (self.players[pid].governor_roster.get("liang"))
            .filter(|state| state.promotions.contains("parks_and_recreation"));
        let Some(state) = titled else {
            return Some("exp_park:titles");
        };
        let Some(city) = state.city.and_then(|cid| self.cities.get(&cid)) else {
            return Some("exp_park:unposted");
        };
        let tiles = || (city.owned_tiles.iter()).filter_map(|pos| self.map.get(*pos));
        if tiles().any(|tile| tile.improvement == Some(park)) {
            return Some("exp_park:moving");
        }
        let takes = self.rules.governors[crate::name!("liang")].establish_turns;
        if self.turn < state.assigned_turn + self.governor_establishment_turns(takes) {
            return Some("exp_park:settling");
        }
        let near = (self.player_unit_ids(pid).iter())
            .map(|id| &self.units[id])
            .filter(|unit| unit.kind == "builder" && unit.charges > 0)
            .map(|unit| self.wdist(unit.pos, city.pos))
            .min();
        let bare = tiles().any(|tile| {
            !tile.hills
                && tile.improvement.is_none()
                && tile.feature.is_none()
                && tile.resource.is_none()
                && tile.district.is_none()
                && !tile.is_a_building_site()
                && tile.wonder.is_none()
        });
        Some(match near {
            None => "exp_park:no_builder",
            Some(far) if far > 9 => "exp_park:no_builder",
            Some(far) if far > 3 => "exp_park:walking",
            Some(_) if !bare => "exp_park:farm",
            Some(_) => "exp_park:there",
        })
    }

    /// Four things priced from seed 1,022,000,000 on, each by a coin of its own: 40
    /// Culture a turn from turn 75, the civic of the league's Communism on turn 100, the
    /// University of Sankore on turn 80 and the Forbidden City on turn 90.
    fn exp_give_late_gifts(&mut self, pid: usize) {
        if self.planning_role != PlanningRole::Off {
            return;
        }
        let holds = |g: &Self, name: &str| -> bool { g.players[pid].counters.contains_key(name) };
        // From seed 1,027,000,000 on: three Housing in every city from turn 30, and the Food
        // of one harvest every sixth turn from turn 42 to turn 84, eight in all, to the city
        // whose next citizen opens a district slot while it has none free.
        if self.turn >= 30
            && holds(self, "exp_housing")
            && !self.players[pid].counters.contains_key(HOUSING)
        {
            self.players[pid].counters.insert(HOUSING.to_string(), 3);
        }
        if (42..=84).contains(&self.turn) && self.turn % 6 == 0 && holds(self, "exp_slot_food") {
            let at_the_door = |cid: &u32| {
                let city = &self.cities[cid];
                let held = (city.districts.keys())
                    .filter(|it| self.rules.districts[**it].specialty)
                    .count();
                city.pop > 0 && city.pop % 3 == 0 && held as i32 >= city.pop / 3
            };
            let city = (self.player_city_ids(pid).into_iter())
                .filter(at_the_door)
                .min_by_key(|cid| (self.cities[cid].pop, *cid));
            if let Some(city) = city {
                let food = self.builder_harvest_base(pid, 20.0);
                self.cities.get_mut(&city).unwrap().food += food;
                self.exp_count(pid, "exp_slot_food_given", 1);
            }
        }
        // From seed 1,028,000,000 on: Liang's City Park in one more city every fifth turn, as
        // she would build them on her way round. From turn 70, when the seat's seventh to
        // ninth titles are in, or from turn 50 with the second coin.
        let start = if holds(self, "exp_parks_soon") {
            50
        } else {
            70
        };
        if self.turn >= start && self.turn % 5 == 0 && holds(self, "exp_free_parks") {
            self.exp_give_park(pid);
        }
        if (40..=120).contains(&self.turn) && holds(self, "exp_liang") {
            if let Some(why) = self.exp_park_wait(pid) {
                self.exp_count(pid, why, 1);
            }
        }
        if self.turn >= 75 && holds(self, "exp_free_culture") && self.players[pid].civic.is_some() {
            self.players[pid].civic_progress += 40.0;
        }
        if self.turn == 80 && holds(self, "exp_free_sankore") {
            self.exp_give_wonder(pid, "university_of_sankore");
        }
        if self.turn == 90 && holds(self, "exp_free_forbidden") {
            self.exp_give_wonder(pid, "forbidden_city");
        }
        let third = crate::name!("class_struggle");
        if self.turn == 100
            && holds(self, "exp_free_third")
            && !self.players[pid].civics.contains(&third)
        {
            let first = self.players[pid].civics.insert(third);
            self.players[pid].boosted_civics.remove(&third);
            if self.players[pid].civic.as_deref() == Some(third.as_str()) {
                self.players[pid].civic = None;
                self.players[pid].civic_progress = 0.0;
            }
            self.apply_tree_completion(pid, false, &third, first);
        }
    }

    /// A won war without its army: the three cities nearest to the seat's capital, of the
    /// nearest rival that is not in the test itself and keeps at least three, by the
    /// game's own capture. Never a capital.
    fn exp_take_cities(&mut self, pid: usize) {
        let home = |game: &Self, seat: usize| {
            let held = game.player_city_ids(seat);
            let capital = held.iter().find(|city| game.cities[*city].is_capital);
            capital.or(held.first()).map(|city| game.cities[city].pos)
        };
        let Some(from) = home(self, pid) else {
            return;
        };
        let rival = (self.players.iter())
            .filter(|rival| rival.id != pid && rival.is_major() && rival.alive)
            .filter(|rival| !rival.counters.contains_key("exp_racer"))
            .filter(|rival| self.player_city_ids(rival.id).len() >= 6)
            .filter_map(|rival| Some((self.wdist(from, home(self, rival.id)?), rival.id)))
            .min();
        let Some((_, rival)) = rival else {
            return;
        };
        let mut prey: Vec<(i32, u32)> = (self.player_city_ids(rival).into_iter())
            .filter(|city| !self.cities[city].is_capital)
            .map(|city| (self.wdist(from, self.cities[&city].pos), city))
            .collect();
        prey.sort_unstable();
        for (_, city) in prey.into_iter().take(3) {
            self.capture_city(city, pid);
            if self.do_keep_city(pid, city).is_ok() {
                self.exp_count(pid, "exp_conquest_taken", 1);
            }
        }
    }

    /// A ready army at the capital on turn 66, and its upkeep to turn 110: can the seat
    /// take cities with one, before it asks whether to pay for one?
    fn exp_give_army(&mut self, pid: usize) {
        if self.planning_role != PlanningRole::Off
            || !(66..=110).contains(&self.turn)
            || !self.players[pid].counters.contains_key("exp_army")
        {
            return;
        }
        // Riders and guns by turns, in every city the seat holds; who finds no room there
        // comes on a later turn.
        let mut plots: Vec<Pos> = (self.player_city_ids(pid).iter())
            .map(|city| self.cities[city].pos)
            .collect();
        while self.turn <= 74 && !plots.is_empty() {
            let given = (self.players[pid].counters.get("exp_army_given").copied()).unwrap_or(0);
            if given >= 9 {
                break;
            }
            let kind = if given % 2 == 0 {
                "cuirassier"
            } else {
                "bombard"
            };
            if self.place_new_unit(kind, pid, plots[0]).is_some() {
                self.exp_count(pid, "exp_army_given", 1);
            } else {
                plots.remove(0);
            }
        }
        self.players[pid].gold += 42.0;
    }

    pub(super) fn exp_give_gifts(&mut self, pid: usize) {
        self.exp_give_army(pid);
        for (coin, turn) in [("exp_conquest_soon", 80), ("exp_conquest_late", 105)] {
            if self.turn == turn
                && self.planning_role == PlanningRole::Off
                && self.players[pid].counters.contains_key(coin)
            {
                self.exp_take_cities(pid);
            }
        }
        self.exp_give_late_gifts(pid);
        // Two technologies at once, as Oxford University gives them: a seat learns only
        // one a turn by research, and needs 59 of 77 for the colony on Mars.
        if self.turn == 110
            && self.planning_role == PlanningRole::Off
            && self.players[pid].counters.contains_key("exp_two_techs")
        {
            self.complete_random_nodes(pid, 2, true);
        }
        let bits = self.exp_gift_bits(pid);
        if bits == 0 {
            return;
        }
        for (bit, name) in [
            (9, "exp_hall"),
            (10, "exp_spread"),
            (11, "exp_swaps"),
            (12, "exp_retain"),
            (13, "exp_dupes"),
            (14, "exp_scout"),
            (15, "exp_librule"),
            (24, "exp_lib"),
            (26, "exp_arenas"),
            (27, "exp_points"),
        ] {
            if bits >> bit & 1 == 1 && !self.players[pid].counters.contains_key(name) {
                self.players[pid].counters.insert(name.to_string(), 1);
            }
        }
        let given = |bit: u64| bits >> bit & 1 == 1;
        if given(0) && self.turn >= 40 && !self.players[pid].counters.contains_key(AMENITIES) {
            self.players[pid].counters.insert(AMENITIES.to_string(), 3);
        }
        if given(1)
            && self.players[pid]
                .civics
                .contains(&crate::name!("feudalism"))
            && !self.players[pid].counters.contains_key(BUILDERS)
        {
            let mut placed = 0;
            for city in self.player_city_ids(pid) {
                let pos = self.cities[&city].pos;
                placed += i64::from(self.place_new_unit("builder", pid, pos).is_some());
            }
            self.players[pid]
                .counters
                .insert(BUILDERS.to_string(), placed);
        }
        if given(2) && (12..=66).contains(&self.turn) && self.turn % 6 == 0 {
            self.players[pid].envoys_free += 1;
        }
        if given(3) && (self.turn == 15 || self.turn == 30) {
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += 1;
        }
        if given(4) && self.turn >= 30 && !self.players[pid].counters.contains_key(HOUSING) {
            self.players[pid].counters.insert(HOUSING.to_string(), 3);
        }
        let home = self.player_city_ids(pid).first().copied();
        if given(5) && (2..=6).contains(&self.turn) {
            let sent = self.players[pid].counters.get(SCOUTS).copied().unwrap_or(0);
            if let Some(city) = home.filter(|_| sent == 0) {
                let pos = self.cities[&city].pos;
                for _ in 0..2 {
                    self.place_new_unit("scout", pid, pos);
                }
                self.players[pid].counters.insert(SCOUTS.to_string(), 2);
            }
        }
        if given(6) && (5..=35).contains(&self.turn) && self.players[pid].civic.is_some() {
            self.players[pid].civic_progress += 3.0;
        }
        for (bit, (wonder, turn)) in (16..).zip(WONDERS) {
            if given(bit) && self.turn == turn {
                self.exp_give_wonder(pid, wonder);
            }
        }
        if given(25) && (40..=80).contains(&self.turn) && self.players[pid].research.is_some() {
            self.players[pid].research_progress += 12.0;
        }
        if given(7) && self.turn == 8 && self.players[pid].pantheon.is_none() {
            let price = self.pantheon_faith_cost();
            self.players[pid].faith += price;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The free City Park brings its city two Housing and an Amenity, once.
    #[test]
    fn a_free_city_park_brings_housing_and_an_amenity_once() {
        let mut g = Game::new_with(GameOptions {
            base_ruleset: BaseRuleset::CplPractice,
            barbarians: false,
            ..GameOptions::new(1, 24, 16, 43_252_011, 150, 0)
        });
        let city = g.found_city_for(0, (9, 7), None);
        for pos in g.nbrs((9, 7)) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("plains");
            (tile.hills, tile.feature, tile.resource) = (false, None, None);
        }
        let read = |g: &Game| {
            let city = &g.cities[&city];
            (g.city_housing(city), g.city_local_amenities(city))
        };
        let before = read(&g);
        g.exp_give_park(0);
        g.exp_give_park(0);
        let after = read(&g);
        assert_eq!((after.0 - before.0, after.1 - before.1), (2.0, 1));
        assert_eq!(g.players[0].counters["exp_parks_given"], 1);
    }

    /// Nine soldiers for the seat on the coin, once, and the Gold that keeps them.
    #[test]
    fn a_given_army_stands_at_the_capital_once() {
        let mut g = Game::new_full(1, 24, 16, 774_507, 200, 0, false);
        let settler = (g.player_unit_ids(0).into_iter())
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        g.found_city_for(0, g.units[&settler].pos, None);
        let soldiers = |g: &Game| {
            (g.player_unit_ids(0).iter())
                .filter(|unit| ["cuirassier", "bombard"].contains(&g.units[*unit].kind.as_str()))
                .count()
        };
        g.turn = 66;
        g.exp_give_gifts(0);
        assert_eq!(soldiers(&g), 0);
        (g.players[0].counters).insert("exp_army".to_string(), 1);
        g.exp_give_gifts(0);
        let first = soldiers(&g);
        assert!((4..=9).contains(&first), "{first} found room");
        // The first company marches off, and the rest find room.
        for unit in g.player_unit_ids(0) {
            g.remove_unit(unit);
        }
        g.turn = 67;
        let gold = g.players[0].gold;
        g.exp_give_gifts(0);
        assert_eq!(first + soldiers(&g), 9);
        assert_eq!(g.players[0].gold - gold, 42.0);
        g.turn = 68;
        g.exp_give_gifts(0);
        assert_eq!(first + soldiers(&g), 9);
    }

    /// The seat on the coin takes three cities of its rival on its turn, and no capital.
    #[test]
    fn a_free_conquest_takes_three_cities_and_no_capital() {
        let held = |coin: &str| {
            let mut g = Game::new_full(2, 44, 26, 91_404, 200, 0, false);
            for pid in [0, 1] {
                let settler = (g.player_unit_ids(pid).into_iter())
                    .find(|unit| g.units[unit].kind == "settler")
                    .unwrap();
                g.found_city_for(pid, g.units[&settler].pos, None);
            }
            let mut plots: Vec<Pos> = (g.map.tiles.iter())
                .filter(|(_, tile)| !g.rules.is_water(tile) && g.rules.is_passable(tile))
                .map(|(pos, _)| *pos)
                .collect();
            plots.sort_unstable();
            for plot in plots {
                let free = g.cities.values().all(|city| g.wdist(city.pos, plot) >= 4);
                if free && g.player_city_ids(1).len() < 7 {
                    g.found_city_for(1, plot, None);
                }
            }
            (g.players[0].counters).insert(coin.to_string(), 1);
            g.turn = 80;
            g.exp_give_gifts(0);
            let capital = (g.player_city_ids(1).iter()).any(|city| g.cities[city].is_capital);
            assert!(capital, "the rival keeps its capital");
            [0, 1].map(|pid| g.player_city_ids(pid).len())
        };
        assert_eq!(held("none"), [1, 7]);
        assert_eq!(held("exp_conquest_late"), [1, 7]);
        assert_eq!(held("exp_conquest_soon"), [4, 4]);
    }

    /// What a city makes and what the seat buys reach its ledger, and only where the
    /// table asks for one.
    #[test]
    fn the_ledger_holds_what_was_made_and_bought() {
        let lines = |asked: bool| {
            let mut g = Game::new_full(1, 24, 16, 774_507, 120, 0, false);
            let settler = (g.player_unit_ids(0).into_iter())
                .find(|unit| g.units[unit].kind == "settler")
                .unwrap();
            let city = g.found_city_for(0, g.units[&settler].pos, None);
            vacate_land_combat_purchase_slot(&mut g, 0, city);
            if asked {
                (g.players[0].counters).insert("exp_ledger".to_string(), 1);
            }
            g.players[0].gold = 1_000.0;
            let building = crate::name!("monument");
            g.cities.get_mut(&city).unwrap().queue = vec![Item::Building { building }];
            g.do_buy(0, city, "warrior", "gold").unwrap();
            g.apply(0, &Action::EndTurn).unwrap();
            g.exp_ledger_lines(0)
        };
        assert!(lines(false).is_empty());
        let told = lines(true);
        let paid = |key: &str| (told.iter().find(|(name, _)| name == key)).map(|line| line.1);
        for key in [
            "exp_led:60:made:building:monument",
            "exp_led:60:gold:unit:warrior",
        ] {
            assert!(paid(key).is_some_and(|sum| sum > 0), "{key}: {told:?}");
        }
    }

    /// Two points more reach the family on the coin and no other.
    #[test]
    fn free_points_go_to_the_family_on_the_coin() {
        let makes = |coin: &str| {
            let mut g = Game::new_full(1, 24, 16, 43_252_011, 150, 0, false);
            let city = g.found_city_for(0, (9, 7), None);
            install_test_district(&mut g, city, "campus");
            install_test_district(&mut g, city, "commercial_hub");
            (g.players[0].counters).insert(coin.to_string(), 1);
            let yields = g.city_yields(city);
            (yields.science, yields.gold)
        };
        let plain = makes("none");
        let campus = makes("exp_points_campus");
        let gold = makes("exp_points_gold");
        assert!(campus.0 >= plain.0 + 2.0 && campus.1 == plain.1);
        assert!(gold.1 >= plain.1 + 2.0 && gold.0 == plain.0);
        assert_eq!(makes("exp_points_zone"), plain);
    }

    /// A seat counts its points on the planning copy, and the game pays none.
    #[test]
    fn counted_points_stay_on_the_planning_copy() {
        let makes = |coins: &[&str], planning: bool| {
            let mut g = Game::new_full(1, 24, 16, 43_252_011, 150, 0, false);
            let city = g.found_city_for(0, (9, 7), None);
            install_test_district(&mut g, city, "campus");
            install_test_district(&mut g, city, "commercial_hub");
            for coin in coins {
                (g.players[0].counters).insert(coin.to_string(), 1);
            }
            g.zone_layout_for = planning.then_some(0);
            let yields = g.city_yields(city);
            (yields.science, yields.gold)
        };
        let all = [
            "exp_count_campus",
            "exp_count_campus_more",
            "exp_count_gold",
        ];
        let plain = makes(&[], true);
        assert_eq!(makes(&all, false), plain, "the game pays nothing");
        let (two, four) = (makes(&all[..1], true), makes(&all[..2], true));
        assert!(two.0 >= plain.0 + 2.0 && two.1 == plain.1);
        assert!(four.0 >= two.0 + 2.0);
        assert_eq!(makes(&all[1..2], true), plain, "the second needs the first");
        assert!(makes(&all[2..], true).1 >= plain.1 + 2.0);
    }

    /// By coin, a harvest's Food goes to the city at three citizens with its slot taken.
    #[test]
    fn food_reaches_the_city_at_the_door_of_its_next_district_slot() {
        let given = |coin: bool, pop: i32| {
            let mut g = Game::new_full(1, 24, 16, 43_252_011, 150, 0, false);
            let city = g.found_city_for(0, (9, 7), None);
            install_test_district(&mut g, city, "campus");
            g.cities.get_mut(&city).unwrap().pop = pop;
            g.turn = 42;
            if coin {
                (g.players[0].counters).insert("exp_slot_food".to_string(), 1);
            }
            let before = g.cities[&city].food;
            g.exp_give_late_gifts(0);
            g.cities[&city].food - before
        };
        assert!(given(true, 3) >= 10.0);
        assert_eq!(given(true, 4), 0.0);
        assert_eq!(given(false, 3), 0.0);
    }
}
