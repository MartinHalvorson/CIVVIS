//! Monopolies and Corporations: resources an empire controls, the
//! industries and corporations built on them, products, and monopolies.
//!
//! Counting resources: connected and controlled, including through
//! suzerained city-states, and the world's totals. Industries and
//! corporations: a city's economic improvement and the effects of its
//! resource industry, founding a corporation by retiring a Great Merchant
//! (`can_found_corporation`, `do_found_corporation`), and its owner.
//! Products: capacity, the slot a product sits in, moving one
//! (`do_move_product`) and the yields it gives a city. Monopolies: the
//! bonuses a controlling share earns (`monopoly_bonuses`,
//! `monopoly_bonuses_with`, the context they read) and the first-monopoly
//! historic moments.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

use super::*;

const CONNECTED_RES_SETS: usize = 32;
const CONNECTED_RES_WAYS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ConnectedResKey {
    rules_ptr: usize,
    owner: usize,
    tiles_state_id: u64,
    owned_stamp: u64,
}

impl ConnectedResKey {
    #[inline]
    fn hash_tag(self) -> (usize, u64) {
        let mut h = (self.rules_ptr as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h ^= (self.owner as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= self.tiles_state_id.wrapping_mul(0x94d0_49bb_1331_11eb);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= self.owned_stamp;
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
        let set = (h as usize) & (CONNECTED_RES_SETS - 1);
        let tag = if h == 0 { 1 } else { h };
        (set, tag)
    }
}

struct ConnectedResEntry {
    key: ConnectedResKey,
    _rules_guard: Weak<Rules>,
    counts: Vec<(Name, i32)>,
}

struct ConnectedResSet {
    tags: [u64; CONNECTED_RES_WAYS],
    entries: [Option<ConnectedResEntry>; CONNECTED_RES_WAYS],
    next_way: u8,
}

impl Default for ConnectedResSet {
    fn default() -> Self {
        Self {
            tags: [0; CONNECTED_RES_WAYS],
            entries: std::array::from_fn(|_| None),
            next_way: 0,
        }
    }
}

thread_local! {
    static CONNECTED_RES_CACHE: RefCell<Box<[ConnectedResSet; CONNECTED_RES_SETS]>> =
        RefCell::new(Box::new(std::array::from_fn(|_| ConnectedResSet::default())));
}

#[inline]
fn monopoly_cache_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_MONOPOLY_CACHE_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

impl Game {
    fn corporation_owner(&self, resource: &str) -> Option<usize> {
        self.cities.values().find_map(|city| {
            city.owned_tiles.iter().find_map(|position| {
                let tile = &self.map.tiles[position];
                (tile.improvement.as_deref() == Some("corporation")
                    && tile.resource.as_deref() == Some(resource))
                .then_some(city.owner)
            })
        })
    }

    pub fn can_found_corporation(&self, pid: usize, pos: Pos) -> bool {
        if !self.game_mode("monopolies") {
            return false;
        }
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let Some(city_id) = tile.owner_city else {
            return false;
        };
        let Some(resource) = tile.resource.as_deref() else {
            return false;
        };
        if self.cities[&city_id].owner != pid
            || tile.improvement.as_deref() != Some("industry")
            || tile.pillaged
            || !self.players[pid].techs.contains(&crate::name!("economics"))
            || self.controlled_resource_count(pid, resource) < 3
            || !self.great_person_class_offered_now(pid, "merchant")
            || self.current_great_person("merchant").is_none_or(|_| {
                self.players[pid]
                    .gpp
                    .get("merchant")
                    .copied()
                    .unwrap_or(0.0)
                    + f64::EPSILON
                    < self.gp_cost(pid, "merchant")
            })
        {
            return false;
        }
        self.corporation_owner(resource).is_none_or(|owner| {
            owner != pid
                && self.controlled_resource_count(pid, resource)
                    > self.controlled_resource_count(owner, resource)
        })
    }

    fn retire_merchant_for_corporation(&mut self, pid: usize) -> Result<(), String> {
        if !self.great_person_class_offered_now(pid, "merchant") {
            return Err("Great Merchant class is not currently offered by the live game".into());
        }
        let (id, era) = self
            .current_great_person("merchant")
            .map(|(id, spec)| (id.to_string(), spec.era))
            .ok_or_else(|| "no Great Merchant is currently available".to_string())?;
        let cost = self.gp_cost(pid, "merchant");
        let points = self.players[pid]
            .gpp
            .get("merchant")
            .copied()
            .unwrap_or(0.0);
        if points + f64::EPSILON < cost {
            return Err("not enough Great Merchant points".into());
        }
        self.players[pid]
            .gpp
            .insert("merchant".to_string(), (points - cost).max(0.0));
        self.retire_great_person(id.clone(), "merchant");
        self.players[pid].great_people.push(id);
        *self.players[pid]
            .gp_claimed
            .entry("merchant".to_string())
            .or_insert(0) += 1;
        self.add_historic_moment(
            pid,
            if era < self.world_era {
                "MOMENT_GREAT_PERSON_CREATED_PAST_ERA"
            } else {
                "MOMENT_GREAT_PERSON_CREATED_GAME_ERA"
            },
        );
        self.dedication_trigger(pid, "great_person", 1);
        bump(&mut self.players[pid], "great_people");
        self.apply_great_person_district_effects(pid);
        self.refresh_great_person_offers();
        Ok(())
    }

    pub(super) fn do_found_corporation(&mut self, pid: usize, pos: Pos) -> Result<(), String> {
        if !self.can_found_corporation(pid, pos) {
            return Err("cannot found a Corporation here".into());
        }
        let resource = self.map.tiles[&pos].resource.unwrap();
        self.retire_merchant_for_corporation(pid)?;
        if let Some(previous) = self.corporation_owner(&resource) {
            if previous != pid {
                let existing = self
                    .map
                    .tiles
                    .iter()
                    .find(|(_, tile)| {
                        tile.improvement.as_deref() == Some("corporation")
                            && tile.resource.as_deref() == Some(resource.as_str())
                    })
                    .map(|(position, _)| *position);
                if let Some(position) = existing {
                    self.map.tiles.get_mut(&position).unwrap().improvement =
                        Some(crate::name!("industry"));
                }
            }
        }
        self.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("corporation"));
        self.map.tiles.get_mut(&pos).unwrap().pillaged = false;
        bump(&mut self.players[pid], "corporations");
        self.first_historic_moment(
            pid,
            "first_corporation",
            Some("MOMENT_FIRST_CORPORATION"),
            Some("MOMENT_FIRST_CORPORATION_IN_WORLD"),
        );
        Ok(())
    }

    pub(super) fn do_move_product(
        &mut self,
        pid: usize,
        from: u32,
        to: u32,
        product: &str,
    ) -> Result<(), String> {
        if from == to {
            return Err("Product is already in that city".into());
        }
        let source = self
            .cities
            .get(&from)
            .filter(|city| city.owner == pid)
            .ok_or_else(|| "not your source city".to_string())?;
        let index = source
            .products
            .iter()
            .position(|candidate| candidate == product)
            .ok_or_else(|| "source city does not house that Product".to_string())?;
        let target = self
            .cities
            .get(&to)
            .filter(|city| city.owner == pid)
            .ok_or_else(|| "not your target city".to_string())?;
        if target.products.len() >= self.product_capacity(target) {
            return Err("target city has no open Product slot".into());
        }
        self.cities.get_mut(&from).unwrap().products.remove(index);
        self.cities
            .get_mut(&to)
            .unwrap()
            .products
            .push(product.to_string());
        Ok(())
    }

    /// Connected native copies before temporary deal imports and exports.
    pub fn connected_resource_count(&self, pid: usize, res: &str) -> i32 {
        let out = crate::logged(|| self.connected_resource_count_inner(pid, res));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} connected_resource_count {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid), crate::Show::show(&res)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn connected_resource_count_inner(&self, pid: usize, res: &str) -> i32 {
        if !self.resource_visible_to(pid, res) {
            return 0;
        }
        self.connected_resource_count_unchecked(pid, res)
    }

    pub(super) fn connected_resource_count_unchecked(&self, pid: usize, res: &str) -> i32 {
        let Some((&resource, _)) = self.rules.resources.get_key_value(res) else {
            return 0;
        };
        self.connected_resource_count_for_name(pid, resource)
    }

    fn connected_resource_count_for_name_uncached(&self, pid: usize, resource: Name) -> i32 {
        if pid < 63 && (self.cities.owners_mask() & (1u64 << pid)) == 0 {
            return 0;
        }
        let map_tiles = self.map.tiles.values().as_slice();
        self.cities.with_ids_for_owner(pid, |cids| {
            let mut count = 0i32;
            for &cid in cids {
                let city = &self.cities[&cid];
                for &position in &city.owned_tiles {
                    let tile = match self.map.tiles.index_of(position) {
                        Some(index) => &map_tiles[index],
                        None => &self.map.tiles[&position],
                    };
                    if tile.resource == Some(resource)
                        && !tile.pillaged
                        && (position == city.pos
                            || tile.improvement.is_some_and(|improvement| {
                                self.improvement_connects_resource(improvement, resource)
                            }))
                    {
                        count += 1;
                    }
                }
            }
            count
        })
    }

    fn connected_resource_counts_for_owner_uncached(&self, pid: usize) -> Vec<(Name, i32)> {
        let map_tiles = self.map.tiles.values().as_slice();
        self.cities.with_ids_for_owner(pid, |cids| {
            let mut counts: Vec<(Name, i32)> = Vec::new();
            for &cid in cids {
                let city = &self.cities[&cid];
                for &position in &city.owned_tiles {
                    let tile = match self.map.tiles.index_of(position) {
                        Some(index) => &map_tiles[index],
                        None => &self.map.tiles[&position],
                    };
                    let Some(resource) = tile.resource else {
                        continue;
                    };
                    if tile.pillaged {
                        continue;
                    }
                    if self.tile_connects_resource(tile, resource, position == city.pos) {
                        if let Some(slot) = counts.iter_mut().find(|(r, _)| *r == resource) {
                            slot.1 += 1;
                        } else {
                            counts.push((resource, 1));
                        }
                    }
                }
            }
            counts
        })
    }

    #[inline]
    fn connected_resource_count_for_name(&self, pid: usize, resource: Name) -> i32 {
        if pid < 63 && (self.cities.owners_mask() & (1u64 << pid)) == 0 {
            return 0;
        }
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0 {
            return self.connected_resource_count_for_name_uncached(pid, resource);
        }
        let owned_stamp = self.cities.with_vision_stamps(|stamps| stamps.owned(pid));
        let key = ConnectedResKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            owner: pid,
            tiles_state_id,
            owned_stamp,
        };
        let (set_idx, tag) = key.hash_tag();
        let hit = CONNECTED_RES_CACHE.with(|cache| {
            let cache = cache.borrow();
            let set = &cache[set_idx];
            for way in 0..CONNECTED_RES_WAYS {
                if set.tags[way] != tag {
                    continue;
                }
                if let Some(entry) = set.entries[way].as_ref() {
                    if entry.key == key && entry._rules_guard.strong_count() > 0 {
                        let val = entry
                            .counts
                            .iter()
                            .find_map(|&(r, c)| (r == resource).then_some(c))
                            .unwrap_or(0);
                        return Some(val);
                    }
                }
            }
            None
        });
        if let Some(cached) = hit {
            if monopoly_cache_audit_enabled() {
                let fresh = self.connected_resource_count_for_name_uncached(pid, resource);
                assert_eq!(
                    cached, fresh,
                    "CONNECTED_RES_CACHE mismatch for pid={pid} resource={resource}"
                );
            }
            return cached;
        }
        let counts = self.connected_resource_counts_for_owner_uncached(pid);
        let val = counts
            .iter()
            .find_map(|&(r, c)| (r == resource).then_some(c))
            .unwrap_or(0);
        let guard = Arc::downgrade(&self.rules);
        CONNECTED_RES_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let set = &mut cache[set_idx];
            let way = set.next_way as usize;
            set.next_way = ((way + 1) & (CONNECTED_RES_WAYS - 1)) as u8;
            set.tags[way] = tag;
            set.entries[way] = Some(ConnectedResEntry {
                key,
                _rules_guard: guard,
                counts,
            });
        });
        val
    }

    /// Improved map copies controlled for the Monopolies & Corporations mode.
    /// Unlike ordinary resource access this includes suzerain city-states, but
    /// deliberately excludes diplomatic imports and synthetic luxury grants.
    pub fn controlled_resource_count(&self, pid: usize, res: &str) -> i32 {
        let out = crate::logged(|| self.controlled_resource_count_inner(pid, res));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} controlled_resource_count {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid), crate::Show::show(&res)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn controlled_resource_count_inner(&self, pid: usize, res: &str) -> i32 {
        let Some((&resource, spec)) = self.rules.resources.get_key_value(res) else {
            return 0;
        };
        if !self.unlocked(pid, &spec.tech, &spec.civic) {
            return 0;
        }
        let mut total = self.connected_resource_count_for_name(pid, resource);
        let Some(player) = self.players.get(pid) else {
            return total;
        };
        if player.is_minor
            || !player.alive
            || (player.envoys.iter().all(|&(_, count)| count < 3)
                && player.governor_roster.is_empty())
        {
            return total;
        }
        for minor in &self.players {
            if minor.is_city_state() && self.suzerain_of(minor.id) == Some(pid) {
                total += self.connected_resource_count_for_name(minor.id, resource);
            }
        }
        total
    }

    /// How many copies of every resource the world holds, in one pass.
    fn world_resource_counts(&self) -> crate::fast_map::FastMap<Name, i32> {
        let mut counts = crate::fast_map::FastMap::default();
        for tile in self.map.tiles.values() {
            if tile.submerged {
                continue;
            }
            if let Some(resource) = tile.resource {
                *counts.entry(resource).or_default() += 1;
            }
        }
        counts
    }

    pub(super) fn city_economic_improvement(&self, city: &City) -> Option<(Name, bool)> {
        if !self.game_mode("monopolies") {
            return None;
        }
        let industry = crate::name!("industry");
        let corporation = crate::name!("corporation");
        let tiles_slice = self.map.tiles.values().as_slice();
        city.owned_tiles.iter().find_map(|&position| {
            let tile = match self.map.tiles.index_of(position) {
                Some(index) => &tiles_slice[index],
                None => &self.map.tiles[&position],
            };
            let imp = tile.improvement?;
            let is_corp = if imp == industry {
                false
            } else if imp == corporation {
                true
            } else {
                return None;
            };
            tile.resource.map(|resource| (resource, is_corp))
        })
    }

    pub(super) fn city_active_economic_improvement(&self, city: &City) -> Option<(Name, bool)> {
        if !self.game_mode("monopolies") {
            return None;
        }
        let industry = crate::name!("industry");
        let corporation = crate::name!("corporation");
        let tiles_slice = self.map.tiles.values().as_slice();
        let mut found: Option<(Name, bool)> = None;
        let mut any_unpillaged = false;
        for &position in &city.owned_tiles {
            let tile = match self.map.tiles.index_of(position) {
                Some(index) => &tiles_slice[index],
                None => &self.map.tiles[&position],
            };
            let Some(imp) = tile.improvement else {
                continue;
            };
            let is_corp = if imp == industry {
                false
            } else if imp == corporation {
                true
            } else {
                continue;
            };
            if !tile.pillaged {
                any_unpillaged = true;
            }
            if found.is_none() {
                if let Some(resource) = tile.resource {
                    found = Some((resource, is_corp));
                }
            }
            if found.is_some() && any_unpillaged {
                return found;
            }
        }
        None
    }

    /// An inactive Product stays in the city and can still move. The active
    /// prefix alone earns yields, resource modifiers and Tourism. With no
    /// Products, none of those queries needs to walk the host buildings.
    pub(super) fn housed_products<'a>(&self, city: &'a City) -> &'a [String] {
        if city.products.is_empty() {
            return &[];
        }
        &city.products[..city.products.len().min(self.product_capacity(city))]
    }

    /// Complete city effect of Industries, Corporations and housed Products.
    /// The improvement is one Industry bundle (two for a Corporation); each
    /// active Product contributes its own shipped Product modifier bundle.
    pub(super) fn city_resource_industry_effects(&self, city: &City) -> ResourceIndustryEffects {
        let mut effects = ResourceIndustryEffects::default();
        for product in self.housed_products(city) {
            if let Some(resource) = self.rules.resources.get(product) {
                effects.add_scaled(resource.product_effects, 1.0);
            }
        }
        if let Some((resource, corporation)) = self.city_active_economic_improvement(city) {
            if let Some(resource) = self.rules.resources.get_interned(resource) {
                effects.add_scaled(
                    resource.industry_effects,
                    if corporation { 2.0 } else { 1.0 },
                );
            }
        }
        effects
    }

    pub(super) fn city_product_yields(&self, city: &City) -> Yields {
        let mut yields = Yields::default();
        for product in self.housed_products(city) {
            if let Some(resource) = self.rules.resources.get(product) {
                yields.add(resource.product_yields);
            }
        }
        yields
    }

    pub(super) fn empire_has_economic_improvement(&self, pid: usize, resource: &str) -> bool {
        self.cities.values().any(|city| {
            city.owner == pid
                && self
                    .city_economic_improvement(city)
                    .is_some_and(|(candidate, _)| candidate == resource)
        })
    }

    pub fn product_capacity(&self, city: &City) -> usize {
        // Stock Exchanges and Seaports exist in every game. Only the
        // Monopolies and Corporations mode gives them Product slots.
        if !self.game_mode("monopolies") {
            return 0;
        }
        city.buildings
            .iter()
            .filter(|building| !city.pillaged_buildings.contains(*building))
            .filter_map(|building| {
                let slots = self.rules.buildings[building]
                    .effects
                    .get("product_slots")?;
                self.building_district_is_active(city, building)
                    .then_some(slots.max(0.0) as usize)
            })
            .sum()
    }

    pub(super) fn world_product_count(&self, resource: &str) -> usize {
        self.cities
            .values()
            .flat_map(|city| city.products.iter())
            .filter(|product| product.as_str() == resource)
            .count()
    }

    pub(super) fn product_slot_city(&self, pid: usize, preferred: u32) -> Option<u32> {
        self.cities
            .get(&preferred)
            .filter(|city| city.owner == pid && city.products.len() < self.product_capacity(city))
            .map(|city| city.id)
            .or_else(|| {
                self.cities
                    .values()
                    .filter(|city| {
                        city.owner == pid && city.products.len() < self.product_capacity(city)
                    })
                    .map(|city| city.id)
                    .min()
            })
    }

    /// Per-turn Gold and outgoing Tourism modifier from live luxury
    /// Monopolies. The percentage follows Civ VI's 1% per controlled copy and
    /// foreign non-controller, or 3% after establishing an Industry/Corporation.
    pub fn monopoly_bonuses(&self, pid: usize) -> (f64, f64) {
        // The host loads the bonus rules only with GAMEMODE_MONOPOLIES.
        // Ordinary luxury connections still feed Amenities and trade.
        if !self.game_mode("monopolies") {
            return (0.0, 0.0);
        }
        // A standalone query must remain a faithful snapshot even for
        // callers that assemble a test/scenario board by editing fields
        // directly. The retained form is populated by the action boundary;
        // without one, build a one-shot context and do not retain it.
        let cached = self
            .query_memo
            .monopoly_context
            .borrow()
            .as_ref()
            .filter(|context| {
                context.connected.len() == self.players.len()
                    && context.minors.len() == self.players.len()
            })
            .cloned();
        let context = cached.unwrap_or_else(|| Arc::new(self.build_monopoly_context()));
        self.monopoly_bonuses_with(&context, pid)
    }

    /// The three world-wide derivations a monopoly answer reads.
    ///
    /// None of them depends on which player is asking, and together they are
    /// nearly all of the cost: the world census walks every tile on the map,
    /// and the connected census walks every owned tile of every city in the
    /// game. Separating them lets a caller that asks about several players
    /// pay once — `note_first_monopoly_moments` asks about every seat after
    /// most actions, which made that scan quadratic in the number of seats.
    pub(super) fn monopoly_context(&self) -> Arc<MonopolyContext> {
        if let Some(context) =
            self.query_memo
                .monopoly_context
                .borrow()
                .as_ref()
                .filter(|context| {
                    context.connected.len() == self.players.len()
                        && context.minors.len() == self.players.len()
                })
        {
            return context.clone();
        }
        let last = self.query_memo.monopoly_last.borrow_mut().take();
        let context = self.build_monopoly_context_keeping(last);
        *self.query_memo.monopoly_last.borrow_mut() = Some(context.clone());
        *self.query_memo.monopoly_context.borrow_mut() = Some(context.clone());
        context
    }

    pub(super) fn build_monopoly_context(&self) -> MonopolyContext {
        let minors = self.monopoly_minors();
        let read = self.monopoly_inputs();
        let connected = self.monopoly_connected_holdings();
        let world_counts = self.monopoly_world_counts(&connected);
        let held = self.monopoly_held(&world_counts, &minors, &connected);
        MonopolyContext {
            world_counts,
            minors,
            connected,
            held,
            read,
        }
    }

    /// `build_monopoly_context`, keeping from `last` each walk whose inputs
    /// are as they were when it was made. The suzerain lists are always
    /// asked again: envoys live on players, which neither stamp covers, and
    /// `suzerain_of` answers them from its own memo.
    fn build_monopoly_context_keeping(
        &self,
        last: Option<Arc<MonopolyContext>>,
    ) -> Arc<MonopolyContext> {
        let Some(last) = last.filter(|last| {
            last.connected.len() == self.players.len() && last.minors.len() == self.players.len()
        }) else {
            return Arc::new(self.build_monopoly_context());
        };
        let minors = self.monopoly_minors();
        let read = self.monopoly_inputs();
        let same_tiles = last.read.tiles == read.tiles;
        if same_tiles && last.read.cities == read.cities {
            if last.minors == minors {
                return last;
            }
            let held = self.monopoly_held(&last.world_counts, &minors, &last.connected);
            return Arc::new(MonopolyContext {
                world_counts: last.world_counts.clone(),
                minors,
                connected: last.connected.clone(),
                held,
                read,
            });
        }
        let connected = self.monopoly_connected_holdings();
        // The world census is skipped while nobody holds a connected copy,
        // so an empty `world_counts` is only a count when someone did.
        let counted = last.connected.iter().any(|counts| !counts.is_empty());
        let world_counts = if same_tiles && counted {
            if connected.iter().all(|counts| counts.is_empty()) {
                crate::fast_map::FastMap::default()
            } else {
                last.world_counts.clone()
            }
        } else {
            self.monopoly_world_counts(&connected)
        };
        let held = self.monopoly_held(&world_counts, &minors, &connected);
        Arc::new(MonopolyContext {
            world_counts,
            minors,
            connected,
            held,
            read,
        })
    }

    fn monopoly_inputs(&self) -> MonopolyInputs {
        MonopolyInputs {
            tiles: (self.map.tiles.epoch(), self.map.tiles.write_chain()),
            cities: self.cities.generation(),
        }
    }

    fn monopoly_minors(&self) -> Vec<Vec<usize>> {
        let mut minors: Vec<Vec<usize>> = vec![Vec::new(); self.players.len()];
        // The suzerain memo is guard-scoped, while this context is retained
        // across calls. Open one scope for the complete build so every
        // city-state patron is resolved once even on a cache miss.
        let _memo = self.query_memo();
        for minor in self.players.iter().filter(|player| player.is_city_state()) {
            if let Some(patron) = self.suzerain_of(minor.id) {
                if let Some(clients) = minors.get_mut(patron) {
                    clients.push(minor.id);
                }
            }
        }
        minors
    }

    fn monopoly_connected_holdings(&self) -> Vec<crate::fast_map::FastMap<Name, i32>> {
        // Walk each city's connected holdings once and count them for its owner.
        let mut connected = vec![crate::fast_map::FastMap::default(); self.players.len()];
        let tiles_slice = self.map.tiles.values().as_slice();
        for city in self.cities.values() {
            let Some(counts) = connected.get_mut(city.owner) else {
                continue;
            };
            for &position in &city.owned_tiles {
                let tile = match self.map.tiles.index_of(position) {
                    Some(index) => &tiles_slice[index],
                    None => &self.map.tiles[&position],
                };
                let Some(resource) = tile.resource else {
                    continue;
                };
                if self.tile_connects_resource(tile, resource, position == city.pos) {
                    *counts.entry(resource).or_insert(0) += 1;
                }
            }
        }
        connected
    }

    fn monopoly_world_counts(
        &self,
        connected: &[crate::fast_map::FastMap<Name, i32>],
    ) -> crate::fast_map::FastMap<Name, i32> {
        // The world total cannot qualify a player before anyone has a connected resource.
        if connected.iter().all(|counts| counts.is_empty()) {
            crate::fast_map::FastMap::default()
        } else {
            self.world_resource_counts()
        }
    }

    fn monopoly_connected_copies(context: &MonopolyContext, player: usize, resource: Name) -> i32 {
        Self::connected_copies_in(&context.minors, &context.connected, player, resource)
    }

    fn connected_copies_in(
        minors: &[Vec<usize>],
        connected: &[crate::fast_map::FastMap<Name, i32>],
        player: usize,
        resource: Name,
    ) -> i32 {
        let copies = |owner: usize| connected[owner].get(&resource).copied().unwrap_or_default();
        copies(player) + minors[player].iter().copied().map(copies).sum::<i32>()
    }

    /// [`MonopolyContext::held`]. The ruleset's luxuries with a copy on the
    /// map are found once and every player is measured against them, rather
    /// than each seat walking the whole resource table after every action.
    fn monopoly_held(
        &self,
        world_counts: &crate::fast_map::FastMap<Name, i32>,
        minors: &[Vec<usize>],
        connected: &[crate::fast_map::FastMap<Name, i32>],
    ) -> Vec<Vec<(Name, i32, i32)>> {
        let mut held = vec![Vec::new(); connected.len()];
        if world_counts.is_empty() {
            return held;
        }
        for (&resource, spec) in self.rules.resources.iter() {
            if spec.class != "luxury" {
                continue;
            }
            let total = world_counts.get(&resource).copied().unwrap_or_default();
            if total <= 0 {
                continue;
            }
            for (player, list) in held.iter_mut().enumerate() {
                let controlled = Self::connected_copies_in(minors, connected, player, resource);
                if controlled * 100 >= total * 60 {
                    list.push((resource, total, controlled));
                }
            }
        }
        held
    }

    fn luxury_monopolies<'a>(
        &'a self,
        context: &'a MonopolyContext,
        pid: usize,
    ) -> impl Iterator<Item = (Name, i32, i32)> + 'a {
        context.held[pid]
            .iter()
            .copied()
            .filter(move |(resource, _, _)| {
                self.rules
                    .resources
                    .get_interned(*resource)
                    .is_some_and(|spec| self.unlocked(pid, &spec.tech, &spec.civic))
            })
    }

    fn monopoly_bonuses_with(&self, context: &MonopolyContext, pid: usize) -> (f64, f64) {
        let mut gold = 0.0;
        let mut tourism_percent = 0.0;
        let mut monopolies = 0usize;
        for (resource, total, player_controlled) in self.luxury_monopolies(context, pid) {
            monopolies += 1;
            gold += if player_controlled >= total {
                25.0
            } else if player_controlled * 100 >= total * 75 {
                10.0
            } else {
                5.0
            };
            let foreign_noncontrollers = self
                .players
                .iter()
                .filter(|player| {
                    player.id != pid
                        && player.alive
                        && player.is_major()
                        && (Self::monopoly_connected_copies(context, player.id, resource) == 0
                            || !self.resource_visible_to(player.id, resource.as_str()))
                })
                .count() as f64;
            let industry = crate::name!("industry");
            let corporation = crate::name!("corporation");
            let tiles_slice = self.map.tiles.values().as_slice();
            let developed = self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter().any(|&cid| {
                    self.cities[&cid].owned_tiles.iter().any(|&position| {
                        let tile = match self.map.tiles.index_of(position) {
                            Some(index) => &tiles_slice[index],
                            None => &self.map.tiles[&position],
                        };
                        tile.resource == Some(resource)
                            && tile
                                .improvement
                                .is_some_and(|imp| imp == industry || imp == corporation)
                    })
                })
            });
            tourism_percent += player_controlled as f64
                * foreign_noncontrollers
                * if developed { 3.0 } else { 1.0 };
        }
        if monopolies > 0 {
            let partners = if self.players.len() <= 64 {
                let mut mask = 0u64;
                for route in &self.routes {
                    if route.owner == pid && route.ends > self.turn {
                        if let Some(city) = self.cities.get(&route.dest) {
                            let owner = city.owner;
                            if owner != pid && self.players[owner].is_major() {
                                mask |= 1u64 << owner;
                            }
                        }
                    }
                }
                mask.count_ones() as usize
            } else {
                self.routes
                    .iter()
                    .filter(|route| route.owner == pid && route.ends > self.turn)
                    .filter_map(|route| self.cities.get(&route.dest).map(|city| city.owner))
                    .filter(|owner| *owner != pid && self.players[*owner].is_major())
                    .collect::<BTreeSet<_>>()
                    .len()
            };
            gold += 5.0 * partners as f64;
        }
        (gold, tourism_percent)
    }

    /// Monopoly control can change through improvements, repair, city
    /// transfer, trade, or Suzerain changes. Running this one transition
    /// detector after each successful action covers every such mutation.
    pub(super) fn note_first_monopoly_moments(&mut self) {
        if !self.game_mode("monopolies") {
            return;
        }
        if !self.players.iter().any(|player| {
            player.alive
                && player.is_major()
                && !player
                    .counters
                    .contains_key("historic_moment:first_luxury_monopoly")
        }) {
            return;
        }
        // One context for the whole sweep. Asking each seat separately made
        // this walk the map and every city's tiles once per seat.
        let context = self.monopoly_context();
        let new_monopolists: Vec<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.alive
                    && player.is_major()
                    && !player
                        .counters
                        .contains_key("historic_moment:first_luxury_monopoly")
                    && self.luxury_monopolies(&context, player.id).next().is_some()
            })
            .map(|player| player.id)
            .collect();
        for pid in new_monopolists {
            self.first_historic_moment(
                pid,
                "first_luxury_monopoly",
                Some("MOMENT_FIRST_LUXURY_RESOURCE_MONOPOLY"),
                Some("MOMENT_FIRST_LUXURY_RESOURCE_MONOPOLY_IN_WORLD"),
            );
        }
    }
}
