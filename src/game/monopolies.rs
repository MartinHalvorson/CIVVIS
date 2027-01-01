//! Monopolies and Corporations: the industries and corporations built on an
//! empire's resources, products, and monopolies. `game/holdings.rs` counts
//! the resources themselves.
//!
//! Industries and corporations: a city's economic improvement and the effects
//! of its resource industry, founding a corporation by retiring a Great Merchant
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

use super::*;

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

    /// Copies counted by the Monopolies and Corporations mode (`1c5030`):
    /// improved copies on `seat`'s own land (`306ae0`, `306c70`) plus every
    /// non-submerged copy on the land of city-states `seat` is Suzerain of
    /// (`307580`, `307e30`), once `seat` can see the resource.
    pub fn monopoly_controlled_resource_count(&self, seat: usize, resource: &str) -> i32 {
        let Some((&resource, _)) = self.rules.resources.get_key_value(resource) else {
            return 0;
        };
        if !self.resource_visible_to(seat, resource) {
            return 0;
        }
        let tiles = self.map.tiles.values().as_slice();
        let own = self.connected_resources(seat).of(resource);
        let clients: i32 = self
            .suzerained_minors(seat)
            .into_iter()
            .map(|minor| {
                self.deposits_on_land(minor)
                    .iter()
                    .filter(|deposit| {
                        deposit.resource == resource && !tiles[deposit.tile].submerged
                    })
                    .count() as i32
            })
            .sum();
        own + clients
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
            || self.monopoly_controlled_resource_count(pid, resource) < 3
            || !self.may_still_have_great_person(pid, "merchant")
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
                && self.monopoly_controlled_resource_count(pid, resource)
                    > self.monopoly_controlled_resource_count(owner, resource)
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
        // Walk each city's connected holdings once and count them for its owner. A
        // city-state's copies need no improvement: the library asks of them only that
        // the city-state or its Suzerain sees the resource (`1c5030`, `307e30`), and a
        // luxury is seen from the first turn.
        let mut connected = vec![crate::fast_map::FastMap::default(); self.players.len()];
        let tiles_slice = self.map.tiles.values().as_slice();
        for city in self.cities.values() {
            let Some(counts) = connected.get_mut(city.owner) else {
                continue;
            };
            let every_copy = self.players[city.owner].is_city_state();
            for &position in &city.owned_tiles {
                let tile = match self.map.tiles.index_of(position) {
                    Some(index) => &tiles_slice[index],
                    None => &self.map.tiles[&position],
                };
                let Some(resource) = tile.resource else {
                    continue;
                };
                if every_copy && !tile.submerged
                    || self.tile_connects_resource(tile, resource, position == city.pos)
                {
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
            .filter(move |(resource, _, _)| self.resource_visible_to(pid, *resource))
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
