//! What a player is shown of the game: the board its AI decides on.
//!
//! [`Game::player_decision_view_inner`] copies the board without what the player
//! cannot see, one named step after another. Something hidden often shows in a
//! number the player can read: a city's Loyalty, a rival's Science. Such a number
//! is carried over as a reading, or as a correction to what the copy works out by
//! itself, and never the thing behind it.
//!
//! The rivals' seats are in `rival_seats.rs`.

use super::*;

mod ffa;

/// The resources a seat cannot see yet, for want of their technology or civic.
struct LockedResources<'a> {
    names: SmallList<Name, 16>,
    /// A bit for each name, so that most questions need no search.
    mask: u64,
    known: &'a [bool],
}

impl<'a> LockedResources<'a> {
    fn of(game: &Game, pid: usize, table: &'a TerrainFlagsTable) -> Self {
        let mut names = SmallList::new(ViewNames::get().unknown);
        let mut mask = 0u64;
        for &name in &table.gated_resources {
            if !game.resource_visible_to(pid, name) {
                mask |= 1u64 << (name.id() & 63);
                names.push(name);
            }
        }
        Self {
            names,
            mask,
            known: &table.known_resources,
        }
    }

    #[inline]
    fn hides(&self, resource: Name) -> bool {
        let id = resource.id() as usize;
        !self.known.get(id).copied().unwrap_or(false)
            || ((self.mask & (1u64 << (id & 63))) != 0 && self.names.contains(&resource))
    }
}

/// A player's own cities as it reads them on the real board.
struct OwnCities {
    ids: Vec<u32>,
    yields: Vec<crate::rules::Yields>,
    loyalty: Arc<BTreeMap<u32, f64>>,
    /// What working the yields out left behind, for the view to take over.
    kept: Option<(KeptDerivations, u64)>,
    luxuries: Option<BTreeMap<u32, i64>>,
    stamps: Option<OwnerRatesStamp>,
}

/// What a player's strategic income depends on.
#[derive(Clone, Copy, PartialEq)]
struct StrategicIncomeStamp {
    rules_ptr: usize,
    turn: u32,
    players_epoch: u64,
    own_full_epoch: u64,
    cities_gen: u64,
    src_write_chain: u64,
    view_tiles_sid: u64,
    locked_mask: u64,
    locked_len: usize,
    at_war_stamp: u64,
    suzerained_stamp: u64,
}

pub(super) struct CachedStrategicIncome {
    stamp: StrategicIncomeStamp,
    adjustments: StrategicIncomeMap,
}

/// A player's own seat with its locked resources off the remembered map.
pub(super) struct CachedOwnRedactedAside {
    rules_ptr: usize,
    aside_epoch: u64,
    aside_ptr: usize,
    mem_content_epoch: u64,
    locked_resources: SmallList<Name, 16>,
    /// `None` when the map held nothing to hide.
    redacted_aside: Option<SharedAside>,
    seat_full_epoch: u64,
    redacted_player: Option<Arc<Player>>,
}

impl Game {
    /// The board as `pid` is shown it, and the foreign Spaceports on it for the
    /// caller to put back into their cities.
    pub(super) fn player_decision_view_inner(
        &self,
        pid: usize,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
    ) -> (Self, Vec<PosAndCity>) {
        let viewers = self.visibility_viewers(pid);
        let memory = SharedMemory::of(self, &viewers);
        let table = TerrainFlagsTable::get(&self.rules);
        let locked = LockedResources::of(self, pid, table);
        let remembered = self.known_foreign_cities(pid, &viewers, visible);

        // The view has other cities than this board. What it lacks of a rival's figures is
        // worked out below, on top of what this board lacks of them.
        for &seat in self.observed_rival_yields.keys() {
            self.yield_correction(seat);
        }
        let mut view = self.clone_for_decision_view(pid, visible);
        view.settle_told_yields();
        view.occ.clear();
        view.observed_settlement_loyalty = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == pid)
            .cloned();
        self.show_taken_pantheons(&mut view, table);
        let hidden_unit_at_home = self.show_units(&mut view, pid, visible);

        // Hold one memo on the immutable authoritative board across the
        // loyalty sweep, public empire reads, and final own/rival yield
        // calibration so `self.city_yields` derived for loyalty is reused
        // verbatim and empire-wide luxury/regional tables are computed once.
        let memo = self.query_memo();
        let rates = self
            .can_use_public_city_rates_cache()
            .then(|| LentRates::of(self));
        let carry_yields = view.current == pid;
        let mut own = self.read_own_cities(pid, rates.as_deref(), carry_yields);
        view.observed_city_loyalty_per_turn = Arc::clone(&own.loyalty);
        let has_view_city = self.show_cities(&mut view, &own.ids, &remembered, visible);
        let tiles = self.populate_redacted_view_tiles(
            &mut view,
            pid,
            visible,
            visible_bits,
            !locked.names.is_empty(),
            &locked.names,
            &|resource| locked.hides(resource),
            &memory,
        );
        view.hide_ffa_map_history();
        let view_tiles_sid = view.map.tiles.state_id();
        if view_tiles_sid != 0 {
            view.query_memo
                .yields_max_fallout
                .set((view_tiles_sid, tiles.max_fallout_until));
        }
        view.show_foreign_districts(pid, tiles.foreign_defending_districts);
        if !tiles.unseen_major_borders.is_empty() || !tiles.closed_borders.is_empty() {
            let host = Arc::make_mut(&mut view.host);
            host.unseen_major_borders.extend(tiles.unseen_major_borders);
            host.closed_borders.extend(tiles.closed_borders);
        }

        let met_minors = self.met_city_states(pid);
        let listed = self.show_standing_wonders(&mut view, pid, &tiles.tile_wonders);
        let rivals = RivalReader::new(self, pid, &met_minors);
        rivals.show_all(&mut view, &listed);
        // IDs are opaque execution handles. Preserve the allocator so actions
        // referring to a city founded earlier in this plan remain replayable.
        for unit in view.units.values() {
            view.occ.push(&view.map.tiles, unit.pos, unit.id);
        }
        for city in view.cities.values() {
            view.city_by_pos.insert(&view.map.tiles, city.pos, city.id);
        }
        self.hide_own_locked_resources(&mut view, pid, &locked);
        view.estimate_ffa_readiness(pid);
        let income = self.strategic_income_adjustments(
            &view,
            pid,
            &locked,
            visible_bits.is_some(),
            rates.as_deref(),
        );
        view.observed_strategic_income_adjustments = income;

        // The player can read actual yields in its city panels even when a
        // modifier depends on off-screen infrastructure. Preserve that reading
        // as a correction, just as the live mirror does, without revealing the
        // hidden infrastructure that caused it.
        //
        // A city's modelled yields read only that city's own correction
        // (`city_yields_inner`), and each met rival's public science/culture
        // reads only that rival's cities (`player_income_yields(..., false)`),
        // so both the own-city readings and every met rival's public rates can
        // share one memo on `view` (and one on `self`) before any correction is
        // written. That computes luxury allocations, national parks, regional
        // slots, and suzerains once per view instead of once per met rival.
        let met_others: Vec<usize> = (0..view.players.len())
            .filter(|&other| other != pid && self.has_met(pid, other))
            .collect();
        // No rule reads what a city-state makes, and there are more of them than of
        // civilizations: only a civilization's public rates are worked out. A city-state
        // keeps an empty correction, which says that the view holds not all of its cities
        // (`Game::has_yield_correction`).
        let rated: Vec<usize> = (met_others.iter().copied())
            .filter(|&other| self.players[other].is_major())
            .collect();
        // Before the calibration below: a correction taken without these
        // Luxuries would already hold the Amenity band they buy.
        view.client_luxuries = self.client_luxuries_for(pid, &view);
        // Populate `view`'s kept city yields, citizen plans, and luxury splits
        // during this mandatory calibration sweep so `ViewYieldKeeping::begin`
        // can reuse them instead of re-deriving every city on pass one.
        if carry_yields {
            view.keep_rival_yields(true);
            view.keep_own_yields(true);
        }
        let (modeled_own, modeled_others) = self.compute_or_reuse_view_modeled(
            &mut view,
            pid,
            &own.ids,
            &own.yields,
            own.kept.as_mut(),
            own.luxuries.as_ref(),
            hidden_unit_at_home,
            &rated,
            &has_view_city,
            &met_minors,
            carry_yields,
            rates.as_deref(),
            own.stamps,
            tiles.view_tiles_delta.as_ref(),
        );
        let readings: Vec<(f64, f64)> = (rated.iter())
            .map(|&other| match rates.as_deref() {
                Some(rates) => self.public_science_and_culture_cached(other, rates),
                None => self.public_science_and_culture(other),
            })
            .collect();
        for &other in &met_others {
            Arc::make_mut(&mut view.observed_yield_adjustments)
                .entry(other)
                .or_default();
            if let Some(religion) = rivals.majority_religion(other) {
                Arc::make_mut(&mut view.observed_majority_religion).insert(other, religion);
            }
        }
        drop(rates);
        drop(memo);
        view.correct_own_yields(modeled_own, own.yields, carry_yields);
        view.correct_rival_yields(modeled_others, readings);
        view.set_fog_memory(false);
        if carry_yields {
            // Pause keeping until the caller opts in (`ViewYieldKeeping::begin`),
            // while keeping the calibrated yields, citizen plans, and luxury splits.
            view.query_memo.keeps_rival_yields.set(false);
            view.query_memo.keeps_own_yields.set(false);
        }
        (view, tiles.foreign_spaceports)
    }

    /// Every city of another player that `pid` can see now, or that it or a player
    /// it shares sight with remembers.
    fn known_foreign_cities(
        &self,
        pid: usize,
        viewers: &BTreeSet<usize>,
        visible: &impl SightSet,
    ) -> BTreeMap<u32, RememberedCity> {
        let mut known: BTreeMap<u32, RememberedCity> = BTreeMap::new();
        for &viewer in viewers {
            for (id, city) in &self.players[viewer].remembered_cities {
                if city.owner == pid || visible.sees_tile(city.pos) {
                    continue;
                }
                if known
                    .get(id)
                    .is_none_or(|old| city.seen_turn >= old.seen_turn)
                {
                    known.insert(*id, city.clone());
                }
            }
        }
        for city in self
            .cities
            .values()
            .filter(|c| c.owner != pid && visible.sees_tile(c.pos))
        {
            known.insert(city.id, self.remember_city_for_viewer(city, pid, visible));
        }
        // A fort can be seen while its center stays under fog.
        for memory in known.values_mut() {
            self.refresh_defending_district_memory(memory, visible);
        }
        known
    }

    /// The chooser exposes which pantheons remain available, including
    /// those taken by unmet civilizations, without exposing their owners.
    fn show_taken_pantheons(&self, view: &mut Game, table: &TerrainFlagsTable) {
        let mut taken = SmallList::<Name, 16>::new(ViewNames::get().unknown);
        for player in self.players.iter() {
            let Some(pantheon) = player.pantheon.as_deref() else {
                continue;
            };
            let name = self
                .player_pantheon_place(player.id)
                .and_then(|place| table.pantheon_names.get(place).copied())
                .unwrap_or_else(|| Name::new(pantheon));
            if !view.blocked_pantheons.contains(&name) {
                taken.push(name);
            }
        }
        if !taken.is_empty() {
            Arc::make_mut(&mut view.blocked_pantheons).extend(taken.iter().copied());
        }
    }

    /// Shows `pid` its own units and the foreign ones in sight. Returns whether a
    /// unit it cannot make out stands on its own land.
    fn show_units(&self, view: &mut Game, pid: usize, visible: &impl SightSet) -> bool {
        let ffa = self.simulated_cpl_ffa();
        let mut hidden_unit_at_home = false;
        let mut shown: crate::idmap::IdMap<Arc<Unit>> = crate::idmap::IdMap::new();
        for (&id, unit) in self.units.0.iter() {
            if unit.owner == pid {
                shown.insert(id, Arc::clone(unit));
                continue;
            }
            // A deployed fighter's flag is at its patrol station. Seeing
            // the flag reveals no base, and seeing the base no station.
            let pos = if ffa {
                unit.air_patrol_pos.unwrap_or(unit.pos)
            } else {
                unit.pos
            };
            if visible.sees_tile(pos) {
                if self.unit_visible_to(id, pid) {
                    let mut unit = (**unit).clone();
                    unit.pos = pos;
                    // Seeing a unit is not access to its owner's investment ledger,
                    // training infrastructure, levy expiry, or hidden escort handle.
                    unit.damage_dealt = 0;
                    unit.production_cost = 0.0;
                    unit.xp_bonus_pct = 0.0;
                    unit.free_upkeep = false;
                    unit.extra_first_promotion = false;
                    unit.linked_to = None;
                    unit.levied_from = None;
                    unit.levied_until = 0;
                    shown.insert(id, Arc::new(unit));
                } else if !hidden_unit_at_home
                    && self.map.get(pos).is_some_and(|tile| {
                        tile.owner_city
                            .is_some_and(|cid| self.cities.owner_of(cid) == Some(pid))
                    })
                {
                    hidden_unit_at_home = true;
                }
            }
        }
        // A rival's General helps the soldiers `pid` sees only while `pid` sees
        // him. The host's have no unit here and are what it shows already.
        let seen = |commander: &GreatCommander| {
            commander.unit.is_none_or(|unit| shown.contains_key(&unit))
        };
        if !view.great_commanders.iter().all(seen) {
            let kept = view.great_commanders.iter().copied().filter(seen).collect();
            view.great_commanders = Arc::new(kept);
        }
        view.units = Units::from_shared_map(shown);
        hidden_unit_at_home
    }

    /// Reads `pid`'s own cities, keeping what it works out for the next view.
    ///
    /// The yields come before Loyalty while the caller's memo is warm, so
    /// `PublicCityRatesCache` reuses unchanged cities and warms amenities / luxury
    /// allocations before `resolve_observed_city_loyalty` checks them.
    fn read_own_cities(
        &self,
        pid: usize,
        rates: Option<&ViewRatesContext>,
        carry_yields: bool,
    ) -> OwnCities {
        let ids = self.player_city_ids(pid);
        let mut sigs: Vec<(u32, u64)> = Vec::new();
        let mut kept_luxuries: Option<BTreeMap<u32, i64>> = None;
        let mut stamps = None;
        let mut seeded = false;
        if let Some(rates) = rates.filter(|_| !ids.is_empty()) {
            let (resolved, full_hit, shared_hit) =
                self.resolve_owner_rates_stamp(pid, rates, &mut sigs);
            if full_hit {
                seeded = self.preseed_own_city_cache(pid, resolved.stamp);
            } else if shared_hit && !self.game_mode("monopolies") {
                kept_luxuries =
                    self.preseed_city_cache_partial(pid, resolved.shared_empire_stamp, &sigs);
            }
            stamps = Some(resolved);
        }
        let read = || -> Vec<crate::rules::Yields> {
            ids.iter().map(|id| self.city_yields(*id)).collect()
        };
        let (yields, kept) = if carry_yields
            && rates.is_some()
            && !ids.is_empty()
            && !self.query_memo.keeps_rival_yields.get()
            && !self.query_memo.keeps_own_yields.get()
        {
            let (yields, kept) = self.with_derivations_kept(read);
            (yields, Some(kept))
        } else {
            (read(), None)
        };
        let luxuries = kept_luxuries
            .clone()
            .or_else(|| self.memo.lux_alloc.get(&pid));
        // Owners can read their city's total loyalty rate even when the
        // population producing its pressure is outside their observations.
        let loyalty = self.resolve_observed_city_loyalty(pid, &ids, &yields, rates.is_some());
        if let Some(stamps) = stamps.filter(|_| !seeded) {
            self.store_own_city_cache(pid, stamps, &sigs, kept_luxuries.as_ref(), &ids, &yields);
        }
        OwnCities {
            ids,
            yields,
            loyalty,
            kept,
            luxuries,
            stamps,
        }
    }

    /// Runs `read` on an unkept authoritative board and returns with its answer
    /// the per-city `KeptDerivations` of any newly derived own city, so
    /// `compute_or_reuse_view_modeled` can bridge locally equivalent cities
    /// straight into the view without running `city_yields_inner` a second time.
    /// The board's own keeping and its counters stay as they were.
    fn with_derivations_kept<T>(&self, read: impl FnOnce() -> T) -> (T, (KeptDerivations, u64)) {
        let memo = &self.query_memo;
        let prev_reused = memo.rival_yields_reused.get();
        let prev_derived = memo.rival_yields_derived.get();
        let prev_plans_reused = memo.kept_plans_reused.get();
        let prev_lux_reused = memo.kept_luxuries_reused.get();
        let prev_epoch = memo.rival_yields_epoch.get();
        let prev_stamp = memo.own_yields_stamp.get();
        memo.keeps_rival_yields.set(true);
        memo.keeps_own_yields.set(true);
        let answer = read();
        let kept = std::mem::take(&mut *memo.own_yields.borrow_mut());
        let kept_stamp = memo.own_yields_stamp.get();
        memo.rival_yields.borrow_mut().clear();
        memo.keeps_rival_yields.set(false);
        memo.keeps_own_yields.set(false);
        memo.rival_yields_reused.set(prev_reused);
        memo.rival_yields_derived.set(prev_derived);
        memo.kept_plans_reused.set(prev_plans_reused);
        memo.kept_luxuries_reused.set(prev_lux_reused);
        memo.rival_yields_epoch.set(prev_epoch);
        memo.own_yields_stamp.set(prev_stamp);
        (answer, (kept, kept_stamp))
    }

    /// Puts a player's own cities, `own`, and the foreign ones it knows into its view,
    /// these with what their banners say. Returns, by player, who else has one there.
    ///
    /// Both lists are by ascending id and go in as one, each city behind the last: one
    /// put in among the others moves all that follow and looks up every city anew.
    fn show_cities(
        &self,
        view: &mut Game,
        own: &[u32],
        known: &BTreeMap<u32, RememberedCity>,
        visible: &impl SightSet,
    ) -> SmallList<bool, 32> {
        let mut has_view_city = SmallList::filled(false, self.players.len());
        view.cities.reserve(own.len() + known.len());
        let mut own = own.iter().copied().peekable();
        let show_own = |cities: &mut Cities, id: u32| {
            let mut city = self.cities[&id].clone();
            // A new owner cannot read the founding team's old loyalty.
            // Its own team's completed pillages stay in its private counters.
            city.phantom_city = None;
            // Which foreign Spies are at work in it is not its owner's to know.
            city.siphoned.hauls.clear();
            cities.insert(id, city);
        };
        if known.is_empty() {
            own.for_each(|id| show_own(&mut view.cities, id));
            return has_view_city;
        }
        let host = Arc::make_mut(&mut view.host);
        let wall_hp = Arc::make_mut(&mut host.observed_city_max_wall_hp);
        for city in known.values() {
            while let Some(id) = own.next_if(|id| *id <= city.id) {
                show_own(&mut view.cities, id);
            }
            if city.owner < has_view_city.len() {
                has_view_city[city.owner] = true;
            }
            let mut shown = public_city(city);
            self.show_city_religion(&mut shown);
            view.cities.insert(city.id, shown);
            wall_hp.insert(city.id, city.wall_max);
            if visible.sees_tile(city.pos) {
                Arc::make_mut(&mut host.observed_city_strength)
                    .insert(city.id, self.city_banner_strength(city.id));
            }
        }
        own.for_each(|id| show_own(&mut view.cities, id));
        has_view_city
    }

    /// On a view: puts the foreign forts in sight back into their cities.
    fn show_foreign_districts(&mut self, pid: usize, forts: Vec<(u32, Name, Pos)>) {
        for (cid, kind, pos) in forts {
            if let Some(city) = self.cities.get_mut(&cid) {
                city.districts.insert(kind, pos);
            }
        }
        let mut foreign = SmallList::<u32, 32>::new(0);
        for city in self.cities.values() {
            if city.owner != pid
                && (!city.districts.is_empty() || !city.defending_districts.is_empty())
            {
                foreign.push(city.id);
            }
        }
        for &cid in &foreign {
            self.restore_other_defending_districts(cid);
        }
    }

    fn met_city_states(&self, pid: usize) -> SmallList<usize, 32> {
        let mut met = SmallList::new(0);
        for player in self.players.iter() {
            if player.is_city_state() && self.has_met(pid, player.id) {
                met.push(player.id);
            }
        }
        met
    }

    /// Tells `pid` which World Wonders stand, and which players it has met hold a
    /// city it does not know. Returns how many cities each player has.
    ///
    /// A finished World Wonder is public. Civilization VI notifies every
    /// player (`NOTIFICATION_WONDER_COMPLETED`,
    /// Base/Assets/Gameplay/Data/Notifications.xml:233), unmet builders
    /// included: "An unmet player has finished building the world wonder
    /// {1_WonderName}." (Base/Assets/Text/en_US/Notifications_Text.xml:690)
    /// — and the wonder leaves every build list at once. Redacting the
    /// builder's city also redacted that fact, so every wonder
    /// standing in an unseen city read as available: the planner ordered
    /// it, the authoritative board refused the order, and the city ended
    /// its turn with an empty queue and its Production lost. Carry the set,
    /// never the owner, on the world-unique block the live bridge fills
    /// from the host's own "no location anywhere" answer.
    fn show_standing_wonders(
        &self,
        view: &mut Game,
        pid: usize,
        tile_wonders: &[Name],
    ) -> SmallList<usize, 32> {
        let mut listed = SmallList::filled(0, self.players.len());
        let host = Arc::make_mut(&mut view.host);
        let mut missing: Vec<Name> = Vec::new();
        for city in self.cities.values() {
            if city.owner < listed.len() && self.on_the_religion_screen(city) {
                listed[city.owner] += 1;
            }
            for &wonder in city.wonders.keys() {
                if !host.host_unavailable_wonders.contains(&wonder) {
                    missing.push(wonder);
                }
            }
            if self.has_met(pid, city.owner)
                && view
                    .cities
                    .get(&city.id)
                    .is_none_or(|seen| seen.owner != city.owner)
            {
                host.unseen_city_owners.insert(city.owner);
            }
        }
        for &wonder in tile_wonders {
            if !host.host_unavailable_wonders.contains(&wonder) {
                missing.push(wonder);
            }
        }
        if !missing.is_empty() {
            Arc::make_mut(&mut host.host_unavailable_wonders).extend(missing);
        }
        listed
    }

    /// Whether Civ VI's Religion screen lists `city`: a founded religion has
    /// followers in it (`ReligionScreen.lua:1060-1094`). The screen asks for no
    /// sight and names the owner to everybody who has met it, so a player can
    /// count a rival's cities there.
    fn on_the_religion_screen(&self, city: &City) -> bool {
        city.pressure
            .keys()
            .any(|faith| self.religious_followers_in_city(city, faith) > 0.0)
    }

    /// Unrevealed resources are hidden even on remembered terrain. Reuse the
    /// cached redacted own `SharedAside` (and `Arc<Player>` when the full
    /// seat is unchanged) so repeated decision views across non-sight actions
    /// skip `PlayerAside`/`TileMemory` chunk cloning and resource scanning.
    fn hide_own_locked_resources(&self, view: &mut Game, pid: usize, locked: &LockedResources) {
        enum Kept {
            Seat(Arc<Player>),
            Aside(SharedAside),
            Tiles(crate::world::TileMemory),
            NothingToHide,
        }
        let rates = &self.query_memo.public_city_rates;
        if locked.names.is_empty() {
            if let Some(kept) = rates.borrow_mut().own_redacted_player.get_mut(pid) {
                *kept = None;
            }
            return;
        }
        let own = &self.players[pid];
        let seat_full_epoch = self.players.seat_full_epoch(pid).unwrap_or(0);
        let aside_epoch = own.aside.epoch();
        let aside_ptr = own.aside.as_ptr();
        let mem_content_epoch = own.remembered_tiles.content_epoch();
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let kept = rates
            .borrow_mut()
            .own_redacted_player
            .get_mut(pid)
            .and_then(Option::as_mut)
            .filter(|c| c.rules_ptr == rules_ptr && *c.locked_resources == *locked.names)
            .and_then(|c| {
                let same_aside = c.aside_epoch == aside_epoch && c.aside_ptr == aside_ptr;
                if !same_aside && c.mem_content_epoch != mem_content_epoch {
                    return None;
                }
                let Some(aside) = c.redacted_aside.as_ref() else {
                    c.aside_epoch = aside_epoch;
                    c.aside_ptr = aside_ptr;
                    return Some(Kept::NothingToHide);
                };
                if !same_aside {
                    return Some(Kept::Tiles(aside.0.remembered_tiles.clone()));
                }
                let seat = c
                    .redacted_player
                    .as_ref()
                    .filter(|_| c.seat_full_epoch == seat_full_epoch);
                Some(match seat {
                    Some(player) => Kept::Seat(Arc::clone(player)),
                    None => Kept::Aside(aside.clone()),
                })
            });
        let hid_something = match kept {
            Some(Kept::NothingToHide) => return,
            Some(Kept::Seat(player)) => {
                view.players.replace_arc(pid, player);
                return;
            }
            Some(Kept::Aside(aside)) => {
                view.players.replace_aside_for_view(pid, aside);
                true
            }
            Some(Kept::Tiles(tiles)) => {
                view.players[pid].remembered_tiles = tiles;
                true
            }
            None => {
                let hidden = own
                    .remembered_tiles
                    .has_hidden_resource(|resource| locked.hides(resource));
                if hidden {
                    view.players[pid]
                        .remembered_tiles
                        .redact_resources(|resource| locked.hides(resource));
                }
                hidden
            }
        };
        let mut cache = rates.borrow_mut();
        if cache.own_redacted_player.len() <= pid {
            cache.own_redacted_player.resize_with(pid + 1, || None);
        }
        cache.own_redacted_player[pid] = Some(CachedOwnRedactedAside {
            rules_ptr,
            aside_epoch,
            aside_ptr,
            mem_content_epoch,
            locked_resources: locked.names.clone(),
            redacted_aside: hid_something.then(|| view.players[pid].aside.clone()),
            seat_full_epoch,
            redacted_player: hid_something.then(|| view.players.arc_at(pid)),
        });
    }

    /// What `view` misses of `pid`'s strategic resources a turn.
    ///
    /// Own gross strategic income is public (shipped Gathering Storm
    /// TopPanel_Expansion2.lua:50-64), even when a source's infrastructure
    /// is redacted. Preserve the reading, not foreign owned-tile ledgers.
    /// Reconcile against the raw model: an inherited host adjustment may
    /// already clamp to zero and cannot safely be adjusted a second time.
    /// The modeled part remains live for own improvement counterfactuals.
    fn strategic_income_adjustments(
        &self,
        view: &Game,
        pid: usize,
        locked: &LockedResources,
        has_sight_bits: bool,
        rates: Option<&ViewRatesContext>,
    ) -> StrategicIncomeMap {
        let table = TerrainFlagsTable::get(&self.rules);
        if !self.observed_strategic_income_adjustments.is_empty() {
            let missed = |&resource: &Name| {
                let actual = self.strategic_resource_rate(pid, resource.as_str());
                let modeled = view.modeled_strategic_resource_rate(pid, resource.as_str());
                (resource, actual - modeled)
            };
            let income = table.strategic_resources.iter().map(missed).collect();
            return Arc::new(BTreeMap::from([(pid, income)]));
        }
        let fresh = || self.missed_strategic_income(view, pid, table);
        let checked = |kept: StrategicIncomeMap| {
            if public_rate_audit_enabled() {
                assert_eq!(*kept, BTreeMap::from([(pid, fresh())]));
            }
            kept
        };
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let keeps = has_sight_bits && !self.query_memo.policy_reads_on.get();
        let own = &self.players[pid];
        let city_states_or_allies_may_pay = own.envoys.iter().any(|&(_, count)| count >= 3)
            || self.emissary_minor(pid).is_some()
            || own
                .governor_roster
                .get(ViewNames::get().amani)
                .is_some_and(|amani| amani.city.is_some())
            || !own.alliances.is_empty();
        if keeps && !city_states_or_allies_may_pay {
            return checked(self.cached_zero_strategic_income(pid, rules_ptr, table));
        }
        let view_tiles_sid = view.map.tiles.state_id();
        let stamp =
            rates
                .filter(|_| keeps && view_tiles_sid != 0)
                .map(|rates| StrategicIncomeStamp {
                    rules_ptr,
                    turn: self.turn,
                    players_epoch: self.players.epoch_beyond_sight(),
                    own_full_epoch: self.players.seat_full_epoch(pid).unwrap_or(0),
                    cities_gen: self.cities.generation(),
                    src_write_chain: self.map.tiles.write_chain(),
                    view_tiles_sid,
                    locked_mask: locked.mask,
                    locked_len: locked.names.len(),
                    at_war_stamp: rates.at_war_stamp[pid].finish(),
                    suzerained_stamp: rates.suzerained_stamp[pid].finish(),
                });
        let kept = stamp.and_then(|stamp| {
            let cache = self.query_memo.public_city_rates.borrow();
            let kept = cache.strategic_income.get(pid).and_then(Option::as_ref);
            kept.filter(|kept| kept.stamp == stamp)
                .map(|kept| Arc::clone(&kept.adjustments))
        });
        if let Some(kept) = kept {
            return checked(kept);
        }
        let income = fresh();
        let adjustments = if income.values().all(|&missed| missed == 0.0) {
            self.cached_zero_strategic_income(pid, rules_ptr, table)
        } else {
            Arc::new(BTreeMap::from([(pid, income)]))
        };
        if let Some(stamp) = stamp {
            let mut cache = self.query_memo.public_city_rates.borrow_mut();
            if cache.strategic_income.len() <= pid {
                cache.strategic_income.resize_with(pid + 1, || None);
            }
            cache.strategic_income[pid] = Some(CachedStrategicIncome {
                stamp,
                adjustments: Arc::clone(&adjustments),
            });
        }
        adjustments
    }

    /// By strategic resource: what `pid` gets a turn beyond what `view` can tell.
    fn missed_strategic_income(
        &self,
        view: &Game,
        pid: usize,
        table: &TerrainFlagsTable,
    ) -> BTreeMap<Name, f64> {
        let resources = &table.strategic_resources;
        let mut missed: BTreeMap<Name, f64> = resources.iter().map(|&name| (name, 0.0)).collect();
        let mut unlocked = SmallList::<Name, 16>::new(ViewNames::get().unknown);
        for &resource in resources {
            if self.resource_visible_to(pid, resource) {
                unlocked.push(resource);
            }
        }
        if !unlocked.is_empty() {
            let actual = self.modeled_strategic_resource_rates_batch(pid, &unlocked);
            let modeled = view.modeled_strategic_resource_rates_batch(pid, &unlocked);
            for ((resource, actual), (_, modeled)) in actual.into_iter().zip(modeled) {
                missed.insert(resource, actual - modeled);
            }
        }
        missed
    }

    /// No strategic income missed at all, which is what most views find.
    fn cached_zero_strategic_income(
        &self,
        pid: usize,
        rules_ptr: usize,
        tf_table: &TerrainFlagsTable,
    ) -> Arc<BTreeMap<usize, BTreeMap<Name, f64>>> {
        {
            let cache = self.query_memo.public_city_rates.borrow();
            if let Some(Some((rp, arc))) = cache.zero_strategic_income.get(pid) {
                if *rp == rules_ptr {
                    return Arc::clone(arc);
                }
            }
        }
        let map: BTreeMap<Name, f64> = tf_table
            .strategic_resources
            .iter()
            .map(|&resource| (resource, 0.0))
            .collect();
        let arc = Arc::new(BTreeMap::from([(pid, map)]));
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.zero_strategic_income.len() <= pid {
            cache.zero_strategic_income.resize_with(pid + 1, || None);
        }
        cache.zero_strategic_income[pid] = Some((rules_ptr, Arc::clone(&arc)));
        arc
    }

    /// On a view: corrects each own city by what its panel says beyond the model.
    fn correct_own_yields(
        &mut self,
        modeled: Vec<(u32, crate::rules::Yields)>,
        observed: Vec<crate::rules::Yields>,
        carry_yields: bool,
    ) {
        for ((id, modeled), observed) in modeled.into_iter().zip(observed) {
            let had_prior = self.observed_city_yield_adjustments.contains_key(&id);
            let correction = Arc::make_mut(&mut self.observed_city_yield_adjustments)
                .entry(id)
                .or_default();
            correction.food += observed.food - modeled.food;
            correction.production += observed.production - modeled.production;
            correction.science += observed.science - modeled.science;
            correction.culture += observed.culture - modeled.culture;
            correction.gold += observed.gold - modeled.gold;
            correction.faith += observed.faith - modeled.faith;
            let applied = *correction;
            if carry_yields {
                let mut own = self.query_memo.own_yields.borrow_mut();
                if had_prior {
                    own.yields.remove(&id);
                } else {
                    let mut adjusted = modeled;
                    adjusted.add(applied);
                    own.yields.insert(id, adjusted);
                }
            }
        }
    }

    /// On a view: corrects the Science and Culture of each civilization it has met.
    fn correct_rival_yields(
        &mut self,
        modeled: Vec<(usize, (f64, f64))>,
        readings: Vec<(f64, f64)>,
    ) {
        for ((other, modeled), (science, culture)) in modeled.into_iter().zip(readings) {
            let correction = Arc::make_mut(&mut self.observed_yield_adjustments)
                .entry(other)
                .or_default();
            correction.science += science - modeled.0;
            correction.culture += culture - modeled.1;
        }
    }
}
