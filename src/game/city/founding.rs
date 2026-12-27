//! A city is founded: the City Center and the land it opens with, what its owner's rules give
//! it, and the news of it.
//!
//! The Loyalty forecast stands the same city on a copy of the board, without the news.

use super::*;
use crate::game::outright_conversion::TWICE_OVER;

impl City {
    /// A City Center and one Citizen: nothing built, and no land yet.
    pub(in crate::game) fn new(id: u32, owner: usize, pos: Pos) -> City {
        City {
            id,
            name: String::new(),
            owner,
            pos,
            pop: 1,
            food: 0.0,
            production: 0.0,
            production_progress: Default::default(),
            leftover_production: 0.0,
            strategic_resource_commitments: Default::default(),
            border_culture: 0.0,
            border_tiles_grown: 0,
            hp: 200,
            buildings: Vec::new(),
            products: Vec::new(),
            building_eras: Default::default(),
            pillaged_buildings: Default::default(),
            ruined: Default::default(),
            atheist_pressure: starting_atheist_pressure(),
            districts: Default::default(),
            wonders: Default::default(),
            owned_tiles: Vec::new(),
            queue: Vec::new(),
            original_owner: owner,
            is_capital: false,
            struck: false,
            extra_strikes_used: 0,
            wall_hp: 0,
            encampment_hp: 0,
            encampment_wall_hp: 0,
            encampment_struck: false,
            encampment_extra_strikes_used: 0,
            encampment_last_attacked: 0,
            rebels: None,
            encampment_pillaged: false,
            center_pillaged: false,
            defending_districts: Vec::new(),
            last_attacked: 0,
            pressure: Default::default(),
            loyalty: 100.0,
            free_city_pressure: Default::default(),
            captured_from: None,
            religion_next_seen: None,
            palace: None,
            occupied_from: None,
            occupation_charges: BTreeMap::new(),
            won_in_war: false,
            roster_place: 0,
            held_before: None,
            freed_by: None,
            asks_to_join: false,
            refused_by: Default::default(),
            reactor_age: 0,
            great_person_foreign_route_gold: 0.0,
            keepsakes: Default::default(),
            district_prices: Vec::new(),
            repaid_buildings: BTreeSet::new(),
        }
    }
}

impl Game {
    pub(crate) fn found_city_for(&mut self, pid: usize, pos: Pos, name: Option<String>) -> u32 {
        let (cid, for_the_crown) = self.raise_city(pid, pos, name);
        self.compare_district_families_for_a_new_city(pid);
        if for_the_crown {
            self.grant_strongest(pid, pos, |class| class == "melee");
        }
        cid
    }

    /// Place a city for `pid` at `pos`.
    ///
    /// Public so a mirrored game can be given the empire it is mirroring.
    /// `mirror::rebuild_game` rebuilds the MAP; without the cities, every score
    /// that reads spacing or owned territory is evaluated against an empty world —
    /// which made CIVVIS's settle ranking recommend plots two tiles from the real
    /// capital, illegal at Civilization VI's own `CITY_MIN_RANGE` of 3.
    ///
    /// The city already stands, so nothing that comes with founding one comes
    /// again: a board rebuilt every turn gave Victoria's first city on each
    /// continent a new soldier every turn, and the seat could count on a garrison
    /// that was not there.
    pub fn place_city(&mut self, pid: usize, pos: Pos, name: Option<String>) -> u32 {
        self.raise_city(pid, pos, name).0
    }

    /// A new city of `pid`'s at `pos`, and whether it is Victoria's first on
    /// its continent ([`Game::settle_for_pax_britannica`]).
    fn raise_city(&mut self, pid: usize, pos: Pos, name: Option<String>) -> (u32, bool) {
        let name = name.unwrap_or_else(|| self.next_city_name(pid));
        let is_minor = self.players[pid].is_minor;
        let cid = self.stand_city(pid, pos);
        self.cities.get_mut(&cid).unwrap().name = name.clone();
        let opening = self.cities[&cid].owned_tiles.clone();
        self.take_sites_inside(cid, &opening);
        if self.cities[&cid].is_capital {
            if let Some(continent) = self.map.tiles[&pos].continent {
                self.players[pid]
                    .counters
                    .insert(format!("discovered_continent:{continent}"), 1);
                self.first_historic_moment(pid, &format!("continent:{continent}"), None, None);
            }
            self.phoenicia_knows_writing(pid);
        }
        self.reveal(pid, pos, 3);
        self.note(pid, "Cities", format!("founded {name}"), Some(pos));
        if !is_minor {
            self.note_city_founding_moments(pid, pos);
        }
        (cid, !is_minor && self.settle_for_pax_britannica(pid, pos))
    }

    pub(in crate::game) fn next_city_name(&self, pid: usize) -> String {
        let civ = &self.players[pid].civ;
        let founded = self
            .cities
            .values()
            .filter(|city| city.original_owner == pid)
            .count();
        let names = city_names(civ);
        // Past the last of them a town is named for an older one, as in New York.
        let again = founded.checked_sub(names.len()).and_then(|past| {
            let mut old = names.iter().filter(|name| !name.starts_with("New"));
            old.nth(past)
        });
        match (names.get(founded), again) {
            (Some(name), _) => name.to_string(),
            (None, Some(name)) => format!("New {name}"),
            (None, None) => format!("{civ} {}", founded + 1),
        }
    }

    /// The place the next city of `pid`'s takes in the list of them, taken now. In 330 logged
    /// games it was the place left empty last (160 of 162), or else the next one (2,544 of 2,544).
    fn next_city_place(&mut self, pid: usize) -> u16 {
        let held = self.cities.with_ids_for_owner(pid, <[u32]>::len);
        let empty = &mut self.players[pid].empty_roster_places;
        empty.pop().unwrap_or(held as u16)
    }

    /// City `cid` leaves its place in its owner's list and takes one in `owner`'s. Call it before
    /// the city is theirs.
    pub(in crate::game) fn move_to_the_list_of(&mut self, cid: u32, owner: usize) {
        let place = self.next_city_place(owner);
        let city = self.cities.get_mut(&cid).unwrap();
        let left = std::mem::replace(&mut city.roster_place, place);
        let old = city.owner;
        self.players[old].empty_roster_places.push(left);
    }

    /// The city `pid` has at `pos` once it is founded, and the land it opens with. It has no
    /// name, and nobody hears of it.
    pub(in crate::game) fn stand_city(&mut self, pid: usize, pos: Pos) -> u32 {
        let is_major = !self.players[pid].is_minor;
        let cid = self.next_id;
        self.next_id += 1;
        let mut city = City::new(cid, pid, pos);
        city.roster_place = self.next_city_place(pid);
        city.is_capital = is_major
            && !self
                .cities
                .values()
                .any(|other| other.original_owner == pid && other.is_capital);
        city.palace = self.palace_passes_by_a_new_city(pid).then_some(false);
        city.pop = self.start_population(&city);
        // It receives any Urban Defenses already unlocked.
        city.wall_hp = self.city_max_wall_hp(&city);
        if is_major
            && self.dedication_active(pid, "hic_sunt_dracones")
            && self.on_foreign_continent(pid, pos)
        {
            // `COMMEMORATION_EXPLORATION_GA_NEW_CITY_POPULATION` 3, on top of its own: both
            // logged cities founded this way opened with 4.
            city.pop += 3;
        }
        let colonists_faith = self.faith_of_new_cities(pid).map(str::to_string);
        if is_major && self.founds_with_a_monument(pid) {
            city.buildings.push(crate::name!("monument"));
            city.building_eras
                .insert(crate::name!("monument"), self.world_era);
        }
        Self::prepare_city_center(self.map.tiles.get_mut(&pos).unwrap());
        city.owned_tiles = self.claim_opening_land(cid, pid, pos);
        self.city_by_pos.insert(&self.map.tiles, pos, cid);
        self.cities.insert(cid, city);
        if let Some(religion) = colonists_faith {
            self.outweigh_other_faiths(cid, &religion, TWICE_OVER);
        }
        self.claim_opening_tiles(cid);
        self.put_up_start_buildings(cid, crate::name!("city_center"));
        cid
    }

    /// Religious Colonization: the religion a new city of `pid`'s starts with, the
    /// one more than half its cities follow, whoever founded it.
    pub(in crate::game) fn faith_of_new_cities(&self, pid: usize) -> Option<&str> {
        self.majority_religion_of(pid).filter(|religion| {
            self.religion_belief_effect(religion, crate::name!("new_city_religion")) > 0.0
        })
    }

    /// The new city `cid` of `pid`'s takes its center, and of the six tiles around it those
    /// nobody has and those its owner's other cities have without a district or Wonder there
    /// (library `2df250`). What it goes without is made up by [`Game::claim_opening_tiles`].
    ///
    /// A city-state takes all six too. `CivilizationLevels.StartingTilesForCity` is 5 for it,
    /// but the game goes round the whole ring before it looks at the number, which only says
    /// how many tiles have to be made up.
    fn claim_opening_land(&mut self, cid: u32, pid: usize, center: Pos) -> Vec<Pos> {
        let before = self.map.tiles[&center].owner_city;
        if let Some(before) = before.filter(|city| self.cities.contains_key(city)) {
            self.lose_tile(before, center);
        }
        let mut land = vec![center];
        land.extend(self.nbrs(center));
        for &position in &land[1..] {
            let tile = self.map.get(position);
            let taken = tile.filter(|tile| self.a_new_city_takes(pid, tile));
            if let Some(sibling) = taken.and_then(|tile| tile.owner_city) {
                self.lose_tile(sibling, position);
                let tile = self.map.tiles.get_mut(&position).unwrap();
                tile.change_hands(None);
            }
        }
        land.retain(|position| {
            let Some(tile) = self.map.tiles.get_mut(position) else {
                return false;
            };
            let free = *position == center || tile.owner_city.is_none();
            if free {
                tile.change_hands(Some(cid));
            }
            free
        });
        land
    }

    /// Whether a new city of `pid`'s takes `tile` if it is one of the six around it: nobody has
    /// it, or another city of the same owner has it without a district or Wonder there.
    pub(in crate::game) fn a_new_city_takes(&self, pid: usize, tile: &Tile) -> bool {
        let Some(holder) = tile.owner_city else {
            return true;
        };
        let built_on =
            tile.district.is_some() || tile.wonder.is_some() || tile.is_a_building_site();
        !built_on && (self.cities.get(&holder)).is_some_and(|city| city.owner == pid)
    }

    /// Whether a new city of `pid`'s at `site` may open with a tile past the six around it that
    /// `counts`. It takes one for each it has to make up ([`Game::claim_opening_tiles`]), and
    /// each lies beside land it has by then. For a forecast that does not stand the city.
    pub(in crate::game) fn may_open_with(
        &self,
        pid: usize,
        site: Pos,
        counts: impl Fn(&Tile) -> bool,
    ) -> bool {
        let ring = self.nbrs(site).into_iter().filter(|&at| {
            let tile = self.map.get(at);
            tile.is_some_and(|tile| self.a_new_city_takes(pid, tile))
        });
        let made_up = self.opening_tiles(pid).saturating_sub(ring.count());
        if made_up == 0 {
            return false;
        }
        // Borders stop five tiles out.
        let reach = self.wdisk(site, (1 + made_up as i32).min(5));
        reach.into_iter().any(|at| {
            let tile = self.map.get(at).filter(|tile| tile.owner_city.is_none());
            tile.is_some_and(&counts) && self.wdist(at, site) > 1
        })
    }

    /// The City Center replaces improvements and clears removable features
    /// (GameplayDB.Features.Removable). Floodplains, fissures, volcanic soil,
    /// hills and resources stay. Site forecasts use the same rule on a copy.
    pub(crate) fn prepare_city_center(tile: &mut Tile) {
        if matches!(tile.feature.as_deref(), Some("forest" | "jungle" | "marsh")) {
            tile.feature = None;
        }
        tile.improvement = None;
        tile.improvement_owner = None;
    }

    pub(in crate::game) fn note_city_founding_moments(&mut self, pid: usize, pos: Pos) {
        let Some(tile) = self.map.get(pos) else {
            return;
        };
        let terrain = tile.terrain;
        if terrain.starts_with("desert") {
            self.add_historic_moment(pid, "MOMENT_CITY_BUILT_ON_DESERT");
        } else if terrain.starts_with("snow") {
            self.add_historic_moment(pid, "MOMENT_CITY_BUILT_ON_SNOW");
        } else if terrain.starts_with("tundra") {
            self.add_historic_moment(pid, "MOMENT_CITY_BUILT_ON_TUNDRA");
        }
        let (floodable_river, volcano, natural_wonders) = {
            // The ball itself rather than a filter over the world: on a
            // 57,762-tile globe that filter ran a path search per tile, about
            // ten seconds for every city founded.
            let nearby: Vec<&crate::world::Tile> = self
                .map
                .disk(pos, 2)
                .into_iter()
                .filter_map(|near| self.map.tiles.get(&near))
                .collect();
            (
                nearby.iter().any(|near| {
                    near.has_river()
                        && matches!(
                            near.feature.as_deref(),
                            Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
                        )
                }),
                nearby.iter().any(|near| self.rules.is_volcano(near)),
                nearby
                    .iter()
                    .filter(|near| self.tile_is_natural_wonder(near))
                    .filter_map(|near| near.feature)
                    .collect::<BTreeSet<Name>>(),
            )
        };
        // The logged games pay these for the first city beside such a river,
        // such a volcano and each Natural Wonder, and for none after it.
        if floodable_river {
            let first = "MOMENT_CITY_BUILT_NEAR_FLOODABLE_RIVER";
            self.first_historic_moment(pid, "city_near_floodable_river", Some(first), None);
        }
        if volcano {
            let first = "MOMENT_CITY_BUILT_NEAR_VOLCANO";
            self.first_historic_moment(pid, "city_near_volcano", Some(first), None);
        }
        for wonder in natural_wonders {
            let first = "MOMENT_CITY_BUILT_NEAR_NATURAL_WONDER";
            self.first_historic_moment(pid, &format!("city_near:{wonder}"), Some(first), None);
        }
        if self.cities.values().any(|other| {
            other.owner != pid
                && self.players[other.owner].is_major()
                && self.wdist(other.pos, pos) <= 5
        }) {
            self.add_historic_moment(pid, "MOMENT_CITY_BUILT_NEAR_OTHER_CIV_CITY");
        }
        // `60f0c8`: none of the player's other cities is on this continent.
        let continent_of = |at: Pos| self.map.tiles[&at].continent;
        let cities = self.player_city_ids(pid);
        let elsewhere = (cities.iter())
            .map(|cid| self.cities[cid].pos)
            .filter(|&other| other != pos)
            .all(|other| continent_of(other) != continent_of(pos));
        if cities.len() > 1 && elsewhere {
            self.add_historic_moment(pid, "MOMENT_CITY_BUILT_NEW_CONTINENT");
        }
        let city_count = cities.len();
        let largest_other = self
            .players
            .iter()
            .filter(|player| player.id != pid && player.alive && player.is_major())
            .map(|player| self.player_city_ids(player.id).len())
            .max()
            .unwrap_or(0);
        if city_count >= largest_other.saturating_add(3) {
            self.first_historic_moment(
                pid,
                "largest_civilization_by_three_cities",
                Some("MOMENT_CITY_BUILT_BECAME_LARGEST_CIV_BY_MARGIN"),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests;
