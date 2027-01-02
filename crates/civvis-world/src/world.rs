//! Tiles and the world map (mirrors civvis/world.py).
use crate::shared_sort::SharedSort;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Index;

use crate::name::Name;
use crate::sphere::trig;
use crate::{hex, Pos};

mod folded;
mod portals;
mod ruler;
mod tile_lookup;
pub use folded::{FoldedGround, FoldedMemory};
use portals::PortalMap;
pub use portals::Zone as PortalZone;
pub use ruler::Ruler;
pub use tile_lookup::TileLookup;

pub type WriteLogSlice<'a> = &'a [(u64, u64, Option<Pos>)];

/// A district site that has been placed but has not finished construction.
/// Placement locks both the chosen district and its production cost.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct DistrictFoundation {
    pub district: Name,
    pub cost: f64,
}

/// `Copy`: every field is plain data (names are interned), so the map's tile
/// vector copies as one block when a game cloned to look ahead first writes
/// a tile — the Loyalty forecast founds a city on such a clone for every
/// site it prices — and drops without visiting each tile.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Tile {
    pub pos: Pos,
    pub terrain: Name,
    /// An external partial-map reconstruction may let pathfinding probe a tile
    /// whose terrain is still `unknown`. This is an explicit planning prior,
    /// separate from the terrain fact, and is never set by ordinary map
    /// generation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assumed_traversable: bool,
    /// The sea's half of the same prior: an `unknown` tile at the edge of
    /// water the seat has charted, which a ship may plan toward. Kept apart
    /// from `assumed_traversable` because that flag is what a LAND unit reads
    /// as passable ground — and `come_ashore` deliberately keeps the land army
    /// out of the water, which it cannot do for fog that has no domain yet.
    /// Set only by the Civilization VI mirror's frontier growth, never by map
    /// generation, so a native world's ships behave exactly as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assumed_navigable: bool,
    pub feature: Option<Name>,
    pub hills: bool,
    pub resource: Option<Name>,
    pub improvement: Option<Name>,
    /// Owner of an improvement when no city owns its ground.
    /// Airstrips keep their own owner on neutral land. Older saves and
    /// ordinary generated ground have no independent ownership observation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub improvement_owner: Option<usize>,
    /// Improvements and ordinary districts stop producing yields while
    /// pillaged. City/Encampment defenses keep their dedicated damage state.
    #[serde(default)]
    pub pillaged: bool,
    pub district: Option<Name>,
    /// Placed districts occupy their tile and count against district limits,
    /// but do not grant completed-district yields or abilities.
    #[serde(default)]
    pub district_foundation: Option<DistrictFoundation>,
    #[serde(default)]
    pub wonder: Option<Name>,
    /// A wonder under way here, or a Canal the Panama Canal will bring. It
    /// holds the tile, and gives nothing until it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wonder_foundation: Option<Name>,
    pub owner_city: Option<u32>,
    #[serde(default)]
    /// River segments on this hex's six edges, in `hex::DIRS` order.
    /// Shared edges are mirrored on both neighboring tiles.
    pub river_edges: [bool; 6],
    /// The host's own answer to "is this plot riverside" (`Plot:IsRiver`), kept
    /// apart from the edges: a segment whose Firaxis holder is an unrevealed
    /// neighbour is on none of this tile's `river_edges`, yet the plot IS
    /// riverside for housing, fresh water and district adjacency. Read by
    /// [`Tile::has_river`]; a crossing still needs the edge. Not serialised
    /// while false, so a generated world's save bytes — and the platform
    /// digests `mapgen` pins over them — are untouched by a flag only a
    /// mirrored board ever sets.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub riverside: bool,
    /// Coastal cliff segments on this hex's six shared edges. Like rivers,
    /// cliff edges are mirrored onto the neighboring tile so saves and
    /// observations remain self-contained.
    #[serde(default)]
    pub cliff_edges: [bool; 6],
    #[serde(default)]
    // Route level, the shipped PlacementValue ladder: 0 none, 1 Ancient,
    // 2 Medieval, 3 Industrial, 4 Modern, 5 Railroad.
    pub road: u8,
    /// The level of a road that a nuclear blast or the sea pillaged, 0 for
    /// none. `road` is 0 until it is whole again, so nobody gains by it.
    #[serde(default, skip_serializing_if = "no_route")]
    pub pillaged_road: u8,
    /// Stock Civ VI continent region, zero-based. Water has no continent.
    #[serde(default)]
    pub continent: Option<usize>,
    /// Permanent Faith added by Great Bath flood mitigation.
    #[serde(default)]
    pub disaster_faith: f64,
    /// Permanent Food and Production a disaster left behind. Gathering Storm
    /// pays for the damage its storms do with fertility, so a tile that keeps
    /// being hit ends up better than it started.
    #[serde(default)]
    pub disaster_food: f64,
    #[serde(default)]
    pub disaster_production: f64,
    /// Permanent Science and Culture an eruption left in its Volcanic Soil.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub disaster_science: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub disaster_culture: u8,
    /// Whether this tile is currently suffering a drought's -1 Food effect.
    #[serde(default)]
    pub drought: bool,
    /// Gathering Storm coastal-lowland elevation band (1–3 meters). Zero
    /// means this tile is not vulnerable to sea-level rise.
    #[serde(default)]
    pub coastal_lowland: u8,
    /// A flooded lowland is unusable until its city completes a Flood Barrier.
    #[serde(default)]
    pub flooded: bool,
    /// Submerged lowlands are permanently converted to Coast.
    #[serde(default)]
    pub submerged: bool,
    /// Submerged, and land units still walk here without embarking, as they do
    /// until it changes hands (docs/FIDELITY.md, "Sunk land is still walked").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub still_walked: bool,
    /// Whether a Builder ever planted Woods here (`Plot:HasFeatureBeenAdded`). What
    /// grows on such a tile is second growth: clearing it pays nothing, and Conservation
    /// adds no Appeal to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second_growth: bool,
    /// CPL plot property SUK_JAHAZI, belonging to these Fishing Boats across
    /// pillage, repair and transfer. An ordinary rebuild clears it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub jahazi_boats: bool,
    /// Turn through which a nuclear accident's fallout makes the tile yieldless.
    #[serde(default)]
    pub fallout_until: u32,
    /// The storm class currently passing over this tile, if any. Storms drift
    /// for three turns, so the marker moves with the system rather than
    /// belonging to the tile.
    #[serde(default)]
    pub storm: Option<Name>,
}

fn no_route(level: &u8) -> bool {
    *level == 0
}

fn is_zero(count: &u8) -> bool {
    *count == 0
}

impl Tile {
    /// The finished district here, unless it is pillaged: what the game means by
    /// a district "beside" a tile. A pillaged one counts for nothing there.
    pub fn working_district(&self) -> Option<Name> {
        self.district.filter(|_| !self.pillaged)
    }

    /// A district or a wonder is laid out here and not finished.
    #[inline]
    pub fn is_a_building_site(&self) -> bool {
        self.district_foundation.is_some() || self.wonder_foundation.is_some()
    }

    /// The tile passes to `city`, or to nobody. The game works out afresh who
    /// may enter it, so sunk land that was walked is sea from then on.
    pub fn change_hands(&mut self, city: Option<u32>) {
        self.still_walked &= self.owner_city == city;
        self.owner_city = city;
    }

    /// Its road is pillaged, if it has one.
    #[inline]
    pub fn pillage_road(&mut self) {
        if self.road > 0 {
            self.pillaged_road = std::mem::take(&mut self.road);
        }
    }

    /// A new road of that level, over a pillaged one too.
    #[inline]
    pub fn build_road(&mut self, level: u8) {
        self.road = level;
        self.pillaged_road = 0;
    }

    /// A number for all that can pay somebody for this tile: for every field but `pos`,
    /// roads and a passing storm.
    pub fn paying_key(&self) -> u64 {
        let still = Tile {
            road: 0,
            pillaged_road: 0,
            storm: None,
            ..*self
        };
        let silt = [
            still.disaster_faith,
            still.disaster_food,
            still.disaster_production,
        ];
        let parts = still.packed().into_iter().chain(silt.map(f64::to_bits));
        let key = parts.fold(0u64, |key, part| {
            (key.rotate_left(5) ^ part).wrapping_mul(0x517c_c1b7_2722_0a95)
        });
        key ^ (key >> 32)
    }

    /// Whether every field but `pos` is the same. Nearly every pair asked about
    /// is, so on a CPU we read all of them before the first branch.
    #[inline]
    pub fn same_contents(&self, other: &Tile) -> bool {
        const LUA: bool = cfg!(all(target_arch = "wasm32", feature = "embedded-orders"));
        self.compare_contents::<LUA>(other)
    }

    #[inline]
    fn compare_contents<const LUA: bool>(&self, other: &Tile) -> bool {
        let matched = if LUA {
            self.same_unpacked(other)
        } else {
            let (ours, theirs) = (self.packed(), other.packed());
            (ours.iter().zip(&theirs)).fold(0, |all, (a, b)| all | (a ^ b)) == 0
        };
        if !matched {
            return false;
        }
        let silt = |tile: &Tile| {
            [
                tile.disaster_faith,
                tile.disaster_food,
                tile.disaster_production,
            ]
        };
        let (ours, theirs) = (silt(self), silt(other));
        if LUA {
            // Most boards have no silt. Avoid converting six doubles to bit pairs.
            ours == theirs || ours.map(f64::to_bits) == theirs.map(f64::to_bits)
        } else {
            ours.map(f64::to_bits) == theirs.map(f64::to_bits) || ours == theirs
        }
    }

    /// Lua has to assemble every packed word by hand and emulate both the
    /// XOR and the OR on each half. Compare the same fields in place. The
    /// foundation cost still compares by its bits, including the sign of zero.
    fn same_unpacked(&self, other: &Tile) -> bool {
        let site = |tile: &Tile| {
            tile.district_foundation
                .map(|site| (site.district, site.cost.to_bits()))
        };
        macro_rules! same {
            ($($field:ident),+) => {{
                let Tile {
                    pos: _, district_foundation: _,
                    disaster_faith: _, disaster_food: _, disaster_production: _,
                    $($field,)+
                } = self;
                $(*$field == other.$field &&)+ site(self) == site(other)
            }};
        }
        same!(
            terrain,
            assumed_traversable,
            assumed_navigable,
            feature,
            hills,
            resource,
            improvement,
            improvement_owner,
            pillaged,
            district,
            wonder,
            wonder_foundation,
            owner_city,
            river_edges,
            riverside,
            cliff_edges,
            road,
            pillaged_road,
            continent,
            disaster_science,
            disaster_culture,
            drought,
            coastal_lowland,
            flooded,
            submerged,
            still_walked,
            second_growth,
            jahazi_boats,
            fallout_until,
            storm
        )
    }

    /// Every field but `pos` and the silt, whose zeros have two spellings.
    ///
    /// ★★ SMALL FIELDS STAND HERE IN THE ORDER THE COMPILER LAYS THEM OUT, by
    /// size and then as declared, so that it reads eight bytes at once.
    /// `small_fields_lie_side_by_side` holds the two orders together.
    #[inline]
    fn packed(&self) -> [u64; 13] {
        let Tile {
            pos: _,
            terrain,
            assumed_traversable,
            assumed_navigable,
            feature,
            hills,
            resource,
            improvement,
            improvement_owner,
            pillaged,
            district,
            district_foundation,
            wonder,
            wonder_foundation,
            owner_city,
            river_edges: [r0, r1, r2, r3, r4, r5],
            riverside,
            cliff_edges: [c0, c1, c2, c3, c4, c5],
            road,
            pillaged_road,
            continent,
            disaster_faith: _,
            disaster_food: _,
            disaster_production: _,
            disaster_science,
            disaster_culture,
            drought,
            coastal_lowland,
            flooded,
            submerged,
            still_walked,
            second_growth,
            jahazi_boats,
            fallout_until,
            storm,
        } = *self;
        let name = |name: Option<Name>| name.map_or(0, |name| name.slot() as u16);
        let names = |names: [u16; 4]| {
            let [a, b, c, d] = names.map(u16::to_le_bytes);
            u64::from_le_bytes([a[0], a[1], b[0], b[1], c[0], c[1], d[0], d[1]])
        };
        let flags = |flags: [bool; 8]| u64::from_le_bytes(flags.map(u8::from));
        let index = |index: Option<usize>| index.map_or(u64::MAX, |index| index as u64);
        let (site, cost) = match district_foundation {
            Some(site) => (site.district.slot() as u64, site.cost.to_bits()),
            None => (0, 0),
        };
        [
            index(improvement_owner),
            index(continent),
            owner_city.map_or(u64::MAX, u64::from),
            site,
            cost,
            u64::from(fallout_until),
            flags([r0, r1, r2, r3, r4, r5, c0, c1]),
            u64::from(u32::from_le_bytes([c2, c3, c4, c5].map(u8::from))),
            names([
                terrain.slot() as u16,
                name(feature),
                name(resource),
                name(improvement),
            ]),
            names([
                name(district),
                name(wonder),
                name(wonder_foundation),
                name(storm),
            ]),
            flags([
                assumed_traversable,
                assumed_navigable,
                hills,
                pillaged,
                riverside,
                drought,
                flooded,
                submerged,
            ]),
            u64::from(u32::from_le_bytes([
                u8::from(still_walked),
                u8::from(second_growth),
                u8::from(jahazi_boats),
                road,
            ])),
            u64::from(u32::from_le_bytes([
                pillaged_road,
                disaster_science,
                disaster_culture,
                coastal_lowland,
            ])),
        ]
    }
}

impl PartialEq for Tile {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.pos == other.pos && self.same_contents(other)
    }
}

/// Last tile state actually observed by one player. `owner` is snapshotted
/// separately because a tile stores its owning city ID, while ownership of
/// that city can change outside the observer's current vision.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct RememberedTile {
    pub tile: Tile,
    pub owner: Option<usize>,
    #[serde(default)]
    pub seen_turn: u32,
}

#[inline]
fn next_tile_memory_epoch() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How many writes a memory can name. Late in a game a player who shares an ally's sight sees
/// more than a hundred tiles change from one turn to the next, and a view whose player's
/// memory cannot name them is built from the whole map.
const TILE_MEMORY_WRITE_LOG: usize = 512;

/// JSON cannot directly encode tuple-keyed maps. Keep fast position lookup at
/// runtime while serializing player map memory as a stable list of snapshots.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(from = "Vec<RememberedTile>", into = "Vec<RememberedTile>")]
pub struct TileMemory {
    tiles: std::sync::Arc<BTreeMap<Pos, RememberedTile>>,
    /// When each remembered tile was last actually looked at.
    ///
    /// This moves every turn while the tiles themselves almost never do, so
    /// it is kept out of the shared map. Restamping it in place would copy
    /// every remembered tile — a few hundred hexes, each with its own
    /// strings — which is most of what refreshing a seat's map used to cost.
    ///
    /// Wrapped in `Arc` so cloning a `Game` shares the stamp table until a
    /// visibility refresh actually updates a turn stamp.
    stamps: std::sync::Arc<crate::fast_map::FastMap<Pos, u32>>,
    /// Sorted `(pos, resource)` pairs in `tiles` whose `tile.resource.is_some()`.
    /// Decision-view hidden-resource redaction filters on `resource` before
    /// touching `self.tiles` or `self.overrides`.
    resource_positions: std::sync::Arc<Vec<(Pos, Name)>>,
    /// Sparse sorted overlay of updated or newly added entries (for example,
    /// unrevealed strategic resources stripped in a decision view, or small
    /// visibility updates on a shared view). Keeping small updates here lets a
    /// decision view share `self.tiles` via `Arc::clone` instead of
    /// deep-cloning and dropping the whole BTreeMap.
    overrides: Option<std::sync::Arc<Vec<(Pos, RememberedTile)>>>,
    /// Count of positions in `overrides` that are not present in `tiles`.
    overrides_new_count: usize,
    /// Sparse sorted overlay of updated `seen_turn` stamps when `stamps` is
    /// shared (`Arc::strong_count > 1`), avoiding cloning `FastMap<Pos, u32>`
    /// on disposable planning views.
    stamp_overrides: Option<std::sync::Arc<Vec<(Pos, u32)>>>,
    /// Monotonic version advancing whenever `tiles` or `overrides` changes,
    /// while staying unchanged across `mark_seen` / `mark_seen_many`.
    content_epoch: u64,
    /// Recent `(epoch, Option<Pos>)` content writes (`None` = bulk/reset),
    /// letting decision-view caching patch only changed remembered tiles.
    writes: std::sync::Arc<Vec<(u64, Option<Pos>)>>,
}

const MAX_TILE_MEMORY_OVERRIDES: usize = 128;
const MAX_TILE_STAMP_OVERRIDES: usize = 256;

pub struct TileMemoryIter<'a> {
    inner: std::iter::Peekable<std::collections::btree_map::Iter<'a, Pos, RememberedTile>>,
    overrides: &'a [(Pos, RememberedTile)],
    ov_idx: usize,
    remaining: usize,
}

impl<'a> Iterator for TileMemoryIter<'a> {
    type Item = (&'a Pos, &'a RememberedTile);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.overrides.is_empty() {
            let item = self.inner.next()?;
            self.remaining = self.remaining.saturating_sub(1);
            return Some(item);
        }
        let item = match (self.inner.peek().copied(), self.overrides.get(self.ov_idx)) {
            (Some((inner_pos, _)), Some(ov_entry)) => match inner_pos.cmp(&ov_entry.0) {
                std::cmp::Ordering::Less => self.inner.next()?,
                std::cmp::Ordering::Equal => {
                    self.inner.next();
                    self.ov_idx += 1;
                    (&ov_entry.0, &ov_entry.1)
                }
                std::cmp::Ordering::Greater => {
                    self.ov_idx += 1;
                    (&ov_entry.0, &ov_entry.1)
                }
            },
            (Some(_), None) => self.inner.next()?,
            (None, Some(ov_entry)) => {
                self.ov_idx += 1;
                (&ov_entry.0, &ov_entry.1)
            }
            (None, None) => return None,
        };
        self.remaining = self.remaining.saturating_sub(1);
        Some(item)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for TileMemoryIter<'_> {}

impl PartialEq for TileMemory {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let fast_stamps = self.stamp_overrides.is_none() && other.stamp_overrides.is_none();
        if fast_stamps
            && !(std::sync::Arc::ptr_eq(&self.stamps, &other.stamps)
                || *self.stamps == *other.stamps)
        {
            return false;
        }
        if fast_stamps && self.overrides.is_none() && other.overrides.is_none() {
            return std::sync::Arc::ptr_eq(&self.tiles, &other.tiles)
                || *self.tiles == *other.tiles;
        }
        self.iter().zip(other.iter()).all(|((p1, t1), (p2, t2))| {
            p1 == p2 && t1 == t2 && (fast_stamps || self.seen_turn(p1) == other.seen_turn(p2))
        })
    }
}

impl TileMemory {
    #[inline]
    pub fn len(&self) -> usize {
        self.tiles.len() + self.overrides_new_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.overrides_new_count == 0
    }

    #[inline]
    pub fn contains_key(&self, pos: &Pos) -> bool {
        // Every remembered position is tracked in `stamps` or `stamp_overrides`
        // (and entries are never individually removed), so querying the O(1)
        // stamp index avoids walking `BTreeMap<Pos, RememberedTile>`.
        self.stamps.contains_key(pos)
            || self.stamp_overrides.as_deref().is_some_and(|ov| {
                !ov.is_empty()
                    && *pos >= ov[0].0
                    && *pos <= ov[ov.len() - 1].0
                    && ov.binary_search_by_key(pos, |&(p, _)| p).is_ok()
            })
    }

    #[inline]
    pub fn get(&self, pos: &Pos) -> Option<&RememberedTile> {
        if let Some(ov) = self.overrides.as_deref() {
            if !ov.is_empty() && *pos >= ov[0].0 && *pos <= ov[ov.len() - 1].0 {
                if let Ok(i) = ov.binary_search_by_key(pos, |&(p, _)| p) {
                    return Some(&ov[i].1);
                }
            }
        }
        self.tiles.get(pos)
    }

    #[inline]
    pub fn iter(&self) -> TileMemoryIter<'_> {
        TileMemoryIter {
            inner: self.tiles.iter().peekable(),
            overrides: self.overrides.as_deref().map_or(&[], Vec::as_slice),
            ov_idx: 0,
            remaining: self.len(),
        }
    }

    #[inline]
    pub fn values(&self) -> impl Iterator<Item = &RememberedTile> + '_ {
        self.iter().map(|(_, tile)| tile)
    }

    #[inline]
    pub fn keys(&self) -> impl Iterator<Item = &Pos> + '_ {
        self.iter().map(|(pos, _)| pos)
    }

    /// Whether any remembered tile still carries a resource matching `is_hidden`.
    pub fn has_hidden_resource(&self, mut is_hidden: impl FnMut(Name) -> bool) -> bool {
        let has_overrides = self.overrides.is_some();
        for &(pos, res) in self.resource_positions.iter() {
            if !is_hidden(res) {
                continue;
            }
            if !has_overrides {
                return true;
            }
            if self
                .get(&pos)
                .is_some_and(|entry| entry.tile.resource.is_some_and(&mut is_hidden))
            {
                return true;
            }
        }
        false
    }

    /// Redact hidden resources into the sparse overlay without cloning `self.tiles`.
    pub fn redact_resources(&mut self, mut is_hidden: impl FnMut(Name) -> bool) {
        if self.resource_positions.is_empty() {
            return;
        }
        let mut redacted: Vec<(Pos, RememberedTile)> = Vec::new();
        let has_overrides = self.overrides.is_some();
        for &(pos, res) in self.resource_positions.iter() {
            if !is_hidden(res) {
                continue;
            }
            if has_overrides {
                if let Some(&entry) = self.get(&pos) {
                    if entry.tile.resource.is_some_and(&mut is_hidden) {
                        let mut copy = entry;
                        copy.tile.resource = None;
                        redacted.push((pos, copy));
                    }
                }
            } else if let Some(&entry) = self.tiles.get(&pos) {
                let mut copy = entry;
                copy.tile.resource = None;
                redacted.push((pos, copy));
            }
        }
        if redacted.is_empty() {
            return;
        }
        if let Some(prev) = self.overrides.as_deref() {
            let mut merged = Vec::with_capacity(prev.len() + redacted.len());
            let (mut i, mut j) = (0usize, 0usize);
            while i < prev.len() && j < redacted.len() {
                match prev[i].0.cmp(&redacted[j].0) {
                    std::cmp::Ordering::Less => {
                        merged.push(prev[i]);
                        i += 1;
                    }
                    std::cmp::Ordering::Greater => {
                        merged.push(redacted[j]);
                        j += 1;
                    }
                    std::cmp::Ordering::Equal => {
                        merged.push(redacted[j]);
                        i += 1;
                        j += 1;
                    }
                }
            }
            merged.extend_from_slice(&prev[i..]);
            merged.extend_from_slice(&redacted[j..]);
            self.overrides = Some(std::sync::Arc::new(merged));
        } else {
            self.overrides = Some(std::sync::Arc::new(redacted));
        }
        self.record_content_write(None);
    }

    #[inline]
    pub fn content_epoch(&self) -> u64 {
        self.content_epoch
    }

    /// Positions whose remembered tile content changed since `epoch`, or `None`
    /// when history has wrapped, been bulk-reset, or starts at an empty epoch.
    pub fn writes_since(&self, epoch: u64) -> Option<Vec<Pos>> {
        if epoch == self.content_epoch {
            return Some(Vec::new());
        }
        if epoch == 0 {
            return None;
        }
        let at = self.writes.iter().rposition(|&(seen, _)| seen == epoch)?;
        self.writes[at + 1..].iter().map(|&(_, pos)| pos).collect()
    }

    #[inline]
    fn record_content_write(&mut self, at: Option<Pos>) {
        let epoch = next_tile_memory_epoch();
        self.content_epoch = epoch;
        if at.is_none() {
            if std::sync::Arc::strong_count(&self.writes) > 1 {
                self.writes = std::sync::Arc::new(vec![(epoch, None)]);
            } else {
                let log = std::sync::Arc::make_mut(&mut self.writes);
                log.clear();
                log.push((epoch, None));
            }
            return;
        }
        let log = std::sync::Arc::make_mut(&mut self.writes);
        if log.len() >= TILE_MEMORY_WRITE_LOG {
            log.drain(..TILE_MEMORY_WRITE_LOG / 2);
        }
        log.push((epoch, at));
    }

    fn record_content_write_batch(&mut self, positions: &[Pos]) {
        if positions.is_empty() {
            return;
        }
        if positions.len() > TILE_MEMORY_WRITE_LOG / 2 {
            self.record_content_write(None);
            return;
        }
        let epoch = next_tile_memory_epoch();
        self.content_epoch = epoch;
        let log = std::sync::Arc::make_mut(&mut self.writes);
        if log.len() + positions.len() > TILE_MEMORY_WRITE_LOG {
            let drop_n = (log.len() + positions.len() - TILE_MEMORY_WRITE_LOG)
                .max(TILE_MEMORY_WRITE_LOG / 2)
                .min(log.len());
            log.drain(..drop_n);
        }
        let last = positions.len() - 1;
        for (i, &pos) in positions.iter().enumerate() {
            log.push((if i == last { epoch } else { 0 }, Some(pos)));
        }
    }

    /// Fold any sparse overlay into `self.tiles` before mutating `self.tiles`.
    fn materialize_overrides(&mut self) {
        if let Some(ov) = self.overrides.take() {
            self.overrides_new_count = 0;
            let tile_map = std::sync::Arc::make_mut(&mut self.tiles);
            let rp = std::sync::Arc::make_mut(&mut self.resource_positions);
            for &(pos, tile) in ov.iter() {
                tile_map.insert(pos, tile);
                match tile.tile.resource {
                    None => {
                        if let Ok(i) = rp.binary_search_by_key(&pos, |&(p, _)| p) {
                            rp.remove(i);
                        }
                    }
                    Some(res) => match rp.binary_search_by_key(&pos, |&(p, _)| p) {
                        Ok(i) => rp[i].1 = res,
                        Err(i) => rp.insert(i, (pos, res)),
                    },
                }
            }
        }
    }

    fn materialize_stamp_overrides(&mut self) {
        if let Some(ov) = self.stamp_overrides.take() {
            let stamps = std::sync::Arc::make_mut(&mut self.stamps);
            for &(pos, turn) in ov.iter() {
                stamps.insert(pos, turn);
            }
        }
    }

    /// Upsert sorted, deduplicated `(Pos, u32)` stamp updates into either
    /// `stamp_overrides` (when `self.stamps` is shared and total fits) or
    /// directly into `self.stamps`.
    fn apply_sorted_stamp_updates(&mut self, updates: &[(Pos, u32)]) {
        if updates.is_empty() {
            return;
        }
        let existing_len = self.stamp_overrides.as_deref().map_or(0, Vec::len);
        if std::sync::Arc::strong_count(&self.stamps) > 1
            && existing_len + updates.len() <= MAX_TILE_STAMP_OVERRIDES
        {
            if let Some(prev) = self.stamp_overrides.as_deref() {
                let mut merged = Vec::with_capacity(prev.len() + updates.len());
                let (mut i, mut j) = (0usize, 0usize);
                while i < prev.len() && j < updates.len() {
                    match prev[i].0.cmp(&updates[j].0) {
                        std::cmp::Ordering::Less => {
                            merged.push(prev[i]);
                            i += 1;
                        }
                        std::cmp::Ordering::Greater => {
                            merged.push(updates[j]);
                            j += 1;
                        }
                        std::cmp::Ordering::Equal => {
                            merged.push(updates[j]);
                            i += 1;
                            j += 1;
                        }
                    }
                }
                merged.extend_from_slice(&prev[i..]);
                merged.extend_from_slice(&updates[j..]);
                self.stamp_overrides = Some(std::sync::Arc::new(merged));
            } else {
                self.stamp_overrides = Some(std::sync::Arc::new(updates.to_vec()));
            }
            return;
        }
        self.materialize_stamp_overrides();
        let stamps = std::sync::Arc::make_mut(&mut self.stamps);
        for &(pos, turn) in updates {
            stamps.insert(pos, turn);
        }
    }

    /// Restamp remembered tiles, in map order, that look as they did.
    pub fn mark_seen_on(&mut self, sightings: &[(Pos, u32)]) {
        debug_assert!(sightings.windows(2).all(|pair| pair[0].0 < pair[1].0));
        debug_assert!(sightings.iter().all(|(pos, _)| self.contains_key(pos)));
        self.apply_sorted_stamp_updates(sightings);
    }

    /// The turn a tile was last seen on, or zero for one never seen.
    #[inline]
    pub fn seen_turn(&self, position: &Pos) -> u32 {
        if let Some(ov) = self.stamp_overrides.as_deref() {
            if !ov.is_empty() && *position >= ov[0].0 && *position <= ov[ov.len() - 1].0 {
                if let Ok(i) = ov.binary_search_by_key(position, |&(p, _)| p) {
                    return ov[i].1;
                }
            }
        }
        self.stamps.get(position).copied().unwrap_or_default()
    }

    #[inline]
    fn stamp_for_save(&self, position: &Pos) -> Option<u32> {
        if let Some(ov) = self.stamp_overrides.as_deref() {
            if !ov.is_empty() && *position >= ov[0].0 && *position <= ov[ov.len() - 1].0 {
                if let Ok(i) = ov.binary_search_by_key(position, |&(p, _)| p) {
                    return Some(ov[i].1);
                }
            }
        }
        self.stamps.get(position).copied()
    }

    /// Note that a remembered tile was looked at again. Cheap: it does not
    /// touch the shared map, and avoids cloning `stamps` when already stamped.
    #[inline]
    pub fn mark_seen(&mut self, position: Pos, turn: u32) {
        if self
            .stamp_for_save(&position)
            .is_some_and(|last| last != turn)
        {
            self.apply_sorted_stamp_updates(&[(position, turn)]);
        }
    }

    /// Batch version of [`Self::mark_seen`] that clones `stamps` at most once
    /// across an entire visibility refresh, or absorbs small updates into
    /// `stamp_overrides` when `stamps` is shared.
    pub fn mark_seen_many(&mut self, positions: impl Iterator<Item = Pos>, turn: u32) {
        if std::sync::Arc::strong_count(&self.stamps) > 1 {
            thread_local! {
                static MARK_SEEN_DIRTY: std::cell::RefCell<Vec<(Pos, u32)>> =
                    const { std::cell::RefCell::new(Vec::new()) };
            }
            let mut dirty = MARK_SEEN_DIRTY.with(|cell| {
                let mut v = std::mem::take(&mut *cell.borrow_mut());
                v.clear();
                v
            });
            // `keys(tiles ∪ overrides) == keys(stamps ∪ stamp_overrides)` holds
            // as an invariant across every `TileMemory` mutation, so probing
            // `stamp_overrides` + `stamps` checks both membership and current
            // turn in O(1) without ever walking `BTreeMap<Pos, RememberedTile>`.
            if let Some(ov) = self.stamp_overrides.as_deref().filter(|ov| !ov.is_empty()) {
                let ov_lo = ov[0].0;
                let ov_hi = ov[ov.len() - 1].0;
                for pos in positions {
                    if pos >= ov_lo && pos <= ov_hi {
                        if let Ok(i) = ov.binary_search_by_key(&pos, |&(p, _)| p) {
                            if ov[i].1 != turn {
                                dirty.push((pos, turn));
                            }
                            continue;
                        }
                    }
                    if self.stamps.get(&pos).is_some_and(|&last| last != turn) {
                        dirty.push((pos, turn));
                    }
                }
            } else {
                for pos in positions {
                    if self.stamps.get(&pos).is_some_and(|&last| last != turn) {
                        dirty.push((pos, turn));
                    }
                }
            }
            if !dirty.is_empty() {
                if self.stamp_overrides.as_deref().map_or(0, Vec::len) + dirty.len()
                    <= MAX_TILE_STAMP_OVERRIDES
                {
                    if !dirty.windows(2).all(|w| w[0].0 < w[1].0) {
                        dirty.sort_unstable_by_key_shared(|&(p, _)| p);
                        dirty.dedup_by_key(|&mut (p, _)| p);
                    }
                    self.apply_sorted_stamp_updates(&dirty);
                } else {
                    self.materialize_stamp_overrides();
                    let stamps = std::sync::Arc::make_mut(&mut self.stamps);
                    for &(pos, t) in &dirty {
                        stamps.insert(pos, t);
                    }
                }
            }
            dirty.clear();
            MARK_SEEN_DIRTY.with(|cell| *cell.borrow_mut() = dirty);
            return;
        }
        self.materialize_stamp_overrides();
        let mut iter = positions;
        while let Some(position) = iter.next() {
            if self.stamps.get(&position).is_some_and(|&last| last != turn) {
                let stamps = std::sync::Arc::make_mut(&mut self.stamps);
                if let Some(last) = stamps.get_mut(&position) {
                    *last = turn;
                }
                for pos in iter {
                    if let Some(last) = stamps.get_mut(&pos) {
                        if *last != turn {
                            *last = turn;
                        }
                    }
                }
                break;
            }
        }
    }

    /// Record what a tile looks like now.
    pub fn remember(&mut self, position: Pos, tile: RememberedTile, turn: u32) {
        if std::sync::Arc::strong_count(&self.tiles) > 1
            && self.overrides.as_deref().map_or(0, Vec::len) < MAX_TILE_MEMORY_OVERRIDES
        {
            self.remember_many(vec![(position, tile)], turn);
            return;
        }
        self.materialize_overrides();
        self.materialize_stamp_overrides();
        let old_res = self
            .tiles
            .get(&position)
            .and_then(|prev| prev.tile.resource);
        let new_res = tile.tile.resource;
        std::sync::Arc::make_mut(&mut self.tiles).insert(position, tile);
        std::sync::Arc::make_mut(&mut self.stamps).insert(position, turn);
        if old_res != new_res {
            let rp = std::sync::Arc::make_mut(&mut self.resource_positions);
            match (rp.binary_search_by_key(&position, |&(p, _)| p), new_res) {
                (Ok(i), None) => {
                    rp.remove(i);
                }
                (Ok(i), Some(res)) => {
                    rp[i].1 = res;
                }
                (Err(i), Some(res)) => {
                    rp.insert(i, (position, res));
                }
                (Err(_), None) => {}
            }
        }
        self.record_content_write(Some(position));
    }

    /// Batch version of [`Self::remember`] that clones each `Arc` map at most
    /// once, or records small updates in the sparse overlay when `self.tiles`
    /// is shared (e.g. inside a disposable decision view).
    pub fn remember_many(&mut self, mut tiles: Vec<(Pos, RememberedTile)>, turn: u32) {
        if tiles.is_empty() {
            return;
        }
        let existing_ov_len = self.overrides.as_deref().map_or(0, Vec::len);
        if std::sync::Arc::strong_count(&self.tiles) > 1
            && existing_ov_len + tiles.len() <= MAX_TILE_MEMORY_OVERRIDES
        {
            type RememberScratch = (Vec<Pos>, Vec<(Pos, u32)>);
            thread_local! {
                static REMEMBER_SCRATCH: std::cell::RefCell<RememberScratch> =
                    const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
            }
            let (mut written_positions, mut stamp_updates) = REMEMBER_SCRATCH.with(|cell| {
                let (mut wp, mut su) = std::mem::take(&mut *cell.borrow_mut());
                wp.clear();
                su.clear();
                (wp, su)
            });
            let track_positions = tiles.len() <= TILE_MEMORY_WRITE_LOG / 2;
            if track_positions {
                written_positions.extend(tiles.iter().map(|&(p, _)| p));
            }
            // Fast-path already-strictly-sorted unique batches (the common case
            // from `refresh_visibility_snapshot_inner`) without sorting or
            // copying every 176-byte `RememberedTile`.
            let deduped = if tiles.windows(2).all(|w| w[0].0 < w[1].0) {
                tiles
            } else {
                // Sort stably so any duplicate position keeps its last entry
                // (matching `BTreeMap::insert`).
                tiles.sort_by_key_shared(|&(p, _)| p);
                let mut out: Vec<(Pos, RememberedTile)> = Vec::with_capacity(tiles.len());
                for entry in tiles {
                    if let Some(last) = out.last_mut() {
                        if last.0 == entry.0 {
                            *last = entry;
                            continue;
                        }
                    }
                    out.push(entry);
                }
                out
            };
            let mut res_changes: Vec<(Pos, Option<Name>)> = Vec::new();
            stamp_updates.reserve(deduped.len());
            let mut added_new_no_prev = 0usize;
            let has_prev_overrides = self.overrides.is_some();
            for &(pos, tile) in &deduped {
                let prev_entry = if has_prev_overrides {
                    self.get(&pos)
                } else {
                    let hit = self.tiles.get(&pos);
                    if hit.is_none() {
                        added_new_no_prev += 1;
                    }
                    hit
                };
                let old_res = prev_entry.and_then(|prev| prev.tile.resource);
                let new_res = tile.tile.resource;
                if old_res != new_res {
                    res_changes.push((pos, new_res));
                }
                stamp_updates.push((pos, turn));
            }
            if let Some(prev) = self.overrides.as_deref() {
                let mut merged = Vec::with_capacity(prev.len() + deduped.len());
                let (mut i, mut j) = (0usize, 0usize);
                let mut added_new = 0usize;
                while i < prev.len() && j < deduped.len() {
                    match prev[i].0.cmp(&deduped[j].0) {
                        std::cmp::Ordering::Less => {
                            merged.push(prev[i]);
                            i += 1;
                        }
                        std::cmp::Ordering::Greater => {
                            if !self.tiles.contains_key(&deduped[j].0) {
                                added_new += 1;
                            }
                            merged.push(deduped[j]);
                            j += 1;
                        }
                        std::cmp::Ordering::Equal => {
                            merged.push(deduped[j]);
                            i += 1;
                            j += 1;
                        }
                    }
                }
                merged.extend_from_slice(&prev[i..]);
                for &entry in &deduped[j..] {
                    if !self.tiles.contains_key(&entry.0) {
                        added_new += 1;
                    }
                    merged.push(entry);
                }
                self.overrides = Some(std::sync::Arc::new(merged));
                self.overrides_new_count += added_new;
            } else {
                self.overrides = Some(std::sync::Arc::new(deduped));
                self.overrides_new_count = added_new_no_prev;
            }
            if !res_changes.is_empty() {
                let rp = std::sync::Arc::make_mut(&mut self.resource_positions);
                for (position, new_res) in res_changes {
                    match (rp.binary_search_by_key(&position, |&(p, _)| p), new_res) {
                        (Ok(i), None) => {
                            rp.remove(i);
                        }
                        (Ok(i), Some(res)) => {
                            rp[i].1 = res;
                        }
                        (Err(i), Some(res)) => {
                            rp.insert(i, (position, res));
                        }
                        (Err(_), None) => {}
                    }
                }
            }
            self.apply_sorted_stamp_updates(&stamp_updates);
            if track_positions {
                self.record_content_write_batch(&written_positions);
            } else {
                self.record_content_write(None);
            }
            written_positions.clear();
            stamp_updates.clear();
            REMEMBER_SCRATCH.with(|cell| *cell.borrow_mut() = (written_positions, stamp_updates));
            return;
        }
        self.materialize_overrides();
        self.materialize_stamp_overrides();
        let track_positions = tiles.len() <= TILE_MEMORY_WRITE_LOG / 2;
        let mut written_positions: Vec<Pos> = if track_positions {
            Vec::with_capacity(tiles.len())
        } else {
            Vec::new()
        };
        let tile_map = std::sync::Arc::make_mut(&mut self.tiles);
        let stamp_map = std::sync::Arc::make_mut(&mut self.stamps);
        let mut res_changes: Vec<(Pos, Option<Name>)> = Vec::new();
        for (position, tile) in tiles {
            if track_positions {
                written_positions.push(position);
            }
            let new_res = tile.tile.resource;
            let old_res = tile_map
                .insert(position, tile)
                .and_then(|prev| prev.tile.resource);
            stamp_map.insert(position, turn);
            if old_res != new_res {
                res_changes.push((position, new_res));
            }
        }
        if !res_changes.is_empty() {
            let rp = std::sync::Arc::make_mut(&mut self.resource_positions);
            for (position, new_res) in res_changes {
                match (rp.binary_search_by_key(&position, |&(p, _)| p), new_res) {
                    (Ok(i), None) => {
                        rp.remove(i);
                    }
                    (Ok(i), Some(res)) => {
                        rp[i].1 = res;
                    }
                    (Err(i), Some(res)) => {
                        rp.insert(i, (position, res));
                    }
                    (Err(_), None) => {}
                }
            }
        }
        if track_positions {
            self.record_content_write_batch(&written_positions);
        } else {
            self.record_content_write(None);
        }
    }

    /// Remember what `read` says of each of `places` and nothing else, all of it
    /// seen in `turn`. The places are in order, each named once.
    ///
    /// A mirrored board is told its whole memory three times while it is built:
    /// as blank land, with the terrain, and with the borders. The places are
    /// the same every time, so the tree stays and its values are replaced.
    pub fn replace_all(
        &mut self,
        places: &[Pos],
        turn: u32,
        mut read: impl FnMut(Pos) -> RememberedTile,
    ) {
        debug_assert!(places.windows(2).all(|pair| pair[0] < pair[1]));
        let same = self.overrides.is_none()
            && self.tiles.len() == places.len()
            && self.tiles.keys().eq(places);
        match std::sync::Arc::get_mut(&mut self.tiles).filter(|_| same) {
            Some(tiles) => {
                for (tile, &pos) in tiles.values_mut().zip(places) {
                    *tile = read(pos);
                }
            }
            None => {
                let tiles = places.iter().map(|&pos| (pos, read(pos))).collect();
                self.tiles = std::sync::Arc::new(tiles);
            }
        }
        // Every remembered place has a stamp and no other place has one, so an
        // equal count means the same places.
        let stamps = std::sync::Arc::get_mut(&mut self.stamps);
        match stamps.filter(|stamps| same && stamps.len() == places.len()) {
            Some(stamps) => stamps.values_mut().for_each(|stamp| *stamp = turn),
            None => {
                let stamps = places.iter().map(|&pos| (pos, turn)).collect();
                self.stamps = std::sync::Arc::new(stamps);
            }
        }
        self.overrides = None;
        self.overrides_new_count = 0;
        self.stamp_overrides = None;
        let resources = self.tiles.iter();
        let resources = resources.filter_map(|(&pos, seen)| Some((pos, seen.tile.resource?)));
        self.resource_positions = std::sync::Arc::new(resources.collect());
        self.record_content_write(None);
    }

    pub fn forget_all(&mut self) {
        self.overrides = None;
        self.overrides_new_count = 0;
        self.stamp_overrides = None;
        if !self.tiles.is_empty() {
            std::sync::Arc::make_mut(&mut self.tiles).clear();
        }
        if !self.stamps.is_empty() {
            std::sync::Arc::make_mut(&mut self.stamps).clear();
        }
        if !self.resource_positions.is_empty() {
            std::sync::Arc::make_mut(&mut self.resource_positions).clear();
        }
        self.record_content_write(None);
    }
}

impl Index<&Pos> for TileMemory {
    type Output = RememberedTile;

    #[inline]
    fn index(&self, pos: &Pos) -> &Self::Output {
        self.get(pos).expect("no entry found for key")
    }
}

impl From<Vec<RememberedTile>> for TileMemory {
    fn from(tiles: Vec<RememberedTile>) -> Self {
        let stamps = tiles
            .iter()
            .map(|remembered| (remembered.tile.pos, remembered.seen_turn))
            .collect();
        let map: BTreeMap<Pos, RememberedTile> = tiles
            .into_iter()
            .map(|remembered| (remembered.tile.pos, remembered))
            .collect();
        let resource_positions: Vec<(Pos, Name)> = map
            .iter()
            .filter_map(|(&pos, remembered)| remembered.tile.resource.map(|res| (pos, res)))
            .collect();
        let (content_epoch, writes) = if map.is_empty() {
            (0, std::sync::Arc::new(Vec::new()))
        } else {
            let epoch = next_tile_memory_epoch();
            (epoch, std::sync::Arc::new(vec![(epoch, None)]))
        };
        TileMemory {
            tiles: std::sync::Arc::new(map),
            stamps: std::sync::Arc::new(stamps),
            resource_positions: std::sync::Arc::new(resource_positions),
            overrides: None,
            overrides_new_count: 0,
            stamp_overrides: None,
            content_epoch,
            writes,
        }
    }
}

/// A save carries the stamp on each tile, which is where it used to live, so
/// the two are put back together on the way out.
impl From<TileMemory> for Vec<RememberedTile> {
    fn from(memory: TileMemory) -> Self {
        let restamp = |stamps: &crate::fast_map::FastMap<Pos, u32>,
                       mut remembered: RememberedTile| {
            remembered.seen_turn = stamps
                .get(&remembered.tile.pos)
                .copied()
                .unwrap_or(remembered.seen_turn);
            remembered
        };
        if memory.overrides.is_some() || memory.stamp_overrides.is_some() {
            return memory
                .values()
                .copied()
                .map(|mut remembered| {
                    if let Some(turn) = memory.stamp_for_save(&remembered.tile.pos) {
                        remembered.seen_turn = turn;
                    }
                    remembered
                })
                .collect();
        }
        let stamps = memory.stamps;
        match std::sync::Arc::try_unwrap(memory.tiles) {
            Ok(tiles) => tiles
                .into_values()
                .map(|remembered| restamp(&stamps, remembered))
                .collect(),
            Err(shared) => shared
                .values()
                .copied()
                .map(|remembered| restamp(&stamps, remembered))
                .collect(),
        }
    }
}

impl Tile {
    pub fn new(pos: Pos) -> Tile {
        Tile {
            pos,
            terrain: crate::name!("ocean"),
            assumed_traversable: false,
            assumed_navigable: false,
            feature: None,
            hills: false,
            resource: None,
            improvement: None,
            improvement_owner: None,
            pillaged: false,
            district: None,
            district_foundation: None,
            wonder: None,
            wonder_foundation: None,
            owner_city: None,
            river_edges: [false; 6],
            riverside: false,
            cliff_edges: [false; 6],
            road: 0,
            pillaged_road: 0,
            continent: None,
            disaster_faith: 0.0,
            disaster_food: 0.0,
            disaster_production: 0.0,
            disaster_science: 0,
            disaster_culture: 0,
            drought: false,
            coastal_lowland: 0,
            flooded: false,
            submerged: false,
            still_walked: false,
            second_growth: false,
            jahazi_boats: false,
            fallout_until: 0,
            storm: None,
        }
    }
}

/// Dense storage for the world's hexes.
///
/// Every position on the cylinder maps to exactly one offset column/row, so
/// the map is a rectangle with no holes and a tile lookup can be a pair of
/// array reads instead of a balanced-tree descent. Tile access sits under
/// essentially every rule in the engine, which made the old `BTreeMap<Pos,
/// Tile>` one of the hottest structures in a simulated turn.
///
/// `tiles` is kept sorted by `Pos` so iteration matches the ordering the map
/// has always had — saves, observations, and per-seed determinism all depend
/// on it — while `slot` indexes that vector by offset coordinates.
/// Tile buffer and per-64-tile chunk version vector co-located behind one
/// `Arc` so cloning/dropping a [`TileGrid`] performs no extra refcount atomic
/// and copy-on-write unshares both in a single check.
#[cfg_attr(not(any(target_arch = "wasm32", test)), derive(Clone))]
#[derive(Default)]
struct TileData {
    tiles: Vec<Tile>,
    /// Per-64-tile chunk version stamped with `state_id` whenever any tile in
    /// that chunk is opened for writing (or all chunks on a bulk write).
    /// Equal nonzero chunk versions across two grids sharing `slot` prove all
    /// 64 tiles in that chunk are identical even after `WRITE_LOG` drains.
    chunk_ver: Vec<u64>,
}

/// The last tile buffer nobody needed any more, for the next copy.
///
/// A look-ahead copies the whole map to change a few tiles, then drops it, and
/// the next one starts from the same board. The Workshop planner runs this as
/// Lua, where the copies were a tenth of an early turn. The chunk versions say
/// which tiles of the old buffer are not the ones to be copied.
#[cfg(any(target_arch = "wasm32", test))]
mod spare_tiles {
    use super::TileData;
    use std::cell::Cell;

    // Not a `TileData`: dropping one is what fills this.
    type Buffers = (Vec<super::Tile>, Vec<u64>);

    thread_local! {
        static SPARE: Cell<Option<Buffers>> = const { Cell::new(None) };
    }

    impl Clone for TileData {
        fn clone(&self) -> Self {
            let spare = SPARE.try_with(Cell::take).ok().flatten();
            let chunks = self.tiles.len().div_ceil(64);
            let fits = |(tiles, versions): &Buffers| {
                tiles.len() == self.tiles.len()
                    && versions.len() == chunks
                    && self.chunk_ver.len() == chunks
            };
            let Some((mut tiles, mut chunk_ver)) = spare.filter(fits) else {
                return Self {
                    tiles: self.tiles.clone(),
                    chunk_ver: self.chunk_ver.clone(),
                };
            };
            let stale = chunk_ver.iter_mut().zip(&self.chunk_ver);
            for ((had, wanted), (old, new)) in
                stale.zip(tiles.chunks_mut(64).zip(self.tiles.chunks(64)))
            {
                // Zero is no version: a buffer that was never stamped.
                if *had != *wanted || *wanted == 0 {
                    old.copy_from_slice(new);
                    *had = *wanted;
                }
            }
            Self { tiles, chunk_ver }
        }
    }

    impl Drop for TileData {
        fn drop(&mut self) {
            if !self.tiles.is_empty() {
                let buffers = (
                    std::mem::take(&mut self.tiles),
                    std::mem::take(&mut self.chunk_ver),
                );
                // At the end of a thread the buffer is simply freed.
                let _ = SPARE.try_with(|spare| spare.set(Some(buffers)));
            }
        }
    }
}

/// How a [`TileGrid`] mixes one more write into its chain.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
mod write_chain {
    #[inline]
    pub(super) fn link(chain: u64, word: u64) -> u64 {
        (chain ^ word).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    #[inline]
    pub(super) fn close(chain: u64) -> u64 {
        chain ^ (chain >> 29)
    }
}

/// See `civvis_foundation::residues`.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
mod write_chain {
    use civvis_foundation::residues::Stamp;

    #[inline]
    pub(super) fn link(chain: u64, word: u64) -> u64 {
        Stamp::from(chain).with(word).state()
    }

    #[inline]
    pub(super) fn close(chain: u64) -> u64 {
        chain
    }
}

/// A flat tile storage kept sorted by `Pos` for deterministic iteration while
/// indexing by offset coordinates.
#[derive(Clone, Default)]
pub struct TileGrid {
    width: i32,
    height: i32,
    /// The offset rectangle the slots cover. A nonpositive dimension
    /// gives an empty grid, while the original dimensions still compare.
    bounds: (u32, u32),
    /// Bumped by every route that can write to a tile. Anything that caches a
    /// conclusion drawn from the map — what a unit can see, say — records the
    /// epoch it was drawn under and recomputes when the map has moved on.
    epoch: u64,
    /// Shared until written to. A game cloned to look ahead usually never
    /// touches the map at all — units move, tiles do not — so the hexes are
    /// copied only when something actually changes one.
    tiles: std::sync::Arc<TileData>,
    /// `row * width + col` -> index into `tiles`, or `u32::MAX` when a save
    /// omitted that hex.
    ///
    /// The topology index never changes after the grid is built, while a
    /// `Game` is cloned for almost every speculative AI action. Keeping it
    /// behind the same shared allocation as the tile vector removes one
    /// map-sized copy from every clone; `rebuild` is the only writer and
    /// replaces the whole index when a grid is constructed from a save.
    slot: std::sync::Arc<Vec<u32>>,
    /// Every offset cell has a slot. A sparse save can have holes even
    /// when it has the expected tile count, if it includes off-grid tiles.
    complete: bool,
    /// A running hash of every write route taken since the grid was built,
    /// mixed from the epoch and the tile each one opened. Unlike the epoch it
    /// tells two histories apart: a game cloned to look ahead numbers its
    /// writes from the same epoch as the board it was cloned from, so equal
    /// epochs on the two can name different maps, and equal chains cannot
    /// unless the two wrote the same tiles in the same order.
    write_chain: u64,
    /// Process-unique monotonic state identifier advanced on every write.
    /// Two grids share a nonzero `state_id` only if neither has been written
    /// since they shared the exact same tile vector.
    state_id: u64,
    /// `state_id` immediately before `writes[0]` (or equal to `state_id` when
    /// `writes` is empty), updated whenever `writes` drains old entries so
    /// ancestry checks and common-ancestor diffs remain exact at the log head.
    base_state_id: u64,
    /// The most recent writes, each with `(write_chain, state_id, pos)` just
    /// after it, and `None` for a route that opened the whole map. See
    /// [`TileGrid::writes_since`]. Shared until written, like `tiles`.
    writes: std::sync::Arc<Vec<(u64, u64, Option<Pos>)>>,
}

/// Non-owning, ABA-proof identity token for a [`TileGrid`] state.
///
/// Unlike cloning [`TileGrid`] (or holding a `Weak<Vec<Tile>>`, which also
/// forces `Arc::make_mut` to clone), holding a [`TileGridWeak`] increments
/// neither the strong nor the weak refcount on `Arc<Vec<Tile>>`, so
/// subsequent writes on an unshared `Game` or cached view mutate in place
/// instead of cloning the full tile array.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TileGridWeak {
    state_id: u64,
    epoch: u64,
    write_chain: u64,
    tiles_len: usize,
    width: i32,
    height: i32,
}

impl TileGridWeak {
    #[inline]
    pub fn matches(&self, grid: &TileGrid) -> bool {
        self.state_id != 0
            && self.state_id == grid.state_id
            && self.epoch == grid.epoch
            && self.write_chain == grid.write_chain
            && self.tiles_len == grid.tiles.tiles.len()
            && self.width == grid.width
            && self.height == grid.height
    }

    #[inline]
    pub fn state_id(&self) -> u64 {
        self.state_id
    }

    #[inline]
    pub fn same_shape(&self, grid: &TileGrid) -> bool {
        self.tiles_len == grid.tiles.tiles.len()
            && self.width == grid.width
            && self.height == grid.height
    }
}

#[inline]
fn next_tile_state_nonce() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

const EMPTY_SLOT: u32 = u32::MAX;

/// How many writes [`TileGrid::writes_since`] can look back over. A reader
/// that has fallen further behind is told nothing is known, which is what
/// every reader of the bare epoch is told about any write at all.
const WRITE_LOG: usize = 1024;
const TILE_DIFF_CACHE_SLOTS: usize = 16;

/// How many tiles a patch names one by one. Most readers follow at most 256
/// writes back, so a larger patch is told as a whole-map write and leaves the
/// log to the small ones.
const NAMED_PATCH: usize = 256;

struct TileDiffCacheEntry {
    a_sid: u64,
    b_sid: u64,
    diff: Option<Vec<Pos>>,
}

struct TileDiffCache {
    entries: Vec<TileDiffCacheEntry>,
    next_evict: usize,
}

impl TileDiffCache {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_evict: 0,
        }
    }

    fn get(&self, a_sid: u64, b_sid: u64) -> Option<Option<Vec<Pos>>> {
        for e in &self.entries {
            if e.a_sid == a_sid && e.b_sid == b_sid {
                return Some(e.diff.clone());
            }
        }
        None
    }

    fn put(&mut self, a_sid: u64, b_sid: u64, diff: Option<Vec<Pos>>) {
        for e in &mut self.entries {
            if e.a_sid == a_sid && e.b_sid == b_sid {
                e.diff = diff;
                return;
            }
        }
        let entry = TileDiffCacheEntry { a_sid, b_sid, diff };
        if self.entries.len() < TILE_DIFF_CACHE_SLOTS {
            self.entries.push(entry);
        } else {
            self.entries[self.next_evict] = entry;
            self.next_evict = (self.next_evict + 1) % TILE_DIFF_CACHE_SLOTS;
        }
    }
}

thread_local! {
    static TILE_DIFF_CACHE: std::cell::RefCell<TileDiffCache> =
        const { std::cell::RefCell::new(TileDiffCache::new()) };
}

#[inline]
fn world_diff_audit_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_WORLD_DIFF_AUDIT").is_some())
}

/// Tile-vector indices for one tile's in-map neighbors. The position form is
/// retained separately for public callers; movement floods already need these
/// indices to address their dense scratch and should not resolve them again.
#[derive(Clone, Copy, Debug, Default)]
pub struct NeighborIndices {
    buf: [u32; 6],
    len: u8,
}

impl NeighborIndices {
    #[inline]
    fn push(&mut self, index: usize) {
        self.buf[self.len as usize] = index as u32;
        self.len += 1;
    }

    #[inline]
    pub fn as_slice(&self) -> &[u32] {
        &self.buf[..self.len as usize]
    }
}

/// A sequence of indexed writes on an exclusive grid. The two Arc
/// allocations only need their copy-on-write check when the walk begins.
pub struct IndexedTileEdits<'a> {
    tiles: &'a mut [Tile],
    epoch: &'a mut u64,
    chain: &'a mut u64,
    state_id: &'a mut u64,
    base_state_id: &'a mut u64,
    chunk_ver: &'a mut [u64],
    log: &'a mut Vec<(u64, u64, Option<Pos>)>,
}

impl IndexedTileEdits<'_> {
    #[inline]
    pub fn tiles(&self) -> &[Tile] {
        self.tiles
    }

    #[inline]
    pub fn open(&mut self, index: usize) -> &mut Tile {
        let tile = &mut self.tiles[index];
        TileGrid::record_write(
            self.epoch,
            self.chain,
            self.state_id,
            self.base_state_id,
            self.log,
            Some(tile.pos),
        );
        if let Some(ver) = self.chunk_ver.get_mut(index >> 6) {
            *ver = *self.state_id;
        }
        tile
    }
}

impl TileGrid {
    pub fn new(width: i32, height: i32) -> TileGrid {
        let mut tiles = Vec::with_capacity((width.max(0) * height.max(0)) as usize);
        // A complete rectangle can be made in tile order (q, r). In the
        // Workshop planner this saves sorting and moving the whole map
        // when each rival first sees it. A column q spans just the rows
        // where 0 <= q + floor(r / 2) < width.
        if width > 0 && height > 0 {
            let first = hex::offset_to_axial(0, height - 1).0;
            for q in first..width {
                let start = 2 * (-q).max(0);
                let end = height.min(width.saturating_sub(q).saturating_mul(2));
                for r in start..end {
                    tiles.push(Tile::new((q, r)));
                }
            }
        }
        Self::from_ordered_tiles(width, height, tiles)
    }

    fn from_tiles(width: i32, height: i32, mut tiles: Vec<Tile>) -> TileGrid {
        tiles.sort_unstable_by_key_shared(|tile| tile.pos);
        tiles.dedup_by_key(|tile| tile.pos);
        Self::from_ordered_tiles(width, height, tiles)
    }

    fn from_ordered_tiles(width: i32, height: i32, tiles: Vec<Tile>) -> TileGrid {
        let init_state = next_tile_state_nonce();
        let mut grid = TileGrid {
            width,
            height,
            bounds: (width.max(0) as u32, height.max(0) as u32),
            epoch: 0,
            tiles: std::sync::Arc::new(TileData::default()),
            slot: std::sync::Arc::new(Vec::new()),
            complete: false,
            write_chain: 0,
            state_id: init_state,
            base_state_id: init_state,
            writes: std::sync::Arc::new(Vec::new()),
        };
        grid.rebuild(tiles);
        grid
    }

    #[inline]
    fn make_tiles_mut_bulk(&mut self) -> &mut Vec<Tile> {
        let data = std::sync::Arc::make_mut(&mut self.tiles);
        let chunks = data.tiles.len().div_ceil(64);
        data.chunk_ver.resize(chunks, self.state_id);
        data.chunk_ver.fill(self.state_id);
        &mut data.tiles
    }

    /// Log the tiles a patch has just changed, as a history of its own.
    ///
    /// The chain names the tiles written and not what was written to them
    /// (see [`Self::record_write`]), and two views of one board can patch the
    /// same tiles with different ground. The nonce tells the two apart, as it
    /// does for a whole-map write. A reader that holds the grid as it stood
    /// before the patch is still told which tiles to read again.
    fn note_patch(&mut self, changed: &[usize]) {
        if changed.len() > NAMED_PATCH {
            self.note_write(None);
            self.make_tiles_mut_bulk();
            return;
        }
        if !changed.is_empty() {
            self.write_chain ^= next_tile_state_nonce();
        }
        for &index in changed {
            self.note_write(Some(self.tiles.tiles[index].pos));
            let versions = &mut std::sync::Arc::make_mut(&mut self.tiles).chunk_ver;
            if let Some(version) = versions.get_mut(index / 64) {
                *version = self.state_id;
            }
        }
    }

    fn rebuild(&mut self, tiles: Vec<Tile>) {
        debug_assert!(tiles.windows(2).all(|pair| pair[0].pos < pair[1].pos));
        self.note_write(None);
        let cells = self.bounds.0 as usize * self.bounds.1 as usize;
        let mut slot = vec![EMPTY_SLOT; cells];
        for (index, tile) in tiles.iter().enumerate() {
            if let Some(cell) = self.cell(tile.pos) {
                slot[cell] = index as u32;
            }
        }
        self.complete = !slot.is_empty() && !slot.contains(&EMPTY_SLOT);
        let chunks = tiles.len().div_ceil(64);
        let chunk_ver = vec![self.state_id; chunks];
        self.slot = std::sync::Arc::new(slot);
        self.tiles = std::sync::Arc::new(TileData { tiles, chunk_ver });
    }

    #[inline]
    pub fn is_complete_dense(&self) -> bool {
        self.complete && self.tiles.tiles.len() == self.slot.len()
    }

    #[inline]
    pub fn slot_slice(&self) -> &[u32] {
        &self.slot
    }

    #[inline]
    pub fn slot_arc(&self) -> &std::sync::Arc<Vec<u32>> {
        &self.slot
    }

    #[inline]
    fn cell(&self, pos: Pos) -> Option<usize> {
        hex::offset_index(pos, self.bounds.0, self.bounds.1)
    }

    /// A number for every [`Self::STAMPED_TOGETHER`] tiles, in the order of the tile vector.
    /// Whoever opens one of those tiles for writing changes it, and no other tiles ever have
    /// it: two grids with the same number there, unless it is 0, have the same tiles there.
    #[inline]
    pub fn stamps(&self) -> &[u64] {
        &self.tiles.chunk_ver
    }

    /// See [`Self::stamps`].
    pub const STAMPED_TOGETHER: usize = 64;

    /// Where a position sits in the tile vector. Callers that keep their own
    /// per-tile table — a visibility sweep's height cache, say — index it by
    /// this, so the table is dense and in the same order as the map itself.
    #[inline]
    pub fn index_of(&self, pos: Pos) -> Option<usize> {
        let slot = *self.slot.get(self.cell(pos)?)?;
        if slot == EMPTY_SLOT {
            None
        } else {
            Some(slot as usize)
        }
    }

    #[inline]
    pub fn get(&self, pos: &Pos) -> Option<&Tile> {
        self.index_of(*pos).map(|index| &self.tiles.tiles[index])
    }

    #[inline]
    pub fn get_mut(&mut self, pos: &Pos) -> Option<&mut Tile> {
        self.note_write(Some(*pos));
        let index = self.index_of(*pos)?;
        let data = std::sync::Arc::make_mut(&mut self.tiles);
        let chunk = index >> 6;
        if chunk < data.chunk_ver.len() {
            data.chunk_ver[chunk] = self.state_id;
        }
        Some(&mut data.tiles[index])
    }

    /// How many times this map has been opened for writing. Only compare on
    /// the same grid. Clones can write different tiles at the same epoch.
    #[inline]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    #[inline]
    fn note_write(&mut self, at: Option<Pos>) {
        Self::record_write(
            &mut self.epoch,
            &mut self.write_chain,
            &mut self.state_id,
            &mut self.base_state_id,
            std::sync::Arc::make_mut(&mut self.writes),
            at,
        );
    }

    /// Every route that can write to a tile comes through here. Advance the
    /// epoch, extend the chain and log the tile (`None` opens the whole map).
    #[inline]
    fn record_write(
        epoch: &mut u64,
        write_chain: &mut u64,
        state_id: &mut u64,
        base_state_id: &mut u64,
        log: &mut Vec<(u64, u64, Option<Pos>)>,
        at: Option<Pos>,
    ) {
        *epoch += 1;
        let tile = at.map_or(u64::MAX, |(q, r)| {
            (u64::from(q as u32) << 32) | u64::from(r as u32)
        });
        let mut chain = write_chain::link(write_chain::link(*write_chain, *epoch), tile);
        *state_id = next_tile_state_nonce();
        // ★ A WHOLE-MAP WRITE IS A HISTORY OF ITS OWN. The chain names the
        // tiles written, never what was written to them, so two clones of one
        // board that each rewrote the whole map (a decision view rebuilt from
        // an unchanged board, with more of it explored the second time) came
        // to the same chain over different tiles. A reader holding the first
        // view's chain was told nothing had been written on the second: an
        // enemy's envelope kept from before two coast tiles were explored
        // still walked a Spearman across them (`CIVVIS_DANGER_FIELD_AUDIT`,
        // 8-player Deity small continents, turn 126). The nonce makes every
        // whole-map write a new history. On its own grid nothing changes: a
        // whole-map write already cannot be told (`writes_since` is `None`).
        if at.is_none() {
            chain = write_chain::link(chain, *state_id);
        }
        *write_chain = write_chain::close(chain);
        if log.len() >= WRITE_LOG {
            let drain = WRITE_LOG / 2;
            *base_state_id = log[drain - 1].1;
            log.drain(..drain);
        }
        log.push((*write_chain, *state_id, at));
    }

    /// Where the grid's history stands. Pass it to [`Self::writes_since`]
    /// later to learn what was opened for writing in between.
    #[inline]
    pub fn write_chain(&self) -> u64 {
        self.write_chain
    }

    /// [`Self::write_chain`], with the whole log free for the writes to come. A
    /// reader that holds an older chain is told nothing is known.
    pub fn start_history(&mut self) -> u64 {
        let log = std::sync::Arc::make_mut(&mut self.writes);
        if let Some(older) = log.len().checked_sub(1).filter(|&older| older > 0) {
            self.base_state_id = log[older - 1].1;
            log.drain(..older);
        }
        self.write_chain
    }

    /// [`Self::start_history`] for one of several grids copied from the same ground.
    ///
    /// The chain names the tiles written and not what was written to them (see
    /// [`Self::record_write`]), so two such grids could come to one chain over
    /// different tiles. From here on this grid has a chain of its own. By `state_id` a
    /// reader still finds the ground they share.
    pub fn start_own_history(&mut self) -> u64 {
        self.start_history();
        self.write_chain ^= next_tile_state_nonce();
        if let Some(last) = std::sync::Arc::make_mut(&mut self.writes).last_mut() {
            last.0 = self.write_chain;
        }
        self.write_chain
    }

    /// The tiles opened for writing since this grid stood at `chain`, in
    /// order and possibly repeated, or `None` when that cannot be told: the
    /// chain is not in this grid's recent history (another branch of a cloned
    /// game, a rebuilt grid, or more than the log holds), or a route in
    /// between opened the whole map. An empty list means nothing was written.
    ///
    /// Opened, not changed: a route that took a tile for writing and left it
    /// as it was is listed too, exactly as it moves the epoch.
    pub fn writes_since(&self, chain: u64) -> Option<Vec<Pos>> {
        if chain == self.write_chain {
            return Some(Vec::new());
        }
        let at = self
            .writes
            .iter()
            .rposition(|&(seen, _, _)| seen == chain)?;
        self.writes[at + 1..]
            .iter()
            .map(|&(_, _, tile)| tile)
            .collect()
    }

    /// Single-tile write entries since `chain` when every write in that suffix
    /// named a specific `Pos` (no bulk write), avoiding a `Vec<Pos>` allocation
    /// on hot visibility reconciliation paths.
    #[inline]
    pub fn single_writes_since_chain(&self, chain: u64) -> Option<WriteLogSlice<'_>> {
        if chain == self.write_chain {
            return Some(&[]);
        }
        let at = self
            .writes
            .iter()
            .rposition(|&(seen, _, _)| seen == chain)?;
        let slice = &self.writes[at + 1..];
        slice
            .iter()
            .all(|&(_, _, tile)| tile.is_some())
            .then_some(slice)
    }

    /// An in-process cache key for the tile state, including writes on
    /// different branches at the same positions. Never persist this nonce
    /// or include it in a game decision.
    #[inline]
    pub fn state_id(&self) -> u64 {
        self.state_id
    }

    /// Single-tile write entries since `state_id` when every write in that
    /// suffix named a specific `Pos` (no bulk write), avoiding a `Vec<Pos>`
    /// allocation on hot cache reconciliation paths.
    #[inline]
    pub fn single_writes_since_state(&self, state_id: u64) -> Option<WriteLogSlice<'_>> {
        if state_id == 0 || self.state_id == 0 {
            return None;
        }
        if state_id == self.state_id {
            return Some(&[]);
        }
        // Every write draws the next number of one counter, so the log's
        // states ascend. A cache tries every player's map it holds something
        // of, and most of them are not in this log.
        let slice = if let Ok(at) = self
            .writes
            .binary_search_by_key(&state_id, |&(_, seen, _)| seen)
        {
            &self.writes[at + 1..]
        } else if self.base_state_id == state_id {
            self.writes.as_slice()
        } else {
            return None;
        };
        slice
            .iter()
            .all(|&(_, _, tile)| tile.is_some())
            .then_some(slice)
    }

    /// Epoch of the earliest state in `self`'s write log from which every
    /// subsequent entry is a single-tile write (`Some(pos)`), so the suffix
    /// after any state at or above this epoch names every possibly-mutated tile.
    #[inline]
    fn min_single_tile_ancestor_epoch(&self) -> Option<u64> {
        if self.state_id == 0 {
            return None;
        }
        let len = self.writes.len();
        if len as u64 > self.epoch {
            return None;
        }
        let base_epoch = self.epoch - len as u64;
        if let Some(last_whole) = self.writes.iter().rposition(|&(_, _, pos)| pos.is_none()) {
            Some(base_epoch + (last_whole + 1) as u64)
        } else {
            Some(base_epoch)
        }
    }

    /// The `state_id` at `target_epoch` within `[epoch - writes.len(), epoch]`.
    #[inline]
    fn state_id_at_epoch(&self, target_epoch: u64) -> u64 {
        let len = self.writes.len();
        let base_epoch = self.epoch - len as u64;
        if target_epoch == base_epoch {
            self.base_state_id
        } else {
            self.writes[(target_epoch - base_epoch - 1) as usize].1
        }
    }

    /// Find the latest common ancestor in `self` and `other`'s write logs where
    /// all subsequent writes on both branches are single-tile writes, returning
    /// the write slices `(self_after, other_after)` in `O(delta)` time via
    /// epoch alignment.
    fn common_ancestor_write_slices<'a>(
        &'a self,
        other: &'a TileGrid,
    ) -> Option<(WriteLogSlice<'a>, WriteLogSlice<'a>)> {
        let min_self = self.min_single_tile_ancestor_epoch()?;
        let min_other = other.min_single_tile_ancestor_epoch()?;
        let lo = min_self.max(min_other);
        let hi = self.epoch.min(other.epoch);
        if lo > hi {
            return None;
        }
        let self_base = self.epoch - self.writes.len() as u64;
        let other_base = other.epoch - other.writes.len() as u64;
        let mut e = hi;
        loop {
            let sid_self = self.state_id_at_epoch(e);
            if sid_self != 0 && sid_self == other.state_id_at_epoch(e) {
                let self_after = (e - self_base) as usize;
                let other_after = (e - other_base) as usize;
                return Some((&self.writes[self_after..], &other.writes[other_after..]));
            }
            if e == lo {
                break;
            }
            e -= 1;
        }
        None
    }

    #[inline]
    pub fn contains_key(&self, pos: &Pos) -> bool {
        self.index_of(*pos).is_some()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.tiles.tiles.len()
    }

    /// `positions` in ascending order without repeats: what `sort_unstable`
    /// followed by `dedup` gives, in time linear in the count. The tiles are
    /// kept in `Pos` order, so marking each position's index in a map-sized
    /// bit set and reading the set back in index order is that order. Short
    /// lists, and any position off this map, take the comparison sort.
    pub fn sort_positions(&self, positions: &mut Vec<Pos>) {
        const BITS_FROM: usize = 96;
        let fallback = |positions: &mut Vec<Pos>| {
            positions.sort_unstable();
            positions.dedup();
        };
        if positions.len() < BITS_FROM {
            return fallback(positions);
        }
        let mut bits = vec![0u64; self.tiles.tiles.len().div_ceil(64)];
        for pos in positions.iter() {
            let Some(index) = self.index_of(*pos) else {
                return fallback(positions);
            };
            bits[index / 64] |= 1 << (index % 64);
        }
        positions.clear();
        for (word_index, mut word) in bits.into_iter().enumerate() {
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                word &= word - 1;
                positions.push(self.tiles.tiles[word_index * 64 + bit].pos);
            }
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tiles.tiles.is_empty()
    }

    #[inline]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Pos> + ExactSizeIterator + '_ {
        self.tiles.tiles.iter().map(|tile| &tile.pos)
    }

    #[inline]
    pub fn values(&self) -> std::slice::Iter<'_, Tile> {
        self.tiles.tiles.iter()
    }

    /// Whether this grid and `other` still share one tile allocation, which
    /// means no tile of either has been written since one was cloned from
    /// the other. Constant time.
    #[inline]
    pub fn shares_tiles_with(&self, other: &TileGrid) -> bool {
        std::sync::Arc::ptr_eq(&self.tiles, &other.tiles)
    }

    /// Non-owning, ABA-proof identity token for read-only caches. Unlike
    /// cloning `TileGrid` (or holding a `Weak<Vec<Tile>>`), holding a
    /// [`TileGridWeak`] pins neither the strong nor the weak refcount on
    /// `Arc<Vec<Tile>>`, allowing `TileGrid::get_mut` to mutate in place.
    #[inline]
    pub fn weak_token(&self) -> TileGridWeak {
        TileGridWeak {
            state_id: self.state_id,
            epoch: self.epoch,
            write_chain: self.write_chain,
            tiles_len: self.tiles.tiles.len(),
            width: self.width,
            height: self.height,
        }
    }

    fn differing_positions_brute(&self, other: &TileGrid) -> Option<Vec<Pos>> {
        let mut changed = Vec::new();
        for (tile, before) in self.tiles.tiles.iter().zip(other.tiles.tiles.iter()) {
            if tile.pos != before.pos {
                return None;
            }
            if !tile.same_contents(before) {
                changed.push(tile.pos);
            }
        }
        Some(changed)
    }

    /// Every position whose tile differs between this grid and `other`, in
    /// map order; empty when the two share one allocation, and `None` when
    /// they are not grids of the same map. A cache that drew conclusions on
    /// `other` reads this to keep the ones whose ground has not moved, which
    /// the epoch cannot say: two grids cloned from one board count their
    /// writes from the same epoch.
    pub fn differing_positions(&self, other: &TileGrid) -> Option<Vec<Pos>> {
        if std::sync::Arc::ptr_eq(&self.tiles, &other.tiles) {
            return Some(Vec::new());
        }
        if self.width != other.width
            || self.height != other.height
            || self.tiles.tiles.len() != other.tiles.tiles.len()
        {
            return None;
        }
        if self.state_id != 0 && self.state_id == other.state_id {
            return Some(Vec::new());
        }
        let shared_slot = std::sync::Arc::ptr_eq(&self.slot, &other.slot);
        let cache_key = if shared_slot && self.state_id != 0 && other.state_id != 0 {
            Some(if self.state_id <= other.state_id {
                (self.state_id, other.state_id)
            } else {
                (other.state_id, self.state_id)
            })
        } else {
            None
        };
        if let Some((a_sid, b_sid)) = cache_key {
            if let Ok(Some(cached)) = TILE_DIFF_CACHE.try_with(|c| c.borrow().get(a_sid, b_sid)) {
                if world_diff_audit_enabled() {
                    let expected = self.differing_positions_brute(other);
                    assert_eq!(cached, expected, "TileGrid diff cache mismatch");
                }
                return cached;
            }
        }
        let result = if shared_slot {
            if let Some((self_after, other_after)) = self.common_ancestor_write_slices(other) {
                let total = self_after.len() + other_after.len();
                if total == 0 {
                    Some(Vec::new())
                } else {
                    let mut indices = Vec::with_capacity(total);
                    for &(_, _, pos) in self_after.iter().chain(other_after.iter()) {
                        if let Some(pos) = pos {
                            if let Some(idx) = self.index_of(pos) {
                                indices.push(idx);
                            }
                        }
                    }
                    if indices.len() > 1 {
                        indices.sort_unstable();
                        indices.dedup();
                    }
                    let mut changed = Vec::with_capacity(indices.len());
                    let mut ok = true;
                    for idx in indices {
                        let tile = &self.tiles.tiles[idx];
                        let before = &other.tiles.tiles[idx];
                        if tile.pos != before.pos {
                            ok = false;
                            break;
                        }
                        if !tile.same_contents(before) {
                            changed.push(tile.pos);
                        }
                    }
                    ok.then_some(changed)
                }
            } else {
                let a_tiles = self.tiles.tiles.as_slice();
                let b_tiles = other.tiles.tiles.as_slice();
                let a_cv = self.tiles.chunk_ver.as_slice();
                let b_cv = other.tiles.chunk_ver.as_slice();
                let n = a_tiles.len();
                let chunks = n.div_ceil(64);
                if a_cv.len() == chunks && b_cv.len() == chunks {
                    let mut changed = Vec::new();
                    let mut ok = true;
                    for c in 0..chunks {
                        let av = a_cv[c];
                        if av != 0 && av == b_cv[c] {
                            continue;
                        }
                        let start = c * 64;
                        let end = (start + 64).min(n);
                        for (tile, before) in a_tiles[start..end].iter().zip(&b_tiles[start..end]) {
                            if tile.pos != before.pos {
                                ok = false;
                                break;
                            }
                            if !tile.same_contents(before) {
                                changed.push(tile.pos);
                            }
                        }
                        if !ok {
                            break;
                        }
                    }
                    ok.then_some(changed)
                } else {
                    self.differing_positions_brute(other)
                }
            }
        } else {
            self.differing_positions_brute(other)
        };
        if world_diff_audit_enabled() {
            let expected = self.differing_positions_brute(other);
            assert_eq!(result, expected, "TileGrid differing_positions mismatch");
        }
        if let Some((a_sid, b_sid)) = cache_key {
            if result.as_ref().is_none_or(|v| v.len() <= 256) {
                let _ =
                    TILE_DIFF_CACHE.try_with(|c| c.borrow_mut().put(a_sid, b_sid, result.clone()));
            }
        }
        result
    }

    #[inline]
    pub fn values_mut(&mut self) -> std::slice::IterMut<'_, Tile> {
        self.note_write(None);
        self.make_tiles_mut_bulk().iter_mut()
    }

    /// Replace every tile in the grid with a freshly built vector in identical
    /// `Pos` order without first cloning the previously shared `Arc<TileData>`
    /// or its write-history ring buffer.
    pub fn replace_tiles_in_order(&mut self, tiles: Vec<Tile>) {
        debug_assert_eq!(tiles.len(), self.tiles.tiles.len());
        let mut log = Vec::with_capacity(1);
        self.base_state_id = self.state_id;
        Self::record_write(
            &mut self.epoch,
            &mut self.write_chain,
            &mut self.state_id,
            &mut self.base_state_id,
            &mut log,
            None,
        );
        let chunks = tiles.len().div_ceil(64);
        let chunk_ver = vec![self.state_id; chunks];
        self.writes = std::sync::Arc::new(log);
        self.tiles = std::sync::Arc::new(TileData { tiles, chunk_ver });
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (&Pos, &Tile)> + '_ {
        self.tiles.tiles.iter().map(|tile| (&tile.pos, tile))
    }

    pub fn into_values(self) -> std::vec::IntoIter<Tile> {
        match std::sync::Arc::try_unwrap(self.tiles) {
            Ok(mut data) => std::mem::take(&mut data.tiles).into_iter(),
            Err(shared) => shared.tiles.as_slice().to_vec().into_iter(),
        }
    }
}

/// Cells in a hex disk of `radius`, `1 + 3r(r + 1)`, the count `hex::disk`
/// reserves; in `u64` so a map-wide radius cannot overflow it.
fn hex_disk_cells(radius: i32) -> u64 {
    let radius = radius.max(0) as u64;
    1 + 3 * radius * (radius + 1)
}

/// The cells of [`hex::ring`] in ascending order. Read down each column of
/// the disk, the first and last columns lie wholly on the ring, and every
/// column between touches it only at its two ends.
#[cfg(test)]
fn ascending_ring(center: Pos, radius: i32) -> impl Iterator<Item = Pos> {
    let radius = radius.max(0);
    (-radius..=radius).flat_map(move |dq| {
        let lo = (-radius).max(-dq - radius);
        let hi = radius.min(-dq + radius);
        let step = if dq.abs() == radius {
            1
        } else {
            (hi - lo) as usize
        };
        (lo..=hi)
            .step_by(step)
            .map(move |dr| (center.0 + dq, center.1 + dr))
    })
}

#[cfg(test)]
mod rectangular_grid_tests;
#[cfg(test)]
mod same_tile_tests;
#[cfg(test)]
mod write_log_tests;

#[cfg(test)]
mod disk_tests;

#[cfg(test)]
#[path = "world/mobius_tests.rs"]
mod mobius_tests;

#[cfg(test)]
#[path = "world/ruler_tests.rs"]
mod ruler_tests;

#[cfg(test)]
mod tile_lookup_tests;

#[cfg(test)]
mod edge_lookup_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_ray_adds_exactly_the_same_tiles_as_the_full_set() {
        // Empty rays and receivers, a partial last word, a wrap across
        // the map seam, holes between marks and the padding of a full set.
        for tiles in [0, 1, 63, 64, 65, 74 * 46] {
            for mut bits in [TileBits::with_capacity(tiles), TileBits::all(tiles)] {
                for marks in [vec![], vec![127, 128, 130], vec![3, 64, 3403]] {
                    for i in marks {
                        bits.insert(i);
                    }
                    let ray = SharedSight::new(std::sync::Arc::new(bits.clone()));
                    for capacity in [0, 64, tiles, 8000] {
                        let mut expected = TileBits::with_capacity(capacity);
                        if capacity > 0 {
                            expected.insert(capacity - 1);
                        }
                        let mut actual = expected.clone();
                        expected.union_with(&bits);
                        ray.add_to(&mut actual);
                        ray.add_to(&mut actual);
                        assert!(expected == actual);
                    }
                }
            }
        }
    }

    /// `disk` skips its sort when no cell wrapped, and reads a disk with more
    /// cells than the map has tiles off the tiles instead; on a wrapping and
    /// a walled map it still returns exactly the folded, on-map, sorted,
    /// de-duplicated cells the unconditional sort returned. The radii run
    /// past twice the width, where a cell wraps more than once.
    #[test]
    fn a_disk_is_the_sorted_folded_cells_with_or_without_a_wrap() {
        for world in [WorldMap::new(9, 7), WorldMap::arena(9, 7)] {
            for x in -2..11 {
                for y in -2..9 {
                    for radius in 0..24 {
                        let mut reference: Vec<Pos> = hex::disk((x, y), radius)
                            .into_iter()
                            .map(|pos| world.fold(pos))
                            .filter(|pos| world.tiles.index_of(*pos).is_some())
                            .collect();
                        reference.sort_unstable();
                        reference.dedup();
                        assert_eq!(
                            world.disk((x, y), radius),
                            reference,
                            "({x}, {y}) r{radius}"
                        );
                    }
                }
            }
        }
    }

    /// `ring` generates its cells in ascending order and sorts only after a
    /// wrap fold; on a wrapping and a walled map it returns exactly the
    /// folded, on-map, sorted, de-duplicated cells of `hex::ring`, past twice
    /// the width.
    #[test]
    fn a_ring_is_the_sorted_folded_cells_with_or_without_a_wrap() {
        for radius in -1..24 {
            let mut cells: Vec<Pos> = ascending_ring((3, 4), radius).collect();
            assert!(cells.is_sorted(), "r{radius} is generated in order");
            let mut walked = hex::ring((3, 4), radius);
            walked.sort_unstable();
            cells.dedup();
            assert_eq!(cells, walked, "r{radius} is the same set of cells");
        }
        for world in [WorldMap::new(9, 7), WorldMap::arena(9, 7)] {
            for x in -2..11 {
                for y in -2..9 {
                    for radius in 0..24 {
                        let mut reference: Vec<Pos> = hex::ring((x, y), radius)
                            .into_iter()
                            .map(|pos| world.fold(pos))
                            .filter(|pos| world.tiles.index_of(*pos).is_some())
                            .collect();
                        reference.sort_unstable();
                        reference.dedup();
                        assert_eq!(
                            world.ring((x, y), radius),
                            reference,
                            "({x}, {y}) r{radius}"
                        );
                    }
                }
            }
        }
    }

    /// `disk_any` and `disk_count` answer exactly what the sorted disk does,
    /// on a wrapping map past half its width (where cells fold onto each
    /// other), on a walled map, and on a globe.
    #[test]
    fn disk_any_and_count_agree_with_the_sorted_disk() {
        for world in [
            WorldMap::new(9, 7),
            WorldMap::arena(9, 7),
            WorldMap::globe(3),
        ] {
            let centers: Vec<Pos> = world.tiles.keys().copied().step_by(7).take(6).collect();
            for center in centers {
                for radius in [0, 1, 3, 4, 5, 9, 13] {
                    let disk = world.disk(center, radius);
                    for modulus in [1, 2, 3, 5, 64] {
                        let wanted = |pos: Pos| (pos.0 * 7 + pos.1 * 3).rem_euclid(modulus) == 0;
                        assert_eq!(
                            world.disk_count(center, radius, wanted),
                            disk.iter().filter(|pos| wanted(**pos)).count(),
                            "{center:?} r{radius} mod {modulus}"
                        );
                        assert_eq!(
                            world.disk_any(center, radius, wanted),
                            disk.iter().any(|pos| wanted(*pos)),
                            "{center:?} r{radius} mod {modulus}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cliff_edges_require_one_land_side_and_one_water_side() {
        let mut world = WorldMap::new(5, 5);
        let land = hex::offset_to_axial(2, 2);
        let neighbors = world.neighbors(land);
        let water = neighbors[0];
        let other_land = neighbors[1];
        world.tiles.get_mut(&land).unwrap().terrain = "plains".into();
        world.tiles.get_mut(&other_land).unwrap().terrain = "grassland".into();

        assert!(
            !world.set_cliff_edge(land, other_land, true),
            "a cliff cannot be placed between two land tiles"
        );
        assert!(!world.has_cliff_edge(land, other_land));
        assert!(
            !world.set_cliff_edge(water, neighbors[2], true),
            "a cliff cannot be placed between two water tiles"
        );

        for terrain in ["coast", "ocean", "lake"] {
            world.tiles.get_mut(&water).unwrap().terrain = terrain.into();
            assert!(
                world.set_cliff_edge(land, water, true),
                "{terrain} is water"
            );
            assert!(world.has_cliff_edge(land, water));
            assert!(world.set_cliff_edge(land, water, false));
        }

        world.tiles.get_mut(&water).unwrap().terrain = "coast".into();
        assert!(world.set_cliff_edge(land, water, true));
        world.tiles.get_mut(&water).unwrap().terrain = "plains".into();
        assert!(
            !world.has_cliff_edge(land, water),
            "a stale serialized edge cannot act as a land-to-land cliff"
        );
        assert!(world.set_cliff_edge(land, water, false));
    }

    #[test]
    fn disk_visitor_has_the_same_membership_as_owned_disk() {
        let worlds = [
            WorldMap::new(9, 7),
            WorldMap::arena(9, 7),
            WorldMap::globe(3),
        ];
        for world in worlds {
            let centers: Vec<Pos> = world.tiles.keys().copied().step_by(13).take(4).collect();
            for center in centers {
                for radius in [0, 1, 6, 7] {
                    let expected = world.disk(center, radius);
                    let mut actual = Vec::new();
                    world.for_each_disk(center, radius, |pos| actual.push(pos));
                    actual.sort_unstable();
                    actual.dedup();
                    assert_eq!(actual, expected, "center {center:?}, radius {radius}");
                }
            }
        }
    }
}

impl<'a> IntoIterator for &'a TileGrid {
    type Item = (&'a Pos, &'a Tile);
    type IntoIter = std::iter::Map<std::slice::Iter<'a, Tile>, fn(&'a Tile) -> (&'a Pos, &'a Tile)>;

    fn into_iter(self) -> Self::IntoIter {
        self.tiles.tiles.iter().map(|tile| (&tile.pos, tile))
    }
}

/// Mutable iteration hands back an owned `Pos`: the position lives inside the
/// tile, so it cannot be lent out immutably while the tile itself is lent out
/// mutably.
impl<'a> IntoIterator for &'a mut TileGrid {
    type Item = (Pos, &'a mut Tile);
    type IntoIter =
        std::iter::Map<std::slice::IterMut<'a, Tile>, fn(&'a mut Tile) -> (Pos, &'a mut Tile)>;

    fn into_iter(self) -> Self::IntoIter {
        self.note_write(None);
        self.make_tiles_mut_bulk()
            .iter_mut()
            .map(|tile| (tile.pos, tile))
    }
}

impl std::ops::Index<&Pos> for TileGrid {
    type Output = Tile;

    #[inline]
    fn index(&self, pos: &Pos) -> &Tile {
        self.get(pos).expect("tile position outside the world map")
    }
}

impl PartialEq for TileGrid {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && (std::sync::Arc::ptr_eq(&self.tiles, &other.tiles)
                || (self.state_id != 0 && self.state_id == other.state_id)
                || self.tiles.tiles == other.tiles.tiles)
    }
}

/// What shape the world is.
///
/// Every stock map script is a cylinder: a rectangle that wraps east to west
/// and ends at a northern and a southern edge. Planet is a closed globe — the
/// hexagons and twelve pentagons of a subdivided icosahedron — whose tiles are
/// stored in the same rectangle but whose adjacency, distance and latitude all
/// come from the sphere instead of from the offset coordinates. Rectangle is
/// neither: a bounded arena with a wall on all four sides.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topology {
    #[default]
    Cylinder,
    /// A geodesic globe, identified by its subdivision frequency.
    Globe(i32),
    /// The same lattice cut from another solid, at a frequency: a
    /// tetrahedron. Closed like a globe, and asked everything a globe is
    /// asked; a globe keeps its own name because its saves have it.
    Solid(crate::sphere::Solid, i32),
    /// A bounded rectangle: four walls, no wrap on either axis.
    ///
    /// A cylinder's east and west edges are the same edge, which is what a
    /// world wants and an arena cannot have — on a Tactics battlefield a
    /// flank that walks off the east side must not reappear behind the enemy
    /// in the west, and an archer on one wall must not be in range of a
    /// spearman on the other. Every question a cylinder answers by wrapping —
    /// who is adjacent, how far apart, which way is that — this shape answers
    /// by stopping at the wall.
    Rectangle,
    /// A Möbius strip with ground on both its faces.
    ///
    /// A band with a half twist in it has two faces over every spot, and they
    /// are one face: go once round and you are on the back of the band behind
    /// where you began, go twice and you are home. So the ground is a sheet
    /// two laps long, walled north and south at the band's edge, whose east
    /// edge is its west edge, the same way up: a cylinder. Every question
    /// about steps, distance and sight is a cylinder's
    /// ([`Self::wraps_east_west`]), and the name says how the world is drawn:
    /// column `c` has column `c + width / 2` behind it, upside down, and
    /// nothing crosses from one to the other but the way round. The sheet has
    /// an odd number of rows, which puts each tile exactly behind another.
    Mobius,
    /// Disjoint disks with numbered, reciprocal edges on their rims.
    Portals {
        zones: u16,
        radius: u16,
        /// A save from before 2026-12-29 does not say, and has hexagons.
        #[serde(default)]
        round: bool,
    },
}

impl Topology {
    /// Whether the map's east and west edges are the same edge.
    ///
    /// A globe wraps in every direction, but through its own geometry rather
    /// than through the offset grid's longitudes, so it answers `false` here
    /// and every wrap-aware helper checks for the sphere first.
    #[inline]
    pub const fn wraps_east_west(self) -> bool {
        matches!(self, Self::Cylinder | Self::Mobius)
    }

    /// The lattice a closed world is laid out on, as its solid and its
    /// frequency. `None` for the two shapes that are a rectangle.
    #[inline]
    pub const fn lattice(self) -> Option<(crate::sphere::Solid, i32)> {
        match self {
            Self::Cylinder | Self::Rectangle | Self::Mobius | Self::Portals { .. } => None,
            Self::Globe(frequency) => Some((crate::sphere::Solid::Icosahedron, frequency)),
            Self::Solid(solid, frequency) => Some((solid, frequency)),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "WorldMapSer", into = "WorldMapSer")]
pub struct WorldMap {
    pub width: i32,
    pub height: i32,
    pub tiles: TileGrid,
    pub topology: Topology,
    portals: Option<std::sync::Arc<PortalMap>>,
    /// The globe this map is laid out on, when it is one. Geometry is a pure
    /// function of the frequency, so it is shared rather than saved.
    globe: Option<std::sync::Arc<crate::sphere::Sphere>>,
    /// In-map adjacency in tile-vector order. The shape and tile membership
    /// are immutable for a world, while the query itself sits under nearly
    /// every movement, yield, and visibility rule. Keep it shared across
    /// speculative game clones and validate it against the public map fields
    /// before using it, so direct map replacement/topology edits still fall
    /// back to the original calculation safely.
    adjacency: std::sync::Arc<Vec<hex::Neighbors>>,
    adjacency_indices: std::sync::Arc<Vec<NeighborIndices>>,
    adjacency_slot: std::sync::Arc<Vec<u32>>,
    adjacency_topology: Topology,
    /// Whether the globe's cells and the grid's tiles carry the same numbers,
    /// as they do when no tile is missing. Told once, when the map is built:
    /// neither changes after, and proving it reads the whole map. A grid
    /// swapped in by hand is caught by `adjacency_slot`.
    cells_in_order: bool,
    /// Each river's floodplain, in the order the rivers were laid. Two that
    /// touch still flood apart, so the tiles alone cannot say which is which.
    /// Empty on a board nobody generated: a mirrored game, a posed battle.
    floodplains: std::sync::Arc<Vec<Vec<Pos>>>,
    /// The tiles to thaw at each climate phase, starting with phase one.
    /// Permanent ice is absent. Shared by planning copies of this map.
    pub polar_thaw: std::sync::Arc<Vec<Vec<Pos>>>,
    /// The tiles of polar ice with land under them, in order of position. A
    /// tile is water until its ice has melted, and nobody is told before.
    pub polar_land: std::sync::Arc<Vec<Pos>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct WorldMapSer {
    width: i32,
    height: i32,
    tiles: Vec<Tile>,
    /// Absent in saves written before Planet existed, which were all cylinders.
    #[serde(default, skip_serializing_if = "is_cylinder")]
    topology: Topology,
    /// Absent in saves written before each river flooded on its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    floodplains: Vec<Vec<Pos>>,
    /// Older saves have no record of the layers. Keep their ice as drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    polar_thaw: Vec<Vec<Pos>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    polar_land: Vec<Pos>,
}

fn is_cylinder(topology: &Topology) -> bool {
    *topology == Topology::Cylinder
}

impl From<WorldMapSer> for WorldMap {
    fn from(s: WorldMapSer) -> WorldMap {
        let tiles = TileGrid::from_tiles(s.width, s.height, s.tiles);
        let globe = s
            .topology
            .lattice()
            .map(|(solid, frequency)| crate::sphere::lattice(solid, frequency));
        let mut map = WorldMap::from_parts(tiles, s.topology, globe);
        map.floodplains = std::sync::Arc::new(s.floodplains);
        map.polar_thaw = std::sync::Arc::new(s.polar_thaw);
        map.polar_land = std::sync::Arc::new(s.polar_land);
        map
    }
}

impl From<WorldMap> for WorldMapSer {
    fn from(m: WorldMap) -> WorldMapSer {
        WorldMapSer {
            width: m.width,
            height: m.height,
            topology: m.topology,
            floodplains: std::sync::Arc::unwrap_or_clone(m.floodplains),
            polar_thaw: std::sync::Arc::unwrap_or_clone(m.polar_thaw),
            polar_land: std::sync::Arc::unwrap_or_clone(m.polar_land),
            tiles: m.tiles.into_values().collect(),
        }
    }
}

impl WorldMap {
    /// Whether no tile is missing: a flat grid with every cell filled, or a
    /// globe's grid numbered as its cells are.
    #[inline]
    pub fn is_whole(&self) -> bool {
        self.tiles.is_complete_dense() || self.cells_are_tiles().is_some()
    }

    /// The globe, if its cell numbers are this grid's tile indices.
    pub fn cells_are_tiles(&self) -> Option<&crate::sphere::Sphere> {
        self.sphere().filter(|_| {
            self.cells_in_order && std::sync::Arc::ptr_eq(&self.adjacency_slot, &self.tiles.slot)
        })
    }

    /// Whether the neighbor table speaks of this grid's tile indices, asked
    /// before using them for writes. A hand-edited map can change its
    /// topology, swap its grid or even keep a tile outside the coordinate
    /// index.
    fn neighbors_match_grid(&self) -> bool {
        let grid = &self.tiles;
        self.adjacency_topology == self.topology
            && std::sync::Arc::ptr_eq(&self.adjacency_slot, &grid.slot)
            && (self.is_whole()
                || grid
                    .values()
                    .enumerate()
                    .all(|(i, tile)| grid.index_of(tile.pos) == Some(i)))
    }

    pub fn indexed_edits(&mut self) -> Option<(&[NeighborIndices], IndexedTileEdits<'_>)> {
        if !self.neighbors_match_grid() {
            return None;
        }
        let grid = &mut self.tiles;
        let data = std::sync::Arc::make_mut(&mut grid.tiles);
        Some((
            &self.adjacency_indices,
            IndexedTileEdits {
                tiles: data.tiles.as_mut_slice(),
                epoch: &mut grid.epoch,
                chain: &mut grid.write_chain,
                state_id: &mut grid.state_id,
                base_state_id: &mut grid.base_state_id,
                chunk_ver: data.chunk_ver.as_mut_slice(),
                log: std::sync::Arc::make_mut(&mut grid.writes),
            },
        ))
    }

    /// Bulk-write counterpart to [`Self::indexed_edits`] for whole-map passes
    /// (such as freshly built decision views) that record a single whole-map
    /// write instead of hashing and logging every individual frontier tile.
    pub fn indexed_tiles_bulk_mut(&mut self) -> Option<(&[NeighborIndices], &mut [Tile])> {
        if !self.neighbors_match_grid() {
            return None;
        }
        let grid = &mut self.tiles;
        grid.note_write(None);
        Some((
            &self.adjacency_indices,
            grid.make_tiles_mut_bulk().as_mut_slice(),
        ))
    }

    /// Change a few tiles by index and log exactly those. `edit` gets the
    /// neighbor table, the tiles, and a list on which it must put every tile
    /// it left different, each once. Returns whether `edit` ran.
    pub fn patch_tiles(
        &mut self,
        edit: impl FnOnce(&[NeighborIndices], &mut [Tile], &mut Vec<usize>),
    ) -> bool {
        if !self.neighbors_match_grid() {
            return false;
        }
        let mut changed = Vec::new();
        let data = std::sync::Arc::make_mut(&mut self.tiles.tiles);
        edit(&self.adjacency_indices, &mut data.tiles, &mut changed);
        self.tiles.note_patch(&changed);
        true
    }

    pub fn new(width: i32, height: i32) -> WorldMap {
        WorldMap::from_parts(TileGrid::new(width, height), Topology::Cylinder, None)
    }

    /// A bounded arena: the same rectangle of tiles as [`Self::new`], walled
    /// on all four sides instead of wrapping east to west.
    pub fn arena(width: i32, height: i32) -> WorldMap {
        WorldMap::from_parts(TileGrid::new(width, height), Topology::Rectangle, None)
    }

    /// The same ground with a wall in the east and in the west, for a world
    /// that ends there. Whatever was laid over the tiles is not carried along.
    pub fn walled(&self) -> WorldMap {
        WorldMap::from_parts(self.tiles.clone(), Topology::Rectangle, None)
    }

    /// A Möbius strip: `width` columns are both faces of the band, end to end,
    /// and wrap east to west as [`Self::new`]'s do. A strip has an odd number
    /// of rows (see [`Topology::Mobius`]); an even `height` is built one row
    /// taller.
    pub fn mobius(width: i32, height: i32) -> WorldMap {
        WorldMap::from_parts(
            TileGrid::new(width, height + (height + 1) % 2),
            Topology::Mobius,
            None,
        )
    }

    /// An all-ocean globe of the given subdivision frequency: `10n² + 2` tiles
    /// laid out in the rectangle [`crate::sphere`] describes.
    pub fn globe(frequency: i32) -> WorldMap {
        WorldMap::solid(crate::sphere::Solid::Icosahedron, frequency)
    }

    /// An all-ocean world on the lattice of a solid: a globe, or a
    /// tetrahedron of `2n² + 2` tiles.
    pub fn solid(solid: crate::sphere::Solid, frequency: i32) -> WorldMap {
        let sphere = crate::sphere::lattice(solid, frequency);
        let tiles: Vec<Tile> = sphere.positions().map(Tile::new).collect();
        WorldMap::from_parts(
            TileGrid::from_tiles(sphere.width(), sphere.height(), tiles),
            match solid {
                crate::sphere::Solid::Icosahedron => Topology::Globe(frequency),
                other => Topology::Solid(other, frequency),
            },
            Some(sphere),
        )
    }

    fn from_parts(
        tiles: TileGrid,
        topology: Topology,
        globe: Option<std::sync::Arc<crate::sphere::Sphere>>,
    ) -> WorldMap {
        let portals = PortalMap::build(&tiles, topology);
        let (adjacency, adjacency_indices) =
            Self::build_adjacency(&tiles, topology, globe.as_deref(), portals.as_deref());
        let cells_in_order = globe
            .as_deref()
            .is_some_and(|globe| globe.positions().eq(tiles.keys().copied()));
        WorldMap {
            width: tiles.width,
            height: tiles.height,
            portals,
            adjacency_slot: std::sync::Arc::clone(&tiles.slot),
            adjacency,
            adjacency_indices,
            adjacency_topology: topology,
            cells_in_order,
            tiles,
            topology,
            globe,
            floodplains: std::sync::Arc::default(),
            polar_thaw: std::sync::Arc::default(),
            polar_land: std::sync::Arc::default(),
        }
    }

    /// Record which tiles each river floods. See [`Self::floodplains`].
    pub fn set_floodplains(&mut self, rivers: Vec<Vec<Pos>>) {
        self.floodplains = std::sync::Arc::new(rivers);
    }

    /// Every river's floodplain, each as its tiles. A board that was never told
    /// takes each patch of touching Floodplains for one river.
    pub fn floodplains(&self) -> std::borrow::Cow<'_, [Vec<Pos>]> {
        if !self.floodplains.is_empty() {
            return std::borrow::Cow::Borrowed(self.floodplains.as_slice());
        }
        let mut left: std::collections::BTreeSet<Pos> = self
            .tiles
            .iter()
            .filter(|(_, tile)| tile.is_floodplain())
            .map(|(position, _)| *position)
            .collect();
        let mut rivers = Vec::new();
        while let Some(source) = left.pop_first() {
            rivers.push(self.patch_around(source, |next| left.remove(&next)));
        }
        std::borrow::Cow::Owned(rivers)
    }

    /// The floodplains `position` lies on, each as its tiles: two where a
    /// tributary shares ground with its main river, none on dry land.
    pub fn floodplains_at(&self, position: Pos) -> Vec<std::borrow::Cow<'_, [Pos]>> {
        let known: Vec<_> = self
            .floodplains
            .iter()
            .filter(|river| river.contains(&position))
            .map(|river| std::borrow::Cow::Borrowed(river.as_slice()))
            .collect();
        let floods = |at: Pos| self.get(at).is_some_and(Tile::is_floodplain);
        if !known.is_empty() || !floods(position) {
            return known;
        }
        let mut met = std::collections::BTreeSet::from([position]);
        let patch = self.patch_around(position, |next| floods(next) && met.insert(next));
        vec![std::borrow::Cow::Owned(patch)]
    }

    /// `source` and every tile reached from it by steps `takes` accepts.
    fn patch_around(&self, source: Pos, mut takes: impl FnMut(Pos) -> bool) -> Vec<Pos> {
        let mut patch = vec![source];
        let mut reached = 0;
        while let Some(position) = patch.get(reached).copied() {
            reached += 1;
            let next = self.neighbors(position).into_iter();
            patch.extend(next.filter(|next| takes(*next)));
        }
        patch
    }

    fn build_adjacency(
        tiles: &TileGrid,
        topology: Topology,
        globe: Option<&crate::sphere::Sphere>,
        portals: Option<&PortalMap>,
    ) -> (
        std::sync::Arc<Vec<hex::Neighbors>>,
        std::sync::Arc<Vec<NeighborIndices>>,
    ) {
        let mut adjacency = Vec::with_capacity(tiles.len());
        let mut adjacency_indices = Vec::with_capacity(tiles.len());
        for tile in tiles.values() {
            let neighbors = {
                if let Some(globe) = globe {
                    globe.neighbors(tile.pos)
                } else {
                    let mut steps = hex::neighbors(tile.pos);
                    if let Some((heading, dest)) = portals.and_then(|p| p.link(tile.pos)) {
                        steps[heading] = dest;
                    }
                    steps
                        .into_iter()
                        .filter_map(|neighbor| {
                            let neighbor = Self::fold_on(topology, tiles.width, neighbor);
                            tiles.contains_key(&neighbor).then_some(neighbor)
                        })
                        .collect()
                }
            };
            let mut indices = NeighborIndices::default();
            for neighbor in neighbors {
                if let Some(index) = tiles.index_of(neighbor) {
                    indices.push(index);
                }
            }
            adjacency.push(neighbors);
            adjacency_indices.push(indices);
        }
        (
            std::sync::Arc::new(adjacency),
            std::sync::Arc::new(adjacency_indices),
        )
    }

    /// The globe this map is laid out on, or `None` on a cylinder.
    #[inline]
    pub fn sphere(&self) -> Option<&crate::sphere::Sphere> {
        self.globe.as_deref()
    }

    /// Whether travelling east far enough comes back round to where it began.
    ///
    /// A cylinder's two longitudes are one longitude and a globe closes on
    /// itself through its own geometry; a bounded arena has a wall there
    /// instead. A Möbius strip comes back round after both its faces. The browser needs
    /// this to know whether the chart it draws may be unrolled at all, so it
    /// is read off the built map rather than off the setup — a loaded save
    /// answers too.
    #[inline]
    pub fn wraps_east_west(&self) -> bool {
        self.sphere().is_some() || self.topology.wraps_east_west()
    }

    #[inline]
    pub fn get(&self, pos: Pos) -> Option<&Tile> {
        self.tiles.get(&pos)
    }

    /// Fold a position back onto the map's own longitudes.
    ///
    /// A cylinder's east and west edges are the same edge, so a step past one
    /// arrives at the other. A bounded rectangle has a wall there instead:
    /// the position stays outside the grid, and the tile lookup that every
    /// caller does next is what turns it into "there is nothing that way".
    #[inline]
    fn fold(&self, pos: Pos) -> Pos {
        Self::fold_on(self.topology, self.width, pos)
    }

    #[inline]
    fn fold_on(topology: Topology, width: i32, pos: Pos) -> Pos {
        if topology.wraps_east_west() {
            hex::canon(pos, width)
        } else {
            pos
        }
    }

    /// A position on the unrolled world read back onto the map: across the
    /// seam of a world that wraps, and left alone anywhere else.
    /// For whoever draws a straight line in plain hex arithmetic and needs to
    /// know which tiles it crossed.
    #[inline]
    pub fn folded(&self, pos: Pos) -> Pos {
        self.fold(pos)
    }

    /// The tiles that share an edge with this one, and are on the map.
    #[inline]
    pub fn neighbors(&self, pos: Pos) -> hex::Neighbors {
        if self.adjacency_topology == self.topology
            && std::sync::Arc::ptr_eq(&self.adjacency_slot, &self.tiles.slot)
        {
            if let Some(index) = self.tiles.index_of(pos) {
                return self.adjacency[index];
            }
        }
        self.neighbors_slow(pos)
    }

    #[cold]
    #[inline(never)]
    fn neighbors_slow(&self, pos: Pos) -> hex::Neighbors {
        if let Some(sphere) = self.sphere() {
            return sphere.neighbors(pos);
        }
        if self.portals.is_some() {
            return (0..6)
                .filter_map(|heading| self.step(pos, heading))
                .collect();
        }
        let mut out = hex::Neighbors::new();
        for neighbor in hex::neighbors(pos) {
            let neighbor = self.fold(neighbor);
            if self.tiles.contains_key(&neighbor) {
                out.push(neighbor);
            }
        }
        out
    }

    /// In-map neighbors for a tile already addressed in tile-vector order.
    /// The normal path is a shared cache; the fallback keeps hand-built maps
    /// correct if their public topology or tile grid was replaced directly.
    #[inline]
    pub fn neighbor_indices(&self, index: usize) -> NeighborIndices {
        if self.adjacency_topology == self.topology
            && std::sync::Arc::ptr_eq(&self.adjacency_slot, &self.tiles.slot)
        {
            if let Some(neighbors) = self.adjacency_indices.get(index) {
                return *neighbors;
            }
        }
        self.neighbor_indices_slow(index)
    }

    /// Direct slice of cached in-map neighbor tables when the adjacency table
    /// matches the current topology and tile slot layout, letting hot loops
    /// hoist the validity check once and borrow `&adj[index]` without copying.
    #[inline]
    pub fn cached_neighbor_indices(&self) -> Option<&[NeighborIndices]> {
        (self.adjacency_topology == self.topology
            && std::sync::Arc::ptr_eq(&self.adjacency_slot, &self.tiles.slot)
            && self.adjacency_indices.len() == self.tiles.len())
        .then_some(self.adjacency_indices.as_slice())
    }

    #[cold]
    #[inline(never)]
    fn neighbor_indices_slow(&self, index: usize) -> NeighborIndices {
        let mut out = NeighborIndices::default();
        let Some(tile) = self.tiles.values().as_slice().get(index) else {
            return out;
        };
        for neighbor in self.neighbors(tile.pos) {
            if let Some(index) = self.tiles.index_of(neighbor) {
                out.push(index);
            }
        }
        out
    }

    /// Every direction out of a tile, whether or not the world continues that
    /// way. A cylinder has an edge at the top and the bottom, and rules that
    /// ask "is this hex surrounded?" must see those as directions that lead
    /// nowhere rather than as directions that do not exist. A bounded arena
    /// has four such edges rather than two. A globe has none, so this is
    /// simply its neighbours.
    #[inline]
    pub fn around(&self, pos: Pos) -> hex::Neighbors {
        if self.sphere().is_some() {
            return self.neighbors(pos);
        }
        let mut steps = hex::neighbors(pos);
        if let Some((heading, dest)) = self.portals.as_ref().and_then(|p| p.link(pos)) {
            steps[heading] = dest;
        }
        steps
            .into_iter()
            .map(|neighbor| self.fold(neighbor))
            .collect()
    }

    #[cold]
    #[inline(never)]
    fn distance_non_planar(&self, a: Pos, b: Pos) -> i32 {
        match self.sphere() {
            Some(sphere) => sphere.distance(a, b),
            None => self.distance_through_portals(a, b),
        }
    }

    /// Apart from a globe's distance, which then saves no registers for it.
    #[cold]
    #[inline(never)]
    fn distance_through_portals(&self, a: Pos, b: Pos) -> i32 {
        match &self.portals {
            Some(portals) => portals.distance(self, a, b),
            None => hex::distance(a, b),
        }
    }

    #[cold]
    #[inline(never)]
    fn distance_capped_sphere(&self, a: Pos, b: Pos, cap: i32) -> i32 {
        self.sphere()
            .expect("distance_capped_sphere called without sphere")
            .distance_capped(a, b, cap)
    }

    /// Steps between two tiles along the world's own shape.
    #[inline]
    pub fn distance(&self, a: Pos, b: Pos) -> i32 {
        if self.globe.is_none() {
            match self.topology {
                Topology::Cylinder | Topology::Mobius => return hex::wdistance(a, b, self.width),
                Topology::Rectangle => return hex::distance(a, b),
                _ => {}
            }
        }
        self.distance_non_planar(a, b)
    }

    /// [`Self::distance`] that stops measuring at `cap`: the true distance up
    /// to it, `cap + 1` beyond. Cheaper on a globe, and the same answer to any
    /// question that only compares the distance with `cap`.
    #[inline]
    pub fn distance_capped(&self, a: Pos, b: Pos, cap: i32) -> i32 {
        if self.globe.is_none() {
            return self.distance(a, b).min(cap.saturating_add(1));
        }
        self.distance_capped_sphere(a, b, cap)
    }

    /// On a flat map one hex step changes each offset coordinate by at
    /// most one. If this whole box is inside a complete grid, no cell of
    /// the disk can hit a hole, leave the map or fold across a seam.
    #[inline]
    fn interior_disk(&self, center: Pos, radius: i32) -> bool {
        if !self.tiles.complete
            || self.width != self.tiles.width
            || self.height != self.tiles.height
            || radius < 0
        {
            return false;
        }
        let (col, row) = hex::axial_to_offset(center.0, center.1);
        col >= radius && row >= radius && col < self.width - radius && row < self.height - radius
    }

    /// Every tile within `radius` steps of `center`, sorted.
    pub fn disk(&self, center: Pos, radius: i32) -> Vec<Pos> {
        if let Some(sphere) = self.sphere() {
            return sphere.disk(center, radius);
        }
        if let Some(portals) = &self.portals {
            return portals.disk(self, center, radius, false);
        }
        if self.interior_disk(center, radius) {
            return hex::disk(center, radius);
        }
        // A disk with more cells than the map has tiles is cheaper to read off
        // the tiles. The settle-site scans ask for radius `width + height`,
        // whose disk has at least twelve cells for every tile of the map
        // (3(w + h)² ≥ 12wh), each folded and looked up, and on a cylinder
        // those that land back on the map sorted with their wrap duplicates.
        //
        // The two agree when the centre is one of the map's own longitudes
        // (`fold` leaves it alone, always true on a walled map): a tile is a
        // folded cell of the disk exactly when some east-west copy of it lies
        // within `radius`, and between two on-map columns the nearest copy is
        // at most one map width away, which is all `distance` measures.
        if radius >= 0
            && hex_disk_cells(radius) > self.tiles.len() as u64
            && self.fold(center) == center
        {
            return self.tiles_within(center, radius);
        }
        if radius < 0 {
            return Vec::new();
        }
        // `dq`/`dr` sweeps in ascending `(q, r)` order without repeats, and
        // dropping off-map cells keeps that order. Only a wrap fold on an
        // in-map cell can move it out of order or onto another, so only then
        // is the sort and de-duplication needed.
        let row_lo = -center.1;
        let row_hi = self.height - 1 - center.1;
        let cap = (hex_disk_cells(radius) as usize).min(self.tiles.len());
        let mut folded = false;
        let mut out = Vec::with_capacity(cap);
        for dq in -radius..=radius {
            let mut lo = (-radius).max(-dq - radius);
            let mut hi = radius.min(-dq + radius);
            lo = lo.max(row_lo);
            hi = hi.min(row_hi);
            if lo > hi {
                continue;
            }
            let q = center.0 + dq;
            for dr in lo..=hi {
                let pos = (q, center.1 + dr);
                let canonical = self.fold(pos);
                if self.tiles.index_of(canonical).is_some() {
                    folded |= canonical != pos;
                    out.push(canonical);
                }
            }
        }
        if folded {
            out.sort_unstable();
            out.dedup();
        }
        out
    }

    /// [`Self::disk`] read off the tile vector: every tile within `radius`
    /// of `center`, sorted. Only a tile its own position addresses counts,
    /// which is the tile a folded cell would have found.
    fn tiles_within(&self, center: Pos, radius: i32) -> Vec<Pos> {
        // `TileGrid::rebuild` stores `tiles` in strictly ascending `tile.pos`
        // order, so filtering preserves sorted order without a trailing sort.
        if self.tiles.is_complete_dense() {
            if self.tiles.index_of(center).is_some() && radius >= self.width + self.height {
                return self.tiles.values().map(|tile| tile.pos).collect();
            }
            return self
                .tiles
                .values()
                .filter(|tile| self.distance(center, tile.pos) <= radius)
                .map(|tile| tile.pos)
                .collect();
        }
        self.tiles
            .values()
            .enumerate()
            .filter(|(index, tile)| {
                self.tiles.index_of(tile.pos) == Some(*index)
                    && self.distance(center, tile.pos) <= radius
            })
            .map(|(_, tile)| tile.pos)
            .collect()
    }

    /// Visit every in-map tile within `radius` steps without allocating the
    /// result. This is for consumers that immediately filter or fold the
    /// answer; [`Self::disk`] remains the owned, sorted form.
    /// [`WorldMap::for_each_disk`], with each tile's distance from the centre
    /// where the globe's ring table already holds it. `None` on a flat map
    /// and beyond the ring table, where the caller measures as it always did.
    #[inline]
    pub fn for_each_disk_with_distance(
        &self,
        center: Pos,
        radius: i32,
        mut visit: impl FnMut(Pos, Option<i32>),
    ) {
        if let Some(sphere) = self.sphere() {
            sphere.for_each_disk_with_distance(center, radius, visit);
            return;
        }
        if let Some(portals) = &self.portals {
            portals.visit(self, center, radius, |p, d| {
                visit(p, Some(d));
                false
            });
            return;
        }
        self.for_each_disk(center, radius, |pos| visit(pos, None));
    }

    /// [`WorldMap::for_each_disk_with_distance`] for a caller that wants the
    /// tile itself: hands out each tile's index in the grid too, without
    /// looking it up where the globe's ring table holds it.
    #[inline]
    pub fn for_each_disk_tile(
        &self,
        center: Pos,
        radius: i32,
        mut visit: impl FnMut(usize, Pos, Option<i32>),
    ) {
        if radius > crate::sphere::NEAR_RADIUS {
            if let Some(sphere) = self.cells_are_tiles() {
                sphere.for_each_disk_cell(center, radius, |index, pos, distance| {
                    visit(index, pos, Some(distance));
                });
                return;
            }
        }
        self.for_each_disk_with_distance(center, radius, |pos, distance| {
            if let Some(index) = self.tiles.index_of(pos) {
                visit(index, pos, distance);
            }
        });
    }

    #[inline]
    pub fn for_each_disk(&self, center: Pos, radius: i32, mut visit: impl FnMut(Pos)) {
        if let Some(sphere) = self.sphere() {
            sphere.for_each_disk(center, radius, visit);
            return;
        }
        self.flat_disk_any(center, radius, |pos| {
            visit(pos);
            false
        });
    }

    /// Whether any tile of [`Self::disk`] satisfies `wanted`, stopping at the
    /// first that does. A yes-or-no answer cannot depend on the order the
    /// tiles are asked in, or on asking one twice. Walk the flat cells where
    /// they lie or the globe's rings as they are discovered.
    #[inline]
    pub fn disk_any(&self, center: Pos, radius: i32, wanted: impl FnMut(Pos) -> bool) -> bool {
        if let Some(sphere) = self.sphere() {
            return sphere.disk_any(center, radius, wanted);
        }
        self.flat_disk_any(center, radius, wanted)
    }

    fn flat_disk_any(&self, center: Pos, radius: i32, mut wanted: impl FnMut(Pos) -> bool) -> bool {
        if radius < 0 {
            return false;
        }
        if let Some(portals) = &self.portals {
            return portals.visit(self, center, radius, |p, _| wanted(p));
        }
        let interior = self.interior_disk(center, radius);
        let row_lo = -center.1;
        let row_hi = self.height - 1 - center.1;
        for dq in -radius..=radius {
            let mut lo = (-radius).max(-dq - radius);
            let mut hi = radius.min(-dq + radius);
            if !interior {
                lo = lo.max(row_lo);
                hi = hi.min(row_hi);
            }
            if lo > hi {
                continue;
            }
            let q = center.0 + dq;
            for dr in lo..=hi {
                let mut pos = (q, center.1 + dr);
                if !interior {
                    pos = self.fold(pos);
                    if self.tiles.index_of(pos).is_none() {
                        continue;
                    }
                }
                if wanted(pos) {
                    return true;
                }
            }
        }
        false
    }

    /// How many tiles of [`Self::disk`] satisfy `wanted`. A count does not
    /// depend on the order either. It would count a tile twice if two cells
    /// folded onto it. A flat disk wide enough to wrap onto itself uses
    /// [`Self::disk`] for deduplication. Globe rings already visit each tile once.
    #[inline]
    pub fn disk_count(
        &self,
        center: Pos,
        radius: i32,
        mut wanted: impl FnMut(Pos) -> bool,
    ) -> usize {
        if self.sphere().is_none() && self.topology.wraps_east_west() && 2 * radius >= self.width {
            return self
                .disk(center, radius)
                .into_iter()
                .filter(|pos| wanted(*pos))
                .count();
        }
        let mut count = 0;
        self.disk_any(center, radius, |pos| {
            count += usize::from(wanted(pos));
            false
        });
        count
    }

    /// Every in-map tile exactly `radius` steps from `center`, sorted.
    ///
    /// Globe rings outside the small shared geometry table are found as a
    /// breadth-first boundary, rather than materializing and sorting every
    /// inner tile in the corresponding disk.
    ///
    /// The cells are generated in ascending order, as [`Self::disk`]'s are,
    /// so only a wrap fold, which can move a cell out of order or onto
    /// another, needs the sort and de-duplication.
    pub fn ring(&self, center: Pos, radius: i32) -> Vec<Pos> {
        if let Some(sphere) = self.sphere() {
            return sphere.ring(center, radius);
        }
        if let Some(portals) = &self.portals {
            return portals.disk(self, center, radius.max(0), true);
        }
        let radius = radius.max(0);
        if radius == 0 {
            let canonical = self.fold(center);
            return if self.tiles.index_of(canonical).is_some() {
                vec![canonical]
            } else {
                Vec::new()
            };
        }
        if self.interior_disk(center, radius) {
            let mut out = Vec::with_capacity((6 * radius) as usize);
            let q_left = center.0 - radius;
            for dr in 0..=radius {
                out.push((q_left, center.1 + dr));
            }
            for dq in (-radius + 1)..radius {
                let lo = (-radius).max(-dq - radius);
                let hi = radius.min(-dq + radius);
                let q = center.0 + dq;
                out.push((q, center.1 + lo));
                out.push((q, center.1 + hi));
            }
            let q_right = center.0 + radius;
            for dr in -radius..=0 {
                out.push((q_right, center.1 + dr));
            }
            return out;
        }
        let row_lo = -center.1;
        let row_hi = self.height - 1 - center.1;
        let mut folded = false;
        let mut out = Vec::with_capacity(((6 * radius) as usize).min(self.tiles.len()));
        let complete_cylinder = self.topology.wraps_east_west()
            && self.tiles.complete
            && self.width == self.tiles.width
            && self.height == self.tiles.height;
        let width = self.width;
        let height = self.height;
        let mut push_cell = |pos: Pos| {
            if pos.1 < 0 || pos.1 >= height {
                return;
            }
            if complete_cylinder {
                let canonical = hex::canon(pos, width);
                folded |= canonical != pos;
                out.push(canonical);
                return;
            }
            let canonical = self.fold(pos);
            if self.tiles.index_of(canonical).is_some() {
                folded |= canonical != pos;
                out.push(canonical);
            }
        };
        let left_lo = 0_i32.max(row_lo);
        let left_hi = radius.min(row_hi);
        let q_left = center.0 - radius;
        for dr in left_lo..=left_hi {
            push_cell((q_left, center.1 + dr));
        }
        for dq in (-radius + 1)..radius {
            let lo = (-radius).max(-dq - radius);
            let hi = radius.min(-dq + radius);
            let q = center.0 + dq;
            push_cell((q, center.1 + lo));
            push_cell((q, center.1 + hi));
        }
        let right_lo = (-radius).max(row_lo);
        let right_hi = 0_i32.min(row_hi);
        let q_right = center.0 + radius;
        for dr in right_lo..=right_hi {
            push_cell((q_right, center.1 + dr));
        }
        if folded {
            out.sort_unstable();
            out.dedup();
        }
        out
    }

    /// How far the tile is from the equator, from 0 at the equator to 1 at a
    /// pole. Climate bands are painted from this, so it has to follow the
    /// world's real shape rather than its storage rectangle.
    pub fn polar_fraction(&self, pos: Pos) -> f64 {
        match self.sphere() {
            Some(sphere) => sphere.latitude(pos).abs() / std::f64::consts::FRAC_PI_2,
            None => {
                let (_, row) = hex::axial_to_offset(pos.0, pos.1);
                (2.0 * row as f64 / (self.height - 1).max(1) as f64 - 1.0).abs()
            }
        }
    }

    /// Where the tile stands on the world, in degrees of longitude
    /// (-180..180, east positive) and latitude (-90..90, north positive).
    ///
    /// A globe reads both off the sphere. A cylinder has no globe to read, so
    /// it is treated as the equirectangular projection it looks like: its
    /// columns are meridians spread evenly around the world and its rows are
    /// parallels from pole to pole, which is the same reading
    /// [`Self::polar_fraction`] already takes of a row. Anything that wants to
    /// place a real-world feature — Earth's coastlines, a civilization's
    /// homeland — can then ask the world where it is without first asking what
    /// shape it is.
    pub fn lon_lat(&self, pos: Pos) -> (f64, f64) {
        match self.sphere() {
            Some(sphere) => (
                sphere.longitude(pos).to_degrees(),
                sphere.latitude(pos).to_degrees(),
            ),
            None => {
                let (col, row) = hex::axial_to_offset(pos.0, pos.1);
                let longitude = 360.0 * col as f64 / self.width.max(1) as f64 - 180.0;
                let latitude = 90.0 - 180.0 * row as f64 / (self.height - 1).max(1) as f64;
                (longitude, latitude)
            }
        }
    }

    /// The unit vector the tile's centre points along, on the unit sphere the
    /// world's longitudes and latitudes describe. A globe has a real centre to
    /// return; a cylinder gets the point its projection names, which is what
    /// makes "nearest to this homeland" answerable on either shape.
    pub fn direction(&self, pos: Pos) -> [f64; 3] {
        if let Some(center) = self.sphere().and_then(|sphere| sphere.center(pos)) {
            return center;
        }
        let (longitude, latitude) = self.lon_lat(pos);
        let (longitude, latitude) = (longitude.to_radians(), latitude.to_radians());
        [
            trig::cos(latitude) * trig::cos(longitude),
            trig::cos(latitude) * trig::sin(longitude),
            trig::sin(latitude),
        ]
    }

    /// The neighbour `heading` steps around the tile, used by anything that
    /// travels in a fixed direction. A cylinder or an arena counts from due
    /// east; a globe counts around the tile's own outline.
    /// [`Self::step`] by the compass: a [`hex::DIRS`] heading means the same
    /// way on every map. On a globe, whose tiles have no first neighbour, it
    /// is the neighbour that lies nearest to that way.
    pub fn compass_step(&self, pos: Pos, heading: usize) -> Option<Pos> {
        if self.sphere().is_none() {
            return self.step(pos, heading);
        }
        let (longitude, latitude) = self.lon_lat(pos);
        let wanted = 60.0 * (heading % 6) as f64;
        self.neighbors(pos).into_iter().min_by(|a, b| {
            let off = |to: Pos| {
                let (to_longitude, to_latitude) = self.lon_lat(to);
                let east = (to_longitude - longitude + 540.0).rem_euclid(360.0) - 180.0;
                let east = east * trig::cos(latitude.to_radians());
                let way = trig::atan2(to_latitude - latitude, east).to_degrees();
                ((way - wanted + 540.0).rem_euclid(360.0) - 180.0).abs()
            };
            off(*a).total_cmp(&off(*b))
        })
    }

    #[inline]
    pub fn step(&self, pos: Pos, heading: usize) -> Option<Pos> {
        if self.sphere().is_some() {
            let neighbors = self.neighbors(pos);
            return neighbors.get(heading % neighbors.len().max(1)).copied();
        }
        if let Some((outward, dest)) = self.portals.as_ref().and_then(|p| p.link(pos)) {
            if heading % 6 == outward {
                return Some(dest);
            }
        }
        let step = hex::DIRS[heading % 6];
        let next = self.fold((pos.0 + step.0, pos.1 + step.1));
        self.tiles.contains_key(&next).then_some(next)
    }

    /// Direction index from one adjacent tile to another, accounting for the
    /// east-west cylindrical seam or, on a globe, for the tile's own outline.
    /// An arena has no seam to account for.
    #[inline]
    pub fn direction_to(&self, from: Pos, to: Pos) -> Option<usize> {
        #[inline]
        fn direct_dir(dq: i32, dr: i32) -> Option<usize> {
            match (dq, dr) {
                (1, 0) => Some(0),
                (1, -1) => Some(1),
                (0, -1) => Some(2),
                (-1, 0) => Some(3),
                (-1, 1) => Some(4),
                (0, 1) => Some(5),
                _ => None,
            }
        }
        if let Some(sphere) = self.sphere() {
            return sphere.direction_to(from, to);
        }
        if let Some(portals) = &self.portals {
            return direct_dir(to.0 - from.0, to.1 - from.1).or_else(|| {
                portals
                    .link(from)
                    .and_then(|(heading, dest)| (dest == to).then_some(heading))
            });
        }
        let dq = to.0 - from.0;
        let dr = to.1 - from.1;
        // A step changes the offset column by at most one. Away from
        // the seam, every neighbour is already in its own column. Keep
        // the folded walk at either edge on narrow maps where several
        // directions can lead to the same tile.
        let (col, _) = hex::axial_to_offset(from.0, from.1);
        if self.topology == Topology::Rectangle || (col > 0 && col < self.width - 1) {
            return direct_dir(dq, dr);
        }
        if self.topology.wraps_east_west() && self.width > 2 && (col == 0 || col == self.width - 1)
        {
            if !(-1..=1).contains(&dr) {
                return None;
            }
            let (to_col, _) = hex::axial_to_offset(to.0, to.1);
            if to_col < 0 || to_col >= self.width {
                return None;
            }
            if let Some(d) = direct_dir(dq, dr) {
                return Some(d);
            }
            return if col == 0 {
                direct_dir(dq - self.width, dr)
            } else {
                direct_dir(dq + self.width, dr)
            };
        }
        hex::neighbors(from)
            .into_iter()
            .map(|p| self.fold(p))
            .position(|p| p == to)
    }

    /// Add or remove the river segment shared by two adjacent tiles.
    /// Returns false when either tile is absent or the positions are not
    /// adjacent. Keeping both edge masks in sync makes saves and observations
    /// self-contained tile by tile.
    pub fn set_river_edge(&mut self, a: Pos, b: Pos, present: bool) -> bool {
        let (Some(there), Some(back)) = (self.direction_to(a, b), self.direction_to(b, a)) else {
            return false;
        };
        if !self.tiles.contains_key(&a) || !self.tiles.contains_key(&b) {
            return false;
        }
        for (at, edge) in [(a, there), (b, back)] {
            // Who opens a tile for writing tells all that keep something about it.
            if self.tiles[&at].river_edges[edge] != present {
                self.tiles.get_mut(&at).unwrap().river_edges[edge] = present;
            }
        }
        true
    }

    /// Whether the shared boundary between two adjacent tiles carries a river.
    #[inline]
    pub fn has_river_edge(&self, a: Pos, b: Pos) -> bool {
        let Some(tile) = self.tiles.get(&a) else {
            return false;
        };
        // Read the actual edges. An observed tile's riverside flag alone
        // cannot tell us which boundary, if any, carries a known river.
        tile.river_edges != [false; 6]
            && self.direction_to(a, b).is_some_and(|d| tile.river_edges[d])
    }

    /// Add or remove a coastal cliff on the shared edge between two tiles.
    ///
    /// A cliff is a shoreline feature, never a generic elevation boundary:
    /// setting one is therefore valid only when exactly one side is water.
    /// Clearing remains allowed for an old save whose terrain later changed.
    pub fn set_cliff_edge(&mut self, a: Pos, b: Pos, present: bool) -> bool {
        let (Some(there), Some(back)) = (self.direction_to(a, b), self.direction_to(b, a)) else {
            return false;
        };
        let (Some(a_tile), Some(b_tile)) = (self.tiles.get(&a), self.tiles.get(&b)) else {
            return false;
        };
        if present && !Self::is_cliff_shore(a_tile, b_tile) {
            return false;
        }
        for (at, edge) in [(a, there), (b, back)] {
            if self.tiles[&at].cliff_edges[edge] != present {
                self.tiles.get_mut(&at).unwrap().cliff_edges[edge] = present;
            }
        }
        true
    }

    /// Whether the two tiles form the shoreline where a coastal cliff may sit.
    /// `WorldMap` deliberately does not own the rules database, so this names
    /// the complete built-in water terrain set directly.
    fn is_cliff_shore(a: &Tile, b: &Tile) -> bool {
        let water = |tile: &Tile| matches!(tile.terrain.as_str(), "coast" | "ocean" | "lake");
        water(a) != water(b)
    }

    #[inline]
    pub fn has_cliff_edge(&self, a: Pos, b: Pos) -> bool {
        let (Some(a_tile), Some(b_tile)) = (self.tiles.get(&a), self.tiles.get(&b)) else {
            return false;
        };
        a_tile.cliff_edges != [false; 6]
            && b_tile.cliff_edges != [false; 6]
            && Self::is_cliff_shore(a_tile, b_tile)
            && self
                .direction_to(a, b)
                .is_some_and(|d| a_tile.cliff_edges[d])
            && self
                .direction_to(b, a)
                .is_some_and(|d| b_tile.cliff_edges[d])
    }

    pub fn clear_rivers(&mut self) {
        for tile in self.tiles.values_mut() {
            tile.river_edges = [false; 6];
            tile.riverside = false;
        }
    }
}

impl Tile {
    /// One of the three Floodplains, the ground a river floods.
    #[inline]
    pub fn is_floodplain(&self) -> bool {
        matches!(
            self.feature.as_deref(),
            Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
        )
    }

    #[inline]
    pub fn has_river(&self) -> bool {
        self.riverside || self.river_edges.iter().any(|edge| *edge)
    }
}

/// A set of tiles held as one bit each.
///
/// Visibility is unioned constantly — every unit's view into its owner's,
/// every ally's into the alliance's — and doing that through a `BTreeSet` of
/// positions meant an allocation and a tree descent per tile. Bits are
/// indexed by [`TileGrid::index_of`], which runs in position order, so
/// reading a `TileBits` back out yields tiles already sorted.
#[derive(Clone, Default, PartialEq)]
pub struct TileBits {
    words: Vec<u64>,
}

/// A unit's immutable sight set and the range of words it occupies.
/// A typical source sees a few columns. The span comes from the actual
/// bits, so a ray across a seam or on a globe can still span the map.
#[derive(Clone)]
pub struct SharedSight {
    bits: std::sync::Arc<TileBits>,
    /// Inclusive start and exclusive end word indices spanning every non-zero
    /// word in `bits.words`, so `SharedSight::new` performs zero heap
    /// allocations and `add_to` vectorizes over just the live slice.
    start: u32,
    end: u32,
}

impl SharedSight {
    #[inline]
    pub fn new(bits: std::sync::Arc<TileBits>) -> Self {
        let words = &bits.words;
        let (start, end) = match words.iter().position(|&w| w != 0) {
            Some(first) => {
                let last = words[first..]
                    .iter()
                    .rposition(|&w| w != 0)
                    .map_or(first, |offset| first + offset);
                (first as u32, (last + 1) as u32)
            }
            None => (0, 0),
        };
        Self { bits, start, end }
    }

    #[inline]
    pub fn bits(&self) -> &std::sync::Arc<TileBits> {
        &self.bits
    }

    #[inline]
    pub fn word_span(&self) -> (usize, usize) {
        (self.start as usize, self.end as usize)
    }

    /// Reclaim and zero the underlying `TileBits` buffer when this sight is
    /// uniquely owned, avoiding `Vec<u64>` reallocation and `Arc` drop churn
    /// when rotating TLS vision caches.
    #[inline]
    pub fn into_reusable_bits(self, tiles_len: usize) -> Option<TileBits> {
        let mut bits = std::sync::Arc::try_unwrap(self.bits).ok()?;
        let words_len = tiles_len.div_ceil(64);
        let start = (self.start as usize).min(bits.words.len());
        let end = (self.end as usize).min(bits.words.len());
        if start < end {
            bits.words[start..end].fill(0);
        }
        if bits.words.len() != words_len {
            bits.words.resize(words_len, 0);
        }
        Some(bits)
    }

    #[inline]
    pub fn add_to(&self, into: &mut TileBits) {
        let src_words = &self.bits.words;
        if into.words.len() < src_words.len() {
            into.words.resize(src_words.len(), 0);
        }
        let start = self.start as usize;
        let end = self.end as usize;
        if start < end {
            for (dst, &src) in into.words[start..end]
                .iter_mut()
                .zip(&src_words[start..end])
            {
                *dst |= src;
            }
        }
    }
}

impl TileBits {
    pub fn with_capacity(tiles: usize) -> TileBits {
        TileBits {
            words: vec![0; tiles.div_ceil(64)],
        }
    }

    /// Every tile of a map of `tiles` hexes. The bits past the last tile in
    /// the final word are set too and are never asked about: nothing looks up
    /// an index the map has no tile for.
    pub fn all(tiles: usize) -> TileBits {
        TileBits {
            words: vec![u64::MAX; tiles.div_ceil(64)],
        }
    }

    #[inline]
    pub fn insert(&mut self, index: usize) {
        let word = index / 64;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (index % 64);
    }

    #[inline]
    pub fn remove(&mut self, index: usize) {
        if let Some(word) = self.words.get_mut(index / 64) {
            *word &= !(1 << (index % 64));
        }
    }

    #[inline]
    pub fn contains(&self, index: usize) -> bool {
        self.words
            .get(index / 64)
            .is_some_and(|word| word & (1 << (index % 64)) != 0)
    }

    #[inline]
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    #[inline]
    pub fn words_mut(&mut self) -> &mut Vec<u64> {
        &mut self.words
    }

    #[inline]
    pub fn union_with(&mut self, other: &TileBits) {
        if self.words.len() < other.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        for (into, from) in self.words.iter_mut().zip(&other.words) {
            *into |= *from;
        }
    }

    #[inline]
    pub fn union_with_span(&mut self, other: &TileBits, start: usize, end: usize) {
        let end = end.min(other.words.len());
        if start >= end {
            return;
        }
        if self.words.len() < end {
            self.words.resize(end, 0);
        }
        for (into, &from) in self.words[start..end]
            .iter_mut()
            .zip(&other.words[start..end])
        {
            *into |= from;
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.words.iter_mut().for_each(|word| *word = 0);
    }

    /// Whether every tile in this set is also in `other`.
    #[inline]
    pub fn is_subset_of(&self, other: &TileBits) -> bool {
        self.words
            .iter()
            .enumerate()
            .all(|(slot, word)| word & !other.words.get(slot).copied().unwrap_or(0) == 0)
    }

    #[inline]
    pub fn is_subset_of_span(&self, other: &TileBits, start: usize, end: usize) -> bool {
        let end = end.min(self.words.len());
        if start >= end {
            return true;
        }
        let dst = &other.words;
        for (offset, &word) in self.words[start..end].iter().enumerate() {
            if word != 0 && (word & !dst.get(start + offset).copied().unwrap_or(0)) != 0 {
                return false;
            }
        }
        true
    }

    /// Whether a tile in the words `span` of both is in this set and in `other`.
    #[inline]
    pub fn meets_in_span(&self, other: &TileBits, (start, end): (usize, usize)) -> bool {
        let end = end.min(self.words.len()).min(other.words.len());
        // Every word is read, which a computer does several at a time.
        start < end
            && self.words[start..end]
                .iter()
                .zip(&other.words[start..end])
                .fold(0, |both, (ours, theirs)| both | (ours & theirs))
                != 0
    }

    /// The set members in ascending index order.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter_except(None)
    }

    /// Repeated views usually cover much the same ground. Remove the
    /// known bits a word at a time before visiting the remaining indices.
    #[inline]
    pub fn iter_except<'a>(
        &'a self,
        covered: Option<&'a Self>,
    ) -> impl Iterator<Item = usize> + 'a {
        let skip = covered.map_or(&[][..], |set| set.words.as_slice());
        self.words.iter().enumerate().flat_map(move |(slot, word)| {
            let mut bits = word & !skip.get(slot).copied().unwrap_or(0);
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(slot * 64 + bit)
            })
        })
    }
}

impl TileGrid {
    /// The positions in a bit set, in map order.
    pub fn positions(&self, bits: &TileBits) -> impl Iterator<Item = Pos> + '_ {
        self.positions_except(bits, None)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Visit the positions in `bits` that are absent from `covered`, in
    /// map order. The last word of `TileBits::all` can include padding.
    #[inline]
    pub fn positions_except<'a>(
        &'a self,
        bits: &'a TileBits,
        covered: Option<&'a TileBits>,
    ) -> impl Iterator<Item = Pos> + 'a {
        bits.iter_except(covered)
            .filter_map(|index| self.tiles.tiles.get(index).map(|tile| tile.pos))
    }
}

#[cfg(test)]
mod cow_overlay_tests {
    use super::*;

    fn remembered_at(
        pos: Pos,
        owner: Option<usize>,
        resource: Option<Name>,
        turn: u32,
    ) -> RememberedTile {
        let mut tile = Tile::new(pos);
        tile.resource = resource;
        RememberedTile {
            tile,
            owner,
            seen_turn: turn,
        }
    }

    #[test]
    fn shared_tile_memory_absorbs_small_writes_without_cloning_base_maps() {
        let mut base = TileMemory::default();
        let initial: Vec<(Pos, RememberedTile)> = (0..10)
            .map(|x| {
                let pos = (x, 0);
                let res = (x == 2).then(|| crate::name!("iron"));
                (pos, remembered_at(pos, Some(0), res, 1))
            })
            .collect();
        base.remember_many(initial, 1);

        let mut shared = base.clone();
        assert!(std::sync::Arc::ptr_eq(&base.tiles, &shared.tiles));
        assert!(std::sync::Arc::ptr_eq(&base.stamps, &shared.stamps));

        // Update an existing position, add two brand-new positions, and
        // update seen turns on a shared TileMemory.
        let epoch_before = shared.content_epoch();
        shared.remember_many(
            vec![
                ((2, 0), remembered_at((2, 0), Some(1), None, 4)),
                (
                    (12, 0),
                    remembered_at((12, 0), Some(0), Some(crate::name!("horses")), 4),
                ),
                ((11, 0), remembered_at((11, 0), None, None, 4)),
            ],
            4,
        );
        shared.mark_seen_many([(0, 0), (1, 0), (11, 0), (99, 99)].into_iter(), 5);

        // Underlying base maps stayed shared without deep cloning.
        assert!(std::sync::Arc::ptr_eq(&base.tiles, &shared.tiles));
        assert!(std::sync::Arc::ptr_eq(&base.stamps, &shared.stamps));
        assert_eq!(base.len(), 10);
        assert_eq!(shared.len(), 12);
        assert!(shared.contains_key(&(11, 0)));
        assert!(shared.contains_key(&(12, 0)));
        assert!(!shared.contains_key(&(99, 99)));
        assert_eq!(shared.seen_turn(&(0, 0)), 5);
        assert_eq!(shared.seen_turn(&(11, 0)), 5);
        assert_eq!(shared.seen_turn(&(12, 0)), 4);
        assert_eq!(shared.get(&(2, 0)).unwrap().owner, Some(1));
        assert!(shared.get(&(2, 0)).unwrap().tile.resource.is_none());
        assert!(shared.has_hidden_resource(|r| r == crate::name!("horses")));
        assert!(!shared.has_hidden_resource(|r| r == crate::name!("iron")));
        assert_eq!(
            shared.writes_since(epoch_before),
            Some(vec![(2, 0), (12, 0), (11, 0)])
        );

        // Compare against an unshared TileMemory given the exact same sequence.
        let mut reference = TileMemory::from(Vec::from(base.clone()));
        reference.remember_many(
            vec![
                ((2, 0), remembered_at((2, 0), Some(1), None, 4)),
                (
                    (12, 0),
                    remembered_at((12, 0), Some(0), Some(crate::name!("horses")), 4),
                ),
                ((11, 0), remembered_at((11, 0), None, None, 4)),
            ],
            4,
        );
        reference.mark_seen_many([(0, 0), (1, 0), (11, 0), (99, 99)].into_iter(), 5);

        assert!(shared == reference);
        assert_eq!(shared.iter().len(), reference.iter().len());
        let shared_items: Vec<_> = shared.iter().map(|(&p, &t)| (p, t)).collect();
        let ref_items: Vec<_> = reference.iter().map(|(&p, &t)| (p, t)).collect();
        assert!(shared_items == ref_items);
        let shared_keys: Vec<_> = shared.keys().copied().collect();
        let ref_keys: Vec<_> = reference.keys().copied().collect();
        assert_eq!(shared_keys, ref_keys);
        assert!(Vec::from(shared.clone()) == Vec::from(reference.clone()));

        // Redaction over an overlaid TileMemory keeps parity too.
        shared.redact_resources(|r| r == crate::name!("horses"));
        reference.redact_resources(|r| r == crate::name!("horses"));
        assert!(shared == reference);
        assert!(!shared.has_hidden_resource(|r| r == crate::name!("horses")));
    }

    #[test]
    fn a_memory_told_again_is_the_memory_told_anew() {
        let mut next = 11u64;
        let mut draw = move |below: usize| {
            next = next
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (next >> 33) as usize % below
        };
        let (mut told, mut anew) = (TileMemory::default(), TileMemory::default());
        let mut places: Vec<Pos> = Vec::new();
        let mut views = Vec::new();
        let mut kept = 0;
        for turn in 1..=300u32 {
            // Mostly the same places, sometimes more, and once in a while fewer.
            if draw(3) == 0 {
                places.extend((0..draw(30)).map(|_| (draw(20) as i32 - 5, draw(20) as i32)));
                places.sort_unstable();
                places.dedup();
            }
            if draw(20) == 0 {
                places.retain(|pos| pos.1 % 4 != 0);
            }
            let salt = draw(50) as i32;
            let read = |pos: Pos| {
                let kind = (pos.0 * 7 + pos.1 * 3 + salt).rem_euclid(9);
                let resource = [
                    Some(crate::name!("iron")),
                    Some(crate::name!("horses")),
                    None,
                ];
                let resource = resource[kind.min(2) as usize];
                remembered_at(pos, (kind > 5).then_some(kind as usize), resource, turn)
            };
            let (epoch, tree) = (told.content_epoch(), std::sync::Arc::as_ptr(&told.tiles));
            told.replace_all(&places, turn, read);
            anew.forget_all();
            for &pos in &places {
                anew.remember(pos, read(pos), turn);
            }
            kept += usize::from(std::sync::Arc::as_ptr(&told.tiles) == tree);
            assert!(told == anew, "turn {turn}");
            assert!(told.keys().eq(&places) && told.len() == places.len());
            assert_eq!(told.resource_positions, anew.resource_positions);
            assert!(places.iter().all(|pos| told.seen_turn(pos) == turn));
            assert!(told.content_epoch() > epoch);
            assert_eq!(told.writes_since(epoch), None);
            // What play does in between: looks and small writes, with views
            // of the memory still held or not.
            match draw(4) {
                0 => views.push(told.clone()),
                1 => views.clear(),
                2 => {
                    for memory in [&mut told, &mut anew] {
                        memory.remember((3, 40), read((3, 40)), turn);
                        memory.mark_seen_many([(0, 0), (3, 40)].into_iter(), turn + 1);
                    }
                }
                _ => {}
            }
        }
        assert!(kept > 60, "the tree was kept {kept} times");
    }

    #[test]
    fn tile_grid_weak_tracks_identity_without_pinning_strong_count() {
        let mut grid = TileGrid::new(6, 4);
        let tok = grid.weak_token();
        assert!(tok.matches(&grid));
        assert_eq!(std::sync::Arc::strong_count(&grid.tiles), 1);

        let before_ptr = std::sync::Arc::as_ptr(&grid.tiles);
        grid.get_mut(&(0, 0)).unwrap().road = 2;
        // Mutated in place because `tok` did not bump strong_count.
        assert_eq!(std::sync::Arc::as_ptr(&grid.tiles), before_ptr);
        assert!(!tok.matches(&grid));

        let tok2 = grid.weak_token();
        assert!(tok2.matches(&grid));
        let other = TileGrid::new(6, 4);
        assert!(!tok2.matches(&other));
        drop(grid);
        assert!(!tok2.matches(&other));
    }

    #[test]
    fn shared_sight_span_preserves_exact_bits_and_length() {
        for word_count in [0usize, 1, 8, 54, 70] {
            let mut bits = TileBits::with_capacity(word_count * 64 + 64);
            for w in 0..word_count {
                bits.insert(w * 64 + (w % 64));
            }
            let shared = SharedSight::new(std::sync::Arc::new(bits.clone()));
            if word_count == 0 {
                assert_eq!((shared.start, shared.end), (0, 0));
            } else {
                assert_eq!(
                    (shared.start as usize, shared.end as usize),
                    (0, word_count)
                );
            }
            let mut dst = TileBits::with_capacity(64);
            shared.add_to(&mut dst);
            assert_eq!(dst.words.len(), bits.words.len());
            assert_eq!(dst.iter().count(), word_count);
            for w in 0..word_count {
                assert!(dst.contains(w * 64 + (w % 64)));
            }
        }
    }

    #[test]
    fn a_copy_into_the_last_look_aheads_buffer_is_the_same_map() {
        let mut next = 7u64;
        let mut draw = move |below: usize| {
            next = next
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (next >> 33) as usize % below
        };
        let positions: Vec<Pos> = TileGrid::new(37, 23).keys().copied().collect();
        // Two boards with histories of their own, and a map of another size.
        let mut boards = [TileGrid::new(37, 23), TileGrid::new(37, 23)];
        let other = TileGrid::new(20, 11);
        let mut write = |grid: &mut TileGrid, kept: &mut Vec<Tile>| {
            let value = draw(5) as u8 + 1;
            if draw(40) == 0 {
                for (tile, kept) in grid.values_mut().zip(kept) {
                    tile.pillaged_road = value;
                    kept.pillaged_road = value;
                }
                return;
            }
            for _ in 0..=draw(4) {
                let at = draw(positions.len());
                let tile = grid.get_mut(&positions[at]).unwrap();
                tile.road = value;
                kept[at].road = value;
            }
        };
        let mut reused = 0;
        let mut last = std::ptr::null();
        for round in 0..400 {
            let board = &mut boards[usize::from(round % 7 == 0)];
            let mut kept: Vec<Tile> = board.values().copied().collect();
            if round % 3 == 0 {
                write(board, &mut kept);
            }
            let before = kept.clone();
            let mut ahead = board.clone();
            write(&mut ahead, &mut kept);
            let buffer = ahead.values().as_slice().as_ptr();
            reused += usize::from(buffer == last);
            assert!(ahead.values().eq(&kept), "round {round}");
            assert!(board.values().eq(&before), "round {round}");
            if round % 11 == 0 {
                let mut small = other.clone();
                small.get_mut(&(0, 0)).unwrap().road = 1;
                assert_eq!(small.values().filter(|tile| tile.road == 1).count(), 1);
            }
            last = buffer;
        }
        assert!(reused > 200, "{reused} copies reused the last buffer");
    }

    #[test]
    fn differing_positions_uses_common_ancestor_across_diverged_branches() {
        let mut base = TileGrid::new(10, 8);
        base.get_mut(&(0, 0)).unwrap().road = 1;
        base.get_mut(&(1, 0)).unwrap().hills = true;

        // Fork two branches from `base` and mutate distinct, overlapping, and
        // reverted tiles on both sides so neither is a linear ancestor of the other.
        let mut left = base.clone();
        let mut right = base.clone();

        left.get_mut(&(2, 0)).unwrap().road = 2;
        left.get_mut(&(3, 0)).unwrap().hills = true;
        left.get_mut(&(4, 0)).unwrap().road = 3;
        left.get_mut(&(4, 0)).unwrap().road = 0; // reverted back to base

        right.get_mut(&(3, 0)).unwrap().hills = true; // identical mutation on both
        right.get_mut(&(5, 0)).unwrap().road = 1;
        right.get_mut(&(0, 0)).unwrap().road = 2;

        // Verify common-ancestor fast path actually engages.
        assert!(left.common_ancestor_write_slices(&right).is_some());
        let expected: Vec<Pos> = left
            .values()
            .zip(right.values())
            .filter(|(a, b)| !a.same_contents(b))
            .map(|(a, _)| a.pos)
            .collect();
        assert_eq!(left.differing_positions(&right), Some(expected.clone()));
        assert_eq!(right.differing_positions(&left), Some(expected));

        // Verify `base_state_id` remains exact even after a branch drains WRITE_LOG.
        let mut drained = base.clone();
        let mut sibling = base.clone();
        sibling.get_mut(&(1, 1)).unwrap().road = 2;
        for step in 0..(WRITE_LOG + 16) {
            drained.get_mut(&(2, 2)).unwrap().road = (step % 3) as u8;
        }
        // `base` is older than `drained`'s drained log window, so common-ancestor
        // safely falls back to the full comparison and still returns exact diffs.
        let expected_drained: Vec<Pos> = drained
            .values()
            .zip(sibling.values())
            .filter(|(a, b)| !a.same_contents(b))
            .map(|(a, _)| a.pos)
            .collect();
        assert_eq!(
            drained.differing_positions(&sibling),
            Some(expected_drained.clone())
        );
        // Repeated queries hit the TLS diff cache symmetrically and stay exact
        // after further mutations advance `state_id`.
        assert_eq!(
            sibling.differing_positions(&drained),
            Some(expected_drained)
        );
        sibling.get_mut(&(3, 3)).unwrap().hills = true;
        let expected_after: Vec<Pos> = drained
            .values()
            .zip(sibling.values())
            .filter(|(a, b)| !a.same_contents(b))
            .map(|(a, _)| a.pos)
            .collect();
        assert_eq!(drained.differing_positions(&sibling), Some(expected_after));
    }
}
