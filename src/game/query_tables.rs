//! What a read-only query keeps while it runs.
//!
//! A candidate loop asks the same handful of cities for their yields over and
//! over, and a route search asks the same unit how it moves at every tile it
//! considers. While a [`QueryMemo`] is alive the game cannot be changed, so an
//! answer given once is the answer for as long as the guard lives. This is the
//! one list of the tables such answers are kept in, and of which tables a guard
//! opens.
//!
//! To keep something new, add a [`Table`] to [`QueryTables`] and name the sets
//! it belongs to in [`QueryTables::each`]: nothing else lists them.

use super::city::{BeforeRoutes, BuilderImprovements, CityTileBonuses, EmpireTileBonuses};
use super::tourism::GreatWorkSlots;
use super::*;
use crate::fast_map::FastMap;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::hash::Hash;

/// Answers by key. A shut table is empty and keeps nothing, so every ask is
/// worked out afresh; an open one keeps the first answer for each key.
pub(crate) struct Table<K, V> {
    open: Cell<bool>,
    kept: RefCell<FastMap<K, V>>,
}

impl<K, V> Default for Table<K, V> {
    fn default() -> Self {
        Self {
            open: Cell::new(false),
            kept: RefCell::default(),
        }
    }
}

impl<K: Hash + Eq, V> Table<K, V> {
    /// A table that grew past this gives its memory back when it shuts. Wiping
    /// one sets a byte for each place it has, while growing there again moves
    /// every answer many times over: a large empire's plots, or the prices of all
    /// its units, are far more than the 256 that stood here before. The whole
    /// map's plots, which one look at a finished frame asks for, are not kept.
    const KEPT_CAPACITY: usize = 2048;

    #[inline]
    pub(crate) fn is_open(&self) -> bool {
        self.open.get()
    }

    #[inline]
    pub(crate) fn get(&self, key: &K) -> Option<V>
    where
        V: Clone,
    {
        self.kept.borrow().get(key).cloned()
    }

    /// The kept answer itself, for one that is dear to copy. Nothing may be
    /// kept in this table while it is held.
    #[inline]
    pub(crate) fn peek(&self, key: &K) -> Option<Ref<'_, V>> {
        Ref::filter_map(self.kept.borrow(), |kept| kept.get(key)).ok()
    }

    #[inline]
    pub(crate) fn keep(&self, key: K, value: V) {
        if self.is_open() {
            self.kept.borrow_mut().insert(key, value);
        }
    }

    #[inline]
    pub(crate) fn keep_all(&self, answers: impl IntoIterator<Item = (K, V)>) {
        if self.is_open() {
            self.kept.borrow_mut().extend(answers);
        }
    }

    /// The kept answer for `key`, or `compute`'s, which is then kept. The table
    /// is free while `compute` runs, so it may ask this one or any other.
    #[inline]
    pub(crate) fn remembered(&self, key: K, compute: impl FnOnce() -> V) -> V
    where
        V: Clone,
    {
        if let Some(value) = self.get(&key) {
            return value;
        }
        let value = compute();
        if self.is_open() {
            self.kept.borrow_mut().insert(key, value.clone());
        }
        value
    }

    /// The open table itself, for a sweep that reads and fills it many times.
    #[inline]
    pub(crate) fn entries(&self) -> Option<RefMut<'_, FastMap<K, V>>> {
        self.is_open().then(|| self.kept.borrow_mut())
    }

    /// Start keeping answers. Whether it was shut until now.
    #[inline]
    pub(crate) fn open(&self) -> bool {
        !self.open.replace(true)
    }

    #[inline]
    pub(crate) fn shut(&self) {
        self.open.set(false);
        self.wipe();
    }

    #[inline]
    fn wipe(&self) {
        let mut kept = self.kept.borrow_mut();
        if kept.capacity() > Self::KEPT_CAPACITY {
            *kept = FastMap::default();
        } else {
            kept.clear();
        }
    }
}

// The sets a table may belong to.

/// Every table: what a [`Game::query_memo`] opens.
const ALL: u8 = 1 << 7;
/// The tables a [`Game::city_yields_query_memo`] opens.
const CITY: u8 = 1 << 0;
/// The tables a [`Game::movement_query_memo`] opens.
const MOVEMENT: u8 = 1 << 1;
/// What still holds for the next city when a city's turn changed nothing but
/// its own food, production and culture.
pub(in crate::game) const NEXT_CITY: u8 = 1 << 2;
/// What no policy card has a say in.
const ANY_DECK: u8 = 1 << 3;
/// What policy cards may change: good for another deck only when none of the
/// cards that differ was read for it.
const LIKE_DECK: u8 = 1 << 4;
/// What a policy card changes only by [`Game::card_effect_on_tiles`].
const TILES: u8 = 1 << 5;

#[derive(Default)]
pub(crate) struct QueryTables {
    /// [`CITY`] and [`MOVEMENT`] while a guard that opened them lives.
    scopes: Cell<u8>,
    pub(in crate::game) yields: Table<u32, Yields>,
    /// By city: the part of its yields that no Trade Route of its own has a say in.
    pub(in crate::game) before_routes: Table<u32, BeforeRoutes>,
    /// The settle and district planners sweep whole regions of the map, and
    /// every sweep asks the same tiles again.
    pub(in crate::game) appeal: Table<Pos, i32>,
    /// `modeled_tile_yields`: a city's yields ask every owned plot to place the
    /// citizens, then the worked ones again to add them up.
    pub(in crate::game) tile_yields: Table<Pos, Yields>,
    /// By city: what it adds to each of its tiles, which is asked for one tile
    /// at a time.
    pub(in crate::game) tile_bonuses: Table<u32, Arc<CityTileBonuses>>,
    /// By player: what of that is the same in every city.
    pub(in crate::game) empire_tiles: Table<usize, Arc<EmpireTileBonuses>>,
    /// `district_yields` of a standing district, which one city's yields ask
    /// three times.
    pub(in crate::game) district_yields: Table<(Name, Pos), Yields>,
    /// Includes the domain check.
    pub(in crate::game) traversal: Table<u32, Option<TraversalClass>>,
    /// What each unit's movement costs before the tile is even named. A flood
    /// asks it for every neighbour of every tile it reaches.
    pub(in crate::game) movement: Table<u32, MovementProfile>,
    /// By player and whether for water: the improvements their Builders may
    /// build.
    pub(in crate::game) builder_candidates: Table<(usize, bool), BuilderImprovements>,
    pub(in crate::game) amenities: Table<u32, i64>,
    /// The modeled housing, without the host's own figure, as in
    /// `Game::city_housing`.
    pub(in crate::game) housing: Table<u32, HousingSources>,
    /// `unit_purchase_cost_for_formation` by player, city, unit and formation.
    /// The menu and the legal actions both ask it for every unit there is.
    pub(in crate::game) purchase_price: Table<(usize, u32, Name, u8, Currency), Option<f64>>,
    /// Each player's worked tiles without an improvement. A policy trace works
    /// it out every time, to note what it reads.
    pub(in crate::game) worked_backlog: Table<usize, usize>,
    /// Each player's worked and idle tiles that a production improvement fits
    /// (`BasicAi::production_tile_backlog`), traced like `worked_backlog`.
    pub(in crate::game) production_backlog: Table<usize, (usize, usize)>,
    /// By the mover's owner and how it treats borders: whose land it may enter.
    pub(in crate::game) unit_territory_access: Table<(usize, u8), Arc<Vec<bool>>>,
    /// How each empire's luxuries are split between its cities.
    pub(in crate::game) lux_alloc: Table<usize, BTreeMap<u32, i64>>,
    pub(in crate::game) lux_names: Table<usize, Arc<BTreeSet<Name>>>,
    pub(in crate::game) housed_works: Table<usize, Arc<GreatWorksByCity>>,
    pub(in crate::game) housed_pieces: Table<usize, Arc<GreatWorkPiecesByCity>>,
    /// Each city-state's Suzerain, a poll of every major's Envoys. A route
    /// search asks it at every border it crosses.
    pub(in crate::game) suzerain: Table<usize, Option<usize>>,
    /// Every Great Work slot an empire has, by city, and how many of each kind.
    pub(in crate::game) gw_slots: Table<usize, GreatWorkSlots>,
    /// Whether so many more works of a kind would find a home.
    pub(in crate::game) gw_housing: Table<(usize, String, usize), bool>,
    /// What every regional building of the empire sends this city: yields and
    /// Amenities.
    pub(in crate::game) regional: Table<u32, (Yields, f64)>,
    pub(in crate::game) powered: Table<u32, bool>,
    /// By player and effect: what the empire's buildings pay a city with a Governor.
    pub(in crate::game) paid_to_governed: Table<(usize, Name), f64>,
    pub(in crate::game) national_parks: Table<usize, Vec<(u32, [Pos; 4])>>,
    /// Where each empire's regional buildings stand and how far they reach.
    pub(in crate::game) regional_slots: Table<usize, Arc<amenities::RegionalSlots>>,
    /// Each empire's Wonders, added up for every effect at the first ask.
    pub(in crate::game) wonder_effects: Table<usize, FastMap<Name, f64>>,
    /// `city_tourism`: a Trader's price for every pair of cities asks it.
    pub(in crate::game) tourism: Table<usize, Arc<[tourism::CityTourism]>>,
    /// `domestic_tourists` with how many all others draw: every seat's victory
    /// tracker reads every rival's.
    pub(in crate::game) tourists_of: Table<usize, tourism::TouristsOf>,
    /// `foreign_tourists`: cultural dominance asks it for every pair of cities a
    /// Trader might join.
    pub(in crate::game) foreign_tourists: Table<usize, i64>,
    /// `concert_audience`: a band weighs hundreds of stages, and the cities that
    /// might hear a concert are the same at each.
    pub(in crate::game) concert_audience: Table<usize, ConcertAudience>,
    /// `player_yield_extras`: the standings read every rival's for each seat.
    pub(in crate::game) yield_extras: Table<usize, Yields>,
    /// `strategic_shortage`: a round of quotes asks both sides of every deal, and asks the
    /// player who trades again for every partner.
    pub(in crate::game) shortage: Table<(usize, Name), f64>,
    /// By player and origin: the cities a Trader reaches and the ways there. A seat's
    /// view quotes some thirty routes from each city it may send one from.
    pub(in crate::game) trade_ways: Table<(usize, Pos), trade_routes::TradeWays>,
    /// `strategic_stockpile_capacity`, which those quotes ask as often.
    pub(in crate::game) stockpile_capacity: Table<usize, f64>,

    // Single answers, which any guard for a city wipes.
    /// The city last asked about and what its Production would be with another
    /// kind of order. A menu prices many items in one city.
    pub(in crate::game) alternate_production: Cell<Option<(u32, OrderKind, f64)>>,
    /// Whether the citizens placed last might work other jobs if Trade Routes brought
    /// their city other Food.
    pub(in crate::game) placed_by_routes: Cell<bool>,
    /// Every unit flying a patrol, as `(owner, tile)`. Entering a tile asks
    /// whether an enemy fighter patrols it, so a flood asks it at every step.
    pub(in crate::game) air_patrols: RefCell<Option<AirPatrols>>,
    /// A mark for each name that might be a living city-state's.
    pub(in crate::game) city_state_names: Cell<Option<u64>>,
    /// The player last asked about and whom that player is at war with. A guard
    /// for a route search wipes it too.
    pub(in crate::game) war_mask_last: Cell<Option<(usize, u64)>>,
}

impl Clone for QueryTables {
    /// A copied board starts with every table shut: the guard lives on this one.
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// Something done to one table, or to it and the same table of another list.
trait Visit {
    fn table<K: Clone + Hash + Eq, V: Clone>(&self, table: &Table<K, V>, other: &Table<K, V>);
}

struct Open;
impl Visit for Open {
    #[inline(always)]
    fn table<K: Clone + Hash + Eq, V: Clone>(&self, table: &Table<K, V>, _: &Table<K, V>) {
        table.open();
    }
}

struct Shut;
impl Visit for Shut {
    #[inline(always)]
    fn table<K: Clone + Hash + Eq, V: Clone>(&self, table: &Table<K, V>, _: &Table<K, V>) {
        table.shut();
    }
}

struct Swap;
impl Visit for Swap {
    #[inline(always)]
    fn table<K: Clone + Hash + Eq, V: Clone>(&self, table: &Table<K, V>, other: &Table<K, V>) {
        debug_assert!(table.is_open(), "answers put where nothing wipes them");
        table.kept.swap(&other.kept);
    }
}

struct CopyFrom;
impl Visit for CopyFrom {
    #[inline(always)]
    fn table<K: Clone + Hash + Eq, V: Clone>(&self, table: &Table<K, V>, other: &Table<K, V>) {
        table.kept.borrow_mut().clone_from(&other.kept.borrow());
    }
}

impl QueryTables {
    /// `visit` every table whose sets are `wanted`, along with the same table of
    /// `other` (or of itself, for a visit that needs only one).
    #[inline(always)]
    fn each(&self, other: &Self, wanted: impl Fn(u8) -> bool, visit: impl Visit) {
        macro_rules! each_table {
            ($($table:ident: $sets:expr,)*) => {
                // Names every field: a table that is not in the list below does
                // not compile.
                let Self {
                    scopes: _,
                    alternate_production: _,
                    placed_by_routes: _,
                    air_patrols: _,
                    city_state_names: _,
                    war_mask_last: _,
                    $($table,)*
                } = self;
                $(if wanted(ALL | $sets) {
                    visit.table($table, &other.$table);
                })*
            };
        }
        each_table! {
            yields: CITY,
            before_routes: CITY,
            appeal: CITY | NEXT_CITY | ANY_DECK,
            tile_yields: TILES,
            tile_bonuses: TILES,
            empire_tiles: CITY | NEXT_CITY | ANY_DECK,
            district_yields: CITY,
            traversal: MOVEMENT,
            movement: MOVEMENT,
            builder_candidates: ALL,
            amenities: CITY | NEXT_CITY | LIKE_DECK,
            housing: CITY,
            purchase_price: ALL,
            worked_backlog: ALL,
            production_backlog: ALL,
            unit_territory_access: MOVEMENT,
            lux_alloc: CITY | NEXT_CITY | LIKE_DECK,
            lux_names: CITY | NEXT_CITY | ANY_DECK,
            housed_works: CITY | NEXT_CITY | LIKE_DECK,
            housed_pieces: CITY | NEXT_CITY,
            suzerain: CITY | MOVEMENT | NEXT_CITY,
            gw_slots: CITY,
            gw_housing: CITY,
            regional: CITY | NEXT_CITY | LIKE_DECK,
            powered: CITY | NEXT_CITY | LIKE_DECK,
            paid_to_governed: CITY | NEXT_CITY | ANY_DECK,
            national_parks: CITY | NEXT_CITY | ANY_DECK,
            regional_slots: CITY | NEXT_CITY | ANY_DECK,
            wonder_effects: CITY | NEXT_CITY | ANY_DECK,
            tourism: ALL,
            tourists_of: ALL,
            foreign_tourists: ALL,
            concert_audience: ALL,
            yield_extras: ALL,
            shortage: ALL,
            trade_ways: ALL,
            stockpile_capacity: ALL,
        }
    }

    /// Whether any guard is alive.
    #[inline]
    pub(in crate::game) fn any_open(&self) -> bool {
        self.scopes.get() != 0
    }

    /// Exchange the open tables in `set` with those put by in `saved`.
    #[inline]
    pub(in crate::game) fn swap(&self, saved: &Self, set: u8) {
        self.each(saved, |sets| sets & set != 0, Swap);
    }

    /// Forget what was put by in the tables of `set`.
    #[inline]
    pub(in crate::game) fn forget(&self, set: u8) {
        self.each(self, |sets| sets & set != 0, Shut);
    }
}

/// While it lives the game cannot change, and the tables of its set keep
/// answers. The guard that opened a table shuts it.
pub struct QueryMemo<'a> {
    game: &'a Game,
    /// [`ALL`], [`CITY`] or [`MOVEMENT`].
    set: u8,
    /// Which of [`CITY`] and [`MOVEMENT`] it opened: neither inside a guard that
    /// covers it.
    opened: u8,
}

impl QueryMemo<'_> {
    #[inline]
    pub(crate) fn is_outermost(&self) -> bool {
        self.opened != 0
    }

    #[inline(never)]
    fn open_tables(&self) {
        let tables = &self.game.memo;
        tables.scopes.set(tables.scopes.get() | self.opened);
        tables.each(tables, |sets| sets & self.set != 0, Open);
    }

    #[inline(never)]
    fn shut_tables(&self) {
        let tables = &self.game.memo;
        let still_open = tables.scopes.get() & !self.opened;
        tables.scopes.set(still_open);
        let ours = |sets| sets & self.set != 0 && sets & still_open == 0;
        tables.each(tables, ours, Shut);
        tables.war_mask_last.set(None);
        if self.opened & CITY != 0 {
            tables.alternate_production.set(None);
            tables.city_state_names.set(None);
            *tables.air_patrols.borrow_mut() = None;
        }
    }
}

impl Drop for QueryMemo<'_> {
    #[inline]
    fn drop(&mut self) {
        if self.opened != 0 {
            self.shut_tables();
        }
    }
}

impl Game {
    /// Keep every table while the guard lives.
    #[inline]
    pub fn query_memo(&self) -> QueryMemo<'_> {
        self.open_memo(ALL, CITY, CITY | MOVEMENT)
    }

    /// Keep only what a route search reads.
    #[inline]
    pub(crate) fn movement_query_memo(&self) -> QueryMemo<'_> {
        self.open_memo(MOVEMENT, MOVEMENT, MOVEMENT)
    }

    /// Keep only what city yields read. Leave `tile_yields` shut for queries
    /// that visit too few plots twice to pay for keeping them.
    #[inline]
    pub(crate) fn city_yields_query_memo(&self) -> QueryMemo<'_> {
        self.open_memo(CITY, CITY, CITY)
    }

    /// A guard for the tables of `set`, which stands for `scopes`. It opens
    /// nothing where a guard for `within` is alive.
    #[inline(always)]
    fn open_memo(&self, set: u8, within: u8, scopes: u8) -> QueryMemo<'_> {
        let open = self.memo.scopes.get();
        let opened = if open & within != 0 {
            0
        } else {
            scopes & !open
        };
        let memo = QueryMemo {
            game: self,
            set,
            opened,
        };
        if opened != 0 {
            memo.open_tables();
        }
        memo
    }

    /// A copy of the open tables that policy cards may change.
    pub(crate) fn copy_deck_tables(&self) -> QueryTables {
        let copy = QueryTables::default();
        copy.each(&self.memo, |sets| sets & LIKE_DECK != 0, CopyFrom);
        copy
    }

    /// Start the open tables that policy cards may change from `copy`, taken on
    /// a board where every card they read was the same.
    pub(crate) fn start_from_deck_tables(&self, copy: &QueryTables) {
        let tables = &self.memo;
        tables.each(copy, |sets| sets & LIKE_DECK != 0, CopyFrom);
    }

    /// Exchange the open tables that no policy card has a say in with `saved`.
    pub(crate) fn swap_deck_free_tables(&self, saved: &QueryTables) {
        self.memo.swap(saved, ANY_DECK);
    }

    /// The same of what plots yield, for a card without
    /// [`Self::card_effect_on_tiles`].
    pub(crate) fn swap_tile_tables(&self, saved: &QueryTables) {
        self.memo.swap(saved, TILES);
    }
}

#[cfg(test)]
mod tests;
