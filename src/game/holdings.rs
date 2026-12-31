//! What an empire holds of each resource: what its cities have connected, and
//! what its city-states, its Great Merchants and its deals add or take away.

use super::*;
use crate::world::{TileBits, TileGrid};
use std::cell::RefCell;
use std::sync::Weak;

/// Copies of each resource, one row to a kind.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Copies(Vec<(Name, i32)>);

impl Copies {
    #[inline]
    pub(super) fn of(&self, resource: Name) -> i32 {
        let row = self.0.iter().find(|(kind, _)| *kind == resource);
        row.map_or(0, |&(_, copies)| copies)
    }

    fn add(&mut self, resource: Name, copies: i32) {
        match self.0.iter_mut().find(|(kind, _)| *kind == resource) {
            Some((_, held)) => *held += copies,
            None => self.0.push((resource, copies)),
        }
    }

    fn kinds(&self) -> impl Iterator<Item = Name> + '_ {
        self.0.iter().map(|&(kind, _)| kind)
    }
}

/// A resource on a seat's land, connected or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Deposit {
    pub(super) city: u32,
    /// Where its tile is in the grid.
    pub(super) tile: usize,
    pub(super) resource: Name,
}

/// What a seat's land holds, seen or not.
#[derive(Debug, PartialEq)]
struct Land {
    /// The copies that its cities have connected.
    connected: Arc<Copies>,
    /// City by city, in the order of the tiles each owns.
    deposits: Arc<[Deposit]>,
}

/// Whose land was looked over: the seat's cities, each with the tiles it owns.
#[derive(PartialEq, Eq)]
struct LandKey {
    rules: usize,
    cities: u64,
    seat: usize,
}

/// [`Land`] as looked over once.
struct KeptLand {
    key: LandKey,
    /// Keeps the address in `key` from being given to other rules.
    _rules: Weak<crate::rules::Rules>,
    /// The state of the grid on which `land` is known to hold.
    tiles: u64,
    /// The tiles that were read.
    read: TileBits,
    land: Land,
}

impl KeptLand {
    /// Whether none of the tiles read has been opened for writing on the way to
    /// `grid` as it is now, and if so, remember that it holds here.
    #[inline]
    fn still_holds(&mut self, grid: &TileGrid) -> bool {
        let now = grid.state_id();
        if self.tiles == now {
            return true;
        }
        let Some(written) = grid.single_writes_since_state(self.tiles) else {
            return false;
        };
        let mut written = written.iter().filter_map(|&(_, _, at)| grid.index_of(at?));
        if written.any(|index| self.read.contains(index)) {
            return false;
        }
        self.tiles = now;
        true
    }
}

/// What a seat holds, source by source.
pub(super) struct Holdings<'g> {
    game: &'g Game,
    seat: usize,
    /// Connected on its own land.
    own: Arc<Copies>,
    /// Connected on the land of each city-state it is Suzerain of.
    clients: Vec<Arc<Copies>>,
    /// Connected on the land of the city-state whose luxuries Amani shares.
    amani: Option<Arc<Copies>>,
    /// What Great Merchants left, and what deals bring less what they take.
    besides: Copies,
}

impl Holdings<'_> {
    /// How many copies of a luxury the seat has, or of a bonus resource. Amani
    /// shares one of each kind, and only with a seat that has none.
    pub(super) fn copies(&self, resource: Name) -> i32 {
        let mut copies = self.without_city_states(resource);
        let mut least = 0;
        if self.game.resource_visible_to(self.seat, resource) {
            let clients = self.clients.iter().map(|land| land.of(resource));
            copies += clients.sum::<i32>();
            let shared = (self.amani.as_ref()).is_some_and(|land| land.of(resource) > 0);
            least = i32::from(shared);
        }
        // A seat may owe more than it has left: the host counts that as none.
        (copies.max(least) + self.game.luxury_adjustment(self.seat, resource)).max(0)
    }

    fn without_city_states(&self, resource: Name) -> i32 {
        let seen = self.game.resource_visible_to(self.seat, resource);
        let own = if seen { self.own.of(resource) } else { 0 };
        own + self.besides.of(resource)
    }

    /// What the seat may use or trade: a strategic resource's stockpile, and
    /// the copies of any other.
    pub(super) fn available(&self, resource: Name) -> i32 {
        if self.game.is_strategic(resource) {
            self.game.whole_stockpile(self.seat, resource)
        } else {
            self.copies(resource)
        }
    }

    /// The kinds of luxury it has at least one copy of.
    pub(super) fn luxuries(&self) -> BTreeSet<Name> {
        let lands = self.clients.iter().chain(&self.amani);
        let kinds = lands.flat_map(|land| land.kinds());
        let kinds = kinds.chain(self.own.kinds()).chain(self.besides.kinds());
        let told = self.game.observed_luxury_adjustments.keys();
        let told = told.filter(|(seat, _)| *seat == self.seat);
        let kinds = kinds.chain(told.map(|&(_, kind)| kind));
        let held = |kind: &Name| self.game.is_luxury(*kind) && self.copies(*kind) > 0;
        kinds.filter(held).collect()
    }

    /// The kinds of bonus resource it has a copy of, but for its city-states'.
    pub(super) fn bonus_resources(&self) -> impl Iterator<Item = Name> + '_ {
        let kinds = self.own.kinds().chain(self.besides.kinds());
        kinds.filter(|&kind| self.game.is_bonus(kind) && self.without_city_states(kind) > 0)
    }
}

impl Game {
    pub(super) fn holdings(&self, seat: usize) -> Holdings<'_> {
        let clients = self.suzerained_minors(seat).into_iter();
        let amani = self.amani_city_state_for_effect(seat, "luxury_resources");
        let mut besides = Copies::default();
        for (luxury, copies) in self.merchant_luxuries(seat) {
            besides.add(luxury, copies);
        }
        for (given, got) in self.running_deals(seat) {
            for (resource, copies) in &given.resources {
                besides.add(Name::new(resource), -copies);
            }
            for (resource, copies) in &got.resources {
                besides.add(Name::new(resource), *copies);
            }
        }
        Holdings {
            game: self,
            seat,
            own: self.connected_resources(seat),
            clients: clients
                .map(|minor| self.connected_resources(minor))
                .collect(),
            amani: amani.map(|(_, minor)| self.connected_resources(minor)),
            besides,
        }
    }

    /// [`Holdings::available`] for one resource alone. A caller with several to
    /// ask about takes the [`Holdings`].
    pub fn resource_access_count(&self, seat: usize, resource: &str) -> i32 {
        let Some((&resource, _)) = self.rules.resources.get_key_value(resource) else {
            return 0;
        };
        if self.is_strategic(resource) {
            self.whole_stockpile(seat, resource)
        } else {
            self.holdings(seat).copies(resource)
        }
    }

    /// Improved copies for the Monopolies and Corporations mode: the seat's own
    /// and its city-states', without deals and Great Merchants.
    pub fn controlled_resource_count(&self, seat: usize, resource: &str) -> i32 {
        let Some((&resource, _)) = self.rules.resources.get_key_value(resource) else {
            return 0;
        };
        if !self.resource_visible_to(seat, resource) {
            return 0;
        }
        let clients = self.suzerained_minors(seat).into_iter();
        let lands = clients.chain([seat]);
        lands
            .map(|land| self.connected_resources(land).of(resource))
            .sum()
    }

    /// Copies connected on the seat's own land, once it can see the resource.
    pub fn connected_resource_count(&self, seat: usize, resource: &str) -> i32 {
        if !self.resource_visible_to(seat, resource) {
            return 0;
        }
        self.connected_resources(seat).of(Name::new(resource))
    }

    /// The luxuries the seat still has a copy of from land of its own or from
    /// a Great Merchant, after what it traded away. What a city-state or a deal
    /// brings is not among them.
    pub(super) fn luxuries_of_their_own(&self, seat: usize) -> Vec<Name> {
        self.exportable_luxuries(seat).kinds().collect()
    }

    /// The same count before collapsing each kind to a single entry.
    pub(super) fn exportable_luxuries(&self, seat: usize) -> Copies {
        let land = self.connected_resources(seat);
        let luxuries = land.0.iter().filter(|(kind, _)| self.is_luxury(*kind));
        let mut own = Copies(luxuries.copied().collect());
        for (luxury, copies) in self.merchant_luxuries(seat) {
            own.add(luxury, copies);
        }
        for (given, _) in self.running_deals(seat) {
            for (resource, copies) in &given.resources {
                own.add(Name::new(resource), -copies);
            }
        }
        own.0.retain(|&(_, copies)| copies > 0);
        own
    }

    /// What each running deal of the seat takes from it, and what it brings.
    fn running_deals(&self, seat: usize) -> impl Iterator<Item = (&DealItems, &DealItems)> {
        let running = self.active_trade_deals.iter();
        let running = running.filter(|deal| deal.ends > self.turn);
        running.filter_map(move |deal| {
            if deal.from == seat {
                Some((&deal.offer, &deal.request))
            } else if deal.to == seat {
                Some((&deal.request, &deal.offer))
            } else {
                None
            }
        })
    }

    /// What the seat's cities have connected, seen or not.
    pub(super) fn connected_resources(&self, seat: usize) -> Arc<Copies> {
        self.with_land(seat, |land| Arc::clone(&land.connected))
    }

    /// Every resource on the seat's land, for a caller that would otherwise look
    /// at each tile of it.
    pub(super) fn deposits_on_land(&self, seat: usize) -> Arc<[Deposit]> {
        self.with_land(seat, |land| Arc::clone(&land.deposits))
    }

    /// `take` from the seat's [`Land`], which is kept while its cities and the
    /// tiles they own are as they were.
    fn with_land<R>(&self, seat: usize, take: impl FnOnce(&Land) -> R) -> R {
        /// Room for the board and the views taken of it, which share the table.
        const WAYS: usize = 4;
        const SETS_LOG2: u32 = 6;
        thread_local! {
            static KEPT: RefCell<Vec<[Option<KeptLand>; WAYS]>> = RefCell::new(
                std::iter::repeat_with(Default::default)
                    .take(1 << SETS_LOG2)
                    .collect(),
            );
        }
        let grid = &self.map.tiles;
        if grid.state_id() == 0 {
            return take(&self.look_over_land(seat).0);
        }
        let key = LandKey {
            rules: Arc::as_ptr(&self.rules) as usize,
            cities: self.cities.with_vision_stamps(|stamps| stamps.owned(seat)),
            seat,
        };
        KEPT.with(|kept| {
            // The stamp of its cities is a hash already, and tells seats apart.
            let set = &mut kept.borrow_mut()[(key.cities >> (64 - SETS_LOG2)) as usize];
            for kept in set.iter_mut().flatten() {
                if kept.key == key && kept.still_holds(grid) {
                    debug_assert_eq!(kept.land, self.look_over_land(seat).0);
                    return take(&kept.land);
                }
            }
            let (land, read) = self.look_over_land(seat);
            let taken = take(&land);
            set.rotate_right(1);
            set[0] = Some(KeptLand {
                key,
                _rules: Arc::downgrade(&self.rules),
                tiles: grid.state_id(),
                read,
                land,
            });
            taken
        })
    }

    /// The seat's [`Land`], and the tiles read for it.
    fn look_over_land(&self, seat: usize) -> (Land, TileBits) {
        let grid = &self.map.tiles;
        let mut connected = Copies::default();
        let mut deposits = Vec::new();
        let mut read = TileBits::with_capacity(grid.len());
        self.cities.with_ids_for_owner(seat, |cids| {
            for city in cids.iter().map(|cid| &self.cities[cid]) {
                for &at in &city.owned_tiles {
                    let index = grid.index_of(at).expect("a city's land is on the map");
                    read.insert(index);
                    let tile = &grid.values().as_slice()[index];
                    let Some(resource) = tile.resource else {
                        continue;
                    };
                    deposits.push(Deposit {
                        city: city.id,
                        tile: index,
                        resource,
                    });
                    if self.tile_connects_resource(tile, resource, at == city.pos) {
                        connected.add(resource, 1);
                    }
                }
            }
        });
        let land = Land {
            connected: Arc::new(connected),
            deposits: deposits.into(),
        };
        (land, read)
    }

    /// Copies of a luxury the host counts for the seat beyond this board's own.
    fn luxury_adjustment(&self, seat: usize, luxury: Name) -> i32 {
        if self.observed_luxury_adjustments.is_empty() {
            return 0;
        }
        let told = self.observed_luxury_adjustments.get(&(seat, luxury));
        told.copied().unwrap_or(0)
    }

    /// Take the host's count of `pid`'s Luxuries: every kind not in `copies`
    /// is one it holds none of. Kept as the difference from this board's own
    /// count, so call it once the tiles, city-states and Great People stand.
    pub(crate) fn observe_luxuries(&mut self, pid: usize, copies: &BTreeMap<Name, i32>) {
        Arc::make_mut(&mut self.observed_luxury_adjustments).retain(|(seat, _), _| *seat != pid);
        let held = self.holdings(pid);
        let kinds = self.rules.resources.keys().copied();
        let luxuries = kinds.filter(|&kind| self.is_luxury(kind));
        let differences = luxuries.map(|luxury| {
            let told = copies.get(&luxury).copied().unwrap_or(0);
            ((pid, luxury), told - held.copies(luxury))
        });
        let differences: Vec<_> = differences.filter(|(_, more)| *more != 0).collect();
        Arc::make_mut(&mut self.observed_luxury_adjustments).extend(differences);
    }

    fn whole_stockpile(&self, seat: usize, resource: Name) -> i32 {
        self.strategic_stockpile(seat, resource).floor().max(0.0) as i32
    }

    pub(super) fn is_luxury(&self, resource: Name) -> bool {
        self.is_of_class(resource, "luxury")
    }

    pub(super) fn is_bonus(&self, resource: Name) -> bool {
        self.is_of_class(resource, "bonus")
    }

    fn is_strategic(&self, resource: Name) -> bool {
        self.is_of_class(resource, "strategic")
    }

    fn is_of_class(&self, resource: Name, class: &str) -> bool {
        let spec = self.rules.resources.get_interned(resource);
        spec.is_some_and(|spec| spec.class == class)
    }
}

#[cfg(test)]
mod tests;
