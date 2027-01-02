//! A player's own city mostly pays the same in the player's view as on the
//! board. Where it must, the view takes the board's yields instead of working
//! them out again.
//!
//! `CIVVIS_PUBLIC_RATE_AUDIT=1` checks each yield against a fresh one.

use super::*;

/// The board's answers for `pid`'s own cities. It opens only where nothing that
/// reaches a whole empire sets the view apart from the board.
pub(super) struct OwnCityBridge<'a> {
    board: &'a Game,
    pid: usize,
    /// The board's split of the luxuries' Amenities between the cities.
    luxuries: BTreeMap<u32, i64>,
    /// The cities whose Trade Routes may pay them otherwise in the view: those another
    /// player's route ends in, and those that send one the two may read differently.
    routed: Vec<u32>,
    /// Where the Temple of Artemis stands and how far it reaches, if only the
    /// board or only the view knows of it.
    unshared_temple: Option<(Pos, i32)>,
    /// The buildings of an Encampment beside the land pay it, and the view knows
    /// no other player's buildings.
    encampments_pay: bool,
    /// A bit for each tile already found to be the same on both.
    same_tiles: RefCell<Vec<u64>>,
}

impl<'a> OwnCityBridge<'a> {
    pub(super) fn open(
        board: &'a Game,
        view: &Game,
        pid: usize,
        hidden_unit_at_home: bool,
        walks_posts: bool,
        luxuries: Option<&BTreeMap<u32, i64>>,
    ) -> Option<Self> {
        if hidden_unit_at_home || board.game_mode("monopolies") {
            return None;
        }
        // What an alliance pays a city comes with a Trade Route, and each city
        // is asked about those. Only the Economic one's third level reaches
        // further: it shares what the ally earns as a Suzerain.
        if board.alliance_partner(pid, "economic", 3).is_some() {
            return None;
        }
        for minor in board.players.iter().filter(|m| m.is_city_state()) {
            let (led, seen_led) = (board.suzerain_of(minor.id), view.suzerain_of(minor.id));
            // A city-state that fell out of the player's sight is alive in the view,
            // and pays for its Envoys there.
            let unseen_fall = minor.alive != view.players[minor.id].alive;
            if (led == Some(pid) || seen_led == Some(pid)) && (led != seen_led || unseen_fall) {
                return None;
            }
            let envoys = board.envoys_at(pid, minor.id);
            if envoys != view.envoys_at(pid, minor.id)
                || (envoys > 0
                    && (unseen_fall
                        || board.is_at_war(pid, minor.id) != view.is_at_war(pid, minor.id)))
            {
                return None;
            }
        }
        let unshared_temple = match (
            board.cities.temple_of_artemis(),
            view.cities.temple_of_artemis(),
        ) {
            (known, seen) if known == seen => None,
            (Some(temple), None) | (None, Some(temple)) => {
                let wonder = board.rules.wonders.get("temple_artemis");
                let range = wonder.and_then(|w| w.effects.get("improvement_amenity_range"));
                Some((temple, range.map_or(0, |range| *range as i32)))
            }
            _ => return None,
        };
        // The view has the player's own routes alone, and of the cities they go to only what
        // the player knows. A route between two of its own cities is the same on both, but
        // for the Trading Posts on its way.
        let mut routed = Vec::new();
        for route in &board.routes {
            if route.owner != pid {
                routed.push(route.dest);
            }
            if board.cities.owner_of(route.origin) == Some(pid)
                && (walks_posts || view.cities.owner_of(route.dest) != Some(pid))
            {
                routed.push(route.origin);
            }
        }
        Some(Self {
            board,
            pid,
            luxuries: luxuries
                .cloned()
                .unwrap_or_else(|| board.luxury_split_in_memo(pid)),
            routed,
            unshared_temple,
            encampments_pay: board.encampments_pay_the_land(pid),
            same_tiles: RefCell::new(vec![0; board.map.tiles.len().div_ceil(64)]),
        })
    }

    /// Fills in each unknown yield that must be the board's. What the board kept
    /// of such a city goes to the view with it. Where only the Trade Routes may pay
    /// otherwise, the view has what the city makes ahead of them from the board.
    pub(super) fn take_the_boards_answers(
        &self,
        view: &Game,
        cities: &[u32],
        observed: &[crate::rules::Yields],
        view_luxuries: &BTreeMap<u32, i64>,
        mut board_kept: Option<&mut KeptDerivations>,
        known: &mut [Option<crate::rules::Yields>],
    ) {
        let share = |split: &BTreeMap<u32, i64>, cid| split.get(&cid).copied().unwrap_or(0);
        for ((&cid, &yields), known) in cities.iter().zip(observed).zip(known) {
            if known.is_some() || share(&self.luxuries, cid) != share(view_luxuries, cid) {
                continue;
            }
            let routes_pay_the_same = self.routes_pay_the_same(view, cid);
            let before_routes = if routes_pay_the_same {
                None
            } else {
                let before = self.board.memo.before_routes.get(&cid);
                match before.filter(|before| self.places_the_same(view, cid, *before)) {
                    None => continue,
                    before => before,
                }
            };
            if !self.land_pays_the_same(view, cid) {
                continue;
            }
            if let Some(before) = before_routes {
                view.memo.before_routes.keep(cid, before);
            } else {
                *known = Some(yields);
            }
            if let Some(held) = view.kept_derivations_for(self.pid) {
                let mut held = held.borrow_mut();
                if let Some(board_kept) = board_kept.as_deref_mut() {
                    board_kept.hand_city_over(cid, &mut held);
                } else if let Some(kept) = self.board.kept_derivations_for(self.pid) {
                    kept.borrow().copy_city_to(cid, &mut held);
                }
                if routes_pay_the_same {
                    held.yields.insert(cid, yields);
                }
                (held.luxuries.entry(self.pid)).or_insert_with(|| view_luxuries.clone());
            }
        }
    }

    /// Whether the citizens of `cid` work the same jobs in the view, as far as its Trade
    /// Routes have a say in that.
    fn places_the_same(&self, view: &Game, cid: u32, before: BeforeRoutes) -> bool {
        !before.placed_by_routes || self.board.routes_feed_as_on(view, cid)
    }

    /// Whether the view has the same land for `cid`.
    fn land_pays_the_same(&self, view: &Game, cid: u32) -> bool {
        let (board, pid) = (self.board, self.pid);
        let city = &board.cities[&cid];
        let tiles = board.map.tiles.values().as_slice();
        let seen = view.map.tiles.values().as_slice();
        let Some(beside) = board.map.cached_neighbor_indices() else {
            return false;
        };
        if tiles.len() != seen.len() {
            return false;
        }
        let mut same_tiles = self.same_tiles.borrow_mut();
        let mut same = |index: usize| {
            let (word, bit) = (index / 64, 1 << (index % 64));
            if same_tiles[word] & bit == 0 {
                if !self.shows(&tiles[index], &seen[index])
                    || self.pays_by_unseen_buildings(&tiles[index])
                {
                    return false;
                }
                same_tiles[word] |= bit;
            }
            true
        };
        // What the player built on others' land pays the Capital, and the view
        // may remember it as it was.
        let mut same_abroad = || {
            let mut built = board.players[pid].improved_abroad.iter();
            built.all(|at| board.map.tiles.index_of(*at).is_some_and(&mut same))
        };
        if board.city_has_palace(city) && !same_abroad() {
            return false;
        }
        let mut same_land = |at: &Pos| {
            board.map.tiles.index_of(*at).is_some_and(|index| {
                same(index)
                    && beside[index].as_slice().iter().all(|&n| same(n as usize))
                    && !self.reached_by_an_unshared_temple(*at, &tiles[index])
            })
        };
        city.owned_tiles.iter().all(&mut same_land)
            && (city.districts.0.iter()).all(|(_, at)| at.iter().all(&mut same_land))
            && city.wonders.values().all(&mut same_land)
    }

    /// Whether the routes from, to and through `cid` give it the same on both.
    fn routes_pay_the_same(&self, view: &Game, cid: u32) -> bool {
        self.board.passing_routes_pay_as_on(view, cid)
            && (!self.routed.contains(&cid) || self.board.routes_pay_as_on(view, cid))
    }

    /// Whether `seen` is `tile` as its city's owner sees it. A resource the
    /// owner has not discovered is left out, and pays no city of the owner's.
    fn shows(&self, tile: &crate::world::Tile, seen: &crate::world::Tile) -> bool {
        if tile.same_contents(seen) {
            return true;
        }
        let undiscovered = (tile.resource)
            .is_some_and(|resource| !self.board.resource_visible_to(self.pid, resource));
        if !undiscovered {
            return false;
        }
        let mut shown = *tile;
        shown.resource = None;
        shown.same_contents(seen)
    }

    /// Whether another player's Encampment or Entertainment Complex stands on `tile` and
    /// its buildings may pay the plots beside it: a Stadium pays an Ice Hockey Rink.
    fn pays_by_unseen_buildings(&self, tile: &crate::world::Tile) -> bool {
        let board = self.board;
        let is = |family| {
            (tile.district).is_some_and(|district| board.district_is_family(district, family))
        };
        ((self.encampments_pay && is(crate::name!("encampment")))
            || (is(crate::name!("entertainment_complex")) && board.is_beside_a_rink(tile.pos)))
            && tile.owner_city.and_then(|cid| board.cities.owner_of(cid)) != Some(self.pid)
    }

    /// Whether the Temple may pay this plot's improvement on one board only.
    fn reached_by_an_unshared_temple(&self, at: Pos, tile: &crate::world::Tile) -> bool {
        self.unshared_temple.is_some_and(|(temple, range)| {
            tile.improvement.is_some() && self.board.wdist(at, temple) <= range
        })
    }
}

impl KeptDerivations {
    /// Copies what is kept about one city to `to`.
    fn copy_city_to(&self, cid: u32, to: &mut Self) {
        fn copy<T: Clone>(from: &BTreeMap<u32, T>, to: &mut BTreeMap<u32, T>, cid: u32) {
            if let Some(kept) = from.get(&cid) {
                to.insert(cid, kept.clone());
            }
        }
        copy(&self.plans, &mut to.plans, cid);
        copy(&self.housing, &mut to.housing, cid);
        copy(&self.local_amenities, &mut to.local_amenities, cid);
        copy(&self.district_yields, &mut to.district_yields, cid);
    }

    /// Moves what is kept about one city, but for its yields, to `to`.
    fn hand_city_over(&mut self, cid: u32, to: &mut Self) {
        fn hand<T>(from: &mut BTreeMap<u32, T>, to: &mut BTreeMap<u32, T>, cid: u32) {
            if let Some(kept) = from.remove(&cid) {
                to.insert(cid, kept);
            }
        }
        hand(&mut self.plans, &mut to.plans, cid);
        hand(&mut self.housing, &mut to.housing, cid);
        hand(&mut self.local_amenities, &mut to.local_amenities, cid);
        hand(&mut self.district_yields, &mut to.district_yields, cid);
    }
}

impl Game {
    /// `pid`'s split of the luxuries' Amenities, kept for the query's length.
    pub(super) fn luxury_split_in_memo(&self, pid: usize) -> BTreeMap<u32, i64> {
        let split = || self.luxury_amenity_allocations_uncached(pid);
        self.memo.lux_alloc.remembered(pid, split)
    }

    /// With the audit on, each of `pid`'s own yields in `view`, and all that is
    /// kept beside them, must be what a fresh copy of the view works out.
    pub(super) fn audit_own_yields(
        &self,
        view: &Game,
        pid: usize,
        own: &[(u32, crate::rules::Yields)],
        kept: bool,
    ) {
        if public_rate_audit_enabled() {
            self.compare_own_yields(view, pid, own, kept);
        }
    }

    fn compare_own_yields(
        &self,
        view: &Game,
        pid: usize,
        own: &[(u32, crate::rules::Yields)],
        kept: bool,
    ) {
        let mut check = view.clone();
        if kept {
            check.keep_rival_yields(true);
            check.keep_own_yields(true);
        }
        let _memo = check.query_memo();
        for &(cid, yields) in own {
            let fresh = check.city_yields(cid);
            assert_eq!(
                yields, fresh,
                "CIVVIS_PUBLIC_RATE_AUDIT: turn {}, player {pid}, its own city {cid}",
                self.turn
            );
        }
        if !kept {
            return;
        }
        let split = check.luxury_amenity_allocations_uncached(pid);
        let (held, fresh) = (
            view.query_memo.own_yields.borrow(),
            check.query_memo.own_yields.borrow(),
        );
        assert!(held.luxuries.get(&pid).is_none_or(|held| *held == split));
        for (cid, plan) in &held.plans {
            assert_eq!(Some(plan), fresh.plans.get(cid));
        }
        for (cid, housing) in &held.housing {
            assert_eq!(Some(housing), fresh.housing.get(cid));
        }
        for (cid, amenities) in &held.local_amenities {
            assert_eq!(Some(amenities), fresh.local_amenities.get(cid));
        }
        for (cid, districts) in &held.district_yields {
            // A view that took what its city makes ahead of the routes places no citizens, and
            // keeps a district only when something asks for it: often some of them, not all.
            let all = fresh.district_yields.get(cid);
            for district in districts {
                assert!(
                    all.is_some_and(|all| all.contains(district)),
                    "CIVVIS_PUBLIC_RATE_AUDIT: turn {}, player {pid}, its own city {cid} keeps \
                     {district:?}, afresh {all:?}",
                    self.turn
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
