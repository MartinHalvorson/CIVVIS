//! A sheet of separate round boards. Only the paired rim hexes join them.
//! Saves carry the zone count and radius. The graph and labels both come
//! from the same ordered gates, including when a save is reopened.

use super::*;
use crate::shared_sort::SharedSort;
use std::sync::{Arc, OnceLock};

#[derive(Serialize)]
pub struct Zone {
    pub center: Pos,
    /// No tile of the zone is more steps than this from its center.
    pub radius: i32,
    /// The square of its radius as a circle, in tiles. Every tile this near
    /// the center is ground, and past it only a gate is.
    pub core: i32,
    pub gates: Vec<Gate>,
}

#[derive(Serialize)]
pub struct Gate {
    /// One-based number printed on the map.
    pub to: usize,
    pub tiles: Vec<Pos>,
}

fn translate(p: Pos, from: Pos, to: Pos) -> Pos {
    (p.0 - from.0 + to.0, p.1 - from.1 + to.1)
}

/// How far from the center a tile is as the crow flies, squared.
fn crow((q, r): Pos) -> i32 {
    q * q + q * r + r * r
}

/// The largest circle whose every tile is within `radius` steps of its center.
fn round_core(radius: i32) -> i32 {
    3 * radius * radius / 4
}

/// The outermost tiles of a round zone, in order round it. Each one touches
/// the next, and each has a side that leads off the board.
fn round_rim(radius: i32) -> Vec<Pos> {
    let core = round_core(radius);
    let mut rim: Vec<Pos> = hex::disk((0, 0), radius)
        .into_iter()
        .filter(|&p| crow(p) <= core && hex::neighbors(p).iter().any(|&n| crow(n) > core))
        .collect();
    let behind = |(q, r): Pos| r < 0 || (r == 0 && q < 0);
    rim.sort_by_shared(|&a, &b| {
        let turn = b.0 * a.1 - a.0 * b.1;
        behind(a).cmp(&behind(b)).then(turn.cmp(&0))
    });
    rim
}

/// `round` zones are what is built. A save from before 2026-12-29 has
/// hexagons, whose gates lie on the ring of tiles `radius` steps out.
fn zones(count: usize, radius: i32, round: bool) -> (i32, i32, Vec<Zone>) {
    let columns = (1..=count).find(|&c| c * c >= count).unwrap_or(1);
    let rows = count.div_ceil(columns);
    let (core, ring) = if round {
        (round_core(radius), round_rim(radius))
    } else {
        ((radius - 1).pow(2), hex::ring((0, 0), radius))
    };
    // A circle is as wide as it is high, and a row is lower than a tile is wide.
    let across = if round { core.isqrt() } else { radius };
    let (pitch_x, pitch_y) = (2 * across + 6, 2 * radius + 6);
    let width = columns as i32 * pitch_x;
    let height = rows as i32 * pitch_y;
    let exits = count.saturating_sub(1);
    let lanes = (ring.len() / exits.max(1)).min(5);
    let zones = (0..count)
        .map(|zone| {
            let x = (zone % columns) as i32 * pitch_x + pitch_x / 2;
            let y = (zone / columns) as i32 * pitch_y + pitch_y / 2;
            let center = hex::offset_to_axial(x, y);
            let gates = (0..exits)
                .map(|i| {
                    let mid = (i * ring.len() + exits / 2) / exits;
                    let tiles = (0..lanes)
                        .map(|lane| {
                            let offset = (mid + ring.len() + lane - lanes / 2) % ring.len();
                            translate(ring[offset], (0, 0), center)
                        })
                        .collect();
                    Gate {
                        to: (zone + i + 1) % count + 1,
                        tiles,
                    }
                })
                .collect();
            Zone {
                center,
                radius,
                core,
                gates,
            }
        })
        .collect();
    (width, height, zones)
}

impl WorldMap {
    /// Just one round board, to roll the terrain on before opening the gates.
    pub fn portal_template(count: usize, radius: i32) -> (Self, Zone) {
        // Laid alone it has the sheet to itself, with its center where the
        // first of many has it.
        let (width, height, _) = zones(1, radius, true);
        let first = zones(count, radius, true).2.remove(0);
        let tiles = hex::disk(first.center, radius)
            .into_iter()
            .filter(|&p| crow(translate(p, first.center, (0, 0))) <= first.core)
            .map(Tile::new)
            .collect();
        (
            Self::from_parts(
                TileGrid::from_tiles(width, height, tiles),
                Topology::Rectangle,
                None,
            ),
            first,
        )
    }

    pub fn repeat_zone(template: &Self, count: usize, radius: i32) -> (Self, Vec<Pos>) {
        let (width, height, layout) = zones(count, radius, true);
        let mut tiles = Vec::with_capacity(template.tiles.len() * count);
        let mut centers = Vec::new();
        for (i, zone) in layout.iter().enumerate() {
            centers.push(zone.center);
            for &source in template.tiles.values() {
                let mut tile = source;
                tile.pos = translate(source.pos, layout[0].center, zone.center);
                tile.continent = source.continent.map(|_| i);
                tiles.push(tile);
            }
        }
        let topology = Topology::Portals {
            zones: count as u16,
            radius: radius as u16,
            round: true,
        };
        (
            Self::from_parts(TileGrid::from_tiles(width, height, tiles), topology, None),
            centers,
        )
    }

    pub fn portal_zones(&self) -> Option<&[Zone]> {
        self.portals.as_ref().map(|map| map.zones.as_slice())
    }
}

pub(super) struct PortalMap {
    zones: Vec<Zone>,
    // At most one outward edge is replaced at any one rim tile.
    links: BTreeMap<Pos, (usize, Pos)>,
    // In zone order, then by position relative to the zone's center.
    order: Vec<usize>,
    rank: Vec<usize>,
    rows: Vec<OnceLock<Row>>,
}

struct Row {
    distance: Vec<u16>,
    near: Vec<u32>,
}

const NEAR: i32 = 6;

impl PortalMap {
    pub(super) fn build(tiles: &TileGrid, topology: Topology) -> Option<Arc<Self>> {
        let Topology::Portals {
            zones: count,
            radius,
            round,
        } = topology
        else {
            return None;
        };
        let count = usize::from(count);
        if count == 0 || radius == 0 || tiles.len() < count || !tiles.len().is_multiple_of(count) {
            return None;
        }
        let (_, _, zones) = zones(count, i32::from(radius), round);
        let mut links = BTreeMap::new();
        for (i, zone) in zones.iter().enumerate() {
            for gate in &zone.gates {
                let dest = &zones[gate.to - 1];
                let back = &dest.gates[(i + count - gate.to) % count];
                for (&a, &b) in gate.tiles.iter().zip(&back.tiles) {
                    let heading = hex::neighbors(a)
                        .iter()
                        .position(|p| !tiles.contains_key(p))?;
                    links.insert(a, (heading, b));
                }
            }
        }
        let per_zone = tiles.len() / count;
        let mut order = Vec::with_capacity(tiles.len());
        let mut rank = vec![0; tiles.len()];
        let first: Vec<_> = tiles
            .keys()
            .copied()
            .filter(|&p| hex::distance(p, zones[0].center) <= i32::from(radius))
            .collect();
        if first.len() != per_zone {
            return None;
        }
        for zone in &zones {
            for &pos in &first {
                let index = tiles.index_of(translate(pos, zones[0].center, zone.center))?;
                rank[index] = order.len();
                order.push(index);
            }
        }
        let rows = (0..per_zone).map(|_| OnceLock::new()).collect();
        Some(Arc::new(Self {
            zones,
            links,
            order,
            rank,
            rows,
        }))
    }

    pub(super) fn link(&self, pos: Pos) -> Option<(usize, Pos)> {
        self.links.get(&pos).copied()
    }

    /// Numbering gates by cyclic offset makes shifting all zone numbers by
    /// one a graph symmetry. A breadth-first search from the corresponding
    /// tile of zone 1 therefore serves every zone, including paths that take
    /// a shortcut through a third board. Keep only the short rings in walk
    /// order for the many small sight, city and combat disks.
    fn row(&self, map: &WorldMap, from: Pos) -> Option<(&Row, usize)> {
        let rank = self.rank[map.tiles.index_of(from)?];
        let local = rank % self.rows.len();
        let row = self.rows[local].get_or_init(|| {
            let start = self.order[local];
            let mut distance = vec![u16::MAX; self.order.len()];
            let mut queue = Vec::with_capacity(self.order.len());
            queue.push(start as u32);
            distance[start] = 0;
            let mut next = 0;
            let mut near = 0;
            while next < queue.len() {
                let at = queue[next] as usize;
                next += 1;
                if i32::from(distance[at]) <= NEAR {
                    near = next;
                }
                for &index in map.adjacency_indices[at].as_slice() {
                    if distance[index as usize] == u16::MAX {
                        distance[index as usize] = distance[at] + 1;
                        queue.push(index);
                    }
                }
            }
            queue.truncate(near);
            queue.shrink_to_fit();
            Row {
                distance,
                near: queue,
            }
        });
        Some((row, rank - local))
    }

    pub(super) fn distance(&self, map: &WorldMap, a: Pos, b: Pos) -> i32 {
        let (Some((row, base)), Some(index)) = (self.row(map, a), map.tiles.index_of(b)) else {
            return hex::distance(a, b);
        };
        let target = (self.rank[index] + self.order.len() - base) % self.order.len();
        i32::from(row.distance[self.order[target]])
    }

    pub(super) fn visit(
        &self,
        map: &WorldMap,
        center: Pos,
        radius: i32,
        mut visit: impl FnMut(Pos, i32) -> bool,
    ) -> bool {
        let Some((row, base)) = self.row(map, center) else {
            return false;
        };
        let tiles = map.tiles.values().as_slice();
        let mut check = |i: usize| {
            let distance = i32::from(row.distance[i]);
            if distance > radius {
                return false;
            }
            let index = self.order[(self.rank[i] + base) % self.order.len()];
            visit(tiles[index].pos, distance)
        };
        if radius <= NEAR {
            row.near.iter().any(|&i| check(i as usize))
        } else {
            (0..tiles.len()).any(check)
        }
    }

    pub(super) fn disk(&self, map: &WorldMap, center: Pos, radius: i32, ring: bool) -> Vec<Pos> {
        let mut out = Vec::new();
        self.visit(map, center, radius, |p, d| {
            if !ring || d == radius {
                out.push(p);
            }
            false
        });
        out.sort_unstable();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game saved on hexagons comes back on them, with every gate where it
    /// was: the save names no outline.
    #[test]
    fn a_save_from_before_round_zones_keeps_its_gates() {
        let (count, radius) = (6, 13);
        let (width, height, layout) = zones(count, radius, false);
        let mut tiles = Vec::new();
        for zone in &layout {
            assert_eq!((zone.core, zone.gates.len()), (12 * 12, 5));
            let rim: Vec<Pos> = zone.gates.iter().flat_map(|g| g.tiles.clone()).collect();
            assert!(rim.iter().all(|&p| hex::distance(p, zone.center) == radius));
            tiles.extend(
                hex::disk(zone.center, radius)
                    .into_iter()
                    .filter(|p| {
                        crow(translate(*p, zone.center, (0, 0))) <= zone.core || rim.contains(p)
                    })
                    .map(Tile::new),
            );
        }
        let topology: Topology =
            serde_json::from_str(r#"{"portals":{"zones":6,"radius":13}}"#).unwrap();
        let map = WorldMap::from_parts(TileGrid::from_tiles(width, height, tiles), topology, None);
        let zones = map.portal_zones().expect("the gates open");
        for (i, zone) in zones.iter().enumerate() {
            for gate in &zone.gates {
                let back = zones[gate.to - 1].gates.iter().find(|g| g.to == i + 1);
                for (&a, &b) in gate.tiles.iter().zip(&back.unwrap().tiles) {
                    assert_eq!(map.distance(a, b), 1);
                }
            }
        }
    }

    /// The tiles of a round rim touch, all the way round.
    #[test]
    fn a_round_rim_is_one_ring() {
        for radius in 3..40 {
            let rim = round_rim(radius);
            for (i, &p) in rim.iter().enumerate() {
                assert_eq!(hex::distance(p, rim[(i + 1) % rim.len()]), 1, "{radius}");
            }
        }
    }
}
