//! Ways through the mountains: the Mountain Tunnel and the Qhapaq Ñan.
//!
//! A mountain is closed to every unit, portal or not. A unit beside a portal
//! goes in and comes out beside that one or any other portal of the same
//! mountain range, which is as far as mountains touch mountains, and the whole
//! trip is one step. Going in costs what a road under the unit does, or
//! `MOVEMENT_PORTAL_COST` 2 where there is none; the way inside costs nothing;
//! coming out is free onto a road and costs what the ground does elsewhere.
//! `docs/FIDELITY.md`, "Mountain Tunnels are portals", has the live counts.
//!
//! A search reads a trip as one more neighbour of the tile it starts from, so
//! borders, stacking and zones of control are asked as for any other step. A
//! board without a portal, which is most, pays one lookup a search.

use super::*;

/// `MOVEMENT_PORTAL_COST`, for a unit that goes in from ground without a road.
const PORTAL_COST: f64 = 2.0;
/// How many boards keep their portals: a seat plans on a few at a time.
const KEPT_BOARDS: usize = 8;

/// A mountain range that has a portal.
struct Range {
    /// Its mountains, by tile index.
    peaks: Vec<u32>,
    /// Each tile beside one of its portals, with that portal, in map order.
    doors: Vec<(u32, u32)>,
}

/// The portals of a board and what they join.
pub(crate) struct Portals {
    /// The portals themselves, in map order.
    holes: Vec<u32>,
    ranges: Vec<Range>,
    /// By a tile beside a portal: the portal, and its range.
    beside: BTreeMap<u32, Vec<(u32, usize)>>,
    /// No trip is longer than this, in tiles.
    longest: i32,
}

struct KeptPortals {
    grid: crate::world::TileGridWeak,
    portals: Option<Arc<Portals>>,
}

thread_local! {
    static KEPT: std::cell::RefCell<Vec<KeptPortals>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl MovementTables {
    /// A mountain, whatever stands on it.
    fn is_peak(&self, tile: &Tile) -> bool {
        self.terrain_flags
            .get(tile.terrain.id() as usize)
            .is_some_and(|flags| flags & (MOV_T_UNKNOWN | MOV_T_PASSABLE | MOV_T_WATER) == 0)
    }

    fn is_portal(&self, tile: &Tile) -> bool {
        tile.improvement.is_some_and(|improvement| {
            self.portal_improvement
                .get(improvement.id() as usize)
                .is_some_and(|portal| *portal)
        }) && self.is_peak(tile)
    }
}

impl Portals {
    fn of(game: &Game) -> Option<Self> {
        let tables = movement_tables(&game.rules);
        let tiles = game.map.tiles.values().as_slice();
        let holes: Vec<u32> = (0..tiles.len())
            .filter(|&at| tables.is_portal(&tiles[at]))
            .map(|at| at as u32)
            .collect();
        if holes.is_empty() {
            return None;
        }
        let mut portals = Self {
            holes,
            ranges: Vec::new(),
            beside: BTreeMap::new(),
            longest: 0,
        };
        let mut seen = vec![false; tiles.len()];
        for &hole in &portals.holes {
            if std::mem::replace(&mut seen[hole as usize], true) {
                continue;
            }
            let mut range = Range {
                peaks: vec![hole],
                doors: Vec::new(),
            };
            let mut asked = 0;
            while let Some(&peak) = range.peaks.get(asked) {
                asked += 1;
                let is_hole = tables.is_portal(&tiles[peak as usize]);
                for &near in game.map.neighbor_indices(peak as usize).as_slice() {
                    if !tables.is_peak(&tiles[near as usize]) {
                        if is_hole {
                            range.doors.push((near, peak));
                        }
                    } else if !std::mem::replace(&mut seen[near as usize], true) {
                        range.peaks.push(near);
                    }
                }
            }
            range.doors.sort_unstable();
            let number = portals.ranges.len();
            for &(door, hole) in &range.doors {
                portals.beside.entry(door).or_default().push((hole, number));
            }
            // Twice the way from one door to the farthest is no less than the
            // way between any two.
            let pos = |&(door, _): &(u32, u32)| tiles[door as usize].pos;
            if let Some(first) = range.doors.first().map(pos) {
                let away = range.doors.iter().map(|door| game.wdist(first, pos(door)));
                portals.longest = portals.longest.max(2 * away.max().unwrap_or(0));
            }
            portals.ranges.push(range);
        }
        Some(portals)
    }

    /// No trip is longer than this, in tiles.
    pub(crate) fn longest(&self) -> i32 {
        self.longest
    }

    /// Every tile that decides where the portals lead: the mountains of each
    /// range that has one, and the tiles beside the portals.
    pub(crate) fn tiles(&self) -> impl Iterator<Item = u32> + '_ {
        let doors = |range: &Range| {
            range
                .doors
                .iter()
                .map(|&(door, _)| door)
                .collect::<Vec<_>>()
        };
        self.ranges
            .iter()
            .flat_map(move |range| range.peaks.iter().copied().chain(doors(range)))
    }

    /// The zones of `zones` with every two that a portal joins made one, for
    /// units that walk. `zones` numbers the tiles a unit can cross without a
    /// portal, 0 for those it cannot.
    pub(in crate::game) fn join(&self, zones: &[u32]) -> Vec<u32> {
        let mut into: BTreeMap<u32, u32> = BTreeMap::new();
        let root = |into: &BTreeMap<u32, u32>, mut zone: u32| {
            while let Some(&next) = into.get(&zone) {
                zone = next;
            }
            zone
        };
        for range in &self.ranges {
            let mut first = None;
            for &(door, _) in &range.doors {
                let zone = zones[door as usize];
                if zone == 0 {
                    continue;
                }
                let zone = root(&into, zone);
                let first = *first.get_or_insert(zone);
                let first = root(&into, first);
                if zone != first {
                    into.insert(zone.max(first), zone.min(first));
                }
            }
        }
        zones.iter().map(|&zone| root(&into, zone)).collect()
    }
}

impl Game {
    /// This board's portals; `None` where there are none.
    pub(crate) fn portals(&self) -> Option<Arc<Portals>> {
        let grid = &self.map.tiles;
        KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if let Some(at) = kept.iter().position(|board| board.grid.matches(grid)) {
                kept[..=at].rotate_right(1);
                return kept[0].portals.clone();
            }
            let tables = movement_tables(&self.rules);
            let tiles = grid.values().as_slice();
            // What was found a few writes ago holds if none of them made or
            // unmade a portal. Mountains themselves do not come and go.
            let still = |board: &KeptPortals| {
                board.grid.same_shape(grid)
                    && grid
                        .single_writes_since_state(board.grid.state_id())
                        .is_some_and(|writes| {
                            writes.iter().all(|&(_, _, pos)| {
                                pos.and_then(|pos| grid.index_of(pos)).is_some_and(|at| {
                                    let was = board.portals.as_ref().is_some_and(|portals| {
                                        portals.holes.binary_search(&(at as u32)).is_ok()
                                    });
                                    tables.is_portal(&tiles[at]) == was
                                })
                            })
                        })
            };
            let portals = match kept.iter().position(still) {
                Some(at) => kept[at].portals.clone(),
                None => Portals::of(self).map(Arc::new),
            };
            kept.truncate(KEPT_BOARDS - 1);
            kept.insert(
                0,
                KeptPortals {
                    grid: grid.weak_token(),
                    portals: portals.clone(),
                },
            );
            portals
        })
    }

    /// The tiles one trip takes `unit` to from the tile at index `from`, in
    /// map order. It says nothing of what stands there: ask that as of a
    /// neighbour. A tile right beside `from` is left to the ordinary step.
    ///
    /// Only the borders on the portals themselves are read, not those on the
    /// mountains between. Nobody goes in from the water or comes out on it: of
    /// 81 trips in 71 live games none did.
    pub(in crate::game) fn ways_through(
        &self,
        portals: &Portals,
        unit: &Unit,
        from: usize,
    ) -> Vec<usize> {
        let Some(holes) = portals.beside.get(&(from as u32)) else {
            return Vec::new();
        };
        let tables = movement_tables(&self.rules);
        let tiles = self.map.tiles.values().as_slice();
        if tables.is_water(&tiles[from]) || tables.unit_flags(unit.kind) & MOV_U_SEA != 0 {
            return Vec::new();
        }
        let open = |hole: u32| {
            let tile = &tiles[hole as usize];
            let owner = tile.owner_city.and_then(|city| self.cities.owner_of(city));
            self.borders_admit(unit, tile.pos, owner)
        };
        let mut ways: Vec<usize> = Vec::new();
        let mut entered: Vec<usize> = Vec::new();
        for &(hole, range) in holes {
            if entered.contains(&range) || !open(hole) {
                continue;
            }
            entered.push(range);
            for &(door, hole) in &portals.ranges[range].doors {
                let to = door as usize;
                if to != from
                    && !ways.contains(&to)
                    && !tables.is_water(&tiles[to])
                    && self.wdist_capped(tiles[from].pos, tiles[to].pos, 1) != 1
                    && open(hole)
                {
                    ways.push(to);
                }
            }
        }
        ways.sort_unstable();
        ways
    }

    /// Whether one trip takes `unit` from `from` to `to`, whatever is there.
    pub(super) fn portals_join(&self, unit: &Unit, from: Pos, to: Pos) -> bool {
        let index = |pos: Pos| self.map.tiles.index_of(pos);
        self.portals().is_some_and(|portals| {
            index(from).zip(index(to)).is_some_and(|(from, to)| {
                self.ways_through(&portals, unit, from)
                    .binary_search(&to)
                    .is_ok()
            })
        })
    }

    /// What a trip between two tiles that portals join costs.
    pub(in crate::game) fn trip_price(&self, terms: &StepTerms, from: &Tile, to: &Tile) -> f64 {
        let into = if from.road > 0 {
            road_price(from.road)
        } else {
            PORTAL_COST
        };
        if to.road > 0 {
            return into;
        }
        let tables = movement_tables(&self.rules);
        let is_city = || self.city_at(to.pos).is_some();
        into + self.ground_cost(tables, to, GroundWaivers::of(terms), is_city)
    }
}

#[cfg(test)]
mod tests;
