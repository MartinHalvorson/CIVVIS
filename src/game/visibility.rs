//! Visibility: line of sight, what each unit and player can see, and fog
//! memory.
//!
//! Sight heights and line of sight (`sight_height`, `has_line_of_sight`,
//! `unit_has_line_of_sight_from`), the tiles a unit sees, a player's and a
//! team's visibility and their refresh (including the parallel, deferred
//! and snapshot paths), revealing tiles, contacts made in sight, sharing
//! visibility memories, and fog memory.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::sync::OnceLock;

use super::*;

mod first_meeting;
use crate::shared_sort::SharedSort;

type TurnVisStamp = (u64, u64, u64, u32, u8, bool);

const UV_PRESENT: u8 = 1;
const UV_SEE_THROUGH_WOODS: u8 = 2;
const UV_FLYING: u8 = 4;
const UV_SUPPORT: u8 = 8;
const UV_NAVAL_RAIDER: u8 = 16;

#[inline]
fn eq_str_inline(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let len = ab.len();
    if len != bb.len() {
        return false;
    }
    if std::ptr::eq(ab.as_ptr(), bb.as_ptr()) {
        return true;
    }
    if len >= 8 {
        if len <= 16 {
            let a0 = u64::from_ne_bytes(ab[..8].try_into().unwrap());
            let b0 = u64::from_ne_bytes(bb[..8].try_into().unwrap());
            let a1 = u64::from_ne_bytes(ab[len - 8..].try_into().unwrap());
            let b1 = u64::from_ne_bytes(bb[len - 8..].try_into().unwrap());
            return ((a0 ^ b0) | (a1 ^ b1)) == 0;
        }
        let (ac, _) = ab.as_chunks::<8>();
        let (bc, _) = bb.as_chunks::<8>();
        for (x, y) in ac.iter().zip(bc.iter()) {
            if u64::from_ne_bytes(*x) != u64::from_ne_bytes(*y) {
                return false;
            }
        }
        let a_tail = u64::from_ne_bytes(ab[len - 8..].try_into().unwrap());
        let b_tail = u64::from_ne_bytes(bb[len - 8..].try_into().unwrap());
        return a_tail == b_tail;
    }
    if len >= 4 {
        let a0 = u32::from_ne_bytes(ab[..4].try_into().unwrap());
        let b0 = u32::from_ne_bytes(bb[..4].try_into().unwrap());
        let a1 = u32::from_ne_bytes(ab[len - 4..].try_into().unwrap());
        let b1 = u32::from_ne_bytes(bb[len - 4..].try_into().unwrap());
        return ((a0 ^ b0) | (a1 ^ b1)) == 0;
    }
    if len >= 2 {
        let a0 = u16::from_ne_bytes(ab[..2].try_into().unwrap());
        let b0 = u16::from_ne_bytes(bb[..2].try_into().unwrap());
        let a1 = u16::from_ne_bytes(ab[len - 2..].try_into().unwrap());
        let b1 = u16::from_ne_bytes(bb[len - 2..].try_into().unwrap());
        return ((a0 ^ b0) | (a1 ^ b1)) == 0;
    }
    len == 0 || ab[0] == bb[0]
}

#[inline(never)]
fn extend_positions_except_span(
    out: &mut BTreeSet<Pos>,
    tiles: &[Tile],
    bits: &TileBits,
    covered: &TileBits,
    start: usize,
    end: usize,
) {
    let words = bits.words();
    let end = end.min(words.len());
    if start >= end {
        return;
    }
    let skip = covered.words();
    let both_end = end.min(skip.len());
    if out.is_empty() {
        struct DiffSpanIter<'a> {
            words: &'a [u64],
            skip: &'a [u64],
            tiles: &'a [Tile],
            slot: usize,
            end: usize,
            both_end: usize,
            cur_bits: u64,
            cur_base: usize,
        }
        impl Iterator for DiffSpanIter<'_> {
            type Item = Pos;
            #[inline]
            fn next(&mut self) -> Option<Pos> {
                loop {
                    while self.cur_bits != 0 {
                        let bit = self.cur_bits.trailing_zeros() as usize;
                        self.cur_bits &= self.cur_bits - 1;
                        if let Some(tile) = self.tiles.get(self.cur_base + bit) {
                            return Some(tile.pos);
                        }
                    }
                    while self.slot < self.end {
                        let s = self.slot;
                        self.slot += 1;
                        let diff = if s < self.both_end {
                            self.words[s] & !self.skip[s]
                        } else {
                            self.words[s]
                        };
                        if diff != 0 {
                            self.cur_bits = diff;
                            self.cur_base = s << 6;
                            break;
                        }
                    }
                    if self.cur_bits == 0 {
                        return None;
                    }
                }
            }
        }
        *out = DiffSpanIter {
            words,
            skip,
            tiles,
            slot: start,
            end,
            both_end,
            cur_bits: 0,
            cur_base: 0,
        }
        .collect();
        return;
    }
    let tile_len = tiles.len();
    let mut push_diff = |slot: usize, mut diff: u64| {
        let base = slot << 6;
        if base + 64 <= tile_len {
            let chunk = &tiles[base..base + 64];
            while diff != 0 {
                let bit = diff.trailing_zeros() as usize;
                diff &= diff - 1;
                out.insert(chunk[bit].pos);
            }
        } else {
            while diff != 0 {
                let bit = diff.trailing_zeros() as usize;
                diff &= diff - 1;
                if let Some(tile) = tiles.get(base + bit) {
                    out.insert(tile.pos);
                }
            }
        }
    };
    if start < both_end {
        for (offset, (&word, &cov)) in words[start..both_end]
            .iter()
            .zip(&skip[start..both_end])
            .enumerate()
        {
            let diff = word & !cov;
            if diff != 0 {
                push_diff(start + offset, diff);
            }
        }
    }
    let tail_start = start.max(both_end);
    for (offset, &word) in words[tail_start..end].iter().enumerate() {
        if word != 0 {
            push_diff(tail_start + offset, word);
        }
    }
}

enum ContactRosterSource<'a> {
    None,
    Shared(&'a ContactRoster),
    Lazy(&'a mut Option<ContactRoster>, Option<u64>),
}

struct BitPositions<'a> {
    words: &'a [u64],
    tiles: &'a [Tile],
    next_slot: usize,
    cur_word: u64,
    cur_base: usize,
}

impl<'a> BitPositions<'a> {
    #[inline]
    fn new(bits: &'a TileBits, tiles: &'a [Tile]) -> Self {
        Self {
            words: bits.words(),
            tiles,
            next_slot: 0,
            cur_word: 0,
            cur_base: 0,
        }
    }
}

impl Iterator for BitPositions<'_> {
    type Item = Pos;

    #[inline]
    fn next(&mut self) -> Option<Pos> {
        loop {
            if self.cur_word != 0 {
                let bit = self.cur_word.trailing_zeros() as usize;
                self.cur_word &= self.cur_word - 1;
                let idx = self.cur_base + bit;
                if let Some(tile) = self.tiles.get(idx) {
                    return Some(tile.pos);
                }
                return None;
            }
            if self.next_slot >= self.words.len() {
                return None;
            }
            let slot = self.next_slot;
            self.next_slot = slot + 1;
            let word = self.words[slot];
            if word != 0 {
                self.cur_word = word;
                self.cur_base = slot * 64;
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct UnitVisionEntry {
    pub(super) sight: i32,
    pub(super) flags: u8,
}

pub(crate) struct UnitVisionTable {
    entries: Vec<UnitVisionEntry>,
    feature_sight_through: Vec<i8>,
    natural_wonders: Vec<bool>,
    defending_districts: Vec<bool>,
    promo_sight: Vec<f64>,
    promo_see_through_woods: Vec<f64>,
    promo_camouflage: Vec<f64>,
}

impl UnitVisionTable {
    #[inline]
    pub(super) fn get(rules: &Rules) -> &Self {
        rules.unit_vision_table.get_or_init(|| Self::build(rules))
    }

    fn build(rules: &Rules) -> Self {
        let names = VisibilityNames::get();
        let mut max_id = 0usize;
        for (name, _) in &rules.units {
            max_id = max_id.max(name.id() as usize);
        }
        let mut entries = vec![UnitVisionEntry::default(); max_id + 1];
        for (name, spec) in &rules.units {
            let mut flags = UV_PRESENT;
            if !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(names.see_through_woods)
                    .unwrap_or(0.0)
                    > 0.0
            {
                flags |= UV_SEE_THROUGH_WOODS;
            }
            if spec.domain.as_deref() == Some("air") {
                flags |= UV_FLYING;
            }
            if spec.class == "support" {
                flags |= UV_SUPPORT;
            }
            if spec.promotion_class == "naval_raider" {
                flags |= UV_NAVAL_RAIDER;
            }
            entries[name.id() as usize] = UnitVisionEntry {
                sight: spec.sight,
                flags,
            };
        }
        let mut max_feat = 0usize;
        let mut max_nw = 0usize;
        for (&name, spec) in &rules.features {
            if spec.sight_through != 0 {
                max_feat = max_feat.max(name.id() as usize);
            }
            if spec.natural_wonder {
                max_nw = max_nw.max(name.id() as usize);
            }
        }
        let mut feature_sight_through = if max_feat > 0 {
            vec![0i8; max_feat + 1]
        } else {
            Vec::new()
        };
        let mut natural_wonders = if max_nw > 0 {
            vec![false; max_nw + 1]
        } else {
            Vec::new()
        };
        for (&name, spec) in &rules.features {
            if spec.sight_through != 0 {
                feature_sight_through[name.id() as usize] = spec.sight_through as i8;
            }
            if spec.natural_wonder {
                natural_wonders[name.id() as usize] = true;
            }
        }
        let city_center = crate::name!("city_center");
        let mut max_dist = 0usize;
        for (&name, spec) in &rules.districts {
            if name != city_center && spec.defense > 0.0 {
                max_dist = max_dist.max(name.id() as usize);
            }
        }
        let mut defending_districts = if max_dist > 0 {
            vec![false; max_dist + 1]
        } else {
            Vec::new()
        };
        for (&name, spec) in &rules.districts {
            if name != city_center && spec.defense > 0.0 {
                defending_districts[name.id() as usize] = true;
            }
        }
        let mut max_p_sight = 0usize;
        let mut max_p_stw = 0usize;
        let mut max_p_camo = 0usize;
        for (&name, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            if spec.effects.get_name(names.sight).is_some() {
                max_p_sight = max_p_sight.max(name.id() as usize + 1);
            }
            if spec.effects.get_name(names.see_through_woods).is_some() {
                max_p_stw = max_p_stw.max(name.id() as usize + 1);
            }
            if spec.effects.get_name(names.camouflage).is_some() {
                max_p_camo = max_p_camo.max(name.id() as usize + 1);
            }
        }
        let mut promo_sight = vec![0.0; max_p_sight];
        let mut promo_see_through_woods = vec![0.0; max_p_stw];
        let mut promo_camouflage = vec![0.0; max_p_camo];
        for (&name, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            let id = name.id() as usize;
            if let Some(v) = spec.effects.get_name(names.sight) {
                promo_sight[id] = v;
            }
            if let Some(v) = spec.effects.get_name(names.see_through_woods) {
                promo_see_through_woods[id] = v;
            }
            if let Some(v) = spec.effects.get_name(names.camouflage) {
                promo_camouflage[id] = v;
            }
        }
        Self {
            entries,
            feature_sight_through,
            natural_wonders,
            defending_districts,
            promo_sight,
            promo_see_through_woods,
            promo_camouflage,
        }
    }

    #[inline]
    pub(super) fn promo_sight(&self, unit: &Unit) -> i32 {
        if unit.promotions.is_empty() || self.promo_sight.is_empty() {
            return 0;
        }
        let mut total = 0.0;
        for &p in &unit.promotions {
            if let Some(&v) = self.promo_sight.get(p.id() as usize) {
                total += v;
            }
        }
        total as i32
    }

    #[inline]
    pub(super) fn promo_see_through_woods_sum(&self, unit: &Unit) -> f64 {
        if unit.promotions.is_empty() || self.promo_see_through_woods.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        for &p in &unit.promotions {
            if let Some(&v) = self.promo_see_through_woods.get(p.id() as usize) {
                total += v;
            }
        }
        total
    }

    #[inline]
    pub(super) fn promo_see_through_woods(&self, unit: &Unit) -> bool {
        self.promo_see_through_woods_sum(unit) > 0.0
    }

    #[inline]
    pub(super) fn promo_has_camouflage(&self, unit: &Unit) -> bool {
        if unit.promotions.is_empty() || self.promo_camouflage.is_empty() {
            return false;
        }
        let mut total = 0.0;
        for &p in &unit.promotions {
            if let Some(&v) = self.promo_camouflage.get(p.id() as usize) {
                total += v;
            }
        }
        total > 0.0
    }

    #[inline]
    pub(super) fn entry(&self, kind: Name) -> UnitVisionEntry {
        self.entries
            .get(kind.id() as usize)
            .copied()
            .unwrap_or_default()
    }

    #[inline]
    pub(super) fn is_support(&self, kind: Name) -> bool {
        self.entry(kind).flags & UV_SUPPORT != 0
    }

    #[inline]
    pub(super) fn is_naval_raider(&self, kind: Name) -> bool {
        self.entry(kind).flags & UV_NAVAL_RAIDER != 0
    }

    #[inline]
    pub(super) fn feature_sight_through(&self, feature: Name) -> i32 {
        self.feature_sight_through
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(0) as i32
    }

    #[inline]
    pub(super) fn is_natural_wonder(&self, feature: Name) -> bool {
        self.natural_wonders
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    pub(super) fn district_has_defenses(&self, kind: Name) -> bool {
        self.defending_districts
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(false)
    }
}

struct VisibilityNames {
    mountain: Name,
    forest: Name,
    jungle: Name,
    encampment: Name,
    sight: Name,
    see_through_woods: Name,
    camouflage: Name,
    destroyer: Name,
    scout: Name,
}

impl VisibilityNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<VisibilityNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            mountain: crate::name!("mountain"),
            forest: crate::name!("forest"),
            jungle: crate::name!("jungle"),
            encampment: crate::name!("encampment"),
            sight: crate::name!("sight"),
            see_through_woods: crate::name!("see_through_woods"),
            camouflage: crate::name!("camouflage"),
            destroyer: crate::name!("destroyer"),
            scout: crate::name!("scout"),
        })
    }
}

/// The six unit axial step vectors in counter-clockwise order so adjacent pairs
/// `(RING1_DIRS[k], RING1_DIRS[(k + 1) % 6])` span the six diagonal ring-2 rays
/// and `2 * RING1_DIRS[k]` span the six straight ring-2 rays.
pub(super) const RING1_DIRS: [Pos; 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];

struct CachedHeightField {
    heights: HeightField,
    rules: std::sync::Weak<Rules>,
}

const UNIT_VISION_BUCKET_COUNT: usize = 16;
const UNIT_VISION_BUCKET_WAYS: usize = 8;
const UNIT_VISION_WHOLE_WAYS: usize = 8;
const VIS_TLS_CACHE_SLOTS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
struct UnitVisionSig {
    uid: u32,
    origin: Pos,
    kind_id: u32,
    promo_packed: u32,
}

#[inline]
fn hash_unit_vision_sig(acc: u64, sig: UnitVisionSig) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let a = (u64::from(sig.uid) << 32) | u64::from(sig.kind_id);
    let b = (u64::from(sig.origin.0 as u32) << 32) | u64::from(sig.origin.1 as u32);
    let mut h = (acc ^ a).wrapping_mul(MUL);
    h ^= h >> 29;
    h = (h ^ b).wrapping_mul(MUL);
    h ^= h >> 29;
    h = (h ^ u64::from(sig.promo_packed)).wrapping_mul(MUL);
    h ^ (h >> 29)
}

#[derive(Default)]
struct UnitBucketSlot {
    stamp: u64,
    tiles_len: usize,
    sig_hash: u64,
    sigs: Vec<UnitVisionSig>,
    sight: Option<SharedSight>,
}

/// Sparse `(word_index, nonzero_word_bits)` bucket entry for per-bucket unit
/// vision caching. Each 1/16 bucket typically covers only 1–3 units (~8–15
/// nonzero words instead of an entire 640-byte map `TileBits`), slashing L1
/// cache footprint and merge bandwidth while avoiding per-bucket `Arc<TileBits>`
/// allocation and zero-fill churn.
#[derive(Default)]
struct UnitBucketSparseSlot {
    stamp: u64,
    tiles_len: usize,
    sig_hash: u64,
    sigs: Vec<UnitVisionSig>,
    words: Vec<(u16, u64)>,
    valid: bool,
}

#[derive(Default)]
struct UnitBucketPair {
    ways: [UnitBucketSparseSlot; UNIT_VISION_BUCKET_WAYS],
    next_way: u8,
}

#[derive(Default)]
struct SeatUnitVisionCache {
    whole: [UnitBucketSlot; UNIT_VISION_WHOLE_WAYS],
    whole_next: u8,
    buckets: [UnitBucketPair; UNIT_VISION_BUCKET_COUNT],
}

struct UnitVisionBucketCache {
    rules: std::sync::Weak<Rules>,
    seats: Vec<SeatUnitVisionCache>,
}

struct UnitVisionMissScratch {
    bucket_sigs: [Vec<UnitVisionSig>; UNIT_VISION_BUCKET_COUNT],
    sparse_bufs: [Vec<(u16, u64)>; UNIT_VISION_BUCKET_COUNT],
    scratch_bits: TileBits,
}

impl UnitVisionMissScratch {
    fn new() -> Self {
        Self {
            bucket_sigs: [const { Vec::new() }; UNIT_VISION_BUCKET_COUNT],
            sparse_bufs: [const { Vec::new() }; UNIT_VISION_BUCKET_COUNT],
            scratch_bits: TileBits::with_capacity(0),
        }
    }
}

thread_local! {
    static FRESH_VIS_SCRATCH: std::cell::RefCell<Vec<(u32, Pos)>> = const { std::cell::RefCell::new(Vec::new()) };
    static NEWLY_EXPLORED_SCRATCH: std::cell::RefCell<Vec<(u32, Pos)>> = const { std::cell::RefCell::new(Vec::new()) };
    static NEWLY_EXPLORED_POS_SCRATCH: std::cell::RefCell<Vec<Pos>> = const { std::cell::RefCell::new(Vec::new()) };
    static IN_SIGHT_SCRATCH: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    static HEIGHT_FIELD_SCRATCH: std::cell::RefCell<[Option<CachedHeightField>; VIS_TLS_CACHE_SLOTS]> =
        const { std::cell::RefCell::new([const { None }; VIS_TLS_CACHE_SLOTS]) };
    static UNIT_VISION_BUCKETS: std::cell::RefCell<[Option<UnitVisionBucketCache>; VIS_TLS_CACHE_SLOTS]> =
        const { std::cell::RefCell::new([const { None }; VIS_TLS_CACHE_SLOTS]) };
    static UNIT_VISION_WHOLE_SCRATCH: std::cell::RefCell<Vec<UnitVisionSig>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static UNIT_VISION_MISS_SCRATCH: std::cell::RefCell<UnitVisionMissScratch> =
        std::cell::RefCell::new(UnitVisionMissScratch::new());
}

/// Format `"discovered_continent:{continent}"` into a stack buffer so checking
/// an already-discovered continent allocates nothing.
#[inline]
fn format_continent_key(buf: &mut [u8; 48], continent: usize) -> &str {
    const PREFIX: &[u8] = b"discovered_continent:";
    buf[..PREFIX.len()].copy_from_slice(PREFIX);
    let mut digits = [0u8; 20];
    let mut n = continent;
    let mut dlen = 0usize;
    if n == 0 {
        digits[0] = b'0';
        dlen = 1;
    } else {
        while n > 0 {
            digits[dlen] = b'0' + (n % 10) as u8;
            n /= 10;
            dlen += 1;
        }
    }
    for i in 0..dlen {
        buf[PREFIX.len() + i] = digits[dlen - 1 - i];
    }
    // SAFETY: PREFIX and decimal digits are strictly ASCII.
    std::str::from_utf8(&buf[..PREFIX.len() + dlen]).expect("ascii key")
}

/// The index of every tile a meetable seat owns, and of every tile a unit of
/// its stands on, grouped by owning seat id.
struct ContactRoster {
    land_tiles: Vec<u32>,
    land_ranges: Vec<(u32, u32)>,
    unit_tiles: Vec<u32>,
    unit_ranges: Vec<(u32, u32)>,
}

impl ContactRoster {
    #[inline]
    fn land_of(&self, owner: usize) -> &[u32] {
        let Some(&(start, end)) = self.land_ranges.get(owner) else {
            return &[];
        };
        &self.land_tiles[start as usize..end as usize]
    }

    #[inline]
    fn units_of(&self, owner: usize) -> &[u32] {
        let Some(&(start, end)) = self.unit_ranges.get(owner) else {
            return &[];
        };
        &self.unit_tiles[start as usize..end as usize]
    }
}

impl Game {
    /// Introduce two seats to each other, permanently and in both directions.
    ///
    /// Meeting is mutual: a scout that walks into sight of a border city has
    /// been seen doing it. Recording both halves here means contact does not
    /// depend on whose visibility happens to be refreshed first.
    pub(crate) fn record_contact(&mut self, first: usize, second: usize) {
        if first == second {
            return;
        }
        let diplomatic = |player: Option<&Player>| {
            player.is_some_and(|player| !player.is_barbarian && !player.is_free_city)
        };
        if !diplomatic(self.players.get(first)) || !diplomatic(self.players.get(second)) {
            return;
        }
        // Reaching for a seat mutably copies it, so ask before taking.
        // MOMENT_PLAYER_MET_MAJOR is +1 to each side, and completing the table
        // is MOMENT_PLAYER_MET_ALL_MAJORS at +3, or +5 first in the world.
        let major = |player: &Player| player.is_major();
        let living_major = |player: &Player| player.alive && player.is_major();
        let major_civilization = |player: &Player| player.is_major();
        let city_state = |player: &Player| player.alive && player.is_minor && !player.is_barbarian;
        let between_majors = self.players.get(first).is_some_and(major)
            && self.players.get(second).is_some_and(major);
        for (observer, subject) in [(first, second), (second, first)] {
            if self.has_met(observer, subject) {
                continue;
            }
            // Civilization VI grants the first major civilization to discover
            // a city-state one Envoy *at that city-state*.  This is not an
            // unallocated envoy stock: it is already the first point of
            // influence, so the next deliberate send is no longer eligible
            // for Diplomatic League's first-send bonus.
            //
            // Check only the durable contact ledger, not map positions or
            // hidden state.  A city-state can be seen by several units in one
            // action; the first insertion below wins deterministically and
            // later sightings see that recorded contact.
            let observer_is_major = self.players.get(observer).is_some_and(living_major);
            let subject_is_city_state = self.players.get(subject).is_some_and(city_state);
            if observer_is_major && subject_is_city_state {
                if self.is_at_war(observer, subject) {
                    self.players[observer].met_at_war.push(subject);
                }
                let first_discovery = !self.players.iter().any(|other| {
                    other.id != observer
                        && major_civilization(other)
                        && other.met.contains(&subject)
                });
                if first_discovery {
                    let envoys = &mut self.players[observer].envoys;
                    match envoys.iter_mut().find(|(minor, _)| *minor == subject) {
                        Some((_, count)) => *count += 1,
                        None => envoys.push((subject, 1)),
                    }
                }
            }
            if between_majors {
                let player = &self.players[observer];
                if player.tourism_lifetime > 0.0
                    || player.tourism_pressure.contains_key(&subject)
                    || player.targeted_tourism.contains_key(&subject)
                    || player.pre_contact_tourism_pressure.contains_key(&subject)
                {
                    // Freeze what could actually reach this rival before contact.
                    // Otherwise the lifetime fallback would backfill the passive
                    // Tourism the next time this pair is read.
                    let pressure = self.tourism_pressure_against(observer, subject);
                    self.players[observer]
                        .tourism_pressure
                        .insert(subject, pressure);
                    self.players[observer]
                        .pre_contact_tourism_pressure
                        .remove(&subject);
                }
            }
            self.players[observer].met.insert(subject);
            if between_majors {
                self.add_historic_moment(observer, "MOMENT_PLAYER_MET_MAJOR");
                self.note_met_all_majors(observer);
            }
        }
    }

    /// `MOMENT_PLAYER_MET_ALL_MAJORS`, +3, or +5 as
    /// `MOMENT_PLAYER_MET_ALL_MAJORS_FIRST_IN_WORLD`.
    pub(super) fn note_met_all_majors(&mut self, pid: usize) {
        if self.players[pid].counters.contains_key("met_all_majors") {
            return;
        }
        let outstanding = self.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && !self.has_met(pid, other.id)
        });
        if outstanding {
            return;
        }
        self.first_historic_moment(
            pid,
            "met_all_majors",
            Some("MOMENT_PLAYER_MET_ALL_MAJORS"),
            Some("MOMENT_PLAYER_MET_ALL_MAJORS_FIRST_IN_WORLD"),
        );
    }

    /// Technology/civic visibility plus the non-stacking relationship sources
    /// Civ VI exposes: an outgoing trade route, one Delegation/Embassy, and the
    /// better of an Alliance and the best Listening Post, up to Top Secret.
    /// Secret Agents and Master Spies provide two levels instead of one while
    /// embedded in a rival city.
    pub fn diplomatic_visibility(&self, source: usize, target: usize) -> f64 {
        // A live host's own answer outranks the derivation: the mirror fills
        // `observed_visibility` from `GetVisibilityOn` and the derived sum
        // below cannot see a rival's trade routes, spies or trees.
        if let Some(observed) = self
            .players
            .get(source)
            .and_then(|player| player.observed_visibility.get(&target))
        {
            return *observed;
        }
        let level = self.tree_effect(source, "diplomatic_visibility")
            + self.great_person_bonus(source, "great_person:diplomatic_visibility")
            + self.diplomatic_mission_to(source, target).is_some() as u8 as f64
            + self.routes.iter().any(|route| {
                route.ends > self.turn
                    && route.owner == source
                    && self
                        .cities
                        .get(&route.dest)
                        .is_some_and(|city| city.owner == target)
            }) as u8 as f64
            + self.trading_post_visibility(source, target)
            // `UNIQUE_LEADER_ADD_VISIBILITY`: Catherine starts one level up.
            + (self.has_flying_squadron(source) && self.has_met(source, target)) as u8 as f64
            // One Listening Post counts, however many there are, and an ally's
            // adds nothing: "it does no good to spy on your allies!"
            + self
                .spies
                .values()
                .filter(|spy| spy.owner == source && spy.captured_by.is_none())
                .filter_map(|spy| {
                    let mission = spy.mission.as_ref()?;
                    let city = self.cities.get(&mission.city)?;
                    (mission.kind == "listening_post"
                        && mission.ends > self.turn
                        && city.owner == target)
                        .then_some(if spy.level >= 2 { 2.0 } else { 1.0 })
                })
                .fold(self.are_allied(source, target) as u8 as f64, f64::max);
        level.min(Self::TOP_SECRET)
    }

    /// The last two of the five `Visibilities`, counted from none.
    const SECRET: f64 = 3.0;
    const TOP_SECRET: f64 = 4.0;

    /// Whether `pid`'s access to a rival opens the panel of its `city`: Secret opens
    /// the Capital's, Top Secret every city's (`Visibilities_XP2`; docs/FIDELITY.md,
    /// "What Secret access shows").
    pub fn sees_inside_city(&self, pid: usize, city: &City) -> bool {
        let level = if self.city_has_palace(city) {
            Self::SECRET
        } else {
            Self::TOP_SECRET
        };
        city.owner != pid
            && self.players[city.owner].is_major()
            && self.has_met(pid, city.owner)
            && self.diplomatic_visibility(pid, city.owner) >= level
    }

    /// Whether a resource is revealed to a player by its technology/civic.
    pub fn resource_visible_to(&self, pid: usize, res: impl crate::specmap::SpecKey) -> bool {
        self.rules
            .resources
            .get(res)
            .is_some_and(|spec| self.unlocked(pid, &spec.tech, &spec.civic))
    }

    /// Borrow a warm thread-local [`HeightField`] keyed on `(vision_geometry_stamp,
    /// tile_count, rules)`. Uses a 4-slot MRU ring so alternating between an
    /// authoritative board and a redacted decision view (`rules_with_unknown_terrain`)
    /// keeps both `HeightField` tables warm without clearing and rebuilding on
    /// every view transition.
    pub(super) fn with_tls_height_field<R>(
        &self,
        geometry_stamp: Option<u64>,
        f: impl FnOnce(&mut HeightField) -> R,
    ) -> R {
        let stamp = geometry_stamp.unwrap_or_else(|| self.vision_geometry_stamp());
        let tiles = self.map.tiles.len();
        let rules_ptr = Arc::as_ptr(&self.rules);
        let mut cached = HEIGHT_FIELD_SCRATCH.with(|cell| {
            let mut slots = cell.borrow_mut();
            // 1. Exact `(stamp, tiles, rules)` match.
            if let Some(idx) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.heights.stamp == stamp
                        && e.heights.tiles == tiles
                        && std::ptr::eq(e.rules.as_ptr(), rules_ptr)
                })
            }) {
                return slots[idx].take();
            }
            // 2. Same `rules` entry whose geometry moved — reuse its backing
            //    vectors without evicting a different `Rules` variant.
            if let Some(idx) = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|e| std::ptr::eq(e.rules.as_ptr(), rules_ptr))
            }) {
                return slots[idx].take();
            }
            // 3. If an empty slot remains, allocate a fresh entry so all live
            //    `Rules` variants stay warm; otherwise recycle the LRU slot.
            if slots.iter().any(Option::is_none) {
                None
            } else {
                slots[VIS_TLS_CACHE_SLOTS - 1].take()
            }
        });
        match cached.as_mut() {
            Some(entry) => {
                let rules_same = std::ptr::eq(entry.rules.as_ptr(), rules_ptr);
                let valid =
                    entry.heights.stamp == stamp && entry.heights.tiles == tiles && rules_same;
                if !valid {
                    entry.heights.stamp = stamp;
                    entry.heights.tiles = tiles;
                    entry.heights.sight.clear();
                    entry.heights.open.clear();
                    entry.heights.wooded.clear();
                    if !rules_same {
                        entry.rules = Arc::downgrade(&self.rules);
                    }
                }
            }
            None => {
                cached = Some(CachedHeightField {
                    heights: HeightField::for_map(stamp, tiles),
                    rules: Arc::downgrade(&self.rules),
                });
            }
        }
        struct ReturnGuard(Option<CachedHeightField>);
        impl Drop for ReturnGuard {
            fn drop(&mut self) {
                if let Some(entry) = self.0.take() {
                    HEIGHT_FIELD_SCRATCH.with(|cell| {
                        let mut slots = cell.borrow_mut();
                        if let Some(empty) = slots.iter().position(Option::is_none) {
                            slots[..=empty].rotate_right(1);
                            slots[0] = Some(entry);
                        } else {
                            slots.rotate_right(1);
                            slots[0] = Some(entry);
                        }
                    });
                }
            }
        }
        let mut guard = ReturnGuard(cached);
        let entry = guard.0.as_mut().unwrap();
        f(&mut entry.heights)
    }

    pub(super) fn reveal(&mut self, pid: usize, pos: Pos, radius: i32) {
        if self.visibility_suppressed
            || pid >= self.players.len()
            || !self.map.tiles.contains_key(&pos)
        {
            return;
        }
        let height = self.see_from_level(pos);
        let shared = self.with_tls_height_field(None, |heights| {
            self.rays_from_shared(heights, pos, radius, height, false, false)
        });
        let span = shared.word_span();
        let visible = &**shared.bits();
        // `apply` refreshes the complete team view after an ordinary action.
        // Here only the sight just revealed by this mutation is needed. In
        // particular, a moving unit must keep ground and Wonders seen en route
        // even when it ends the turn somewhere else; recomputing every other
        // unit's unchanged sight at every step merely duplicates the refresh
        // below. Recording contacts locally preserves the same mid-turn
        // diplomacy unlocks while an AI turn is being coalesced.
        self.record_contacts_in_sight_bounded(
            pid,
            visible,
            span,
            None,
            ContactRosterSource::None,
            Some((pos, radius)),
        );
        let mut memory_world = None;
        self.refresh_visibility_snapshot_span(pid, visible, span, &mut memory_world);
    }

    /// A sight height the sweep has already worked out, or a fresh one.
    #[inline]
    fn sight_height_via(&self, heights: &mut HeightField, pos: Pos) -> i32 {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return 0;
        };
        self.sight_height_via_index(heights, index)
    }

    #[inline]
    fn sight_height_via_index(&self, heights: &mut HeightField, index: usize) -> i32 {
        let tiles = heights.tiles;
        if let Some(cache) = HeightField::table(tiles, &mut heights.sight) {
            if cache[index] != HeightField::UNKNOWN {
                return cache[index] as i32;
            }
            let tile = &self.map.tiles.values().as_slice()[index];
            let height = self.strike_target_height_at(tile);
            heights.sight[index] = height as i16;
            return height;
        }
        let tile = &self.map.tiles.values().as_slice()[index];
        self.strike_target_height_at(tile)
    }

    #[inline]
    fn blocker_height_via(
        &self,
        heights: &mut HeightField,
        pos: Pos,
        see_through_woods: bool,
    ) -> i32 {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return 0;
        };
        self.blocker_height_via_index(heights, index, see_through_woods)
    }

    #[inline]
    fn blocker_height_via_index(
        &self,
        heights: &mut HeightField,
        index: usize,
        see_through_woods: bool,
    ) -> i32 {
        let tiles = heights.tiles;
        let slot = if see_through_woods {
            &mut heights.open
        } else {
            &mut heights.wooded
        };
        if let Some(cache) = HeightField::table(tiles, slot) {
            if cache[index] != HeightField::UNKNOWN {
                return cache[index] as i32;
            }
            let tile = &self.map.tiles.values().as_slice()[index];
            let height = self.blocker_height_at(tile, see_through_woods);
            cache[index] = height as i16;
            return height;
        }
        let tile = &self.map.tiles.values().as_slice()[index];
        self.blocker_height_at(tile, see_through_woods)
    }

    /// The shipped `Terrains.SightModifier`/`SightThroughModifier`, which carry
    /// the same value for every terrain in the game database: Mountain 2, Hills
    /// 1, everything else — including all water — 0. Elevation is a terrain
    /// property alone; no feature raises the ground a unit stands on.
    #[inline]
    pub(super) fn terrain_sight_level(tile: &Tile) -> i32 {
        if tile.terrain == VisibilityNames::get().mountain {
            2
        } else {
            i32::from(tile.hills)
        }
    }

    /// How high a viewer standing here looks out from — the shipped
    /// `SightModifier`, and at least a Hill's from a City Center or a standing
    /// defended district. On top of Hills it adds nothing: in 60 live Deity
    /// games a viewer in a Hills city saw over none of 34 Mountains and wooded
    /// Hills two tiles off, and one in a flat city over all of 156 Hills.
    #[inline]
    pub(super) fn see_from_level(&self, pos: Pos) -> i32 {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return 0;
        };
        let tile = &self.map.tiles.values().as_slice()[index];
        self.see_from_level_at(index, tile)
    }

    #[inline]
    pub(crate) fn unit_sees_through_woods(&self, unit: &super::Unit) -> bool {
        self.unit_effect(unit, "see_through_woods") > 0.0
    }

    #[inline]
    pub(crate) fn see_from_level_at(&self, index: usize, tile: &Tile) -> i32 {
        Self::terrain_sight_level(tile).max(self.district_viewpoint_at(index, tile))
    }

    #[inline]
    fn see_from_level_at_with_tables(
        &self,
        index: usize,
        tile: &Tile,
        unit_vis: &UnitVisionTable,
        names: &VisibilityNames,
    ) -> i32 {
        Self::terrain_sight_level(tile)
            .max(self.district_viewpoint_at_with_tables(index, tile, unit_vis, names))
    }

    #[inline]
    pub(crate) fn strike_target_height_at(&self, tile: &Tile) -> i32 {
        let base = Self::terrain_sight_level(tile);
        match tile.feature {
            Some(_) => base + self.feature_sight_through_name(tile.feature),
            None => base,
        }
    }

    #[inline]
    pub(crate) fn blocker_height_at(&self, tile: &Tile, see_through_woods: bool) -> i32 {
        let base = Self::terrain_sight_level(tile);
        let Some(feature) = tile.feature else {
            return base;
        };
        if see_through_woods {
            let names = VisibilityNames::get();
            if feature == names.forest || feature == names.jungle {
                return base;
            }
        }
        base + self.feature_sight_through_name(Some(feature))
    }

    /// How high the terrain on a tile stands: the shipped `SightThroughModifier`
    /// of its terrain plus that of its feature. Woods and Rainforest each add 1,
    /// so a wooded Hill reaches 2 and stands exactly as tall as a Mountain;
    /// Mount Everest and Yosemite add 2 more while Crater Lake, the Pantanal and
    /// the Great Barrier Reef add nothing at all.
    fn sight_height(&self, pos: Pos) -> i32 {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return 0;
        };
        let tile = &self.map.tiles.values().as_slice()[index];
        self.strike_target_height_at(tile)
    }

    #[inline]
    fn feature_sight_through_name(&self, feature: Option<Name>) -> i32 {
        feature.map_or(0, |feature| {
            UnitVisionTable::get(&self.rules).feature_sight_through(feature)
        })
    }

    /// The nearest unwrapped image of `to`, plus its distance from `from`, so
    /// a ray across the seam is drawn as the short way round rather than back
    /// across the whole cylinder. The ray consumes both values, and retaining
    /// the winning comparison avoids measuring the same three images again.
    pub(super) fn unwrapped_toward(&self, from: Pos, to: Pos) -> (Pos, i32) {
        if self.map.topology == crate::world::Topology::Rectangle
            || self.map.portal_zones().is_some()
        {
            return (to, hex::distance(from, to));
        }
        let width = self.map.width;
        let d0 = hex::distance(from, to);
        if d0 * 2 < width {
            return (to, d0);
        }
        let left = (to.0 - width, to.1);
        let dl = hex::distance(from, left);
        let right = (to.0 + width, to.1);
        let dr = hex::distance(from, right);
        if dl <= d0 && dl <= dr {
            (left, dl)
        } else if d0 <= dr {
            (to, d0)
        } else {
            (right, dr)
        }
    }

    /// Walk one hex corridor from `from` to `to`, checking every tile strictly
    /// between the two endpoints for cover.
    ///
    /// The corridor is consumed as it is drawn — one position of lookahead is
    /// enough to know whether the tile just passed was an interior one — so a
    /// sight ray costs no allocation at all.
    #[allow(clippy::too_many_arguments)]
    /// Where a point of a flat sight line lies: wrapped on a cylinder, and left where it is on a map that does not
    /// wrap, where a point past the wall reads no tile and so gives no cover.
    ///
    /// ★ A Rectangle used to be wrapped like a cylinder, so a ray on its east
    /// edge read cover from a tile on the far west edge, and a ray kept from
    /// before that tile changed outlived the change, because the ray cache
    /// rightly counts the far edge as out of reach (`CIVVIS_RAY_CACHE_AUDIT`,
    /// 6-player Deity Inland Sea, turn 160).
    #[inline]
    fn sight_line_cell(&self, p: Pos) -> Pos {
        if self.map.topology == crate::world::Topology::Rectangle
            || self.map.portal_zones().is_some()
        {
            p
        } else {
            hex::canon(p, self.map.width)
        }
    }

    fn corridor_is_clear(
        &self,
        heights: &mut HeightField,
        from: Pos,
        to: Pos,
        distance: i32,
        nudge: (f64, f64, f64),
        viewer_height: i32,
        target_height: i32,
        see_through_woods: bool,
    ) -> bool {
        let from_cube = (from.0 as f64, from.1 as f64, (-from.0 - from.1) as f64);
        let to_cube = (to.0 as f64, to.1 as f64, (-to.0 - to.1) as f64);
        let mut previous: Option<Pos> = None;
        let mut distinct = 0usize;
        for step in 0..=distance {
            let t = step as f64 / distance as f64;
            let q = from_cube.0 + (to_cube.0 - from_cube.0) * t + nudge.0;
            let r = from_cube.1 + (to_cube.1 - from_cube.1) * t + nudge.1;
            let s = from_cube.2 + (to_cube.2 - from_cube.2) * t + nudge.2;
            let position = self.sight_line_cell(cube_round(q, r, s));
            if previous == Some(position) {
                continue;
            }
            // A position becomes interior once a further one follows it, and
            // the corridor's own origin is never cover.
            if distinct >= 2 {
                let blocker =
                    self.blocker_height_via(heights, previous.unwrap(), see_through_woods);
                if blocker > viewer_height && blocker >= target_height {
                    return false;
                }
            }
            previous = Some(position);
            distinct += 1;
        }
        true
    }

    /// The same corridor on a globe, where cube coordinates do not reach.
    ///
    /// A flat map draws its sight line by interpolating hex coordinates, which
    /// only works because the whole world is one lattice. On Planet the line
    /// between two tiles is a great circle, so the ray is walked along the arc
    /// itself: sample the arc at each step and follow the tile graph to the
    /// tile nearest that point. The corridor that comes out is the same
    /// object — every tile strictly between the two ends — so the cover rules
    /// above it are unchanged.
    #[allow(clippy::too_many_arguments)]
    fn arc_is_clear(
        &self,
        heights: &mut HeightField,
        from: Pos,
        to: Pos,
        steps: i32,
        viewer_height: i32,
        target_height: i32,
        see_through_woods: bool,
    ) -> bool {
        if let Some(arc) = self.map.sphere().and_then(|sphere| {
            sphere.short_sight_arc(from, to, steps, || {
                self.draw_short_sight_arc(sphere, from, to, steps)
            })
        }) {
            return arc.interior().iter().all(|position| {
                let blocker = self.blocker_height_via(heights, *position, see_through_woods);
                !(blocker > viewer_height && blocker >= target_height)
            });
        }
        self.arc_is_clear_uncached(
            heights,
            from,
            to,
            steps,
            viewer_height,
            target_height,
            see_through_woods,
        )
    }

    fn draw_short_sight_arc(
        &self,
        sphere: &crate::sphere::Sphere,
        from: Pos,
        to: Pos,
        steps: i32,
    ) -> crate::sphere::ShortSightArc {
        let start = sphere.center(from).unwrap();
        let end = sphere.center(to).unwrap();
        // Keep the scalar reader's arithmetic and neighbour order verbatim.
        let angle = start
            .iter()
            .zip(end)
            .map(|(a, b)| a * b)
            .sum::<f64>()
            .clamp(-1.0, 1.0)
            .acos();
        let mut arc = crate::sphere::ShortSightArc {
            positions: [(0, 0); 4],
            len: 0,
        };
        let mut at = from;
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            let (first, second) = if angle < 1e-9 {
                (1.0 - t, t)
            } else {
                (
                    ((1.0 - t) * angle).sin() / angle.sin(),
                    (t * angle).sin() / angle.sin(),
                )
            };
            let sample = [
                start[0] * first + end[0] * second,
                start[1] * first + end[1] * second,
                start[2] * first + end[2] * second,
            ];
            at = self.tile_nearest(at, sample);
            if arc.len == 0 || arc.positions[arc.len - 1] != at {
                arc.positions[arc.len] = at;
                arc.len += 1;
            }
        }
        arc
    }

    #[allow(clippy::too_many_arguments)]
    fn arc_is_clear_uncached(
        &self,
        heights: &mut HeightField,
        from: Pos,
        to: Pos,
        steps: i32,
        viewer_height: i32,
        target_height: i32,
        see_through_woods: bool,
    ) -> bool {
        let Some(sphere) = self.map.sphere() else {
            return true;
        };
        let (Some(start), Some(end)) = (sphere.center(from), sphere.center(to)) else {
            return true;
        };
        debug_assert!(steps > 1);
        let angle = start
            .iter()
            .zip(end)
            .map(|(a, b)| a * b)
            .sum::<f64>()
            .clamp(-1.0, 1.0)
            .acos();
        let mut previous: Option<Pos> = None;
        let mut at = from;
        let mut distinct = 0usize;
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            // Along the arc, not along the chord: an interpolated chord would
            // drift off the surface and pick tiles beside the sight line.
            let (first, second) = if angle < 1e-9 {
                (1.0 - t, t)
            } else {
                (
                    ((1.0 - t) * angle).sin() / angle.sin(),
                    (t * angle).sin() / angle.sin(),
                )
            };
            let sample = [
                start[0] * first + end[0] * second,
                start[1] * first + end[1] * second,
                start[2] * first + end[2] * second,
            ];
            at = self.tile_nearest(at, sample);
            if previous == Some(at) {
                continue;
            }
            if distinct >= 2 {
                let blocker =
                    self.blocker_height_via(heights, previous.unwrap(), see_through_woods);
                if blocker > viewer_height && blocker >= target_height {
                    return false;
                }
            }
            previous = Some(at);
            distinct += 1;
        }
        true
    }

    /// Walk from a tile to whichever tile the given direction actually points
    /// at. Each step is short, so following the steepest neighbour arrives in
    /// one or two moves.
    fn tile_nearest(&self, mut at: Pos, point: [f64; 3]) -> Pos {
        let Some(sphere) = self.map.sphere() else {
            return at;
        };
        let toward = |pos: Pos| {
            sphere.center(pos).map_or(f64::MIN, |center| {
                center.iter().zip(point).map(|(a, b)| a * b).sum()
            })
        };
        loop {
            // Each step strictly improves, so the walk cannot circle.
            let mut best = (toward(at), at);
            for neighbor in self.nbrs(at) {
                let score = toward(neighbor);
                if score > best.0 {
                    best = (score, neighbor);
                }
            }
            if best.1 == at {
                return at;
            }
            at = best.1;
        }
    }

    /// The two small cube-coordinate nudges produce both direct corridors
    /// when a ray lies exactly on a hex edge. A target is visible when either
    /// corridor is open, matching Civ VI's "half-hidden" hex behavior.
    fn tile_has_visibility_line(
        &self,
        heights: &mut HeightField,
        from: Pos,
        to: Pos,
        known_distance: Option<i32>,
        viewer_height: i32,
        see_through_woods: bool,
    ) -> bool {
        if from == to || known_distance.is_some_and(|d| d <= 1) {
            return true;
        }
        if self.map.portal_zones().is_some() {
            let target_height = self.sight_height_via(heights, to);
            return self.tile_has_line_to(
                heights,
                from,
                to,
                known_distance,
                viewer_height,
                target_height,
                see_through_woods,
            );
        }
        if self.map.sphere().is_some() {
            let distance = known_distance.unwrap_or_else(|| self.wdist(from, to));
            if distance <= 1 {
                return true;
            }
            let target_height = self.sight_height_via(heights, to);
            return self.arc_is_clear(
                heights,
                from,
                to,
                distance,
                viewer_height,
                target_height,
                see_through_woods,
            );
        }
        let wraps = self.map.topology.wraps_east_west();
        if !wraps && self.wdist(from, to) <= 1 {
            return true;
        }
        let (unwrapped, distance) = self.unwrapped_toward(from, to);
        if distance == 0 || (wraps && distance == 1) {
            return true;
        }
        let target_height = self.sight_height_via(heights, to);
        self.flat_line_is_clear(
            heights,
            from,
            unwrapped,
            distance,
            viewer_height,
            target_height,
            see_through_woods,
        )
    }

    /// A ranged strike's corridor. The target stands at its terrain and
    /// feature height only: a City Center's or Encampment's vantage raises
    /// what a viewer standing there sees, not how tall the tile stands to a
    /// shooter. Over the live King games of 2026-09-30 the host refused all
    /// ten range-2 strikes on a Hills city across a Hills tile from flat
    /// ground (`can_start=false`) that the district's +1 had read as clear,
    /// and none of the 47 recorded range-2 city hits needs that +1.
    fn tile_has_strike_line(
        &self,
        from: Pos,
        to: Pos,
        viewer_height: i32,
        see_through_woods: bool,
    ) -> bool {
        let mut heights = HeightField::none();
        let target_height = self.sight_height(to);
        self.tile_has_line_to(
            &mut heights,
            from,
            to,
            None,
            viewer_height,
            target_height,
            see_through_woods,
        )
    }

    /// `known_distance` is `from`'s distance to `to` when the caller already
    /// walked it (the sight sweep's ring table); it saves asking the globe
    /// again and is ignored on a flat map.
    #[allow(clippy::too_many_arguments)]
    fn tile_has_line_to(
        &self,
        heights: &mut HeightField,
        from: Pos,
        to: Pos,
        known_distance: Option<i32>,
        viewer_height: i32,
        target_height: i32,
        see_through_woods: bool,
    ) -> bool {
        // Beyond a portal there is no straight line on the displayed
        // sheet. A ray may take any shortest corridor through the gate,
        // with the same cover test as an ordinary flat ray.
        if self.map.portal_zones().is_some() {
            let distance = known_distance.unwrap_or_else(|| self.wdist(from, to));
            if distance <= 1 {
                return true;
            }
            if distance != hex::distance(from, to) {
                let mut front = vec![from];
                for remaining in (1..distance).rev() {
                    let mut next = Vec::new();
                    for pos in front {
                        for step in self.map.neighbors(pos) {
                            if self.wdist(step, to) != remaining || next.contains(&step) {
                                continue;
                            }
                            let cover = self.blocker_height_via(heights, step, see_through_woods);
                            if cover <= viewer_height || cover < target_height {
                                next.push(step);
                            }
                        }
                    }
                    if next.is_empty() {
                        return false;
                    }
                    front = next;
                }
                return true;
            }
        }
        let sphere = self.map.sphere().is_some();
        let wraps = self.map.topology.wraps_east_west();
        // On a cylinder `unwrapped_toward` chooses the same minimum as
        // `wdist`; let its retained distance answer this fast path below.
        // A globe does not have a cube ray and an arena must keep its
        // non-wrapping distance, so both retain the original check.
        if sphere {
            let distance = known_distance.unwrap_or_else(|| self.wdist(from, to));
            if distance <= 1 {
                return true;
            }
            return self.arc_is_clear(
                heights,
                from,
                to,
                distance,
                viewer_height,
                target_height,
                see_through_woods,
            );
        }
        if !wraps && self.wdist(from, to) <= 1 {
            return true;
        }
        let (unwrapped, distance) = self.unwrapped_toward(from, to);
        if distance == 0 || (wraps && distance == 1) {
            return true;
        }
        self.flat_line_is_clear(
            heights,
            from,
            unwrapped,
            distance,
            viewer_height,
            target_height,
            see_through_woods,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn flat_line_is_clear(
        &self,
        heights: &mut HeightField,
        from: Pos,
        unwrapped: Pos,
        distance: i32,
        viewer_height: i32,
        target_height: i32,
        see_through_woods: bool,
    ) -> bool {
        // Distance-2 rays are the common case for both sight and ranged fire.
        // Straight axial rays pass through one exact integer midpoint (both
        // nudges hit the same tile), and diagonal rays split across the exact
        // two common neighbours of `from` and `unwrapped`.
        if distance == 2 && self.map.width > 3 {
            let dq = unwrapped.0 - from.0;
            let dr = unwrapped.1 - from.1;
            let clear_at = |heights: &mut HeightField, p: Pos| {
                let blocker =
                    self.blocker_height_via(heights, self.sight_line_cell(p), see_through_woods);
                !(blocker > viewer_height && blocker >= target_height)
            };
            if (dq & 1) == 0 && (dr & 1) == 0 {
                return clear_at(heights, (from.0 + dq / 2, from.1 + dr / 2));
            }
            let (m1, m2) = match (dq, dr) {
                (1, 1) => ((from.0 + 1, from.1), (from.0, from.1 + 1)),
                (-1, -1) => ((from.0 - 1, from.1), (from.0, from.1 - 1)),
                (2, -1) => ((from.0 + 1, from.1), (from.0 + 1, from.1 - 1)),
                (-2, 1) => ((from.0 - 1, from.1), (from.0 - 1, from.1 + 1)),
                (1, -2) => ((from.0 + 1, from.1 - 1), (from.0, from.1 - 1)),
                (-1, 2) => ((from.0 - 1, from.1 + 1), (from.0, from.1 + 1)),
                _ => unreachable!("hex distance 2 has only 12 offsets"),
            };
            return clear_at(heights, m1) || clear_at(heights, m2);
        }
        [(1e-6, 1e-6, -2e-6), (-1e-6, -1e-6, 2e-6)]
            .into_iter()
            .any(|nudge| {
                self.corridor_is_clear(
                    heights,
                    from,
                    unwrapped,
                    distance,
                    nudge,
                    viewer_height,
                    target_height,
                    see_through_woods,
                )
            })
    }

    /// 1 on a City Center or a standing defended district, else 0: what the
    /// place gives a viewer or a shooter, and never cover against either. In
    /// 60 live Deity games a viewer saw past a foreign City Center on flat
    /// ground to all but one of 900 tiles behind it.
    #[inline]
    fn district_viewpoint_at(&self, index: usize, tile: &Tile) -> i32 {
        if self.city_by_pos.get_index(index).is_some() {
            return 1;
        }
        let Some(kind) = tile.district else {
            return 0;
        };
        if tile.pillaged || !UnitVisionTable::get(&self.rules).district_has_defenses(kind) {
            return 0;
        }
        self.district_viewpoint_slow(tile, kind, VisibilityNames::get().encampment)
    }

    #[inline]
    fn district_viewpoint_at_with_tables(
        &self,
        index: usize,
        tile: &Tile,
        unit_vis: &UnitVisionTable,
        names: &VisibilityNames,
    ) -> i32 {
        if self.city_by_pos.get_index(index).is_some() {
            return 1;
        }
        let Some(kind) = tile.district else {
            return 0;
        };
        if tile.pillaged || !unit_vis.district_has_defenses(kind) {
            return 0;
        }
        self.district_viewpoint_slow(tile, kind, names.encampment)
    }

    #[cold]
    #[inline(never)]
    fn district_viewpoint_slow(&self, tile: &Tile, kind: Name, encampment: Name) -> i32 {
        let pos = tile.pos;
        let active = |city: &City| {
            city.districts
                .iter()
                .any(|(district, p)| *district == kind && *p == pos)
                && if self.district_is_family(kind, encampment) {
                    !city.encampment_pillaged
                } else {
                    city.defending_districts
                        .iter()
                        .any(|d| d.pos == pos && !d.pillaged)
                }
        };
        if let Some(city) = tile.owner_city.and_then(|city| self.cities.get(&city)) {
            return i32::from(active(city));
        }
        i32::from(self.cities.values().any(active))
    }

    pub(super) fn visible_tiles_from(
        &self,
        heights: &mut HeightField,
        from: Pos,
        radius: i32,
        viewer_height: i32,
        see_through_woods: bool,
        flying: bool,
    ) -> TileBits {
        let mut visible = TileBits::with_capacity(self.map.tiles.len());
        if radius < 0 {
            return visible;
        }
        // Fast path for flat cylindrical/interior-rectangular maps when no
        // target can wrap onto itself (`width > 2 * radius` and `width > 4`):
        // Ring 0 and Ring 1 are unconditionally visible, Ring 2's 12 targets
        // share only the 6 Ring-1 blockers (skipping target elevation reads
        // whenever `min_blocker <= viewer_height`), and Ring 3+ calls
        // `flat_line_is_clear` directly without `unwrapped_toward`.
        let wraps = self.map.topology.wraps_east_west();
        if !flying
            && wraps
            && self.map.sphere().is_none()
            && self.map.width > 4
            && self.map.width > radius.saturating_mul(2)
        {
            let tiles = &self.map.tiles;
            let width = self.map.width;
            let height = self.map.height;
            let slots = tiles.slot_slice();
            let dense =
                tiles.is_complete_dense() && height > 0 && slots.len() == (width * height) as usize;
            let idx_of_unwrapped = |q: i32, r: i32| -> Option<usize> {
                if dense {
                    if (r as u32) >= (height as u32) {
                        return None;
                    }
                    let mut col = q + (r >> 1);
                    if col < 0 {
                        col += width;
                        if col < 0 {
                            col = col.rem_euclid(width);
                        }
                    } else if col >= width {
                        col -= width;
                        if col >= width {
                            col = col.rem_euclid(width);
                        }
                    }
                    Some(slots[(r * width + col) as usize] as usize)
                } else {
                    tiles.index_of(hex::canon((q, r), width))
                }
            };
            if let Some(from_idx) = idx_of_unwrapped(from.0, from.1) {
                let tile_slice = tiles.values().as_slice();
                let tiles_len = tile_slice.len();
                {
                    let vis_words = visible.words_mut().as_mut_slice();
                    if let Some(w) = vis_words.get_mut(from_idx >> 6) {
                        *w |= 1u64 << (from_idx & 63);
                    }
                    if radius == 0 {
                        return visible;
                    }
                    let mut ring1_blocker = [0i32; 6];
                    if radius == 1 {
                        for &(dq, dr) in &RING1_DIRS {
                            if let Some(idx) = idx_of_unwrapped(from.0 + dq, from.1 + dr) {
                                if let Some(w) = vis_words.get_mut(idx >> 6) {
                                    *w |= 1u64 << (idx & 63);
                                }
                            }
                        }
                        return visible;
                    }
                    if heights.tiles == tiles_len && tiles_len > 0 {
                        if heights.sight.len() < tiles_len {
                            heights.sight.resize(tiles_len, HeightField::UNKNOWN);
                        }
                        let blocker_vec = if see_through_woods {
                            &mut heights.open
                        } else {
                            &mut heights.wooded
                        };
                        if blocker_vec.len() < tiles_len {
                            blocker_vec.resize(tiles_len, HeightField::UNKNOWN);
                        }
                        let blocker_slice = &mut blocker_vec[..tiles_len];
                        let sight_slice = &mut heights.sight[..tiles_len];
                        for (k, &(dq, dr)) in RING1_DIRS.iter().enumerate() {
                            if let Some(idx) = idx_of_unwrapped(from.0 + dq, from.1 + dr) {
                                if let Some(w) = vis_words.get_mut(idx >> 6) {
                                    *w |= 1u64 << (idx & 63);
                                }
                                let cached = blocker_slice[idx];
                                ring1_blocker[k] = if cached != HeightField::UNKNOWN {
                                    i32::from(cached)
                                } else {
                                    let h =
                                        self.blocker_height_at(&tile_slice[idx], see_through_woods);
                                    blocker_slice[idx] = h as i16;
                                    h
                                };
                            }
                        }
                        for k in 0..6 {
                            let (dq1, dr1) = RING1_DIRS[k];
                            if let Some(idx) = idx_of_unwrapped(from.0 + dq1 * 2, from.1 + dr1 * 2)
                            {
                                let b = ring1_blocker[k];
                                let ok = if b <= viewer_height {
                                    true
                                } else {
                                    let cached = sight_slice[idx];
                                    let sh = if cached != HeightField::UNKNOWN {
                                        i32::from(cached)
                                    } else {
                                        let h = self.strike_target_height_at(&tile_slice[idx]);
                                        sight_slice[idx] = h as i16;
                                        h
                                    };
                                    b < sh
                                };
                                if ok {
                                    if let Some(w) = vis_words.get_mut(idx >> 6) {
                                        *w |= 1u64 << (idx & 63);
                                    }
                                }
                            }
                            let next = if k == 5 { 0 } else { k + 1 };
                            let (dq2, dr2) = RING1_DIRS[next];
                            if let Some(idx) =
                                idx_of_unwrapped(from.0 + dq1 + dq2, from.1 + dr1 + dr2)
                            {
                                let b = ring1_blocker[k].min(ring1_blocker[next]);
                                let ok = if b <= viewer_height {
                                    true
                                } else {
                                    let cached = sight_slice[idx];
                                    let sh = if cached != HeightField::UNKNOWN {
                                        i32::from(cached)
                                    } else {
                                        let h = self.strike_target_height_at(&tile_slice[idx]);
                                        sight_slice[idx] = h as i16;
                                        h
                                    };
                                    b < sh
                                };
                                if ok {
                                    if let Some(w) = vis_words.get_mut(idx >> 6) {
                                        *w |= 1u64 << (idx & 63);
                                    }
                                }
                            }
                        }
                    } else {
                        for (k, &(dq, dr)) in RING1_DIRS.iter().enumerate() {
                            if let Some(idx) = idx_of_unwrapped(from.0 + dq, from.1 + dr) {
                                if let Some(w) = vis_words.get_mut(idx >> 6) {
                                    *w |= 1u64 << (idx & 63);
                                }
                                ring1_blocker[k] =
                                    self.blocker_height_via_index(heights, idx, see_through_woods);
                            }
                        }
                        for k in 0..6 {
                            let (dq1, dr1) = RING1_DIRS[k];
                            if let Some(idx) = idx_of_unwrapped(from.0 + dq1 * 2, from.1 + dr1 * 2)
                            {
                                let b = ring1_blocker[k];
                                if b <= viewer_height
                                    || b < self.sight_height_via_index(heights, idx)
                                {
                                    if let Some(w) = vis_words.get_mut(idx >> 6) {
                                        *w |= 1u64 << (idx & 63);
                                    }
                                }
                            }
                            let next = if k == 5 { 0 } else { k + 1 };
                            let (dq2, dr2) = RING1_DIRS[next];
                            if let Some(idx) =
                                idx_of_unwrapped(from.0 + dq1 + dq2, from.1 + dr1 + dr2)
                            {
                                let b = ring1_blocker[k].min(ring1_blocker[next]);
                                if b <= viewer_height
                                    || b < self.sight_height_via_index(heights, idx)
                                {
                                    if let Some(w) = vis_words.get_mut(idx >> 6) {
                                        *w |= 1u64 << (idx & 63);
                                    }
                                }
                            }
                        }
                    }
                    if radius == 2 {
                        return visible;
                    }
                    let row_lo = -from.1;
                    let row_hi = height - 1 - from.1;
                    for dq in -radius..=radius {
                        let lo = (-radius).max(-dq - radius).max(row_lo);
                        let hi = radius.min(-dq + radius).min(row_hi);
                        for dr in lo..=hi {
                            let dist = dq.abs().max(dr.abs()).max((dq + dr).abs());
                            if dist < 3 {
                                continue;
                            }
                            let unwrapped = (from.0 + dq, from.1 + dr);
                            if let Some(idx) = idx_of_unwrapped(unwrapped.0, unwrapped.1) {
                                let target_height = self.sight_height_via_index(heights, idx);
                                if self.flat_line_is_clear(
                                    heights,
                                    from,
                                    unwrapped,
                                    dist,
                                    viewer_height,
                                    target_height,
                                    see_through_woods,
                                ) {
                                    if let Some(w) = vis_words.get_mut(idx >> 6) {
                                        *w |= 1u64 << (idx & 63);
                                    }
                                }
                            }
                        }
                    }
                }
                return visible;
            }
        }
        // The globe keeps these rays together. A sweep can read each
        // target by cell number on a grid still in cell order. Only ask
        // how high it stands when some cover rises above the observer.
        if !flying {
            if let Some(sphere) = self.map.cells_are_tiles() {
                let done = sphere.visit_short_sight(
                    from,
                    radius,
                    |to, steps| self.draw_short_sight_arc(sphere, from, to, steps),
                    |index, interior| {
                        if interior.iter().all(|&pos| {
                            let cover = self.blocker_height_via(heights, pos, see_through_woods);
                            cover <= viewer_height
                                || cover < self.sight_height_via_index(heights, index)
                        }) {
                            visible.insert(index);
                        }
                    },
                );
                if done {
                    return visible;
                }
            }
        }
        // Sight range is a hard cap in Civ VI. Elevation decides what a unit can
        // see *past*, never how far it can see: a Mountain outside a Settler's
        // three tiles stays dark until something walks close enough to it.
        self.map
            .for_each_disk_with_distance(from, radius, |target, distance| {
                if flying
                    || self.tile_has_visibility_line(
                        heights,
                        from,
                        target,
                        distance,
                        viewer_height,
                        see_through_woods,
                    )
                {
                    self.mark_visible(&mut visible, target);
                }
            });
        visible
    }

    #[inline]
    fn mark_visible(&self, visible: &mut TileBits, pos: Pos) {
        if let Some(index) = self.map.tiles.index_of(pos) {
            visible.insert(index);
        }
    }

    /// The positions in a visibility set, in map order.
    fn tiles_of(&self, bits: &TileBits) -> BTreeSet<Pos> {
        self.map.tiles.positions(bits).collect()
    }

    /// Elevation a ranged shooter fires from. A City Center or defending
    /// district gives flat ground a hill-like vantage (1), never stacking on
    /// top of Hills to reach Mountain height (2): across 40 live Deity games
    /// (2026-12), 280 of 291 range-2 strikes from flat cities over height-1
    /// cover landed, while 0 of 54 strikes from Hills cities over Mountains
    /// or wooded Hills (`SightThroughModifier` 2) ever fired (17 unit
    /// `RANGE_ATTACK` host refusals, 37 `city_strike` no-combats).
    fn strike_vantage_level(&self, from: Pos, unit_in_district: bool) -> i32 {
        let Some(index) = self.map.tiles.index_of(from) else {
            return 0;
        };
        let tile = &self.map.tiles.values().as_slice()[index];
        if unit_in_district {
            self.see_from_level_at(index, tile)
        } else {
            Self::terrain_sight_level(tile)
        }
    }

    /// Civ VI line of sight for the ranges represented by this ruleset. At
    /// range 2 either unobstructed hex corridor is enough; hills provide a
    /// vantage point, while wooded hills and mountains remain taller cover.
    pub(super) fn has_line_of_sight(&self, from: Pos, to: Pos, unit_in_district: bool) -> bool {
        let distance = self.wdist_capped(from, to, 2);
        if distance <= 1 || distance >= 3 {
            return true; // adjacent fire is unconditional; range 3+ lobs shots
        }
        let attacker_height = self.strike_vantage_level(from, unit_in_district);
        self.tile_has_strike_line(from, to, attacker_height, false)
    }

    /// Whether a unit standing on `from` would have line of sight to `to`.
    ///
    /// The same test `do_ranged` applies before it will let a shot happen, but
    /// asked of a tile the unit is only *considering*. Movement scoring needs
    /// it because line of sight binds at exactly range 2 — adjacent fire is
    /// unconditional and range 3+ lobs — which is precisely where a Field
    /// Cannon parks.
    pub fn line_of_sight_from(&self, from: Pos, to: Pos) -> bool {
        if !self.map.tiles.contains_key(&from) || !self.map.tiles.contains_key(&to) {
            return false;
        }
        self.has_line_of_sight(from, to, true)
    }

    /// The line-of-sight test `do_ranged` applies, asked of a unit that may
    /// fire from `from`. This preserves a Ranger's `see_through_woods` rule
    /// while also letting threat readers inspect a legal future firing tile.
    pub(crate) fn unit_has_line_of_sight_from(&self, uid: u32, from: Pos, to: Pos) -> bool {
        let unit = &self.units[&uid];
        if self.unit_effect(unit, "see_through_woods") > 0.0 && self.wdist_capped(from, to, 2) == 2
        {
            let attacker_height = self.strike_vantage_level(from, true);
            return self.tile_has_strike_line(from, to, attacker_height, true);
        }
        self.has_line_of_sight(from, to, true)
    }

    /// The line-of-sight test `do_ranged` applies, asked of a unit that
    /// already exists. This is *not* `line_of_sight_from`: that one asks about
    /// a tile a unit is only considering standing on, and cannot know about
    /// the firing unit's own `see_through_woods`. Gating a candidate shot with
    /// the tile version would refuse a Ranger the engine would have allowed.
    pub(crate) fn unit_has_line_of_sight(&self, uid: u32, to: Pos) -> bool {
        self.unit_has_line_of_sight_from(uid, self.units[&uid].pos, to)
    }

    pub fn unit_sight(&self, uid: u32) -> i32 {
        let unit = &self.units[&uid];
        let unit_vis = UnitVisionTable::get(&self.rules);
        let entry = unit_vis.entry(unit.kind);
        let base = if entry.flags & UV_PRESENT != 0 {
            entry.sight
        } else {
            self.rules.units[unit.kind].sight
        };
        base + unit_vis.promo_sight(unit) + self.unit_conditional_sight(unit)
    }

    /// Terrain-aware sight from a proposed observation post. This prices a
    /// scout's destination without moving it or adding that vision to the
    /// board. Native orders still need the host's observed sight afterwards.
    pub(crate) fn unit_would_see_from(&self, uid: u32, from: Pos, to: Pos) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let distance = self.wdist(from, to);
        if distance > self.unit_sight(uid)
            || self.map.get(from).is_none()
            || self.map.get(to).is_none()
        {
            return false;
        }
        self.rules.units[unit.kind].domain.as_deref() == Some("air")
            || self.tile_has_visibility_line(
                &mut HeightField::none(),
                from,
                to,
                Some(distance),
                self.see_from_level(from),
                self.unit_effect(unit, "see_through_woods") > 0.0,
            )
    }

    /// Terrain-aware tiles currently observed by one unit. Air units ignore
    /// terrain obstruction; ground and naval units use their data-defined
    /// sight, promotions, elevation, and City Center/Encampment vantage.
    pub fn unit_visible_tiles(&self, uid: u32) -> BTreeSet<Pos> {
        self.with_tls_height_field(None, |heights| self.unit_visible_tiles_via(heights, uid))
    }

    fn unit_visible_tiles_via(&self, heights: &mut HeightField, uid: u32) -> BTreeSet<Pos> {
        let mut seen = TileBits::with_capacity(self.map.tiles.len());
        self.union_unit_vision(&mut seen, heights, uid);
        self.tiles_of(&seen)
    }

    /// What one unit can see, from the sweep cache when the answer still
    /// stands.
    ///
    /// A unit's view depends only on where it stands, how far it sees, and
    /// the map — so between two moves the answer does not change, and a
    /// player's visibility is asked for hundreds of times a turn. Only the
    /// unit that just moved needs a fresh sweep; the rest of the army's
    /// views are still good.
    fn union_unit_vision(&self, into: &mut TileBits, heights: &mut HeightField, uid: u32) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        self.rebase_ray_cache(heights.stamp);
        self.union_unit_vision_ref(into, heights, unit);
    }

    fn union_unit_vision_ref(&self, into: &mut TileBits, heights: &mut HeightField, unit: &Unit) {
        let uid = unit.id;
        let unit_vis = UnitVisionTable::get(&self.rules);
        let entry = unit_vis.entry(unit.kind);
        let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
        let (base_sight, base_stw, flying) = if entry.flags & UV_PRESENT != 0 {
            (
                entry.sight,
                entry.flags & UV_SEE_THROUGH_WOODS != 0,
                entry.flags & UV_FLYING != 0,
            )
        } else {
            let spec = &self.rules.units[unit.kind];
            let names = VisibilityNames::get();
            let stw = !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(names.see_through_woods)
                    .unwrap_or(0.0)
                    > 0.0;
            (spec.sight, stw, spec.domain.as_deref() == Some("air"))
        };
        let sight = base_sight + unit_vis.promo_sight(unit) + self.unit_conditional_sight(unit);
        let see_through_woods = base_stw || unit_vis.promo_see_through_woods(unit);
        // Under a fixed `heights.stamp` (`vision_geometry_stamp`), `origin`
        // uniquely determines `see_from_level(origin)`, so defer reading the
        // 160-byte tile and district vantage until a `VisionCache` miss.
        let key = vision_key(&[
            (u64::from(origin.0 as u32) << 32) | u64::from(origin.1 as u32),
            (u64::from(sight as u32) << 32)
                | (u64::from(see_through_woods) << 1)
                | u64::from(flying),
        ]);
        {
            let mut cache = self.vision.borrow_mut();
            if let Some(seen) = cache.lookup(heights.stamp, uid, key) {
                seen.add_to(into);
                if Self::ray_cache_audit_enabled() {
                    let kept = Arc::clone(seen.bits());
                    drop(cache);
                    let viewer_height = self.see_from_level(origin);
                    let fresh = self.visible_tiles_from(
                        heights,
                        origin,
                        sight,
                        viewer_height,
                        see_through_woods,
                        flying,
                    );
                    assert!(
                        *kept == fresh,
                        "CIVVIS_RAY_CACHE_AUDIT: unit {uid}'s kept sight ray differs from a \
                         fresh one on turn {}",
                        self.turn
                    );
                }
                return;
            }
        }
        let viewer_height = self.see_from_level(origin);
        let seen = self.rays_from_shared(
            heights,
            origin,
            sight,
            viewer_height,
            see_through_woods,
            flying,
        );
        seen.add_to(into);
        self.vision
            .borrow_mut()
            .put_shared(heights.stamp, uid, key, seen);
    }

    /// [`Self::visible_tiles_from`], kept by where and how the rays were cast
    /// under the sight geometry's stamp (`heights.stamp`), the same stamp
    /// and the same inputs the per-unit entries are validated by.
    ///
    /// ★★ ONE STEP, CAST TWICE. A unit that moves is revealed from its new
    /// tile at once (`Game::relocate` → [`Self::reveal`]), and the seat's sight
    /// rebuilt after the action then missed that unit's own entry, because
    /// its position moved, and cast the very same rays again. Both now read
    /// one table.
    #[cfg(test)]
    pub(super) fn rays_from(
        &self,
        heights: &mut HeightField,
        origin: Pos,
        radius: i32,
        viewer_height: i32,
        see_through_woods: bool,
        flying: bool,
    ) -> Arc<TileBits> {
        Arc::clone(
            self.rays_from_shared(
                heights,
                origin,
                radius,
                viewer_height,
                see_through_woods,
                flying,
            )
            .bits(),
        )
    }

    /// The [`SharedSight`] cast from `origin`, from the board's own table
    /// ([`crate::game::RayAt`]) when the sight geometry around it has not
    /// changed since it was cast.
    ///
    /// ⚠ A second table, one a thread and shared by every board on it, stood
    /// in front of this one from 2026-12-15 to 2026-12-22. It cost the
    /// tournament cycles: see `docs/SIMULATOR_PERFORMANCE.md`, 2026-12-22.
    fn rays_from_shared(
        &self,
        heights: &mut HeightField,
        origin: Pos,
        radius: i32,
        viewer_height: i32,
        see_through_woods: bool,
        flying: bool,
    ) -> SharedSight {
        let stamp = heights.stamp;
        self.rebase_ray_cache(stamp);
        let at = crate::game::RayAt {
            origin,
            radius,
            viewer_height,
            see_through_woods,
            flying,
        };
        let kept = self.vision.borrow_mut().ray_at(stamp, &at);
        if let Some(seen) = kept {
            if Self::ray_cache_audit_enabled() {
                self.audit_ray_cache_entry(
                    heights,
                    origin,
                    radius,
                    viewer_height,
                    see_through_woods,
                    flying,
                    seen.bits(),
                );
            }
            return seen;
        }
        let seen = SharedSight::new(Arc::new(self.visible_tiles_from(
            heights,
            origin,
            radius,
            viewer_height,
            see_through_woods,
            flying,
        )));
        self.vision.borrow_mut().put_ray_at(stamp, at, seen.clone());
        seen
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn audit_ray_cache_entry(
        &self,
        heights: &mut HeightField,
        origin: Pos,
        radius: i32,
        viewer_height: i32,
        see_through_woods: bool,
        flying: bool,
        cached: &TileBits,
    ) {
        assert!(
            *cached
                == self.visible_tiles_from(
                    heights,
                    origin,
                    radius,
                    viewer_height,
                    see_through_woods,
                    flying
                ),
            "CIVVIS_RAY_CACHE_AUDIT: the ray kept for {origin:?} differs from a fresh \
             one on turn {}",
            self.turn
        );
    }

    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_RAY_CACHE_AUDIT` set, every unit ray
    /// the cache answers is cast again and compared, and a difference panics
    /// naming the unit: the way to find a sight input the ray cache's stamp
    /// (`Game::height_field`) does not fold.
    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_MEMORY_AUDIT` set, every tile in
    /// sight that the memory pass keeps as already reconciled is compared
    /// with its memory, and a difference panics.
    #[inline]
    fn memory_audit_enabled() -> bool {
        use std::sync::atomic::{AtomicU8, Ordering};
        static STATE: AtomicU8 = AtomicU8::new(0);
        match STATE.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                #[cold]
                fn init() -> bool {
                    let on = std::env::var_os("CIVVIS_MEMORY_AUDIT").is_some();
                    STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                    on
                }
                init()
            }
        }
    }

    #[inline]
    fn ray_cache_audit_enabled() -> bool {
        use std::sync::atomic::{AtomicU8, Ordering};
        static STATE: AtomicU8 = AtomicU8::new(0);
        match STATE.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                #[cold]
                fn init() -> bool {
                    let on = std::env::var_os("CIVVIS_RAY_CACHE_AUDIT").is_some();
                    STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                    on
                }
                init()
            }
        }
    }

    /// Reuse one pid's shared-vision viewer set until the diplomacy epoch
    /// moves, folding a pid's entry lazily so one nobody asks about this
    /// epoch is never built.
    pub(super) fn with_visibility_viewers<R>(
        &self,
        pid: usize,
        read: impl FnOnce(&BTreeSet<usize>) -> R,
    ) -> R {
        self.with_visibility_viewers_at(pid, self.diplomacy_epoch(), read)
    }

    pub(super) fn with_visibility_viewers_at<R>(
        &self,
        pid: usize,
        epoch: u64,
        read: impl FnOnce(&BTreeSet<usize>) -> R,
    ) -> R {
        {
            let cache = self.vision_frames.viewers.borrow();
            if let Some((cached_epoch, entries)) = cache.as_ref() {
                if *cached_epoch == epoch {
                    if let Some(Some(viewers)) = entries.get(pid) {
                        return read(viewers);
                    }
                }
            }
        }
        let viewers = self.visibility_viewers(pid);
        let mut cache = self.vision_frames.viewers.borrow_mut();
        match cache.as_mut() {
            Some((cached_epoch, entries)) if *cached_epoch == epoch => {
                if entries.len() <= pid {
                    entries.resize_with(pid + 1, || None);
                }
                entries[pid] = Some(viewers);
            }
            _ => {
                let mut entries = vec![None; self.players.len().max(pid + 1)];
                entries[pid] = Some(viewers);
                *cache = Some((epoch, entries));
            }
        }
        let installed = cache.as_ref().expect("just installed").1[pid]
            .as_ref()
            .expect("just installed");
        read(installed)
    }

    #[allow(clippy::too_many_arguments)]
    fn union_unit_with_cache<'a>(
        &'a self,
        into: &mut TileBits,
        heights: &mut HeightField,
        stamp: u64,
        uid: u32,
        unit: &Unit,
        unit_vis: &UnitVisionTable,
        names: &VisibilityNames,
        grid: &crate::world::TileGrid,
        tiles: &[Tile],
        audit: bool,
        cache: &mut Option<std::cell::RefMut<'a, super::VisionCache>>,
    ) -> (usize, usize) {
        let entry = unit_vis.entry(unit.kind);
        let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
        let (base_sight, base_stw, flying) = if entry.flags & UV_PRESENT != 0 {
            (
                entry.sight,
                entry.flags & UV_SEE_THROUGH_WOODS != 0,
                entry.flags & UV_FLYING != 0,
            )
        } else {
            let spec = &self.rules.units[unit.kind];
            let stw = !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(names.see_through_woods)
                    .unwrap_or(0.0)
                    > 0.0;
            (spec.sight, stw, spec.domain.as_deref() == Some("air"))
        };
        let sight = base_sight + unit_vis.promo_sight(unit) + self.unit_conditional_sight(unit);
        let see_through_woods = base_stw || unit_vis.promo_see_through_woods(unit);
        let key = vision_key(&[
            (u64::from(origin.0 as u32) << 32) | u64::from(origin.1 as u32),
            (u64::from(sight as u32) << 32)
                | (u64::from(see_through_woods) << 1)
                | u64::from(flying),
        ]);
        let cache_ref = cache.get_or_insert_with(|| self.vision.borrow_mut());
        if let Some(seen) = cache_ref.lookup(stamp, uid, key) {
            seen.add_to(into);
            let span = seen.word_span();
            if audit {
                let kept = Arc::clone(seen.bits());
                *cache = None;
                let viewer_height = grid.index_of(origin).map_or(0, |idx| {
                    self.see_from_level_at_with_tables(idx, &tiles[idx], unit_vis, names)
                });
                let fresh = self.visible_tiles_from(
                    heights,
                    origin,
                    sight,
                    viewer_height,
                    see_through_woods,
                    flying,
                );
                assert!(
                    *kept == fresh,
                    "CIVVIS_RAY_CACHE_AUDIT: unit {uid}'s kept sight ray differs from a \
                     fresh one on turn {}",
                    self.turn
                );
            }
            return span;
        }
        *cache = None;
        let viewer_height = grid.index_of(origin).map_or(0, |idx| {
            self.see_from_level_at_with_tables(idx, &tiles[idx], unit_vis, names)
        });
        let seen = self.rays_from_shared(
            heights,
            origin,
            sight,
            viewer_height,
            see_through_woods,
            flying,
        );
        seen.add_to(into);
        let span = seen.word_span();
        cache
            .get_or_insert_with(|| self.vision.borrow_mut())
            .put_shared(stamp, uid, key, seen);
        span
    }

    #[allow(clippy::too_many_arguments)]
    fn union_unit_sig_with_cache<'a>(
        &'a self,
        into: &mut TileBits,
        heights: &mut HeightField,
        stamp: u64,
        sig: UnitVisionSig,
        unit_vis: &UnitVisionTable,
        names: &VisibilityNames,
        grid: &crate::world::TileGrid,
        tiles: &[Tile],
        dense_slot: Option<(i32, i32, bool, &[u32])>,
        cache: &mut Option<std::cell::RefMut<'a, super::VisionCache>>,
    ) -> (usize, usize) {
        let entry = unit_vis
            .entries
            .get(sig.kind_id as usize)
            .copied()
            .unwrap_or_default();
        if entry.flags & UV_PRESENT == 0 {
            if let Some(unit) = self.units.get(&sig.uid) {
                return self.union_unit_with_cache(
                    into, heights, stamp, sig.uid, unit, unit_vis, names, grid, tiles, false, cache,
                );
            }
            return (0, 0);
        }
        let origin = sig.origin;
        let sight_delta = ((sig.promo_packed >> 1) as u16 as i16) as i32;
        let sight = entry.sight + sight_delta;
        let see_through_woods =
            (entry.flags & UV_SEE_THROUGH_WOODS != 0) || (sig.promo_packed & 1 != 0);
        let flying = entry.flags & UV_FLYING != 0;
        let key = vision_key(&[
            (u64::from(origin.0 as u32) << 32) | u64::from(origin.1 as u32),
            (u64::from(sight as u32) << 32)
                | (u64::from(see_through_woods) << 1)
                | u64::from(flying),
        ]);
        let cache_ref = cache.get_or_insert_with(|| self.vision.borrow_mut());
        if let Some(seen) = cache_ref.lookup(stamp, sig.uid, key) {
            seen.add_to(into);
            return seen.word_span();
        }
        *cache = None;
        let origin_idx = match dense_slot {
            Some((w, h, wraps, slots)) if (origin.1 as u32) < (h as u32) => {
                let mut col = origin.0 + (origin.1 >> 1);
                if (col as u32) < (w as u32) {
                    Some(slots[(origin.1 * w + col) as usize] as usize)
                } else if wraps {
                    col = col.rem_euclid(w);
                    Some(slots[(origin.1 * w + col) as usize] as usize)
                } else {
                    None
                }
            }
            Some(_) => None,
            None => grid.index_of(origin),
        };
        let viewer_height = origin_idx.map_or(0, |idx| {
            self.see_from_level_at_with_tables(idx, &tiles[idx], unit_vis, names)
        });
        let seen = self.rays_from_shared(
            heights,
            origin,
            sight,
            viewer_height,
            see_through_woods,
            flying,
        );
        seen.add_to(into);
        let span = seen.word_span();
        cache
            .get_or_insert_with(|| self.vision.borrow_mut())
            .put_shared(stamp, sig.uid, key, seen);
        span
    }

    fn union_player_units_vision(
        &self,
        into: &mut TileBits,
        heights: &mut HeightField,
        pid: usize,
    ) {
        let audit = Self::ray_cache_audit_enabled();
        let stamp = heights.stamp;
        let grid = &self.map.tiles;
        let tiles = grid.values().as_slice();
        let tiles_len = tiles.len();
        let owner_epoch = self.units.owner_sight_epoch(pid);
        self.units.with_owner_ids(pid, |owner_uids| {
            if owner_uids.is_empty() {
                return;
            }
            if !audit {
                let has_unit_sight_mods = self.player_has_unit_sight_modifiers(pid);
                if !has_unit_sight_mods {
                    if let Some(seen) =
                        self.vision
                            .borrow()
                            .unit_union(stamp, pid, tiles_len, owner_epoch)
                    {
                        seen.add_to(into);
                        return;
                    }
                }
                self.vision.borrow_mut().clear_unit_union(pid);
                self.rebase_ray_cache(stamp);
                let names = VisibilityNames::get();
                let unit_vis = UnitVisionTable::get(&self.rules);
                let mut whole_sigs =
                    UNIT_VISION_WHOLE_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
                whole_sigs.clear();
                let use_buckets = owner_uids.len() >= 6;
                let mut bucket_hashes = [0x517c_c1b7_2722_0a95u64; UNIT_VISION_BUCKET_COUNT];
                let mut whole_hash = 0x517c_c1b7_2722_0a95u64;
                if use_buckets {
                    for &uid in owner_uids {
                        let Some(unit) = self.units.get(&uid) else {
                            continue;
                        };
                        let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
                        let promo_packed = if unit.promotions.is_empty() && !has_unit_sight_mods {
                            0
                        } else {
                            let sight_delta = unit_vis.promo_sight(unit)
                                + if has_unit_sight_mods {
                                    self.unit_conditional_sight(unit)
                                } else {
                                    0
                                };
                            let stw_promo = unit_vis.promo_see_through_woods(unit);
                            ((sight_delta as i16 as u16 as u32) << 1) | u32::from(stw_promo)
                        };
                        let sig = UnitVisionSig {
                            uid,
                            origin,
                            kind_id: unit.kind.id(),
                            promo_packed,
                        };
                        let b = (uid as usize) & (UNIT_VISION_BUCKET_COUNT - 1);
                        bucket_hashes[b] = hash_unit_vision_sig(bucket_hashes[b], sig);
                        whole_sigs.push(sig);
                    }
                    whole_hash ^= whole_sigs.len() as u64;
                    for &bh in &bucket_hashes {
                        whole_hash = (whole_hash ^ bh).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                        whole_hash ^= whole_hash >> 29;
                    }
                } else {
                    for &uid in owner_uids {
                        let Some(unit) = self.units.get(&uid) else {
                            continue;
                        };
                        let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
                        let promo_packed = if unit.promotions.is_empty() && !has_unit_sight_mods {
                            0
                        } else {
                            let sight_delta = unit_vis.promo_sight(unit)
                                + if has_unit_sight_mods {
                                    self.unit_conditional_sight(unit)
                                } else {
                                    0
                                };
                            let stw_promo = unit_vis.promo_see_through_woods(unit);
                            ((sight_delta as i16 as u16 as u32) << 1) | u32::from(stw_promo)
                        };
                        let sig = UnitVisionSig {
                            uid,
                            origin,
                            kind_id: unit.kind.id(),
                            promo_packed,
                        };
                        whole_hash = hash_unit_vision_sig(whole_hash, sig);
                        whole_sigs.push(sig);
                    }
                }
                let rules_ptr = Arc::as_ptr(&self.rules);
                let dense_slot = || {
                    let w = self.map.width;
                    let h = self.map.height;
                    let slots = grid.slot_slice();
                    let ok = self.map.sphere().is_none()
                        && matches!(
                            self.map.topology,
                            crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                        )
                        && grid.is_complete_dense()
                        && w > 0
                        && h > 0
                        && slots.len() == (w * h) as usize;
                    ok.then_some((
                        w,
                        h,
                        self.map.topology == crate::world::Topology::Cylinder,
                        slots,
                    ))
                };
                if !use_buckets {
                    enum SmallProbe {
                        Hit(SharedSight),
                        Miss(Option<TileBits>, usize),
                    }
                    let probe = UNIT_VISION_BUCKETS.with(|cell| {
                        let mut slots = cell.borrow_mut();
                        let bcache = if let Some(idx) = slots.iter().position(|s| {
                            s.as_ref()
                                .is_some_and(|c| std::ptr::eq(c.rules.as_ptr(), rules_ptr))
                        }) {
                            if idx != 0 {
                                slots[..=idx].rotate_right(1);
                            }
                            slots[0].as_mut().unwrap()
                        } else {
                            slots.rotate_right(1);
                            slots[0] = Some(UnitVisionBucketCache {
                                rules: Arc::downgrade(&self.rules),
                                seats: Vec::new(),
                            });
                            slots[0].as_mut().unwrap()
                        };
                        if bcache.seats.len() <= pid {
                            bcache
                                .seats
                                .resize_with(pid + 1, SeatUnitVisionCache::default);
                        }
                        let seat_cache = &mut bcache.seats[pid];
                        if let Some(slot) = seat_cache.whole.iter().find(|slot| {
                            slot.stamp == stamp
                                && slot.tiles_len == tiles_len
                                && slot.sig_hash == whole_hash
                                && slot.sigs.as_slice() == whole_sigs.as_slice()
                                && slot.sight.is_some()
                        }) {
                            if let Some(sight) = slot.sight.as_ref() {
                                sight.add_to(into);
                                return SmallProbe::Hit(sight.clone());
                            }
                        }
                        let way = usize::from(seat_cache.whole_next) % UNIT_VISION_WHOLE_WAYS;
                        seat_cache.whole_next = seat_cache.whole_next.wrapping_add(1);
                        let slot = &mut seat_cache.whole[way];
                        slot.stamp = 0;
                        let reused = slot
                            .sight
                            .take()
                            .and_then(|s| s.into_reusable_bits(tiles_len));
                        SmallProbe::Miss(reused, way)
                    });
                    match probe {
                        SmallProbe::Hit(shared) => {
                            self.vision.borrow_mut().put_unit_union(
                                stamp,
                                pid,
                                tiles_len,
                                owner_epoch,
                                shared,
                            );
                            UNIT_VISION_WHOLE_SCRATCH.with(|cell| {
                                *cell.borrow_mut() = whole_sigs;
                            });
                            return;
                        }
                        SmallProbe::Miss(reused_bits, way) => {
                            let dense_slot = dense_slot();
                            let mut whole_bits =
                                reused_bits.unwrap_or_else(|| TileBits::with_capacity(tiles_len));
                            let mut cache: Option<std::cell::RefMut<'_, super::VisionCache>> = None;
                            for &sig in &whole_sigs {
                                let _ = self.union_unit_sig_with_cache(
                                    &mut whole_bits,
                                    heights,
                                    stamp,
                                    sig,
                                    unit_vis,
                                    names,
                                    grid,
                                    tiles,
                                    dense_slot,
                                    &mut cache,
                                );
                            }
                            let shared = SharedSight::new(Arc::new(whole_bits));
                            shared.add_to(into);
                            cache
                                .get_or_insert_with(|| self.vision.borrow_mut())
                                .put_unit_union(stamp, pid, tiles_len, owner_epoch, shared.clone());
                            drop(cache);
                            UNIT_VISION_BUCKETS.with(|cell| {
                                let mut slots = cell.borrow_mut();
                                if let Some(bcache) = slots[0]
                                    .as_mut()
                                    .filter(|c| std::ptr::eq(c.rules.as_ptr(), rules_ptr))
                                {
                                    if let Some(seat_cache) = bcache.seats.get_mut(pid) {
                                        let slot = &mut seat_cache.whole[way];
                                        slot.stamp = stamp;
                                        slot.tiles_len = tiles_len;
                                        slot.sig_hash = whole_hash;
                                        std::mem::swap(&mut slot.sigs, &mut whole_sigs);
                                        slot.sight = Some(shared);
                                    }
                                }
                            });
                            UNIT_VISION_WHOLE_SCRATCH.with(|cell| {
                                *cell.borrow_mut() = whole_sigs;
                            });
                            return;
                        }
                    }
                }
                // Check `whole` first and, on miss, probe all 16 sparse buckets
                // inside a single `UNIT_VISION_BUCKETS` borrow, keeping the
                // 16 bucket signature & sparse buffers in TLS scratch instead
                // of heap-allocating `Box<BucketMiss>`.
                enum BucketProbe {
                    Hit(SharedSight),
                    Miss {
                        whole_bits: TileBits,
                        whole_way: usize,
                        bucket_ways: [u8; UNIT_VISION_BUCKET_COUNT],
                        missed_mask: u16,
                    },
                }
                let probe = UNIT_VISION_BUCKETS.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    let bcache = if let Some(idx) = slots.iter().position(|s| {
                        s.as_ref()
                            .is_some_and(|c| std::ptr::eq(c.rules.as_ptr(), rules_ptr))
                    }) {
                        if idx != 0 {
                            slots[..=idx].rotate_right(1);
                        }
                        slots[0].as_mut().unwrap()
                    } else {
                        slots.rotate_right(1);
                        slots[0] = Some(UnitVisionBucketCache {
                            rules: Arc::downgrade(&self.rules),
                            seats: Vec::new(),
                        });
                        slots[0].as_mut().unwrap()
                    };
                    if bcache.seats.len() <= pid {
                        bcache
                            .seats
                            .resize_with(pid + 1, SeatUnitVisionCache::default);
                    }
                    let seat_cache = &mut bcache.seats[pid];
                    if let Some(slot) = seat_cache.whole.iter().find(|slot| {
                        slot.stamp == stamp
                            && slot.tiles_len == tiles_len
                            && slot.sig_hash == whole_hash
                            && slot.sigs.as_slice() == whole_sigs.as_slice()
                            && slot.sight.is_some()
                    }) {
                        if let Some(sight) = slot.sight.as_ref() {
                            sight.add_to(into);
                            return BucketProbe::Hit(sight.clone());
                        }
                    }
                    let mut bucket_ways = [0u8; UNIT_VISION_BUCKET_COUNT];
                    let mut missed_mask = 0u16;
                    let evict_whole_way =
                        usize::from(seat_cache.whole_next) % UNIT_VISION_WHOLE_WAYS;
                    seat_cache.whole_next = seat_cache.whole_next.wrapping_add(1);
                    let wslot = &mut seat_cache.whole[evict_whole_way];
                    wslot.stamp = 0;
                    let mut whole_bits = wslot
                        .sight
                        .take()
                        .and_then(|s| s.into_reusable_bits(tiles_len))
                        .unwrap_or_else(|| TileBits::with_capacity(tiles_len));
                    let whole_words = whole_bits.words_mut().as_mut_slice();
                    UNIT_VISION_MISS_SCRATCH.with(|sc| {
                        let mut miss = sc.borrow_mut();
                        for b in &mut miss.bucket_sigs {
                            b.clear();
                        }
                        for &sig in &whole_sigs {
                            let b = (sig.uid as usize) & (UNIT_VISION_BUCKET_COUNT - 1);
                            miss.bucket_sigs[b].push(sig);
                        }
                        for b in 0..UNIT_VISION_BUCKET_COUNT {
                            let sigs = &miss.bucket_sigs[b];
                            if sigs.is_empty() {
                                continue;
                            }
                            let pair = &mut seat_cache.buckets[b];
                            let bhash = bucket_hashes[b];
                            if let Some(w) = pair.ways.iter().position(|slot| {
                                slot.valid
                                    && slot.stamp == stamp
                                    && slot.tiles_len == tiles_len
                                    && slot.sig_hash == bhash
                                    && slot.sigs.as_slice() == sigs.as_slice()
                            }) {
                                for &(wi, mask) in &pair.ways[w].words {
                                    whole_words[wi as usize] |= mask;
                                }
                            } else {
                                missed_mask |= 1u16 << b;
                                let bway = usize::from(pair.next_way) % UNIT_VISION_BUCKET_WAYS;
                                pair.next_way = pair.next_way.wrapping_add(1);
                                bucket_ways[b] = bway as u8;
                                let bslot = &mut pair.ways[bway];
                                bslot.valid = false;
                                bslot.stamp = 0;
                                std::mem::swap(&mut miss.sparse_bufs[b], &mut bslot.words);
                                miss.sparse_bufs[b].clear();
                            }
                        }
                    });
                    if missed_mask == 0 {
                        let shared = SharedSight::new(Arc::new(whole_bits));
                        shared.add_to(into);
                        let slot = &mut seat_cache.whole[evict_whole_way];
                        slot.stamp = stamp;
                        slot.tiles_len = tiles_len;
                        slot.sig_hash = whole_hash;
                        std::mem::swap(&mut slot.sigs, &mut whole_sigs);
                        slot.sight = Some(shared.clone());
                        return BucketProbe::Hit(shared);
                    }
                    BucketProbe::Miss {
                        whole_bits,
                        whole_way: evict_whole_way,
                        bucket_ways,
                        missed_mask,
                    }
                });
                let (mut whole_bits, whole_way, bucket_ways, missed_mask) = match probe {
                    BucketProbe::Hit(shared) => {
                        self.vision.borrow_mut().put_unit_union(
                            stamp,
                            pid,
                            tiles_len,
                            owner_epoch,
                            shared,
                        );
                        UNIT_VISION_WHOLE_SCRATCH.with(|cell| {
                            *cell.borrow_mut() = whole_sigs;
                        });
                        return;
                    }
                    BucketProbe::Miss {
                        whole_bits,
                        whole_way,
                        bucket_ways,
                        missed_mask,
                    } => (whole_bits, whole_way, bucket_ways, missed_mask),
                };
                let dense_slot = dense_slot();
                let words_len = whole_bits.words().len();
                let mut cache: Option<std::cell::RefMut<'_, super::VisionCache>> = None;
                let whole_words = whole_bits.words_mut().as_mut_slice();
                UNIT_VISION_MISS_SCRATCH.with(|sc| {
                    let mut miss = sc.borrow_mut();
                    let miss = &mut *miss;
                    if miss.scratch_bits.words().len() != words_len {
                        let sw = miss.scratch_bits.words_mut();
                        sw.clear();
                        sw.resize(words_len, 0);
                    }
                    let mut mask = missed_mask;
                    while mask != 0 {
                        let b = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let mut min_w = words_len;
                        let mut max_w = 0usize;
                        for &sig in &miss.bucket_sigs[b] {
                            let (s, e) = self.union_unit_sig_with_cache(
                                &mut miss.scratch_bits,
                                heights,
                                stamp,
                                sig,
                                unit_vis,
                                names,
                                grid,
                                tiles,
                                dense_slot,
                                &mut cache,
                            );
                            if s < e {
                                if s < min_w {
                                    min_w = s;
                                }
                                if e > max_w {
                                    max_w = e;
                                }
                            }
                        }
                        let sparse_out = &mut miss.sparse_bufs[b];
                        sparse_out.clear();
                        let sw = miss.scratch_bits.words_mut();
                        let end_w = max_w.min(words_len).min(sw.len());
                        if min_w < end_w {
                            for (offset, word) in sw[min_w..end_w].iter_mut().enumerate() {
                                let bits = *word;
                                if bits != 0 {
                                    *word = 0;
                                    let wi = min_w + offset;
                                    whole_words[wi] |= bits;
                                    sparse_out.push((wi as u16, bits));
                                }
                            }
                        }
                    }
                });
                let shared_whole = SharedSight::new(Arc::new(whole_bits));
                shared_whole.add_to(into);
                cache
                    .get_or_insert_with(|| self.vision.borrow_mut())
                    .put_unit_union(stamp, pid, tiles_len, owner_epoch, shared_whole.clone());
                drop(cache);
                UNIT_VISION_BUCKETS.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    if let Some(bcache) = slots[0]
                        .as_mut()
                        .filter(|c| std::ptr::eq(c.rules.as_ptr(), rules_ptr))
                    {
                        if let Some(seat_cache) = bcache.seats.get_mut(pid) {
                            UNIT_VISION_MISS_SCRATCH.with(|sc| {
                                let mut miss = sc.borrow_mut();
                                let mut mask = missed_mask;
                                while mask != 0 {
                                    let b = mask.trailing_zeros() as usize;
                                    mask &= mask - 1;
                                    let slot = &mut seat_cache.buckets[b].ways
                                        [usize::from(bucket_ways[b])];
                                    slot.stamp = stamp;
                                    slot.tiles_len = tiles_len;
                                    slot.sig_hash = bucket_hashes[b];
                                    std::mem::swap(&mut slot.sigs, &mut miss.bucket_sigs[b]);
                                    std::mem::swap(&mut slot.words, &mut miss.sparse_bufs[b]);
                                    slot.valid = true;
                                }
                            });
                            let slot = &mut seat_cache.whole[whole_way];
                            slot.stamp = stamp;
                            slot.tiles_len = tiles_len;
                            slot.sig_hash = whole_hash;
                            std::mem::swap(&mut slot.sigs, &mut whole_sigs);
                            slot.sight = Some(shared_whole);
                        }
                    }
                });
                UNIT_VISION_WHOLE_SCRATCH.with(|cell| {
                    *cell.borrow_mut() = whole_sigs;
                });
                return;
            }
            let audited_cached = self
                .vision
                .borrow()
                .unit_union(stamp, pid, tiles_len, owner_epoch)
                // Never read, above, for a seat whose units a modifier lets see
                // further: one kept from before the modifier is not wrong.
                .filter(|_| !self.player_has_unit_sight_modifiers(pid))
                .map(|s| Arc::clone(s.bits()));
            self.rebase_ray_cache(stamp);
            let names = VisibilityNames::get();
            let unit_vis = UnitVisionTable::get(&self.rules);
            let mut fresh_bits = TileBits::with_capacity(tiles_len);
            let mut cache: Option<std::cell::RefMut<'_, super::VisionCache>> = None;
            for &uid in owner_uids {
                let Some(unit) = self.units.get(&uid) else {
                    continue;
                };
                self.union_unit_with_cache(
                    &mut fresh_bits,
                    heights,
                    stamp,
                    uid,
                    unit,
                    unit_vis,
                    names,
                    grid,
                    tiles,
                    audit,
                    &mut cache,
                );
            }
            if let Some(kept) = audited_cached {
                assert!(
                    *kept == fresh_bits,
                    "CIVVIS_RAY_CACHE_AUDIT: seat {pid}'s unit_union cache differs from a fresh \
                     union on turn {}",
                    self.turn
                );
            }
            let shared = SharedSight::new(Arc::new(fresh_bits));
            shared.add_to(into);
            cache
                .get_or_insert_with(|| self.vision.borrow_mut())
                .put_unit_union(stamp, pid, tiles_len, owner_epoch, shared);
        });
    }

    pub(super) fn base_player_visibility(&self, heights: &mut HeightField, pid: usize) -> TileBits {
        let mut visible = TileBits::clone(&self.standing_sight(heights, pid));
        self.union_player_units_vision(&mut visible, heights, pid);
        visible
    }

    pub(super) fn union_base_player_visibility(
        &self,
        into: &mut TileBits,
        heights: &mut HeightField,
        pid: usize,
    ) {
        into.union_with(&self.standing_sight(heights, pid));
        self.union_player_units_vision(into, heights, pid);
    }

    /// What a seat sees from everything but its units: its borders and the
    /// ring beyond them, and its established spies. Kept per seat behind a key of exactly those
    /// inputs (`standing_sight_key`).
    ///
    /// ★★ THE SPIES' RAYS AGAIN FOR EVERY STEP. A seat's sight frame is
    /// rebuilt whenever one of its units moves, and the rebuild cast every
    /// spy's three-tile ray and marked every border tile again, though none
    /// of them moved: 0.8% of a gene-screen game in the spies alone. The
    /// union of sight sources is order-free, so this part is taken whole and
    /// the unit rays are added to it.
    pub(super) fn standing_sight(&self, heights: &mut HeightField, pid: usize) -> Arc<TileBits> {
        let key = self.standing_sight_key(pid, heights.stamp);
        let kept = self
            .vision_frames
            .standing
            .borrow()
            .get(pid)
            .and_then(|slot| slot.as_ref())
            .filter(|(at, _)| *at == key)
            .map(|(_, bits)| Arc::clone(bits));
        if let Some(bits) = kept {
            if Self::ray_cache_audit_enabled() {
                assert!(
                    *bits == self.standing_sight_uncached(heights, pid),
                    "CIVVIS_RAY_CACHE_AUDIT: seat {pid}'s kept standing sight differs from a \
                     fresh one on turn {}",
                    self.turn
                );
            }
            return bits;
        }
        let bits = Arc::new(self.standing_sight_uncached(heights, pid));
        let mut standing = self.vision_frames.standing.borrow_mut();
        if standing.len() <= pid {
            standing.resize(pid + 1, None);
        }
        standing[pid] = Some((key, Arc::clone(&bits)));
        bits
    }

    /// Everything [`Self::standing_sight_uncached`] reads: this seat's borders
    /// and which spies of its stand established where. Border rings
    /// are unconditional (independent of terrain blockers), so on a map with
    /// no tile missing `geometry_stamp` is only folded when this seat actually
    /// has an active established spy casting sight rays.
    fn standing_sight_key(&self, pid: usize, geometry_stamp: u64) -> u64 {
        let city_stamps = self.cities.vision_stamps();
        let whole = self.map.is_whole();
        let topology = match self.map.topology {
            crate::world::Topology::Cylinder => 0,
            crate::world::Topology::Rectangle => 1,
            crate::world::Topology::Mobius => 1 << 31,
            crate::world::Topology::Portals { zones, radius } => {
                (1 << 63) | (u64::from(zones) << 16) | u64::from(radius)
            }
            crate::world::Topology::Globe(frequency) => 2_u64.wrapping_add(frequency as i64 as u64),
            crate::world::Topology::Solid(solid, frequency) => (solid as u64 + 1)
                .wrapping_mul(1 << 32)
                .wrapping_add(frequency as i64 as u64),
        };
        let mut key = if whole {
            vision_key(&[
                0x73,
                pid as u64,
                self.map.width as i64 as u64,
                self.map.height as i64 as u64,
                topology,
                self.map.tiles.len() as u64,
                city_stamps.owned(pid),
            ])
        } else {
            vision_key(&[0x74, pid as u64, geometry_stamp, city_stamps.owned(pid)])
        };
        if !self.spies.is_empty() {
            let mut has_active_spy = false;
            for spy in self.spies.values().filter(|spy| {
                spy.owner == pid && spy.captured_by.is_none() && spy.ready_turn <= self.turn
            }) {
                key = vision_key(&[key, 5, spy.id as u64, spy.city.unwrap_or(u32::MAX) as u64]);
                if let Some(position) = spy
                    .city
                    .and_then(|city| self.cities.get(&city).map(|city| city.pos))
                {
                    has_active_spy = true;
                    key = vision_key(&[key, position.0 as i64 as u64, position.1 as i64 as u64]);
                }
            }
            if whole && has_active_spy {
                key = vision_key(&[key, 6, geometry_stamp]);
            }
        }
        key
    }

    pub(super) fn standing_sight_uncached(
        &self,
        heights: &mut HeightField,
        pid: usize,
    ) -> TileBits {
        let mut visible = TileBits::with_capacity(self.map.tiles.len());
        let cached_adj = self.map.cached_neighbor_indices();
        // Civ VI grants unconditional visibility to every owned border tile
        // and the one-tile ring beyond it, regardless of terrain blockers.
        self.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                let city = &self.cities[cid];
                for &position in &city.owned_tiles {
                    if let Some(index) = self.map.tiles.index_of(position) {
                        visible.insert(index);
                        if let Some(adj) = cached_adj {
                            for &neighbor in adj[index].as_slice() {
                                visible.insert(neighbor as usize);
                            }
                        } else {
                            for &neighbor in self.map.neighbor_indices(index).as_slice() {
                                visible.insert(neighbor as usize);
                            }
                        }
                    }
                }
            }
        });
        // Spies are city-based rather than map Units in this engine, but have
        // the stock three-tile sight while established and uncaptured.
        if !self.spies.is_empty() {
            for spy in self.spies.values().filter(|spy| {
                spy.owner == pid && spy.captured_by.is_none() && spy.ready_turn <= self.turn
            }) {
                let Some(position) = spy
                    .city
                    .and_then(|city| self.cities.get(&city).map(|city| city.pos))
                else {
                    continue;
                };
                let height = self.see_from_level(position);
                self.rays_from_shared(heights, position, 3, height, false, false)
                    .add_to(&mut visible);
            }
        }
        visible
    }

    /// Whether these allies see what the other sees and have each other's map: a
    /// Military Alliance from its second level, and any with Poundmaker.
    #[inline]
    pub(crate) fn alliance_shares_sight(
        &self,
        pid: usize,
        partner: usize,
        alliance: &AllianceState,
    ) -> bool {
        alliance.ends > self.turn
            && (alliance.kind == "military" && alliance.level >= 2
                || self.shares_sight_with_allies(pid)
                || self.shares_sight_with_allies(partner))
    }

    /// Seats whose live map vision is directly shared with `pid`. Visibility
    /// does not relay through a partner's other relationships.
    ///
    /// ★ A suzerain sees what its city-state sees: its land, the ring beyond
    /// it, and what its units see wherever they are. Measured on 60 live Deity
    /// games: of the tiles no unit or border of ours could show, the suzerain
    /// saw all 36,000 on the city-state's land and in the ring, all 12,000
    /// within a tile of its units and 0.1% of 109,000 away from both. The
    /// engine showed a fixed three-tile disk around the city instead.
    pub(crate) fn visibility_viewers(&self, pid: usize) -> BTreeSet<usize> {
        let mut viewers = BTreeSet::from([pid]);
        let Some(player) = self.players.get(pid) else {
            return viewers;
        };
        viewers.extend(
            self.team_members(pid)
                .into_iter()
                .filter(|member| self.players[*member].alive),
        );
        viewers.extend(player.alliances.iter().filter_map(|(partner, alliance)| {
            self.alliance_shares_sight(pid, *partner, alliance)
                .then_some(*partner)
        }));
        for emergency in self
            .active_emergencies
            .iter()
            .filter(|emergency| emergency.shares_sight_with(pid, self.turn))
        {
            viewers.extend(emergency.members.iter().copied());
        }
        if self.may_be_a_suzerain(pid) {
            viewers.extend(
                self.suzerained_minors(pid).into_iter().filter(|minor| {
                    self.players[*minor].alive && !player.met_at_war.contains(minor)
                }),
            );
        }
        viewers
    }

    /// Whether `pid` has what a suzerain needs, three Envoys at one city-state
    /// or Amani posted: a cheap no for most seats on most turns, ahead of
    /// asking every city-state who its suzerain is.
    pub(super) fn may_be_a_suzerain(&self, pid: usize) -> bool {
        self.players.get(pid).is_some_and(|seat| {
            seat.alive
                && seat.is_major()
                && (seat.envoys.iter().any(|&(_, envoys)| envoys >= 3)
                    || seat
                        .governor_roster
                        .get_interned(crate::name!("amani"))
                        .is_some_and(|amani| amani.city.is_some()))
        })
    }

    pub(crate) fn player_visibility_bits(&self, pid: usize) -> Arc<TileBits> {
        self.vision_frame_cached(pid)
    }

    pub fn player_visibility(&self, pid: usize) -> BTreeSet<Pos> {
        let visible = self.vision_frame_cached(pid);
        self.tiles_of(&visible)
    }

    /// Build the memory a seat keeps of a city it has seen.
    ///
    /// `pub(crate)` for the Civilization VI bridge: `mirror::apply_city_memory` needs
    /// the same shape the engine's own fog bookkeeping produces, and duplicating it
    /// there would let the two drift.
    pub(crate) fn remember_city(&self, city: &City) -> RememberedCity {
        RememberedCity {
            id: city.id,
            name: city.name.clone(),
            owner: city.owner,
            pos: city.pos,
            pop: city.pop,
            hp: city.hp,
            is_capital: city.is_capital,
            palace: city.palace,
            original_owner: city.original_owner,
            captured_from: city.captured_from,
            occupied_from: city.occupied_from,
            wall_hp: city.wall_hp,
            wall_max: self.city_max_wall_hp(city),
            encampment_hp: city.encampment_hp,
            encampment_wall_hp: city.encampment_wall_hp,
            encampment_pillaged: city.encampment_pillaged,
            defending_districts: city
                .defending_districts
                .iter()
                .map(|d| d.remembered())
                .collect(),
            religion: self.city_religion(city).map(str::to_string),
            seen_turn: self.turn,
        }
    }

    /// Seeing the center does not disclose defenses on an unseen district.
    pub(crate) fn remember_city_for_viewer(
        &self,
        city: &City,
        pid: usize,
        visible: &impl SightSet,
    ) -> RememberedCity {
        let mut memory = self.remember_city(city);
        memory
            .defending_districts
            .retain(|state| city.owner == pid || visible.sees_tile(state.pos));
        if let Some(previous) = self.players[pid]
            .remembered_cities
            .get(&city.id)
            .filter(|old| old.owner == city.owner)
        {
            for state in &previous.defending_districts {
                if !visible.sees_tile(state.pos) && city.owner != pid {
                    memory.defending_districts.push(*state);
                }
            }
        }
        memory
            .defending_districts
            .sort_unstable_by_key_shared(|state| state.pos);
        memory
    }

    /// Fast check whether `previous` already records `city` identically apart
    /// from `seen_turn`, without allocating strings or district vectors.
    fn remembered_city_matches_fields(
        &self,
        previous: &RememberedCity,
        city: &City,
        pid: usize,
        visible: &impl SightSet,
    ) -> bool {
        if !(previous.id == city.id
            && previous.owner == city.owner
            && previous.pos == city.pos
            && previous.pop == city.pop
            && previous.hp == city.hp
            && previous.is_capital == city.is_capital
            && previous.palace == city.palace
            && previous.original_owner == city.original_owner
            && previous.captured_from == city.captured_from
            && previous.occupied_from == city.occupied_from
            && previous.wall_hp == city.wall_hp
            && previous.encampment_hp == city.encampment_hp
            && previous.encampment_wall_hp == city.encampment_wall_hp
            && previous.encampment_pillaged == city.encampment_pillaged
            && eq_str_inline(&previous.name, &city.name)
            && previous.wall_max == self.city_max_wall_hp(city)
            && if city.pressure.is_empty() {
                previous.religion.is_none()
            } else {
                previous.religion.as_deref() == self.city_religion(city)
            })
        {
            return false;
        }
        if previous.defending_districts.is_empty() && city.defending_districts.is_empty() {
            return true;
        }
        // When both defending-district lists are strictly sorted by `pos`,
        // `remember_city_for_viewer` preserves every invisible prior entry and
        // replaces visible entries with `d.remembered()` sorted by `pos`, so
        // the result equals `previous` iff the visible sub-sequences match.
        let show_all = city.owner == pid;
        previous
            .defending_districts
            .windows(2)
            .all(|w| w[0].pos < w[1].pos)
            && city
                .defending_districts
                .windows(2)
                .all(|w| w[0].pos < w[1].pos)
            && previous
                .defending_districts
                .iter()
                .filter(|p| show_all || visible.sees_tile(p.pos))
                .copied()
                .eq(city
                    .defending_districts
                    .iter()
                    .filter(|d| show_all || visible.sees_tile(d.pos))
                    .map(|d| d.remembered()))
    }

    fn snapshot_tile(&self, position: Pos) -> Option<RememberedTile> {
        let tile = *self.map.get(position)?;
        let owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        Some(RememberedTile {
            tile,
            owner,
            seen_turn: self.turn,
        })
    }

    /// Refresh one player's last-known map from exactly the tiles currently
    /// visible to that player. Nothing under fog is touched.
    #[cfg(test)]
    pub(super) fn refresh_player_visibility(&mut self, pid: usize) {
        let mut memory_world = None;
        self.refresh_player_visibility_via(
            pid,
            &mut memory_world,
            ContactRosterSource::None,
            None,
            true,
        );
    }

    /// Per-seat city memory world stamp keying only on global city structure
    /// (`location_stamp`, `vision_geometry`) plus the `(owner_generation, techs,
    /// civics)` of owners whose cities or defending districts are in `pid`'s
    /// sight (`owners_mask`). Unrelated rival/minor city ticks leave this stamp
    /// invariant so non-acting major seats hit the snapshot early-out on every
    /// `EndTurn` sweep.
    pub(super) fn seat_city_world_stamp(&self, owners_mask: u64) -> Option<u64> {
        if owners_mask == u64::MAX
            || self.players.len() > 64
            || !self.observed_city_max_wall_hp.is_empty()
        {
            return None;
        }
        let mut key = vision_key(&[
            self.map.tiles.len() as u64,
            self.turn as u64,
            self.world_era as u64,
            self.track_fog_memory as u64,
            self.cities.location_stamp(),
            self.cities.vision_geometry(),
            owners_mask,
        ]);
        let mut bits = owners_mask;
        while bits != 0 {
            let owner = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if let Some(other) = self.players.get(owner) {
                key = vision_key(&[
                    key,
                    owner as u64,
                    self.cities.owner_generation(owner),
                    other.techs.len() as u64,
                    other.civics.len() as u64,
                ]);
            }
        }
        Some(key)
    }

    fn refresh_player_visibility_via(
        &mut self,
        pid: usize,
        memory_world: &mut Option<u64>,
        roster: ContactRosterSource<'_>,
        shared_key: Option<&mut Option<vision_memo::PrecomputedVisionKey>>,
        check_contacts: bool,
    ) {
        if self.visibility_suppressed || pid >= self.players.len() {
            return;
        }
        let (frame_stamp, visible) = self.vision_frame_cached_with_shared_key(pid, shared_key);
        let span = (0, visible.words().len());
        // Ahead of the snapshot's early-out rather than inside it: that guard
        // is keyed on the seat's own memory and the world's cities, so a rival
        // unit walking into a standing scout's sight would not disturb it.
        if check_contacts {
            self.record_contacts_in_sight_bounded(
                pid,
                &visible,
                span,
                Some(frame_stamp),
                roster,
                None,
            );
        }
        self.refresh_visibility_snapshot_span(pid, &visible, span, memory_world);
    }

    /// Whether a player's memory of one tile already matches what is there.
    /// Only `seen_turn` differs on a tile nobody has touched, and refreshing
    /// that in place saves cloning the tile — the common case by far, since
    /// most of what a unit sees when it moves is unchanged terrain.
    fn remembered_tile_is_current(&self, pid: usize, position: Pos) -> bool {
        let Some(tile) = self.map.get(position) else {
            return true;
        };
        let Some(remembered) = self.players[pid].remembered_tiles.get(&position) else {
            return false;
        };
        let owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        remembered.owner == owner && &remembered.tile == tile
    }

    /// Everything the *tile* half of the snapshot is drawn from, and nothing
    /// else.
    ///
    /// `remembered_tile_is_current` reads a tile's contents and the seat that
    /// owns the hex — not a city's population, its walls, its religion or
    /// anybody's research. Those all live in `memory_world_stamp`, which is what
    /// decides whether the whole pass can be skipped; folding them in here too
    /// would throw away a seat's reconciled ground every time any city
    /// anywhere gained a point of pressure.
    ///
    /// The map's own writes are not folded in: the pass reads them from the
    /// grid's write log (`TileGrid::writes_since`) and re-checks only the
    /// tiles written, rather than every tile it covered.
    ///
    /// ★ Nor is the turn. A tile's contents and owner do not change with the
    /// turn; only the day the seat last saw it does, and that is
    /// `TileMemory::mark_seen`, which the pass now does for everything in
    /// sight whenever the turn has moved on since it last covered it
    /// (`MemoryUnder::turn`). With the turn in here, the first refresh of
    /// every turn compared every tile in sight with its memory again.
    fn tile_memory_stamp(&self, pid: usize) -> u64 {
        let seat = &self.players[pid];
        // A capture changes the owner stored for a tile even if its city
        // id on the map stays put. Share that roster check across seats,
        // including the second stamp taken after recording new ground.
        vision_key(&[
            self.track_fog_memory as u64,
            seat.explored.len() as u64,
            seat.remembered_tiles.len() as u64,
            self.cities.location_stamp(),
        ])
    }

    /// Everything shared by every seat's remembered map.
    ///
    /// Full team/all-player refreshes compute this once, then add the three
    /// seat-local collection lengths below. This avoids walking every city's
    /// defenses and religious pressures once per player in the same sweep.
    ///
    /// ★★ EVERY CITY, AFTER EVERY ACTION. A sight refresh follows each action
    /// and each step of a move, and every one of them walked the whole roster
    /// here (the city half is most of this fold, defences and religious
    /// pressures included), though a unit's step changes no city. The
    /// roster now keeps its half (`Cities::memory_stamp`) until a city is
    /// next exposed mutably. The value is only ever compared with another
    /// value of this function, never saved (`remembered_under` is skipped by
    /// serde), so folding the roster on its own and mixing the result in
    /// last changes no answer.
    pub(super) fn memory_world_stamp(&self) -> u64 {
        let mut key = vision_key(&[
            self.map.tiles.len() as u64,
            self.turn as u64,
            self.world_era as u64,
            self.track_fog_memory as u64,
        ]);
        for other in self.players.iter() {
            // A city's outer defenses are read from the trees.
            key = vision_key(&[key, other.techs.len() as u64, other.civics.len() as u64]);
        }
        vision_key(&[key, self.cities.memory_stamp(Self::city_memory_fold)])
    }

    /// The cities' half of [`Self::memory_world_stamp`]: what a remembered
    /// city is drawn from, every city in id order. Reads the roster only, as
    /// `Cities::memory_stamp` requires.
    fn city_memory_fold(cities: &crate::idmap::IdMap<City>) -> u64 {
        const MUL: u64 = 0x517c_c1b7_2722_0a95;
        #[inline(always)]
        fn mix(acc: u64, v: u64) -> u64 {
            let mut h = (acc ^ v).wrapping_mul(MUL);
            h ^= h >> 29;
            h
        }
        let mut key = mix(0xcbf2_9ce4_8422_2325 ^ 0x6d, cities.len() as u64);
        for city in cities.values() {
            key = mix(key, (u64::from(city.id) << 32) | (city.owner as u64));
            key = mix(
                key,
                (u64::from(city.pos.0 as u32) << 32) | u64::from(city.pos.1 as u32),
            );
            key = mix(
                key,
                (u64::from(city.pop as u32) << 32) | u64::from(city.hp as u32),
            );
            key = mix(
                key,
                (u64::from(city.is_capital) << 63)
                    | ((city.original_owner as u64) << 32)
                    | u64::from(city.wall_hp as u32),
            );
            key = mix(key, city.palace_key());
            key = mix(key, city.captured_from.map_or(u64::MAX, |seat| seat as u64));
            key = mix(key, city.occupied_from.map_or(u64::MAX, |seat| seat as u64));
            key = mix(
                key,
                (u64::from(city.encampment_hp as u32) << 32)
                    | (u64::from(city.encampment_wall_hp as u32) << 1)
                    | u64::from(city.encampment_pillaged),
            );
            key = mix(
                key,
                ((city.name.len() as u64) << 32) | (city.buildings.len() as u64),
            );
            for state in &city.defending_districts {
                key = mix(
                    key,
                    (u64::from(state.kind.id()) << 1) | u64::from(state.pillaged),
                );
                key = mix(
                    key,
                    (u64::from(state.pos.0 as u32) << 32) | u64::from(state.pos.1 as u32),
                );
                key = mix(
                    key,
                    (u64::from(state.hp as u32) << 32) | u64::from(state.wall_hp as u32),
                );
            }
            // Which religion a city holds is decided by its pressures.
            for (religion, pressure) in &city.pressure {
                key = mix(key, religion.len() as u64);
                key = mix(key, pressure.to_bits());
            }
        }
        key
    }

    fn snapshot_world_stamp(&self, pid: usize) -> u64 {
        let keeps_observation_memory = self.track_fog_memory
            && self
                .players
                .get(pid)
                .is_some_and(|player| player.is_major());
        if keeps_observation_memory {
            self.memory_world_stamp()
        } else {
            // With last-seen observation memory disabled, a snapshot only
            // grows explored ground and discovers Natural Wonders. Both are
            // determined by the map, not by every city's population,
            // religion, defenses or every civilization's tree lengths.
            vision_key(&[
                self.map.tiles.len() as u64,
                self.turn as u64,
                self.world_era as u64,
                self.track_fog_memory as u64,
            ])
        }
    }

    fn memory_stamp_with_world(&self, pid: usize, world: u64) -> u64 {
        let seat = &self.players[pid];
        vision_key(&[
            world,
            seat.explored.len() as u64,
            seat.remembered_tiles.len() as u64,
            seat.remembered_cities.len() as u64,
        ])
    }

    /// Stop (or resume) maintaining the remembered map of fogged tiles and
    /// cities. Outcomes are unchanged either way; only observations are.
    pub fn set_fog_memory(&mut self, track: bool) {
        self.track_fog_memory = track;
    }

    /// Run a synchronous action sequence while coalescing full visibility
    /// maintenance at its boundary.
    ///
    /// Built-in agents expose no intermediate state: a server call enters
    /// `take_turn`, receives control back after the seat has finished, and
    /// only then can serialize another frame. The old path nevertheless
    /// rebuilt that seat's complete sight after every purchase, policy swap,
    /// production choice and unit step, then rebuilt every seat again at End
    /// Turn. This preserves the exact boundary state while doing those full
    /// sweeps once. Local `reveal` calls still record explored ground, Wonders
    /// and newly met civilizations immediately because agents can consult
    /// those gameplay facts later in the same turn.
    pub fn with_deferred_visibility<R>(&mut self, actions: impl FnOnce(&mut Game) -> R) -> R {
        self.with_deferred_visibility_pool(None, actions)
    }

    /// Coalesce a turn like [`Game::with_deferred_visibility`], computing
    /// each seat's final sight on persistent workers before publishing any of
    /// it. Contacts, discoveries, historic moments, and fog memory remain on
    /// the simulation thread in the original player order.
    pub(crate) fn with_deferred_visibility_pool<R>(
        &mut self,
        pool: Option<&WorkPool>,
        actions: impl FnOnce(&mut Game) -> R,
    ) -> R {
        self.visibility_batch.depth += 1;
        let result = actions(self);
        self.visibility_batch.depth -= 1;
        if self.visibility_batch.depth == 0 {
            let players_before = self.players.epoch_beyond_sight();
            match pool {
                Some(pool) => self.flush_deferred_visibility_parallel(pool),
                None => self.flush_deferred_visibility(),
            }
            // ★ The flush runs after the seat's last action, outside any
            // `Game::apply`, and it records contacts: a seat that now sees a
            // city-state's unit meets it and takes its first envoy, and with
            // it a suzerain's bonus. Kept city yields, luxury sets and splits
            // would answer from before the meeting. Found by
            // `gene_screen --audit-kept-yields` (fjords, turn 15: a capital's
            // Gold kept at 7.0 while the board gave 9.8). A flush that wrote
            // only sight leaves them standing.
            if self.players.epoch_beyond_sight() != players_before {
                self.board_written();
            }
        }
        result
    }

    #[inline]
    pub(crate) fn unit_has_special_sight(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let unit_vis = UnitVisionTable::get(&self.rules);
        let entry = unit_vis.entry(unit.kind);
        (entry.flags & (UV_SEE_THROUGH_WOODS | UV_FLYING)) != 0
            || unit_vis.promo_see_through_woods(unit)
    }

    #[inline]
    pub(crate) fn flush_deferred_visibility_if_pending(&mut self) {
        if self.visibility_batch.refresh_all || !self.visibility_batch.refresh_teams.is_empty() {
            self.flush_deferred_visibility();
        }
    }

    fn flush_deferred_visibility(&mut self) {
        if self.planning_role == PlanningRole::Seat {
            // A planning seat's deliberation is the only reader its private
            // world will ever have, and it has just finished: the boundary
            // publish is for observers this world cannot acquire.
            self.visibility_batch.refresh_all = false;
            self.visibility_batch.refresh_teams.clear();
            return;
        }
        if self.visibility_batch.refresh_all {
            self.visibility_batch.refresh_all = false;
            self.visibility_batch.refresh_teams.clear();
            self.refresh_all_visibility();
            return;
        }
        let teams = std::mem::take(&mut self.visibility_batch.refresh_teams);
        for pid in teams {
            self.refresh_team_visibility(pid);
        }
    }

    fn flush_deferred_visibility_parallel(&mut self, pool: &WorkPool) {
        if self.planning_role == PlanningRole::Seat {
            self.visibility_batch.refresh_all = false;
            self.visibility_batch.refresh_teams.clear();
            return;
        }
        if pool.threads() == 1 || self.players.len() < PARALLEL_VISIBILITY_MIN_PLAYERS {
            self.flush_deferred_visibility();
            return;
        }
        if self.visibility_batch.refresh_all {
            self.visibility_batch.refresh_all = false;
            self.visibility_batch.refresh_teams.clear();
            self.refresh_all_visibility_parallel(pool);
            return;
        }
        let teams = std::mem::take(&mut self.visibility_batch.refresh_teams);
        for pid in teams {
            self.refresh_team_visibility_parallel(pid, pool);
        }
    }

    pub(super) fn defer_or_refresh_visibility(&mut self, pid: usize, all: bool) {
        if self.visibility_suppressed {
            return;
        }
        if self.visibility_batch.depth > 0 {
            if all {
                self.visibility_batch.refresh_all = true;
                self.visibility_batch.refresh_teams.clear();
            } else if !self.visibility_batch.refresh_all {
                self.visibility_batch.refresh_teams.insert(pid);
            }
        } else if all {
            self.refresh_all_visibility();
        } else {
            self.refresh_team_visibility(pid);
        }
    }

    #[inline(never)]
    fn refresh_visibility_explored_only(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
    ) {
        let map_len = self.map.tiles.len() as u64;
        let exp_sid = self.players[pid].explored.state_id();
        if let Some(under) = self.remembered_under.get(pid) {
            if under.explored_only
                && under.tiles == map_len
                && exp_sid != 0
                && under.explored_state_id == exp_sid
                && visible.is_subset_of_span(&under.covered, span.0, span.1)
            {
                return;
            }
        }
        if self.remembered_under.len() < self.players.len() {
            self.remembered_under
                .resize_with(self.players.len(), || Arc::new(MemoryUnder::default()));
        }
        let mut under = self
            .remembered_under
            .get_mut(pid)
            .map(|slot| std::mem::take(Arc::make_mut(slot)))
            .unwrap_or_default();
        let has_covered = under.explored_only
            && under.tiles == map_len
            && exp_sid != 0
            && under.explored_state_id == exp_sid;
        let mut fresh = FRESH_VIS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        fresh.clear();
        {
            let grid_tiles = self.map.tiles.values().as_slice();
            let tile_len = grid_tiles.len();
            let vis_words = visible.words();
            let cov_words: &[u64] = if has_covered {
                under.covered.words()
            } else {
                &[]
            };
            let start = span.0.min(vis_words.len());
            let end = span.1.min(vis_words.len());
            let both_end = end.min(cov_words.len());
            let mut push_bits = |word_idx: usize, mut bits: u64| {
                let base = word_idx << 6;
                while bits != 0 {
                    let index = base + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    if index < tile_len {
                        fresh.push((index as u32, grid_tiles[index].pos));
                    }
                }
            };
            if start < both_end {
                for (offset, (&w, &c)) in vis_words[start..both_end]
                    .iter()
                    .zip(&cov_words[start..both_end])
                    .enumerate()
                {
                    let bits = w & !c;
                    if bits != 0 {
                        push_bits(start + offset, bits);
                    }
                }
            }
            let tail_start = start.max(both_end);
            for (offset, &w) in vis_words[tail_start..end].iter().enumerate() {
                if w != 0 {
                    push_bits(tail_start + offset, w);
                }
            }
        }
        if !fresh.is_empty() {
            let _ = self.refresh_visibility_snapshot_inner(pid, visible, &fresh, false, None);
        }
        fresh.clear();
        FRESH_VIS_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if fresh.capacity() > slot.capacity() {
                *slot = fresh;
            }
        });
        if has_covered {
            under.covered.union_with_span(visible, span.0, span.1);
        } else {
            under.covered.clone_from(visible);
        }
        under.explored_only = true;
        under.explored_state_id = self.players[pid].explored.state_id();
        under.tiles = map_len;
        under.stamp = 0;
        under.city_world_stamp = 0;
        under.city_owners_mask = 0;
        under.turn_vis_flags = 0;
        if let Some(slot) = self.remembered_under.get_mut(pid) {
            *Arc::make_mut(slot) = under;
        }
    }

    #[cold]
    #[inline(never)]
    fn audit_remembered_cities_early_out(&self, pid: usize, visible: &TileBits) {
        let grid_sight = GridSight::new(&self.map.tiles, visible);
        let remembered_cities = &self.players[pid].remembered_cities;
        let explored = &self.players[pid].explored;
        for city in self.cities.values() {
            let in_sight = grid_sight.sees_tile(city.pos);
            if !in_sight && !explored.contains(&city.pos) {
                continue;
            }
            let prev = remembered_cities.get(&city.id);
            if !in_sight && prev.is_some() {
                continue;
            }
            let prev = prev.expect("CIVVIS_MEMORY_AUDIT: early-out missed remembered city entry");
            assert!(
                self.remembered_city_matches_fields(prev, city, pid, &grid_sight)
                    && prev.seen_turn == self.turn,
                "CIVVIS_MEMORY_AUDIT: early-out missed city {} update for seat {pid} on turn {}",
                city.id,
                self.turn
            );
        }
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn refresh_visibility_snapshot_miss(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
        memory_world: &mut Option<u64>,
        tracks_tile_memory: bool,
        tile_stamp: u64,
        cur_chain: u64,
        same_world_turn: bool,
        fallback_stamp: Option<u64>,
        turn_vis_memo: Option<(u64, u64, u64, u32, u8, bool)>,
    ) {
        // Take the slot out before mutating so `covered` and `sight` reuse
        // their backing `Vec<u64>` allocations instead of cloning and dropping
        // two `TileBits` bitsets on every pass that misses the early return.
        let mut under = self
            .remembered_under
            .get_mut(pid)
            .map(|slot| std::mem::take(Arc::make_mut(slot)))
            .unwrap_or_default();
        let mut has_reconciled = false;
        // Whether every tile `under.covered` keeps was already marked seen this
        // turn. When it was not, the pass marks all of `visible`.
        let mut marked_this_turn = true;
        if !under.explored_only && under.tiles == tile_stamp {
            if !tracks_tile_memory || under.chain == cur_chain {
                has_reconciled = true;
                marked_this_turn = under.turn == self.turn;
            } else if let Some(written) = self.map.tiles.single_writes_since_chain(under.chain) {
                for &(_, _, pos_opt) in written {
                    if let Some(index) = pos_opt.and_then(|pos| self.map.tiles.index_of(pos)) {
                        under.covered.remove(index);
                        under.sight.remove(index);
                    }
                }
                has_reconciled = true;
                marked_this_turn = under.turn == self.turn;
            }
        }
        if tracks_tile_memory && Self::memory_audit_enabled() && has_reconciled {
            let grid = &self.map.tiles;
            for index in visible
                .iter()
                .take_while(|i| *i < grid.len())
                .filter(|index| under.covered.contains(*index))
            {
                let position = grid.values().as_slice()[index].pos;
                assert!(
                    self.remembered_tile_is_current(pid, position),
                    "CIVVIS_MEMORY_AUDIT: seat {pid}'s memory of {position:?} was kept as \
                     current on turn {} but differs from the tile",
                    self.turn
                );
            }
        }
        // TileGrid visits each position once in the same order as a
        // BTreeSet. Keep that order for the snapshot and discovery events,
        // collecting in a single pass into a reused TLS buffer.
        let mut fresh = FRESH_VIS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        fresh.clear();
        let check_skip_cities = same_world_turn;
        let mut saw_city_or_district = false;
        {
            let grid_tiles = self.map.tiles.values().as_slice();
            let tile_len = grid_tiles.len();
            let vis_words = visible.words();
            let cov_words: &[u64] = if has_reconciled {
                under.covered.words()
            } else {
                &[]
            };
            let sight_words: &[u64] = if check_skip_cities {
                under.sight.words()
            } else {
                &[]
            };
            let start = span.0.min(vis_words.len());
            let end = span.1.min(vis_words.len());
            let city_slots = self.city_by_pos.slots().as_slice();
            let cov_end = end.min(cov_words.len());
            let mut process_word = |word_idx: usize, w: u64, cov: u64| {
                let mut bits = w & !cov;
                let base = word_idx << 6;
                while bits != 0 {
                    let index = base + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    if index < tile_len {
                        fresh.push((index as u32, grid_tiles[index].pos));
                    }
                }
                if check_skip_cities && !saw_city_or_district {
                    let mut new_sight = w & !sight_words.get(word_idx).copied().unwrap_or(0);
                    while new_sight != 0 {
                        let index = base + new_sight.trailing_zeros() as usize;
                        new_sight &= new_sight - 1;
                        if pos_map::CityIndex::names_a_city(city_slots.get(index))
                            || (index < tile_len && grid_tiles[index].district.is_some())
                        {
                            saw_city_or_district = true;
                            break;
                        }
                    }
                }
            };
            if start < cov_end {
                for (offset, (&w, &cov)) in vis_words[start..cov_end]
                    .iter()
                    .zip(&cov_words[start..cov_end])
                    .enumerate()
                {
                    if w != 0 {
                        process_word(start + offset, w, cov);
                    }
                }
            }
            let tail_start = start.max(cov_end);
            for (offset, &w) in vis_words[tail_start..end].iter().enumerate() {
                if w != 0 {
                    process_word(tail_start + offset, w, 0);
                }
            }
        }
        let can_skip_cities = check_skip_cities && !saw_city_or_district;
        let cities_gen_before = self.cities.generation();
        let tiles_epoch_before = self.map.tiles.epoch();
        let (mutated, seen_owners_opt, remembered_a_new_city) = self
            .refresh_visibility_snapshot_inner(
                pid,
                visible,
                &fresh,
                tracks_tile_memory && !marked_this_turn,
                can_skip_cities.then_some(&under.sight),
            );
        fresh.clear();
        FRESH_VIS_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if fresh.capacity() > slot.capacity() {
                *slot = fresh;
            }
        });
        if has_reconciled && marked_this_turn {
            under.covered.union_with_span(visible, span.0, span.1);
        } else {
            under.covered.clone_from(visible);
        }
        let preserved_wider_sight = same_world_turn
            && (!tracks_tile_memory || has_reconciled)
            && self.cities.generation() == cities_gen_before
            && self.map.tiles.epoch() == tiles_epoch_before
            // ★ A city remembered for the first time is drawn from this
            // pass's sight alone. A district of it seen on an earlier pass
            // of the turn, before the city was known, is in the wider sight
            // but not in the memory, so keeping the wider sight would let the
            // next pass that sees the district again skip the cities and
            // never record it (CIVVIS_MEMORY_AUDIT: a Gaul's Oppidum at Deity).
            && !remembered_a_new_city
            && !under.sight.is_subset_of(visible);
        if preserved_wider_sight {
            under.sight.union_with_span(visible, span.0, span.1);
        } else {
            under.sight.clone_from(visible);
        }
        if let Some(seen_owners) = seen_owners_opt {
            under.city_owners_mask = if preserved_wider_sight {
                if under.city_owners_mask == u64::MAX || seen_owners == u64::MAX {
                    u64::MAX
                } else {
                    under.city_owners_mask | seen_owners
                }
            } else {
                seen_owners
            };
        }
        if let Some(cw) = self.seat_city_world_stamp(under.city_owners_mask) {
            under.city_world_stamp = self.memory_stamp_with_world(pid, cw);
            under.stamp = 0;
        } else {
            under.city_world_stamp = 0;
            let mw = *memory_world.get_or_insert_with(|| self.memory_world_stamp());
            under.stamp = if mutated {
                self.memory_stamp_with_world(pid, mw)
            } else {
                fallback_stamp.unwrap_or_else(|| self.memory_stamp_with_world(pid, mw))
            };
        }
        under.tiles = if mutated {
            self.tile_memory_stamp(pid)
        } else {
            tile_stamp
        };
        under.explored_only = false;
        under.explored_state_id = 0;
        under.chain = self.map.tiles.write_chain();
        under.turn = self.turn;
        if let Some((unit_epoch, seat_epoch, extra_stamp, map_len, flags, used_incremental)) =
            turn_vis_memo
        {
            if preserved_wider_sight && !used_incremental {
                under.turn_vis_flags = 0;
            } else {
                under.turn_vis_unit_epoch = unit_epoch;
                under.turn_vis_seat_epoch = seat_epoch;
                under.turn_vis_extra_stamp = extra_stamp;
                under.turn_vis_map_len = map_len;
                under.turn_vis_flags = flags;
            }
        } else if pid != self.current {
            under.turn_vis_flags = 0;
        }
        if let Some(slot) = self.remembered_under.get_mut(pid) {
            *Arc::make_mut(slot) = under;
        }
    }

    fn refresh_visibility_snapshot_span(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
        memory_world: &mut Option<u64>,
    ) {
        if self.visibility_suppressed {
            return;
        }
        let keeps_memory = self.track_fog_memory && self.players[pid].is_major();
        if !keeps_memory {
            self.refresh_visibility_explored_only(pid, visible, span);
            return;
        }
        // This active-turn union is deliberately recorded before the
        // last-known snapshot's early-out. A unit can walk back across ground
        // whose tile memory is already current; the browser still needs to
        // know that it was in sight earlier in this player turn.
        let (turn_vis_memo, known_subset_of_under_sight) =
            self.record_turn_visibility(pid, visible, span);
        if self.remembered_under.len() < self.players.len() {
            self.remembered_under
                .resize_with(self.players.len(), || Arc::new(MemoryUnder::default()));
        }
        let tracks_tile_memory = self.planning_role != PlanningRole::Seat;
        let tile_stamp = self.tile_memory_stamp(pid);
        let cur_chain = self.map.tiles.write_chain();
        let mut same_world_turn = false;
        let mut fallback_stamp: Option<u64> = None;
        if let Some(under) = self.remembered_under.get(pid) {
            if !under.explored_only && under.turn == self.turn {
                if under.city_world_stamp != 0 && under.city_owners_mask != u64::MAX {
                    if let Some(cw) = self.seat_city_world_stamp(under.city_owners_mask) {
                        same_world_turn =
                            self.memory_stamp_with_world(pid, cw) == under.city_world_stamp;
                    }
                } else {
                    let mw = *memory_world.get_or_insert_with(|| self.memory_world_stamp());
                    let st = self.memory_stamp_with_world(pid, mw);
                    fallback_stamp = Some(st);
                    same_world_turn = under.stamp == st;
                }
            }
            // ⚠ The last pass's *sight*, not everything it covered: cities are
            // remembered only while in sight, so a hex seen earlier this turn
            // but not at the last pass may hold a city that changed since.
            // Map tile writes outside `visible` (e.g. a distant builder's
            // improvement or border expansion) do not invalidate any tile or
            // city currently in `visible`.
            if same_world_turn
                && (known_subset_of_under_sight
                    || visible.is_subset_of_span(&under.sight, span.0, span.1))
            {
                let no_visible_tile_writes = if !tracks_tile_memory {
                    true
                } else if under.tiles != tile_stamp {
                    false
                } else if under.chain == cur_chain {
                    true
                } else {
                    self.map
                        .tiles
                        .single_writes_since_chain(under.chain)
                        .is_some_and(|written| {
                            written.iter().all(|&(_, _, pos_opt)| {
                                pos_opt
                                    .and_then(|pos| self.map.tiles.index_of(pos))
                                    .is_none_or(|idx| !visible.contains(idx))
                            })
                        })
                };
                if no_visible_tile_writes {
                    if Self::memory_audit_enabled() {
                        self.audit_remembered_cities_early_out(pid, visible);
                    }
                    if let Some((
                        unit_epoch,
                        seat_epoch,
                        extra_stamp,
                        map_len,
                        flags,
                        used_incremental,
                    )) = turn_vis_memo
                    {
                        if (under.sight.is_subset_of(visible) || used_incremental)
                            && (under.turn_vis_flags != flags
                                || under.turn_vis_unit_epoch != unit_epoch
                                || under.turn_vis_seat_epoch != seat_epoch
                                || under.turn_vis_extra_stamp != extra_stamp
                                || under.turn_vis_map_len != map_len)
                        {
                            if let Some(slot) = self.remembered_under.get_mut(pid) {
                                let slot = Arc::make_mut(slot);
                                slot.turn_vis_unit_epoch = unit_epoch;
                                slot.turn_vis_seat_epoch = seat_epoch;
                                slot.turn_vis_extra_stamp = extra_stamp;
                                slot.turn_vis_map_len = map_len;
                                slot.turn_vis_flags = flags;
                            }
                        }
                    }
                    return;
                }
            }
        }
        self.refresh_visibility_snapshot_miss(
            pid,
            visible,
            span,
            memory_world,
            tracks_tile_memory,
            tile_stamp,
            cur_chain,
            same_world_turn,
            fallback_stamp,
            turn_vis_memo,
        );
    }

    /// Opt-in runtime audit verifying that `record_turn_visibility`'s fast-skip
    /// path produces bit-identical `turn_units` and `turn_visible` state.
    #[inline]
    fn turn_vis_audit_enabled() -> bool {
        use std::sync::atomic::{AtomicU8, Ordering};
        static STATE: AtomicU8 = AtomicU8::new(0);
        match STATE.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                #[cold]
                fn init() -> bool {
                    let on = std::env::var("CIVVIS_TURN_VIS_AUDIT")
                        .is_ok_and(|value| value != "0" && !value.is_empty());
                    STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                    on
                }
                init()
            }
        }
    }

    /// Retain every visibility frame acquired by the player who is currently
    /// acting, including rival units that have since fallen back under fog.
    /// Other seats continue to expose only their exact current sight: their
    /// previous player turn has ended, even if the world turn has not.
    ///
    /// Returns `Some((unit_epoch, seat_epoch, extra_stamp, map_len, flags))`
    /// when a full scan ran so `refresh_visibility_snapshot_with_world` can
    /// stamp `MemoryUnder` in place without allocating an extra `TileBits`.
    #[inline(never)]
    fn record_turn_visibility(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
    ) -> (Option<TurnVisStamp>, bool) {
        const TV_VALID: u8 = 1;
        const TV_STEALTH: u8 = 2;
        const TV_HAS_AIR_PATROL: u8 = 4;
        if !self.track_fog_memory
            || pid != self.current
            || pid >= self.players.len()
            || !self.players[pid].is_major()
        {
            return (None, false);
        }
        // On a disposable seat planning view (`PlanningRole::Seat`), no AI
        // pass or game rule ever reads `turn_units` (only spectator
        // observations read it). Keep `turn_visible` exact because opening
        // rules (`scout_first`, `monument_opens_the_city`) do consult it.
        if self.planning_role == PlanningRole::Seat {
            let seat = &self.players[pid];
            let needs_visible_update = seat.turn_visible_bits.len != seat.turn_visible.len()
                || !visible.is_subset_of_span(&seat.turn_visible_bits.bits, span.0, span.1);
            if needs_visible_update {
                let tiles = &self.map.tiles;
                let player = self.players.sight_mut(pid).memory();
                let (union, known) = (player.turn_visible, player.turn_visible_bits);
                if known.len != union.len() {
                    known.bits = TileBits::with_capacity(tiles.len());
                    for index in union
                        .iter()
                        .filter_map(|position| tiles.index_of(*position))
                    {
                        known.bits.insert(index);
                    }
                }
                extend_positions_except_span(
                    union,
                    tiles.values().as_slice(),
                    visible,
                    &known.bits,
                    span.0,
                    span.1,
                );
                known.bits.union_with_span(visible, span.0, span.1);
                known.len = union.len();
            }
            return (None, false);
        }
        let unit_epoch = self.units.foreign_epoch_for(pid);
        let seat_epoch = self.players.seat_epoch(pid).unwrap_or(0);
        let map_len = self.map.tiles.len() as u32;
        let extra_stamp_of = |g: &Self| {
            vision_key(&[
                g.map.tiles.epoch(),
                g.cities.generation(),
                g.players.epoch_beyond_sight(),
                g.host_observed.len() as u64,
                g.units.sight_epoch(),
            ])
        };
        let audit = Self::turn_vis_audit_enabled();
        let can_skip = self.remembered_under.get(pid).is_some_and(|under| {
            (under.turn_vis_flags & TV_VALID) != 0
                && under.turn == self.turn
                && under.turn_vis_unit_epoch == unit_epoch
                && under.turn_vis_seat_epoch == seat_epoch
                && under.turn_vis_map_len == map_len
                && ((under.turn_vis_flags & TV_STEALTH) == 0
                    || under.turn_vis_extra_stamp == extra_stamp_of(self))
                && visible.is_subset_of_span(&under.sight, span.0, span.1)
                && {
                    let seat = &self.players[pid];
                    seat.turn_visible_bits.len == seat.turn_visible.len()
                        && visible.is_subset_of_span(&seat.turn_visible_bits.bits, span.0, span.1)
                }
        });
        if can_skip && !audit {
            return (None, true);
        }
        // Incremental fast path on the same turn when no foreign unit changed
        // and no foreign air patrols exist: even if `visible` does not include
        // all of `prev_under.sight` (e.g. a moving unit's `reveal` ray or a
        // step that drops tiles behind it), `turn_units` retains units that
        // fell into fog and every tile in `visible ∩ prev_under.sight` was
        // already reconciled under the exact same `unit_epoch`. Only check
        // newly visible hexes (`visible \ prev_under.sight`).
        let incremental_res = self.remembered_under.get(pid).and_then(|prev_under| {
            let eligible = (prev_under.turn_vis_flags & TV_VALID) != 0
                && (prev_under.turn_vis_flags & TV_HAS_AIR_PATROL) == 0
                && prev_under.turn == self.turn
                && prev_under.turn_vis_unit_epoch == unit_epoch
                && prev_under.turn_vis_seat_epoch == seat_epoch
                && prev_under.turn_vis_map_len == map_len
                && ((prev_under.turn_vis_flags & TV_STEALTH) == 0
                    || prev_under.turn_vis_extra_stamp == extra_stamp_of(self));
            if !eligible {
                return None;
            }
            let tiles = &self.map.tiles;
            let width = self.map.width;
            let height = self.map.height;
            let slot_slice = tiles.slot_slice();
            let dense_flat = tiles.is_complete_dense()
                && width > 0
                && height > 0
                && slot_slice.len() == (width * height) as usize;
            let vis_words = visible.words();
            let prev_words = prev_under.sight.words();
            let pos_in_diff = |pos: Pos| -> bool {
                let idx = if dense_flat {
                    let col = pos.0 + (pos.1 >> 1);
                    if (col as u32) < (width as u32) && (pos.1 as u32) < (height as u32) {
                        slot_slice[(pos.1 * width + col) as usize] as usize
                    } else {
                        return false;
                    }
                } else {
                    match tiles.index_of(pos) {
                        Some(i) => i,
                        None => return false,
                    }
                };
                let word = idx >> 6;
                let mask = 1u64 << (idx & 63);
                let in_vis = word < vis_words.len() && (vis_words[word] & mask) != 0;
                let in_prev = word < prev_words.len() && (prev_words[word] & mask) != 0;
                in_vis && !in_prev
            };
            let recorded = &self.players[pid].turn_units;
            let ghost_reentered = recorded.values().any(|rec_unit| {
                let rpos = rec_unit.air_patrol_pos.unwrap_or(rec_unit.pos);
                pos_in_diff(rpos)
            });
            if ghost_reentered {
                return None;
            }
            let tile_count = tiles.len();
            let unit_vis = UnitVisionTable::get(&self.rules);
            let mut extra_viewers: Option<BTreeSet<usize>> = None;
            let mut checked_stealth = (prev_under.turn_vis_flags & TV_STEALTH) != 0;
            let mut changed: Vec<Unit> = Vec::new();
            let mut any_diff = false;
            let start = span.0.min(vis_words.len());
            let end = span.1.min(vis_words.len());
            for (offset, &w) in vis_words[start..end].iter().enumerate() {
                let word_idx = start + offset;
                let mut bits = w & !prev_words.get(word_idx).copied().unwrap_or(0);
                if bits == 0 {
                    continue;
                }
                any_diff = true;
                let base = word_idx << 6;
                while bits != 0 {
                    let idx = base + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    if idx >= tile_count {
                        continue;
                    }
                    for &uid in self.occ.get_index(idx) {
                        let Some(unit) = self.units.get(&uid) else {
                            continue;
                        };
                        if unit.owner == pid {
                            continue;
                        }
                        let stealth_check = unit_vis.is_naval_raider(unit.kind)
                            || unit_vis.promo_has_camouflage(unit);
                        if stealth_check {
                            checked_stealth = true;
                        }
                        let detected = !stealth_check
                            || self.unit_detected_by(unit, pid)
                            || extra_viewers
                                .get_or_insert_with(|| self.visibility_viewers(pid))
                                .iter()
                                .any(|&viewer| {
                                    viewer != pid && self.unit_detected_by(unit, viewer)
                                });
                        if !detected {
                            continue;
                        }
                        if recorded.get(&unit.id) != Some(unit) {
                            changed.push(unit.clone());
                        }
                    }
                }
            }
            let seat = &self.players[pid];
            let needs_visible_update = seat.turn_visible_bits.len != seat.turn_visible.len()
                || !visible.is_subset_of_span(&seat.turn_visible_bits.bits, span.0, span.1);
            let extra_stamp = if checked_stealth {
                extra_stamp_of(self)
            } else {
                0
            };
            let flags = TV_VALID | if checked_stealth { TV_STEALTH } else { 0 };
            Some((changed, needs_visible_update, extra_stamp, flags, !any_diff))
        });
        let audit_incremental = if audit {
            incremental_res
        } else {
            if let Some((changed, needs_visible_update, extra_stamp, flags, was_subset)) =
                incremental_res
            {
                if !changed.is_empty() || needs_visible_update {
                    let tiles = &self.map.tiles;
                    let player = self.players.sight_mut(pid).memory();
                    if !changed.is_empty() {
                        player
                            .turn_units
                            .extend(changed.into_iter().map(|unit| (unit.id, unit)));
                    }
                    if needs_visible_update {
                        let (union, known) = (player.turn_visible, player.turn_visible_bits);
                        if known.len != union.len() {
                            known.bits = TileBits::with_capacity(tiles.len());
                            for index in union
                                .iter()
                                .filter_map(|position| tiles.index_of(*position))
                            {
                                known.bits.insert(index);
                            }
                        }
                        extend_positions_except_span(
                            union,
                            tiles.values().as_slice(),
                            visible,
                            &known.bits,
                            span.0,
                            span.1,
                        );
                        known.bits.union_with_span(visible, span.0, span.1);
                        known.len = union.len();
                    }
                }
                return (
                    Some((unit_epoch, seat_epoch, extra_stamp, map_len, flags, true)),
                    was_subset,
                );
            }
            None
        };
        // This runs behind every action the seat takes. A foreign unit that
        // stood in sight at the last action and has not changed is already
        // recorded exactly as a fresh clone would record it, so only the new
        // and the changed are cloned; the rest are only named as in sight.
        // Delay computing shared-vision partners until a foreign unit in sight
        // is not already directly detected by `pid` (e.g. a stealthed raider).
        let mut extra_viewers: Option<BTreeSet<usize>> = None;
        let mut checked_stealth = false;
        let mut has_air_patrol = false;
        let recorded = &self.players[pid].turn_units;
        let track_in_sight = !recorded.is_empty();
        let mut rec_iter = recorded.iter().peekable();
        let mut needs_retain = false;
        let mut in_sight = IN_SIGHT_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        in_sight.clear();
        let mut changed: Vec<Unit> = Vec::new();
        let tiles = &self.map.tiles;
        let width = self.map.width;
        let height = self.map.height;
        let slot_slice = tiles.slot_slice();
        let dense_flat = tiles.is_complete_dense()
            && width > 0
            && height > 0
            && slot_slice.len() == (width * height) as usize;
        let vis_words = visible.words();
        let pos_visible = |pos: Pos| -> bool {
            let idx = if dense_flat {
                let col = pos.0 + (pos.1 >> 1);
                if (col as u32) < (width as u32) && (pos.1 as u32) < (height as u32) {
                    slot_slice[(pos.1 * width + col) as usize] as usize
                } else {
                    return false;
                }
            } else {
                match tiles.index_of(pos) {
                    Some(i) => i,
                    None => return false,
                }
            };
            let word = idx >> 6;
            word < vis_words.len() && (vis_words[word] & (1u64 << (idx & 63))) != 0
        };
        let unit_vis = UnitVisionTable::get(&self.rules);
        for unit in self.units.values() {
            if unit.owner == pid {
                continue;
            }
            if unit.air_patrol_pos.is_some() {
                has_air_patrol = true;
            }
            let position = unit.air_patrol_pos.unwrap_or(unit.pos);
            if !pos_visible(position) {
                continue;
            }
            let stealth_check =
                unit_vis.is_naval_raider(unit.kind) || unit_vis.promo_has_camouflage(unit);
            if stealth_check {
                checked_stealth = true;
            }
            let detected = !stealth_check
                || self.unit_detected_by(unit, pid)
                || extra_viewers
                    .get_or_insert_with(|| self.visibility_viewers(pid))
                    .iter()
                    .any(|&viewer| viewer != pid && self.unit_detected_by(unit, viewer));
            if !detected {
                continue;
            }
            if track_in_sight {
                in_sight.push(unit.id);
                while let Some(&(&rid, rec_unit)) = rec_iter.peek() {
                    if rid >= unit.id {
                        break;
                    }
                    rec_iter.next();
                    if !needs_retain {
                        let rpos = rec_unit.air_patrol_pos.unwrap_or(rec_unit.pos);
                        if pos_visible(rpos) {
                            needs_retain = true;
                        }
                    }
                }
                if let Some(&(&rid, rec_unit)) = rec_iter.peek() {
                    if rid == unit.id {
                        rec_iter.next();
                        if rec_unit != unit {
                            changed.push(unit.clone());
                        }
                        continue;
                    }
                }
            }
            changed.push(unit.clone());
        }
        debug_assert!(in_sight.windows(2).all(|pair| pair[0] < pair[1]));
        if track_in_sight && !needs_retain {
            for (_, rec_unit) in rec_iter {
                let rpos = rec_unit.air_patrol_pos.unwrap_or(rec_unit.pos);
                if pos_visible(rpos) {
                    needs_retain = true;
                    break;
                }
            }
        }
        let seat = &self.players[pid];
        let needs_visible_update = seat.turn_visible_bits.len != seat.turn_visible.len()
            || !visible.is_subset_of_span(&seat.turn_visible_bits.bits, span.0, span.1);
        if can_skip && audit {
            assert!(
                !needs_retain && changed.is_empty() && !needs_visible_update,
                "CIVVIS_TURN_VIS_AUDIT: record_turn_visibility fast-skip missed update for seat {pid} on turn {}",
                self.turn
            );
        }
        if let Some((mut inc_changed, inc_vis_upd, _, _, _)) = audit_incremental {
            inc_changed.sort_by_key_shared(|u| u.id);
            assert!(
                !needs_retain && inc_changed == changed && inc_vis_upd == needs_visible_update,
                "CIVVIS_TURN_VIS_AUDIT: incremental path mismatch for seat {pid} on turn {}: needs_retain={needs_retain} inc_changed={} full_changed={} inc_vis={inc_vis_upd} full_vis={needs_visible_update}",
                self.turn,
                inc_changed.len(),
                changed.len()
            );
        }
        let extra_stamp = if checked_stealth {
            extra_stamp_of(self)
        } else {
            0
        };
        let flags = TV_VALID
            | if checked_stealth { TV_STEALTH } else { 0 }
            | if has_air_patrol { TV_HAS_AIR_PATROL } else { 0 };
        if !needs_retain && changed.is_empty() && !needs_visible_update {
            in_sight.clear();
            IN_SIGHT_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if in_sight.capacity() > slot.capacity() {
                    *slot = in_sight;
                }
            });
            return (
                Some((unit_epoch, seat_epoch, extra_stamp, map_len, flags, false)),
                can_skip,
            );
        }
        let player = self.players.sight_mut(pid).memory();
        if needs_retain {
            player.turn_units.retain(|id, unit| {
                let position = unit.air_patrol_pos.unwrap_or(unit.pos);
                !tiles
                    .index_of(position)
                    .is_some_and(|index| visible.contains(index))
                    || in_sight.binary_search(id).is_ok()
            });
        }
        in_sight.clear();
        IN_SIGHT_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if in_sight.capacity() > slot.capacity() {
                *slot = in_sight;
            }
        });
        if !changed.is_empty() {
            player
                .turn_units
                .extend(changed.into_iter().map(|unit| (unit.id, unit)));
        }
        // Every action reports the seat's whole sight again, and nearly all
        // of it is in the union already: each hex of it used to be looked up
        // in the ordered set once an action. The bits answer that instead, so
        // only the hexes the union lacks are added.
        if needs_visible_update {
            let (union, known) = (player.turn_visible, player.turn_visible_bits);
            if known.len != union.len() {
                known.bits = TileBits::with_capacity(tiles.len());
                for index in union
                    .iter()
                    .filter_map(|position| tiles.index_of(*position))
                {
                    known.bits.insert(index);
                }
            }
            extend_positions_except_span(
                union,
                tiles.values().as_slice(),
                visible,
                &known.bits,
                span.0,
                span.1,
            );
            known.bits.union_with_span(visible, span.0, span.1);
            known.len = union.len();
        }
        (
            Some((unit_epoch, seat_epoch, extra_stamp, map_len, flags, false)),
            can_skip,
        )
    }

    /// Meet everyone standing in `pid`'s sight.
    ///
    /// A unit, a city or a tile of its land makes an empire meetable. In 222
    /// live games to turn 60 our own move brought an unmet empire's land into
    /// sight 96 times with no unit of theirs in sight, and every one of them
    /// was met by the next frame the log holds. (Land that grows into sight
    /// already held waits for the next look there: 7 of 8. Here it counts at
    /// once.) The unmet list is built first and the whole
    /// pass is skipped once it is empty, so a table that has already been
    /// introduced pays one loop over the seats and nothing else — the common
    /// case, since this runs behind every action a player takes.
    fn record_contacts_in_sight_bounded(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
        frame_stamp: Option<u64>,
        roster: ContactRosterSource<'_>,
        reveal_disk: Option<(Pos, i32)>,
    ) {
        if self.visibility_suppressed
            || self
                .players
                .get(pid)
                .is_none_or(|seat| seat.is_barbarian || seat.is_free_city)
        {
            return;
        }
        let seats = self.players.len();
        let arena = self.is_arena();
        if seats <= 64 {
            let mut all_in_range = true;
            let mut unmet_mask: u64 = 0;
            for other in self.players.iter() {
                if other.id >= seats {
                    all_in_range = false;
                    break;
                }
                if other.id != pid
                    && !other.is_barbarian
                    && !other.is_free_city
                    && (other.alive || arena)
                {
                    unmet_mask |= 1u64 << other.id;
                }
            }
            if all_in_range {
                for &known in &self.players[pid].met {
                    if known < seats {
                        unmet_mask &= !(1u64 << known);
                    }
                }
                if unmet_mask == 0 {
                    return;
                }
                let tiles = &self.map.tiles;
                let initial_unmet = unmet_mask;
                // Fold only unmet seats' unit sight epochs so moves by
                // barbarians or already-met civilizations never invalidate
                // this seat's contact memo.
                let mut unmet_units_epoch = 0xcbf2_9ce4_8422_2325u64;
                {
                    let mut rem = initial_unmet;
                    while rem != 0 {
                        let other = rem.trailing_zeros() as usize;
                        rem &= rem - 1;
                        unmet_units_epoch = unmet_units_epoch.wrapping_mul(0x1000_0000_01b3)
                            ^ self.units.owner_sight_epoch(other);
                    }
                }
                // Land contact checks read only which tiles each unmet seat's
                // cities own, so key off that rather than `generation` to
                // survive routine city ticks.
                let land_gen = self.cities.with_vision_stamps(|stamps| {
                    let mut key = 0xcbf2_9ce4_8422_2325u64;
                    let mut rem = initial_unmet;
                    while rem != 0 {
                        let other = rem.trailing_zeros() as usize;
                        rem &= rem - 1;
                        key = key.wrapping_mul(0x1000_0000_01b3) ^ stamps.owned(other);
                    }
                    key
                });
                let map_len = tiles.len();
                let slot_ptr = Arc::as_ptr(tiles.slot_arc()) as usize;
                let memo_valid = {
                    let contacts = self.vision_frames.contacts.borrow();
                    if let Some(Some(memo)) = contacts.get(pid) {
                        if memo.unmet_mask == initial_unmet
                            && memo.unmet_units_epoch == unmet_units_epoch
                            && memo.land_gen == land_gen
                            && memo.map_len == map_len
                            && memo.slot_ptr == slot_ptr
                        {
                            if frame_stamp.is_some() && memo.full_frame_stamp == frame_stamp {
                                return;
                            }
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if memo_valid
                    && self.record_contacts_delta_scan(
                        pid,
                        seats,
                        initial_unmet,
                        map_len,
                        visible,
                        span,
                        frame_stamp,
                    )
                {
                    return;
                }
                self.record_contacts_full_scan(
                    pid,
                    seats,
                    initial_unmet,
                    unmet_units_epoch,
                    land_gen,
                    map_len,
                    slot_ptr,
                    visible,
                    span,
                    frame_stamp,
                    roster,
                    reveal_disk,
                );
                return;
            }
        }
        self.record_contacts_large_game(pid, seats, arena, visible, roster);
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn record_contacts_delta_scan(
        &mut self,
        pid: usize,
        seats: usize,
        initial_unmet: u64,
        map_len: usize,
        visible: &TileBits,
        span: (usize, usize),
        frame_stamp: Option<u64>,
    ) -> bool {
        let mut unmet_mask = initial_unmet;
        let mut found_mask: u64 = 0;
        let mut delta_indices = [0u32; 65];
        let delta_len;
        {
            let contacts = self.vision_frames.contacts.borrow();
            let Some(Some(memo)) = contacts.get(pid) else {
                return false;
            };
            let vis_words = visible.words();
            let chk_words = memo.checked_sight.words();
            let start = span.0.min(vis_words.len());
            let end = span.1.min(vis_words.len());
            let mut n = 0usize;
            'diff_words: for (offset, &w) in vis_words[start..end].iter().enumerate() {
                let word_idx = start + offset;
                if w == 0 {
                    continue;
                }
                let mut bits = w & !chk_words.get(word_idx).copied().unwrap_or(0);
                if bits == 0 {
                    continue;
                }
                let base = word_idx << 6;
                while bits != 0 {
                    let idx = base + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    if idx < map_len {
                        if n < delta_indices.len() {
                            delta_indices[n] = idx as u32;
                        }
                        n += 1;
                        if n == delta_indices.len() {
                            break 'diff_words;
                        }
                    }
                }
            }
            if n == 0 {
                drop(contacts);
                if frame_stamp.is_some() {
                    if let Some(Some(memo)) = self.vision_frames.contacts.borrow_mut().get_mut(pid)
                    {
                        memo.full_frame_stamp = frame_stamp;
                    }
                }
                return true;
            }
            if n > 64 {
                return false;
            }
            delta_len = n;
            for &(owner, tile_idx) in &memo.unmet_land {
                let bit = 1u64 << owner;
                if (unmet_mask & bit) != 0 && visible.contains(tile_idx as usize) {
                    found_mask |= bit;
                    unmet_mask &= !bit;
                    if unmet_mask == 0 {
                        break;
                    }
                }
            }
        }
        if unmet_mask != 0 {
            'delta: for &idx in &delta_indices[..delta_len] {
                let occupants = self.occ.get_index(idx as usize);
                if !occupants.is_empty() {
                    for uid in occupants {
                        if let Some(unit) = self.units.get(uid) {
                            let owner = unit.owner;
                            if owner < seats {
                                let bit = 1u64 << owner;
                                if (unmet_mask & bit) != 0 {
                                    found_mask |= bit;
                                    unmet_mask &= !bit;
                                    if unmet_mask == 0 {
                                        break 'delta;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        {
            let mut contacts = self.vision_frames.contacts.borrow_mut();
            if let Some(slot) = contacts.get_mut(pid) {
                if found_mask != 0 {
                    *slot = None;
                } else if let Some(memo) = slot.as_mut() {
                    for &idx in &delta_indices[..delta_len] {
                        memo.checked_sight.insert(idx as usize);
                    }
                    if frame_stamp.is_some() {
                        memo.full_frame_stamp = frame_stamp;
                    }
                }
            }
        }
        while found_mask != 0 {
            let other = found_mask.trailing_zeros() as usize;
            found_mask &= found_mask - 1;
            self.record_contact_in_sight(pid, other);
        }
        true
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn record_contacts_full_scan(
        &mut self,
        pid: usize,
        seats: usize,
        initial_unmet: u64,
        unmet_units_epoch: u64,
        land_gen: u64,
        map_len: usize,
        slot_ptr: usize,
        visible: &TileBits,
        span: (usize, usize),
        frame_stamp: Option<u64>,
        mut roster: ContactRosterSource<'_>,
        reveal_disk: Option<(Pos, i32)>,
    ) {
        let mut unmet_mask = initial_unmet;
        let mut found_mask: u64 = 0;
        let tiles = &self.map.tiles;
        let roster_ref: Option<&ContactRoster> = match &mut roster {
            ContactRosterSource::None => None,
            ContactRosterSource::Shared(r) => Some(*r),
            ContactRosterSource::Lazy(slot, targets) => {
                let targets = *targets;
                Some(slot.get_or_insert_with(|| self.contact_roster(targets)))
            }
        };
        match roster_ref {
            Some(roster) => {
                let vis_words = visible.words();
                let tile_visible = |tile: u32| -> bool {
                    let idx = tile as usize;
                    let word = idx >> 6;
                    word < vis_words.len() && (vis_words[word] & (1u64 << (idx & 63))) != 0
                };
                let mut rem = unmet_mask;
                while rem != 0 {
                    let other = rem.trailing_zeros() as usize;
                    rem &= rem - 1;
                    if roster.land_of(other).iter().copied().any(tile_visible)
                        || roster.units_of(other).iter().copied().any(tile_visible)
                    {
                        found_mask |= 1u64 << other;
                    }
                }
                let mut contacts = self.vision_frames.contacts.borrow_mut();
                if found_mask != 0 {
                    if let Some(slot) = contacts.get_mut(pid) {
                        *slot = None;
                    }
                } else {
                    if contacts.len() <= pid {
                        contacts.resize_with(pid + 1, || None);
                    }
                    let memo = contacts[pid].get_or_insert_with(ContactsMemo::default);
                    let same_world = memo.unmet_mask == initial_unmet
                        && memo.unmet_units_epoch == unmet_units_epoch
                        && memo.land_gen == land_gen
                        && memo.map_len == map_len
                        && memo.slot_ptr == slot_ptr;
                    if same_world {
                        memo.checked_sight.union_with_span(visible, span.0, span.1);
                        if frame_stamp.is_some() {
                            memo.full_frame_stamp = frame_stamp;
                        }
                    } else {
                        memo.unmet_mask = initial_unmet;
                        memo.unmet_units_epoch = unmet_units_epoch;
                        memo.land_gen = land_gen;
                        memo.map_len = map_len;
                        memo.slot_ptr = slot_ptr;
                        memo.full_frame_stamp = frame_stamp;
                        memo.checked_sight.clone_from(visible);
                        memo.unmet_land.clear();
                        let mut rem_land = initial_unmet;
                        while rem_land != 0 {
                            let other = rem_land.trailing_zeros() as usize;
                            rem_land &= rem_land - 1;
                            for &tile in roster.land_of(other) {
                                memo.unmet_land.push((other as u8, tile));
                            }
                        }
                    }
                }
            }
            None => {
                let used_disk = if let Some((center, radius)) = reveal_disk {
                    let width = self.map.width;
                    let height = self.map.height;
                    let slots = tiles.slot_slice();
                    let in_disk_range = (0..=4).contains(&radius);
                    let disk_tiles = if in_disk_range {
                        1 + 3 * radius * (radius + 1)
                    } else {
                        i32::MAX
                    };
                    let dense_disk = in_disk_range
                        && (unmet_mask.count_ones() as i32) * 20 > disk_tiles
                        && self.map.topology.wraps_east_west()
                        && self.map.sphere().is_none()
                        && tiles.is_complete_dense()
                        && height > 0
                        && width > radius * 2
                        && (0..width).contains(&(center.0 + (center.1 >> 1)))
                        && slots.len() == (width * height) as usize;
                    if dense_disk {
                        let tile_slice = tiles.values().as_slice();
                        let owners_mask = self.cities.owners_mask();
                        let unmet_has_cities =
                            (owners_mask & (1u64 << 63)) != 0 || (unmet_mask & owners_mask) != 0;
                        let dr_min = (-radius).max(-center.1);
                        let dr_max = radius.min(height - 1 - center.1);
                        'disk: for dr in dr_min..=dr_max {
                            let r = center.1 + dr;
                            let row_base = (r * width) as usize;
                            let col_base = center.0 + (r >> 1);
                            let dq_min = (-radius).max(-radius - dr);
                            let dq_max = radius.min(radius - dr);
                            for dq in dq_min..=dq_max {
                                let mut col = col_base + dq;
                                if col < 0 {
                                    col += width;
                                } else if col >= width {
                                    col -= width;
                                }
                                let idx = slots[row_base + col as usize] as usize;
                                if !visible.contains(idx) {
                                    continue;
                                }
                                if unmet_has_cities {
                                    if let Some(cid) = tile_slice[idx].owner_city {
                                        if let Some(city) = self.cities.get(&cid) {
                                            let owner = city.owner;
                                            if owner < seats {
                                                let bit = 1u64 << owner;
                                                if (unmet_mask & bit) != 0 {
                                                    found_mask |= bit;
                                                    unmet_mask &= !bit;
                                                    if unmet_mask == 0 {
                                                        break 'disk;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                let occupants = self.occ.get_index(idx);
                                if !occupants.is_empty() {
                                    for uid in occupants {
                                        if let Some(unit) = self.units.get(uid) {
                                            let owner = unit.owner;
                                            if owner < seats {
                                                let bit = 1u64 << owner;
                                                if (unmet_mask & bit) != 0 {
                                                    found_mask |= bit;
                                                    unmet_mask &= !bit;
                                                    if unmet_mask == 0 {
                                                        break 'disk;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !used_disk {
                    let width = self.map.width;
                    let height = self.map.height;
                    let slot_slice = tiles.slot_slice();
                    let dense_flat = self.map.sphere().is_none()
                        && matches!(
                            self.map.topology,
                            crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                        )
                        && tiles.is_complete_dense()
                        && width > 0
                        && height > 0
                        && slot_slice.len() == (width * height) as usize;
                    let wraps = self.map.topology == crate::world::Topology::Cylinder;
                    let pos_index = |pos: Pos| -> Option<usize> {
                        if dense_flat {
                            if (pos.1 as u32) < (height as u32) {
                                let mut col = pos.0 + (pos.1 >> 1);
                                if (col as u32) < (width as u32) {
                                    return Some(
                                        slot_slice[(pos.1 * width + col) as usize] as usize,
                                    );
                                }
                                if wraps {
                                    col = col.rem_euclid(width);
                                    return Some(
                                        slot_slice[(pos.1 * width + col) as usize] as usize,
                                    );
                                }
                            }
                            None
                        } else {
                            tiles.index_of(pos)
                        }
                    };
                    let vis_words = visible.words();
                    let pos_visible = |pos: Pos| -> bool {
                        let Some(idx) = pos_index(pos) else {
                            return false;
                        };
                        let word = idx >> 6;
                        word < vis_words.len() && (vis_words[word] & (1u64 << (idx & 63))) != 0
                    };
                    let owners_mask = self.cities.owners_mask();
                    let unmet_city_owners = if (owners_mask & (1u64 << 63)) != 0 {
                        unmet_mask
                    } else {
                        unmet_mask & owners_mask
                    };
                    let mut remaining = unmet_city_owners;
                    while remaining != 0 {
                        let other = remaining.trailing_zeros() as usize;
                        remaining &= remaining - 1;
                        let seen_land = self.cities.with_ids_for_owner(other, |cids| {
                            cids.iter().any(|cid| {
                                let land = &self.cities[cid].owned_tiles;
                                land.iter().any(|pos| pos_visible(*pos))
                            })
                        });
                        if seen_land {
                            let bit = 1u64 << other;
                            found_mask |= bit;
                            unmet_mask &= !bit;
                        }
                    }
                    if unmet_mask != 0 {
                        let mut remaining = unmet_mask;
                        while remaining != 0 {
                            let other = remaining.trailing_zeros() as usize;
                            remaining &= remaining - 1;
                            let seen_unit = self.units.with_owner_ids(other, |uids| {
                                uids.iter().any(|uid| {
                                    self.units
                                        .get(uid)
                                        .is_some_and(|unit| pos_visible(unit.pos))
                                })
                            });
                            if seen_unit {
                                found_mask |= 1u64 << other;
                            }
                        }
                    }
                    let mut contacts = self.vision_frames.contacts.borrow_mut();
                    if found_mask != 0 {
                        if let Some(slot) = contacts.get_mut(pid) {
                            *slot = None;
                        }
                    } else {
                        if contacts.len() <= pid {
                            contacts.resize_with(pid + 1, || None);
                        }
                        let memo = contacts[pid].get_or_insert_with(ContactsMemo::default);
                        let same_world = memo.unmet_mask == initial_unmet
                            && memo.unmet_units_epoch == unmet_units_epoch
                            && memo.land_gen == land_gen
                            && memo.map_len == map_len
                            && memo.slot_ptr == slot_ptr;
                        if same_world {
                            memo.checked_sight.union_with_span(visible, span.0, span.1);
                            if frame_stamp.is_some() {
                                memo.full_frame_stamp = frame_stamp;
                            }
                        } else {
                            memo.unmet_mask = initial_unmet;
                            memo.unmet_units_epoch = unmet_units_epoch;
                            memo.land_gen = land_gen;
                            memo.map_len = map_len;
                            memo.slot_ptr = slot_ptr;
                            memo.full_frame_stamp = frame_stamp;
                            memo.checked_sight.clone_from(visible);
                            memo.unmet_land.clear();
                            let mut rem_land = unmet_city_owners;
                            while rem_land != 0 {
                                let other = rem_land.trailing_zeros() as usize;
                                rem_land &= rem_land - 1;
                                self.cities.with_ids_for_owner(other, |cids| {
                                    for pos in cids.iter().flat_map(|c| &self.cities[c].owned_tiles)
                                    {
                                        if let Some(idx) = pos_index(*pos) {
                                            memo.unmet_land.push((other as u8, idx as u32));
                                        }
                                    }
                                });
                            }
                        }
                    }
                } else if found_mask != 0 {
                    let mut contacts = self.vision_frames.contacts.borrow_mut();
                    if let Some(slot) = contacts.get_mut(pid) {
                        *slot = None;
                    }
                }
            }
        }
        while found_mask != 0 {
            let other = found_mask.trailing_zeros() as usize;
            found_mask &= found_mask - 1;
            self.record_contact_in_sight(pid, other);
        }
    }

    #[cold]
    #[inline(never)]
    fn record_contacts_large_game(
        &mut self,
        pid: usize,
        seats: usize,
        arena: bool,
        visible: &TileBits,
        mut roster: ContactRosterSource<'_>,
    ) {
        let mut unmet = vec![false; seats];
        for other in self.players.iter() {
            unmet[other.id] = other.id != pid
                && !other.is_barbarian
                && !other.is_free_city
                && (other.alive || arena);
        }
        for known in &self.players[pid].met {
            if let Some(entry) = unmet.get_mut(*known) {
                *entry = false;
            }
        }
        let unmet_count = unmet.iter().filter(|wanted| **wanted).count();
        if unmet_count == 0 {
            return;
        }
        let mut found = vec![false; seats];
        let mut found_count = 0;
        let roster_ref: Option<&ContactRoster> = match &mut roster {
            ContactRosterSource::None => None,
            ContactRosterSource::Shared(r) => Some(*r),
            ContactRosterSource::Lazy(slot, targets) => {
                let targets = *targets;
                Some(slot.get_or_insert_with(|| self.contact_roster(targets)))
            }
        };
        match roster_ref {
            Some(roster) => {
                let vis_words = visible.words();
                let tile_visible = |tile: u32| -> bool {
                    let idx = tile as usize;
                    let word = idx >> 6;
                    word < vis_words.len() && (vis_words[word] & (1u64 << (idx & 63))) != 0
                };
                for (owner, &is_unmet) in unmet.iter().enumerate() {
                    if !is_unmet {
                        continue;
                    }
                    if roster.land_of(owner).iter().copied().any(tile_visible)
                        || roster.units_of(owner).iter().copied().any(tile_visible)
                    {
                        found[owner] = true;
                    }
                }
            }
            None => {
                let tiles = &self.map.tiles;
                for city in self.cities.values() {
                    if found_count == unmet_count {
                        break;
                    }
                    let owner = city.owner;
                    if unmet.get(owner).copied().unwrap_or(false)
                        && !found[owner]
                        && city.owned_tiles.iter().any(|pos| {
                            tiles
                                .index_of(*pos)
                                .is_some_and(|tile| visible.contains(tile))
                        })
                    {
                        found[owner] = true;
                        found_count += 1;
                    }
                }
                if found_count < unmet_count {
                    for unit in self.units.values() {
                        if found_count == unmet_count {
                            break;
                        }
                        let owner = unit.owner;
                        if unmet.get(owner).copied().unwrap_or(false)
                            && !found[owner]
                            && tiles
                                .index_of(unit.pos)
                                .is_some_and(|tile| visible.contains(tile))
                        {
                            found[owner] = true;
                            found_count += 1;
                        }
                    }
                }
            }
        }
        for other in (0..seats).filter(|other| found[*other]) {
            self.record_contact_in_sight(pid, other);
        }
    }

    /// Bitmask of seats that at least one seat has not yet met (`Some(0)` when
    /// every meetable pair has already met; `None` when seats exceed 64 or seat
    /// ids are not compact).
    fn unmet_contact_targets(&self) -> Option<u64> {
        let seats = self.players.len();
        if seats > 64 || !self.players.iter().all(|other| other.id < seats) {
            return None;
        }
        let arena = self.is_arena();
        let mut meetable: u64 = 0;
        for other in self.players.iter() {
            if !other.is_barbarian && !other.is_free_city && (other.alive || arena) {
                meetable |= 1u64 << other.id;
            }
        }
        let mut any_living_unmet = false;
        let mut targets: u64 = 0;
        for seat in self.players.iter() {
            if seat.is_barbarian || seat.is_free_city {
                continue;
            }
            let bit = 1u64 << seat.id;
            let mut remaining = meetable & !bit;
            for &known in &seat.met {
                if known < seats {
                    remaining &= !(1u64 << known);
                }
            }
            if remaining != 0 {
                targets |= remaining;
                if (meetable & bit) != 0 {
                    any_living_unmet = true;
                }
            }
        }
        if !any_living_unmet {
            Some(0)
        } else {
            Some(targets)
        }
    }

    /// Where every unmet meetable unit stands and land lies, grouped by owner so
    /// each seat checks only the owners it has not met yet.
    fn contact_roster(&self, targets_mask: Option<u64>) -> ContactRoster {
        let tiles = &self.map.tiles;
        let width = self.map.width;
        let height = self.map.height;
        let slot_slice = tiles.slot_slice();
        let dense_flat = tiles.is_complete_dense()
            && width > 0
            && height > 0
            && slot_slice.len() == (width * height) as usize;
        let index_fast = |pos: Pos| -> Option<usize> {
            if dense_flat {
                let col = pos.0 + (pos.1 >> 1);
                if (col as u32) < (width as u32) && (pos.1 as u32) < (height as u32) {
                    Some(slot_slice[(pos.1 * width + col) as usize] as usize)
                } else {
                    None
                }
            } else {
                tiles.index_of(pos)
            }
        };
        let seats = self.players.len();
        let owners_mask = self.cities.owners_mask();
        let has_high_city_owner = (owners_mask & (1u64 << 63)) != 0;
        let range_len = if targets_mask.is_some() {
            seats
        } else {
            self.players
                .iter()
                .map(|p| p.id + 1)
                .max()
                .unwrap_or(0)
                .max(seats)
        };
        let mut land_tiles = Vec::new();
        let mut unit_tiles = Vec::new();
        let mut land_ranges = vec![(0u32, 0u32); range_len];
        let mut unit_ranges = vec![(0u32, 0u32); range_len];
        let mut populate_owner = |owner: usize| {
            if has_high_city_owner || (owner < 63 && (owners_mask & (1u64 << owner)) != 0) {
                let c0 = land_tiles.len() as u32;
                self.cities.with_ids_for_owner(owner, |cids| {
                    for pos in cids.iter().flat_map(|cid| &self.cities[cid].owned_tiles) {
                        if let Some(tile) = index_fast(*pos) {
                            land_tiles.push(tile as u32);
                        }
                    }
                });
                land_ranges[owner] = (c0, land_tiles.len() as u32);
            }
            let u0 = unit_tiles.len() as u32;
            self.units.with_owner_ids(owner, |uids| {
                for uid in uids {
                    if let Some(unit) = self.units.get(uid) {
                        if let Some(tile) = index_fast(unit.pos) {
                            unit_tiles.push(tile as u32);
                        }
                    }
                }
            });
            unit_ranges[owner] = (u0, unit_tiles.len() as u32);
        };
        if let Some(mut mask) = targets_mask {
            while mask != 0 {
                let owner = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                populate_owner(owner);
            }
        } else {
            for seat in self.players.iter() {
                if !seat.is_barbarian && !seat.is_free_city {
                    populate_owner(seat.id);
                }
            }
        }
        ContactRoster {
            land_tiles,
            land_ranges,
            unit_tiles,
            unit_ranges,
        }
    }

    /// `visible` is everything the seat can see; `fresh` is the part of it
    /// that still has to be reconciled with the world. They differ only when
    /// the caller has proved the rest was reconciled under the same stamp.
    fn refresh_visibility_snapshot_inner(
        &mut self,
        pid: usize,
        visible: &TileBits,
        fresh: &[(u32, Pos)],
        mark_all_seen: bool,
        skip_cities_prev_sight: Option<&TileBits>,
    ) -> (bool, Option<u64>, bool) {
        // The tiles of `fresh` the seat has not explored, in `fresh`'s own
        // (position) order: what `BTreeSet::difference` yields, asked of the
        // explored set's hashed index. ★ The ordered difference merges the two
        // trees once `fresh` is more than a sixteenth of what the seat has
        // explored, as a seat's whole sight is on the first refresh of every
        // turn, so it walked everything the seat had ever seen, every time.
        let mut newly_explored = if fresh.is_empty() {
            Vec::new()
        } else {
            let mut buf =
                NEWLY_EXPLORED_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            buf.clear();
            let explored = &self.players[pid].explored;
            for &(index, position) in fresh {
                if !explored.contains(&position) {
                    buf.push((index, position));
                }
            }
            buf
        };
        // The fogged-tile and remembered-city memory is only for
        // observations, so a search that never observes leaves it be. What
        // remains — explored ground and, below, Natural-Wonder discovery —
        // does change the game and is kept either way.
        // A city-state's or barbarian's remembered map is never read: no rule
        // and no agent consults it, allies pool sight only among major
        // civilizations, and the browser refuses to view a minor seat at all.
        // Most seats in a game are minor, so keeping their memory was most of
        // the memory kept.
        let observed_seat = self.players[pid].is_major();
        let tracks_tile_memory = self.planning_role != PlanningRole::Seat;
        let mut mutated = false;
        let mut seen_city_owners: Option<u64> = None;
        let mut remembered_a_new_city = false;
        if self.track_fog_memory && observed_seat {
            let turn = self.turn;
            let mut tiles: Vec<(Pos, RememberedTile)> = Vec::new();
            let mut needs_mark_seen = tracks_tile_memory && mark_all_seen;
            if tracks_tile_memory && !fresh.is_empty() {
                let remembered_tiles = &self.players[pid].remembered_tiles;
                let grid_tiles = self.map.tiles.values().as_slice();
                let mut last_cid = u32::MAX;
                let mut last_owner: Option<usize> = None;
                let mut newly_cursor = 0usize;
                let newly_slice = newly_explored.as_slice();
                let mem_len = remembered_tiles.len();
                let use_merge = mem_len > 0 && fresh.len().saturating_mul(6) >= mem_len;
                let mut mem_iter = use_merge.then(|| remembered_tiles.iter().peekable());
                for &(index, position) in fresh {
                    let tile = &grid_tiles[index as usize];
                    let owner = match tile.owner_city {
                        None => None,
                        Some(cid) => {
                            if cid != last_cid {
                                last_cid = cid;
                                last_owner = self.cities.owner_of(cid);
                            }
                            last_owner
                        }
                    };
                    let remembered = if mem_len == 0 {
                        None
                    } else if let Some(iter) = mem_iter.as_mut() {
                        while let Some(&(&mp, _)) = iter.peek() {
                            if mp < position {
                                iter.next();
                            } else {
                                break;
                            }
                        }
                        iter.peek()
                            .and_then(|&(&mp, r)| (mp == position).then_some(r))
                    } else if newly_cursor < newly_slice.len()
                        && newly_slice[newly_cursor].1 == position
                    {
                        newly_cursor += 1;
                        // In live games a newly explored tile is not in `remembered_tiles`,
                        // so the O(1) stamp check avoids a BTreeMap lookup while remaining
                        // exact if a test cleared `explored` without clearing `remembered_tiles`.
                        if remembered_tiles.contains_key(&position) {
                            remembered_tiles.get(&position)
                        } else {
                            None
                        }
                    } else {
                        remembered_tiles.get(&position)
                    };
                    debug_assert_eq!(
                        remembered.is_some(),
                        remembered_tiles.get(&position).is_some()
                    );
                    let is_current = remembered.is_some_and(|remembered| {
                        remembered.owner == owner && remembered.tile.same_contents(tile)
                    });
                    if is_current {
                        if !needs_mark_seen && remembered_tiles.seen_turn(&position) != turn {
                            needs_mark_seen = true;
                        }
                    } else {
                        tiles.push((
                            position,
                            RememberedTile {
                                tile: *tile,
                                owner,
                                seen_turn: turn,
                            },
                        ));
                    }
                }
            }
            // A city founded on ground the seat has already explored is a map
            // change Civilization VI reports through fog. Give it an initial
            // memory even though no unit currently has sight of it. Existing
            // memories remain strictly last-seen: only current sight may
            // refresh their population, defenses, or other live details.
            // Read the sight bits through the grid: the answers the tile set
            // `tiles_of(visible)` would give, without building that set on
            // every refresh.
            let visible = &GridSight::new(&self.map.tiles, visible);
            let width = self.map.width;
            let height = self.map.height;
            let slots = self.map.tiles.slot_slice();
            let dense_flat = self.map.sphere().is_none()
                && matches!(
                    self.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                )
                && self.map.tiles.is_complete_dense()
                && width > 0
                && height > 0
                && slots.len() == (width * height) as usize;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let pos_to_idx = |pos: Pos| -> Option<usize> {
                if dense_flat {
                    if (pos.1 as u32) < (height as u32) {
                        let mut col = pos.0 + (pos.1 >> 1);
                        if (col as u32) < (width as u32) {
                            return Some(slots[(pos.1 * width + col) as usize] as usize);
                        }
                        if wraps {
                            col = col.rem_euclid(width);
                            return Some(slots[(pos.1 * width + col) as usize] as usize);
                        }
                    }
                    None
                } else {
                    self.map.tiles.index_of(pos)
                }
            };
            let vis_words = visible.bits.words();
            let sees_pos = |pos: Pos| -> bool {
                pos_to_idx(pos).is_some_and(|idx| {
                    let w = idx >> 6;
                    w < vis_words.len() && (vis_words[w] & (1u64 << (idx & 63))) != 0
                })
            };
            let explored = &self.players[pid].explored;
            let remembered_cities = &self.players[pid].remembered_cities;
            let mut cities: Vec<RememberedCity> = Vec::new();
            let mut city_seen_turns: Vec<u32> = Vec::new();
            let skip_cities = skip_cities_prev_sight.is_some_and(|prev_sight| {
                let prev_words = prev_sight.words();
                remembered_cities.iter().all(|(cid, memory)| {
                    self.cities.contains_key(cid)
                        && memory.defending_districts.iter().all(|d| {
                            pos_to_idx(d.pos).is_none_or(|idx| {
                                let w = idx >> 6;
                                let bit = 1u64 << (idx & 63);
                                (w >= vis_words.len() || (vis_words[w] & bit) == 0)
                                    || (w < prev_words.len() && (prev_words[w] & bit) != 0)
                            })
                        })
                })
            });
            let audit = Self::memory_audit_enabled();
            let has_removed_city = if skip_cities && !audit {
                false
            } else {
                let track_owners =
                    self.players.len() <= 64 && self.observed_city_max_wall_hp.is_empty();
                let mut owners_mask = if track_owners { 0u64 } else { u64::MAX };
                for city in self.cities.values() {
                    let in_sight = sees_pos(city.pos);
                    if in_sight && track_owners && city.owner < 64 {
                        owners_mask |= 1u64 << city.owner;
                    }
                    if !in_sight && !explored.contains(&city.pos) {
                        continue;
                    }
                    let previous = remembered_cities.get(&city.id);
                    if !in_sight && previous.is_some() {
                        continue;
                    }
                    if let Some(prev) = previous {
                        if self.remembered_city_matches_fields(prev, city, pid, visible) {
                            if prev.seen_turn != turn {
                                city_seen_turns.push(city.id);
                            }
                            continue;
                        }
                    }
                    let memory = self.remember_city_for_viewer(city, pid, visible);
                    if previous.is_none_or(|prev| prev != &memory) {
                        remembered_a_new_city |= previous.is_none();
                        cities.push(memory);
                    }
                }
                let mut removed = false;
                for (cid, previous) in remembered_cities.iter() {
                    if sees_pos(previous.pos) {
                        if track_owners && previous.owner < 64 {
                            owners_mask |= 1u64 << previous.owner;
                        }
                        if !removed && !self.cities.contains_key(cid) {
                            removed = true;
                        }
                        continue;
                    }
                    let Some(city) = self
                        .cities
                        .get(&previous.id)
                        .filter(|city| city.owner == previous.owner)
                    else {
                        continue;
                    };
                    if previous.defending_districts.is_empty()
                        && city.defending_districts.is_empty()
                    {
                        continue;
                    }
                    if !previous.defending_districts.iter().any(|d| sees_pos(d.pos))
                        && !city.defending_districts.iter().any(|d| sees_pos(d.pos))
                    {
                        continue;
                    }
                    if track_owners && city.owner < 64 {
                        owners_mask |= 1u64 << city.owner;
                    }
                    let mut memory = previous.clone();
                    self.refresh_defending_district_memory(&mut memory, visible);
                    if memory.defending_districts != previous.defending_districts {
                        cities.push(memory);
                    }
                }
                if !skip_cities {
                    seen_city_owners = Some(owners_mask);
                }
                if skip_cities && audit {
                    assert!(
                        cities.is_empty() && city_seen_turns.is_empty() && !removed,
                        "CIVVIS_MEMORY_AUDIT: city-memory fast skip missed update for seat {pid} on turn {turn}"
                    );
                }
                removed
            };
            // Only reach for the memory mutably when something actually has to
            // move: taking it mutably copies a shared seat/aside, and after
            // the first refresh of a turn unchanged sight leaves tiles and
            // cities untouched.
            if needs_mark_seen
                || !newly_explored.is_empty()
                || !tiles.is_empty()
                || !cities.is_empty()
                || !city_seen_turns.is_empty()
                || has_removed_city
            {
                mutated = true;
                let live_cities = &self.cities;
                let grid = &self.map.tiles;
                let player = self.players.sight_mut(pid).memory();
                if tracks_tile_memory {
                    if mark_all_seen {
                        player.remembered_tiles.mark_seen_many(
                            BitPositions::new(visible.bits, grid.values().as_slice()),
                            turn,
                        );
                    } else if needs_mark_seen {
                        player
                            .remembered_tiles
                            .mark_seen_many(fresh.iter().map(|&(_, position)| position), turn);
                    }
                }
                if !newly_explored.is_empty() {
                    player
                        .explored
                        .extend(newly_explored.iter().map(|&(_, pos)| pos));
                }
                if tracks_tile_memory {
                    player.remembered_tiles.remember_many(tiles, turn);
                }
                if has_removed_city {
                    player.remembered_cities.retain(|city, memory| {
                        !visible.sees_tile(memory.pos) || live_cities.contains_key(city)
                    });
                }
                for city_id in city_seen_turns {
                    if let Some(memory) = player.remembered_cities.get_mut(&city_id) {
                        memory.seen_turn = turn;
                    }
                }
                for city in cities {
                    player.remembered_cities.insert(city.id, city);
                }
            }
        } else if !newly_explored.is_empty() {
            mutated = true;
            // Explored ground is kept for every seat either way: minor
            // civilizations steer their own exploration by it, and it decides
            // Natural-Wonder discovery.
            self.players
                .sight_mut(pid)
                .explored
                .extend(newly_explored.iter().map(|&(_, pos)| pos));
        }

        if newly_explored.is_empty() || !self.players[pid].is_major() {
            if newly_explored.capacity() > 0 {
                newly_explored.clear();
                NEWLY_EXPLORED_SCRATCH.with(|cell| {
                    let mut slot = cell.borrow_mut();
                    if newly_explored.capacity() > slot.capacity() {
                        *slot = newly_explored;
                    }
                });
            }
            return (mutated, seen_city_owners, remembered_a_new_city);
        }

        let mut continent_mask: u64 = 0;
        let mut continent_overflow: Option<BTreeSet<usize>> = None;
        let mut wonders: Vec<(Name, Pos)> = Vec::new();
        {
            let grid_tiles = self.map.tiles.values().as_slice();
            let unit_vis = UnitVisionTable::get(&self.rules);
            for &(index, pos) in &newly_explored {
                let tile = &grid_tiles[index as usize];
                if let Some(continent) = tile.continent {
                    if continent < 64 {
                        continent_mask |= 1u64 << continent;
                    } else {
                        continent_overflow
                            .get_or_insert_with(BTreeSet::new)
                            .insert(continent);
                    }
                }
                if let Some(feature) = tile.feature {
                    if unit_vis.is_natural_wonder(feature) {
                        wonders.push((feature, pos));
                    }
                }
            }
        }

        let mut key_buf = [0u8; 48];
        let mut new_continents: Vec<usize> = Vec::new();
        while continent_mask != 0 {
            let continent = continent_mask.trailing_zeros() as usize;
            continent_mask &= continent_mask - 1;
            let key_str = format_continent_key(&mut key_buf, continent);
            if !self.players[pid].counters.contains_key(key_str) {
                new_continents.push(continent);
            }
        }
        for continent in continent_overflow.into_iter().flatten() {
            let key_str = format_continent_key(&mut key_buf, continent);
            if !self.players[pid].counters.contains_key(key_str) {
                new_continents.push(continent);
            }
        }
        if !new_continents.is_empty() {
            self.note_new_continents(pid, &new_continents);
        }

        // Only ground nobody had seen can close the ring, so this is asked on
        // the turns exploring actually got somewhere rather than on every
        // refresh behind every move.
        let mut pos_scratch =
            NEWLY_EXPLORED_POS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        pos_scratch.clear();
        pos_scratch.extend(newly_explored.iter().map(|&(_, pos)| pos));
        self.update_world_lap(pid, &pos_scratch);
        pos_scratch.clear();
        NEWLY_EXPLORED_POS_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if pos_scratch.capacity() > slot.capacity() {
                *slot = pos_scratch;
            }
        });

        newly_explored.clear();
        NEWLY_EXPLORED_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if newly_explored.capacity() > slot.capacity() {
                *slot = newly_explored;
            }
        });

        if !wonders.is_empty() {
            wonders.sort_unstable();
            wonders.dedup_by_key(|(wonder, _)| *wonder);
            for (wonder, tile) in wonders {
                if !self.players[pid].discovered_natural_wonders.insert(wonder) {
                    continue;
                }
                let first = !self.players.iter().any(|other| {
                    other.id != pid && other.discovered_natural_wonders.contains(&wonder)
                });
                self.add_historic_moment(
                    pid,
                    if first {
                        "MOMENT_FIND_NATURAL_WONDER_FIRST_IN_WORLD"
                    } else {
                        "MOMENT_FIND_NATURAL_WONDER"
                    },
                );
                self.award_natural_wonder_xp(pid, tile);
                self.dedication_trigger(pid, "continent_or_wonder", 1);
                if self.grants_city_state_unique_bonus(pid, "Kandy") {
                    let era = self.world_era;
                    self.grant_great_work(pid, "relic", era, "kandy");
                }
            }
        }
        (true, seen_city_owners, remembered_a_new_city)
    }

    /// `pid` sees ground on `continents` for the first time.
    ///
    /// The one its people start on is theirs and earns nothing, and so nobody
    /// is the first to find it later: of 259 homelands of rivals sighted in
    /// logged games none paid. Any other pays whoever sees it first, from the
    /// first turn on.
    fn note_new_continents(&mut self, pid: usize, continents: &[usize]) {
        let known = &self.players[pid].counters;
        // ';' is the character after ':'.
        let knows_one = known.has_rule_in_range("discovered_continent:", "discovered_continent;");
        let home = if knows_one {
            None
        } else {
            let stands_on = |uid: &u32| self.map.tiles[&self.units[uid].pos].continent;
            let units = self.player_unit_ids(pid);
            let settler = units.iter().find(|uid| self.units[uid].kind == "settler");
            settler
                .and_then(stands_on)
                .or_else(|| units.iter().find_map(stands_on))
                .or(continents.first().copied())
        };
        for &continent in continents {
            self.players[pid]
                .counters
                .insert(format!("discovered_continent:{continent}"), 1);
            let found = home != Some(continent);
            self.first_historic_moment(
                pid,
                &format!("continent:{continent}"),
                None,
                found.then_some("MOMENT_FIND_NEW_CONTINENT_FIRST_IN_WORLD"),
            );
            if found {
                self.dedication_trigger(pid, "continent_or_wonder", 1);
            }
        }
    }

    /// Take note of the longitudes this seat's knowledge now reaches, and of
    /// whether they have closed the ring.
    ///
    /// A civilization does not begin knowing what shape it lives on. The world
    /// could be a plain that runs on forever, and every unknown quarter is
    /// somewhere it might keep running. What settles it is going round: once a
    /// people have seen ground at every longitude, with no gap left for the
    /// world to continue through, the two ends of their chart have to be the
    /// same ground. That is the moment the world is known to come back on
    /// itself, and it is the moment one lap of exploring arrives at.
    ///
    /// The award is era score (the circumnavigation moment), so the answer has
    /// to stay exact; only the cost changed. The chart's coverage is a running
    /// accumulation in [`Player::lap_bands`], so each call classifies only the
    /// ground that just left the fog — `new_positions` — instead of rescanning
    /// everything the seat has ever seen. The seat also reads the flag as
    /// `me.went_around` in [`crate::obs`].
    pub(super) fn update_world_lap(&mut self, pid: usize, new_positions: &[Pos]) {
        if self.map.width <= 0 || self.players[pid].went_around {
            return;
        }
        let bands = self.lap_band_count();
        // An empty accumulation is a seat this cache has never counted — a new
        // game, or a save from before the cache existed. Both are settled the
        // same way: one classification of the full explored set, after which
        // only fresh ground is ever looked at again.
        if self.players[pid].lap_bands.is_empty() {
            let everything: Vec<Pos> = self.players[pid].explored.iter().copied().collect();
            self.note_lap_bands(pid, bands, &everything);
        } else {
            self.note_lap_bands(pid, bands, new_positions);
        }
        if self.players[pid].lap_bands.len() < bands {
            return;
        }
        // The answer can never change back, so the accumulation has done its
        // job and does not need carrying or serializing any further.
        self.players[pid].lap_bands.clear();
        self.players[pid].went_around = true;
        self.first_historic_moment(
            pid,
            "circumnavigation",
            Some("MOMENT_WORLD_CIRCUMNAVIGATED"),
            Some("MOMENT_WORLD_CIRCUMNAVIGATED_FIRST_IN_WORLD"),
        );
        self.note_important(
            pid,
            "World",
            "went the whole way around the world: the east and west ends of the map are the same place",
            None,
        );
    }

    /// How many longitude bands a lap of this world has to cover. A globe is
    /// carved into a fixed number of meridian slices; a cylinder's columns are
    /// its own bands.
    fn lap_band_count(&self) -> usize {
        if self.map.sphere().is_some() {
            GLOBE_LAP_BANDS
        } else {
            self.map.width as usize
        }
    }

    /// Fold these tiles into the seat's covered-longitude accumulation.
    fn note_lap_bands(&mut self, pid: usize, bands: usize, positions: &[Pos]) {
        if positions.is_empty() {
            return;
        }
        for position in positions {
            let band = match self.map.sphere() {
                Some(sphere) => {
                    // Near a pole every longitude is a short walk from every
                    // other, so a circuit of the ice says nothing about how
                    // big the world is. A cylinder's rows are all one length,
                    // so this is a globe's problem only.
                    if sphere.latitude(*position).abs() > POLAR_LAP_LIMIT {
                        continue;
                    }
                    let turns =
                        (sphere.longitude(*position) / std::f64::consts::TAU).rem_euclid(1.0);
                    ((turns * bands as f64) as usize).min(bands - 1)
                }
                None => crate::hex::axial_to_offset(position.0, position.1)
                    .0
                    .rem_euclid(self.map.width) as usize,
            };
            // Check membership via shared access first so exploring ground in
            // an already-visited longitude band never bumps `Players` epochs or
            // detaches shared `Arc<Player>` seats.
            let band_u32 = band as u32;
            if !self
                .players
                .get(pid)
                .is_some_and(|p| p.lap_bands.contains(&band_u32))
            {
                self.players[pid].lap_bands.insert(band_u32);
            }
        }
    }

    /// The vision passes poll `suzerain_of` for every (viewer, city-state)
    /// pair — an every-major envoy poll each, so one full refresh makes
    /// seats × minors × majors envoy queries when asked cold. The answers
    /// cannot change inside one pass: publishing sight records contacts,
    /// moments, and remembered ground, never envoys, governors, or a seat's
    /// life. So install the ordinary suzerain memo for the duration of the
    /// pass. A `QueryMemo` guard can never be alive here — it pins `&Game`,
    /// and every caller of a refresh holds `&mut Game` — so the slot is
    /// always free; the install mirrors the guard's outermost discipline
    /// anyway so nesting stays sound if that ever changes.
    fn with_suzerain_memo<R>(&mut self, pass: impl FnOnce(&mut Game) -> R) -> R {
        let installed = self.query_memo.suzerain.borrow().is_none();
        if installed {
            *self.query_memo.suzerain.borrow_mut() = Some(Default::default());
        }
        let result = pass(self);
        if installed {
            *self.query_memo.suzerain.borrow_mut() = None;
        }
        result
    }

    pub(super) fn refresh_all_visibility(&mut self) {
        if self.visibility_suppressed {
            return;
        }
        let mut memory_world = None;
        self.with_suzerain_memo(|game| {
            let unmet_targets = game.unmet_contact_targets();
            let check_contacts = unmet_targets != Some(0);
            let mut lazy_roster: Option<ContactRoster> = None;
            let mut shared_key: Option<vision_memo::PrecomputedVisionKey> = None;
            for pid in 0..game.players.len() {
                game.refresh_player_visibility_via(
                    pid,
                    &mut memory_world,
                    if check_contacts {
                        ContactRosterSource::Lazy(&mut lazy_roster, unmet_targets)
                    } else {
                        ContactRosterSource::None
                    },
                    Some(&mut shared_key),
                    check_contacts,
                );
            }
        });
    }

    /// Compute current sight from one immutable final position, then publish
    /// each result serially. Worker game clones inherit immutable unit rays;
    /// any missing entries use copy-on-write storage and are merged back before
    /// returning.
    fn refresh_visibility_parallel(
        &mut self,
        players: Vec<usize>,
        memory_world: u64,
        pool: &WorkPool,
    ) {
        if self.visibility_suppressed || players.is_empty() {
            return;
        }
        // Do the cheap stamp pass on the authoritative world first. A worker
        // clone starts with no compact frames, so sending an unchanged seat to
        // a worker would throw away exactly the reuse this cache is for. The
        // input-stamp memo lets an unchanged seat skip the old per-viewer
        // signature walk here as well as in single-seat callers.
        let mut cached = Vec::<(usize, u64, Arc<TileBits>)>::new();
        let mut pending = Vec::<(usize, u64)>::new();
        for pid in players.iter().copied() {
            self.with_vision_input_stamp(pid, |input_stamp| {
                match self.matching_vision_frame(pid, input_stamp) {
                    Some(visible) => cached.push((pid, input_stamp, visible)),
                    None => pending.push((pid, input_stamp)),
                }
            });
        }

        let count = pending.len();
        let mut fresh = Vec::<(usize, u64, TileBits)>::with_capacity(count);
        if count > 0 {
            let active = pool.threads().min(count);
            let states = (0..active).map(|_| self.clone()).collect::<Vec<_>>();
            let worker_players = Arc::new(pending.iter().map(|(pid, _)| *pid).collect::<Vec<_>>());
            let worker_players_for_pool = Arc::clone(&worker_players);
            let mut computed = pool.map_stateful(count, states, move |game, indices| {
                // Worker clones start with an empty query cache; the same
                // suzerain answers the serial pass memoizes would otherwise
                // be re-derived from scratch for every seat this worker computes.
                let memo = game.query_memo();
                let mut heights = game.height_field();
                let mut results = indices
                    .map(|index| {
                        // The authoritative pre-pass already stamped which
                        // seats need work.  Compute the ray answer directly
                        // here; asking the worker to stamp it a second time
                        // would spend the saved work before it reaches main.
                        let visible =
                            game.player_vision(&mut heights, worker_players_for_pool[index]);
                        (index, (visible, None))
                    })
                    .collect::<Vec<_>>();
                drop(memo);
                if let Some((_, (_, cache))) = results.last_mut() {
                    *cache = Some(game.vision.into_inner());
                }
                results
            });

            let vision_stamp = self.vision_geometry_stamp();
            // Move the authoritative cache to this stamp keeping the rays the
            // change cannot reach, before a merge would reset it plainly.
            self.rebase_ray_cache(vision_stamp);
            for (_, cache) in &mut computed {
                if let Some(cache) = cache.take() {
                    self.vision.borrow_mut().merge_current(cache, vision_stamp);
                }
            }
            for ((pid, input_stamp), (visible, _)) in pending.into_iter().zip(computed) {
                fresh.push((pid, input_stamp, visible));
            }
        }

        // Publish in the requested player order, exactly as the old all-worker
        // path did.  Contacts and fog memory are observer-visible state, so a
        // cached frame saves the ray work but not this serial publication.
        let unmet_targets = if players.len() <= 1 {
            None
        } else {
            self.unmet_contact_targets()
        };
        let check_contacts = players.len() <= 1 || unmet_targets != Some(0);
        let roster =
            (players.len() > 1 && check_contacts).then(|| self.contact_roster(unmet_targets));
        let mut memory_world_opt = Some(memory_world);
        for pid in players {
            let (input_stamp, visible) = if let Some((_, stamp, visible)) =
                cached.iter().find(|(cached_pid, _, _)| *cached_pid == pid)
            {
                (*stamp, Arc::clone(visible))
            } else {
                let index = fresh
                    .iter()
                    .position(|(fresh_pid, _, _)| *fresh_pid == pid)
                    .expect("every pending visibility frame has a result");
                let (_, stamp, visible) = fresh.swap_remove(index);
                (stamp, Arc::new(visible))
            };
            self.store_vision_frame(pid, input_stamp, Arc::clone(&visible));
            let span = (0, visible.words().len());
            if check_contacts {
                self.record_contacts_in_sight_bounded(
                    pid,
                    &visible,
                    span,
                    Some(input_stamp),
                    match roster.as_ref() {
                        Some(r) => ContactRosterSource::Shared(r),
                        None => ContactRosterSource::None,
                    },
                    None,
                );
            }
            self.refresh_visibility_snapshot_span(pid, &visible, span, &mut memory_world_opt);
        }
    }

    pub(super) fn refresh_all_visibility_parallel(&mut self, pool: &WorkPool) {
        if self.visibility_suppressed {
            return;
        }
        let memory_world = if self.track_fog_memory {
            self.memory_world_stamp()
        } else {
            self.snapshot_world_stamp(0)
        };
        self.refresh_visibility_parallel((0..self.players.len()).collect(), memory_world, pool);
    }

    fn refresh_team_visibility(&mut self, pid: usize) {
        if self.visibility_suppressed {
            return;
        }
        let members = self.team_members(pid);
        let mut memory_world = None;
        self.with_suzerain_memo(|game| {
            let mut shared_key: Option<vision_memo::PrecomputedVisionKey> = None;
            for member in members {
                if game.players[member].alive {
                    game.refresh_player_visibility_via(
                        member,
                        &mut memory_world,
                        ContactRosterSource::None,
                        Some(&mut shared_key),
                        true,
                    );
                }
            }
        });
    }

    fn refresh_team_visibility_parallel(&mut self, pid: usize, pool: &WorkPool) {
        if self.visibility_suppressed {
            return;
        }
        let members = self
            .team_members(pid)
            .into_iter()
            .filter(|member| self.players[*member].alive)
            .collect();
        let memory_world = if self.track_fog_memory {
            self.memory_world_stamp()
        } else {
            self.snapshot_world_stamp(pid)
        };
        self.refresh_visibility_parallel(members, memory_world, pool);
    }

    /// Show `pid` the ground in `shown` once, as it stands now. What it had not
    /// explored it now has: its Natural Wonders and continents are found and the
    /// owners of its land are met. Nothing of it stays in sight, and what was
    /// explored before keeps the memory it had.
    fn show_ground(&mut self, pid: usize, shown: impl Iterator<Item = Pos>) {
        if self.visibility_suppressed {
            return;
        }
        let explored = &self.players[pid].explored;
        let mut fresh: Vec<(u32, Pos)> = shown
            .filter(|pos| !explored.contains(pos))
            .filter_map(|pos| Some((self.map.tiles.index_of(pos)? as u32, pos)))
            .collect();
        if fresh.is_empty() {
            return;
        }
        fresh.sort_unstable();
        let mut bits = TileBits::with_capacity(self.map.tiles.len());
        for &(index, _) in &fresh {
            bits.insert(index as usize);
        }
        let span = (0, bits.words().len());
        self.record_contacts_in_sight_bounded(
            pid,
            &bits,
            span,
            None,
            ContactRosterSource::None,
            None,
        );
        let _ = self.refresh_visibility_snapshot_inner(pid, &bits, &fresh, false, None);
        self.forget_last_snapshots();
    }

    /// The Earth Satellite "reveals the geography of any unexplored corner of
    /// the world". That is no voyage around it: in 9 logged games a launch
    /// uncovered the last longitudes and none paid for a circumnavigation, then
    /// or later.
    pub(super) fn show_the_world(&mut self, pid: usize) {
        let world: Vec<Pos> = self.map.tiles.keys().copied().collect();
        if !self.host_runs(pid) {
            let player = &mut self.players[pid];
            player.went_around = true;
            player.lap_bands.clear();
            self.show_ground(pid, world.iter().copied());
        }
        self.players[pid].explored.extend(world);
    }

    /// A city-state shows its Suzerain everything it has explored, and not only
    /// what it sees now. One first met at war shares neither.
    pub(super) fn show_city_state_map(&mut self, pid: usize, minor: usize) {
        if self.host_runs(pid) || self.players[pid].met_at_war.contains(&minor) {
            return;
        }
        let known = self.players[minor].explored.clone();
        self.show_ground(pid, known.iter().copied());
    }

    /// The maps of every city-state that follows `pid` as its turn begins,
    /// however it came to: a Governor makes a Suzerain too.
    pub(super) fn show_city_state_maps(&mut self, pid: usize) {
        if !self.may_be_a_suzerain(pid) {
            return;
        }
        for minor in self.suzerained_minors(pid) {
            self.show_city_state_map(pid, minor);
        }
    }

    /// Permanently exchange the newest last-seen map state among players who
    /// share explored-map knowledge. Current visibility is still calculated
    /// separately and units are deliberately never copied into memory.
    pub(super) fn share_visibility_memories(&mut self, members: &[usize]) {
        if self.visibility_suppressed {
            return;
        }
        // Everything is read before anything is written: what one member has
        // just been told is no news of its own to the next.
        let news: Vec<MapNews> = members
            .iter()
            .map(|&member| self.map_news_for(member, members))
            .collect();
        for (&member, news) in members.iter().zip(&news) {
            self.take_map_news(member, news);
        }
        // Allies pool what they know, and a ring closed between two of them is
        // still a closed ring: each side has sailed its half and the charts
        // agree where they meet. Shared memory is the one path that grows
        // `explored` without a visibility refresh, so the ground a member did
        // not know is handed to the lap accumulation here.
        for (&member, news) in members.iter().zip(&news) {
            self.update_world_lap(member, &news.ground);
        }
    }

    /// What `pid` does not know yet of what the others in `members` do. Of
    /// two sightings of one tile or city the newer counts, and of two as new
    /// the one of the member named first.
    fn map_news_for(&self, pid: usize, members: &[usize]) -> MapNews {
        let seat = &self.players[pid];
        let mine = &seat.remembered_tiles;
        let mut news = MapNews::default();
        let mut newer: Vec<(Pos, u32, &RememberedTile)> = Vec::new();
        let mut cities: BTreeMap<u32, &RememberedCity> = BTreeMap::new();
        for other in members.iter().filter(|&&other| other != pid) {
            let other = &self.players[*other];
            let unknown = |pos: &&Pos| !seat.explored.contains(pos);
            news.ground.extend(other.explored.iter().filter(unknown));
            let theirs = &other.remembered_tiles;
            for (pos, tile) in theirs.iter() {
                let (seen, known) = (theirs.seen_turn(pos), mine.seen_turn(pos));
                if seen > known || (known == 0 && !mine.contains_key(pos)) {
                    newer.push((*pos, seen, tile));
                }
            }
            for (id, city) in &other.remembered_cities {
                let older = |known: &RememberedCity| known.seen_turn < city.seen_turn;
                if seat.remembered_cities.get(id).is_none_or(older)
                    && cities.get(id).is_none_or(|known| older(known))
                {
                    cities.insert(*id, city);
                }
            }
        }
        if members.len() > 2 {
            news.ground.sort_unstable();
            news.ground.dedup();
            newer.sort_by_key_shared(|&(pos, seen, _)| (pos, std::cmp::Reverse(seen)));
            newer.dedup_by_key(|(pos, ..)| *pos);
        }
        for (pos, seen, tile) in newer {
            // Most of it is ground both know, which looks as it did.
            let same = |known: &RememberedTile| {
                known.owner == tile.owner && known.tile.same_contents(&tile.tile)
            };
            if mine.get(&pos).is_some_and(same) {
                news.looks_the_same.push((pos, seen));
            } else {
                news.tiles.push((pos, *tile, seen));
            }
        }
        news.cities = cities.into_values().cloned().collect();
        news
    }

    fn take_map_news(&mut self, pid: usize, news: &MapNews) {
        let player = &mut self.players[pid];
        player.explored.extend(&news.ground);
        player.remembered_tiles.mark_seen_on(&news.looks_the_same);
        for &(pos, tile, seen) in &news.tiles {
            player.remembered_tiles.remember(pos, tile, seen);
        }
        for city in &news.cities {
            player.remembered_cities.insert(city.id, city.clone());
        }
        let changed = !(news.ground.is_empty() && news.tiles.is_empty() && news.cities.is_empty());
        if let Some(slot) = self.remembered_under.get_mut(pid).filter(|_| changed) {
            Self::forget_last_snapshot(slot);
        }
    }

    /// Memory just arrived from somewhere other than a sweep, so no seat's last
    /// snapshot can be assumed to still describe it.
    fn forget_last_snapshots(&mut self) {
        self.remembered_under
            .iter_mut()
            .for_each(Self::forget_last_snapshot);
    }

    fn forget_last_snapshot(slot: &mut Arc<MemoryUnder>) {
        let under = Arc::make_mut(slot);
        under.stamp = 0;
        under.tiles = 0;
        under.turn_vis_flags = 0;
        under.explored_only = false;
        under.explored_state_id = 0;
        under.city_owners_mask = 0;
        under.city_world_stamp = 0;
    }

    pub(super) fn backfill_visibility_memory(&mut self) {
        for pid in 0..self.players.len() {
            let visible = self.player_visibility(pid);
            let missing_tiles: Vec<(Pos, RememberedTile)> = self.players[pid]
                .explored
                .iter()
                .filter(|position| !self.players[pid].remembered_tiles.contains_key(position))
                .filter_map(|position| self.snapshot_tile(*position).map(|tile| (*position, tile)))
                .collect();
            let missing_cities: Vec<RememberedCity> = self
                .cities
                .values()
                .filter(|city| self.players[pid].explored.contains(&city.pos))
                .filter(|city| !self.players[pid].remembered_cities.contains_key(&city.id))
                .map(|city| self.remember_city_for_viewer(city, pid, &visible))
                .collect();
            for (position, tile) in missing_tiles {
                let seen = tile.seen_turn;
                self.players[pid]
                    .remembered_tiles
                    .remember(position, tile, seen);
            }
            for city in missing_cities {
                self.players[pid].remembered_cities.insert(city.id, city);
            }
        }
    }

    /// Camouflaged recon and Naval Raider units are hidden unless an
    /// adjacent unit detects them. `CLASS_REVEAL_STEALTH` (a Destroyer, a Scout
    /// or a Naval Raider) detects a raider as far as it sees.
    pub fn unit_visible_to(&self, uid: u32, viewer: usize) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        self.unit_detected_by(unit, viewer)
    }

    /// The same detection check for a caller walking this board's roster.
    pub(crate) fn unit_detected_by(&self, unit: &Unit, viewer: usize) -> bool {
        if unit.owner == viewer {
            return true;
        }
        let names = VisibilityNames::get();
        let unit_vis = UnitVisionTable::get(&self.rules);
        let raider = unit_vis.is_naval_raider(unit.kind);
        let camouflaged = unit_vis.promo_has_camouflage(unit);
        if !raider && !camouflaged {
            return true;
        }
        // On a mirrored board every foreign unit arrived from the Civ 6 export,
        // and the export carries a rival's units ONLY under current visibility —
        // the HOST has already run its own detection over this raider before
        // showing it to the seat. Re-deriving stealth here vetoed that ground
        // truth: measured live on `civvis-20260807T162004Z` turns 237–251
        // (#1362), a rival UNIT_NUCLEAR_SUBMARINE the export carried in full was
        // planted and then hidden from the seat's board, orders and threat
        // reads, because no destroyer of ours stood near it. `host_observed` is
        // exactly the set of tiles the host proved this seat can see; trust it
        // the same way `player_vision` already does. Seat-0-gated like that
        // site, and an ordinary CIVVIS game leaves the set empty.
        let target = unit.air_patrol_pos.unwrap_or(unit.pos);
        if viewer == MIRRORED_SEAT && self.host_observed.contains(&target) {
            return true;
        }
        let by_owner = self.units.by_owner_arc();
        let Some(viewer_uids) = by_owner.get(viewer) else {
            return false;
        };
        viewer_uids.iter().any(|uid| {
            let Some(other) = self.units.get(uid) else {
                return false;
            };
            let origin = other.air_patrol_pos.unwrap_or(other.pos);
            let distance = self.wdist_capped(origin, target, 1);
            // The hull test comes before the sight disk: only Destroyers, Scouts
            // and other raiders spot a raider, and most units are none of them.
            distance <= 1
                || (raider
                    && (other.kind == names.destroyer
                        || other.kind == names.scout
                        || unit_vis.is_naval_raider(other.kind))
                    && self.unit_visible_tiles(other.id).contains(&target))
        })
    }

    pub(super) fn share_emergency_visibility(&mut self) {
        for emergency in self.active_emergencies.clone() {
            if emergency.is_a_war() {
                self.share_visibility_memories(
                    &emergency.members.iter().copied().collect::<Vec<_>>(),
                );
            }
        }
    }
}

/// What the seats one shares maps with know and it does not, in map order.
#[derive(Default)]
struct MapNews {
    /// Ground it had not explored.
    ground: Vec<Pos>,
    /// Tiles seen later than its own sighting, which look as it remembers.
    looks_the_same: Vec<(Pos, u32)>,
    /// Tiles seen later that do not, or that it never saw.
    tiles: Vec<(Pos, RememberedTile, u32)>,
    cities: Vec<RememberedCity>,
}

/// Whether a tile is visible, by position or during a scan in map order.
pub(crate) trait SightSet {
    fn sees_tile(&self, pos: Pos) -> bool;

    #[inline]
    fn sees_index(&self, _index: usize, pos: Pos) -> bool {
        self.sees_tile(pos)
    }
}

impl SightSet for BTreeSet<Pos> {
    #[inline]
    fn sees_tile(&self, pos: Pos) -> bool {
        self.contains(&pos)
    }
}

/// A sight bitset read through its grid. Grid positions and indices map one
/// to one, so it answers exactly what the tile set built from the same bits
/// would.
pub(crate) struct GridSight<'a> {
    grid: &'a crate::world::TileGrid,
    bits: &'a TileBits,
}

impl<'a> GridSight<'a> {
    pub(super) fn new(grid: &'a crate::world::TileGrid, bits: &'a TileBits) -> Self {
        Self { grid, bits }
    }
}

impl SightSet for GridSight<'_> {
    #[inline]
    fn sees_tile(&self, pos: Pos) -> bool {
        self.grid
            .index_of(pos)
            // Hand-built maps can hold a tile outside their rectangle. It
            // has a place in the ordered vector but no coordinate slot.
            .or_else(|| {
                self.grid
                    .values()
                    .as_slice()
                    .binary_search_by_key(&pos, |t| t.pos)
                    .ok()
            })
            .is_some_and(|index| self.bits.contains(index))
    }

    #[inline]
    fn sees_index(&self, index: usize, pos: Pos) -> bool {
        debug_assert_eq!(self.grid.values().as_slice()[index].pos, pos);
        self.bits.contains(index)
    }
}

#[cfg(test)]
mod kept_yields_meeting_tests;
#[cfg(test)]
mod sight_arc_cache_tests;
