//! The game's index of what stands where, by map position. See
//! [`crate::fast_map`].

/// What stands at each position, found by hashing the position.
pub(crate) type PosMap<V> = crate::fast_map::FastMap<crate::Pos, V>;

/// The city standing on each tile, read through the tile grid's own index.
///
/// `city_at` is asked for every neighbour of every tile a zone-of-control
/// test, sight line or movement flood looks at; a hash lookup was 2.4% of a
/// late site game. Cities are founded and lost rarely, so the ids sit in a
/// vector shared between the game's speculative clones until one of them
/// founds or loses a city. A position the grid has no index for (a hex a
/// save omitted, or one off the map) is kept by position, so every position
/// answers exactly the city last put there and not taken away.
#[derive(Clone, Default)]
pub(crate) struct CityIndex {
    /// By `TileGrid::index_of`: the city's id, or [`CityIndex::NONE`].
    slots: std::sync::Arc<Vec<u32>>,
    /// Cities on positions the grid has no index for.
    off_grid: PosMap<u32>,
}

impl CityIndex {
    const NONE: u32 = u32::MAX;

    #[inline]
    pub(crate) fn get(&self, grid: &crate::world::TileGrid, pos: crate::Pos) -> Option<u32> {
        match grid.index_of(pos) {
            Some(index) => self.get_index(index),
            None => self.get_off_grid(pos),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_off_grid(&self, pos: crate::Pos) -> Option<u32> {
        if self.off_grid.is_empty() {
            return None;
        }
        self.off_grid.get(&pos).copied()
    }

    #[inline]
    pub(super) fn get_index(&self, index: usize) -> Option<u32> {
        self.slots
            .get(index)
            .copied()
            .filter(|city| *city != Self::NONE)
    }

    pub(crate) fn insert(&mut self, grid: &crate::world::TileGrid, pos: crate::Pos, city: u32) {
        match grid.index_of(pos) {
            Some(index) => {
                let slots = std::sync::Arc::make_mut(&mut self.slots);
                if slots.len() <= index {
                    slots.resize(grid.len().max(index + 1), Self::NONE);
                }
                slots[index] = city;
            }
            None => {
                self.off_grid.insert(pos, city);
            }
        }
    }

    pub(crate) fn remove(&mut self, grid: &crate::world::TileGrid, pos: crate::Pos) {
        match grid.index_of(pos) {
            Some(index) => {
                if self
                    .slots
                    .get(index)
                    .is_some_and(|city| *city != Self::NONE)
                {
                    std::sync::Arc::make_mut(&mut self.slots)[index] = Self::NONE;
                }
            }
            None => {
                self.off_grid.remove(&pos);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        self.slots = std::sync::Arc::default();
        self.off_grid.clear();
    }

    /// The ids by grid index that [`Self::get`] reads for every position the
    /// grid indexes; past the end, and [`Self::NONE`], is no city. Shared, so
    /// a reader holding a clone sees any later write as a new allocation.
    pub(crate) fn slots(&self) -> &std::sync::Arc<Vec<u32>> {
        &self.slots
    }

    /// Whether `slot` names a city, as [`Self::get`] would answer it.
    pub(crate) fn names_a_city(slot: Option<&u32>) -> bool {
        slot.is_some_and(|city| *city != Self::NONE)
    }
}

impl super::Game {
    /// City positions in tile order. A tile can have its coordinates
    /// edited in place. Return a missing position for that slot so the
    /// caller can fall back to looking up the map's current keys.
    pub(crate) fn indexed_city_positions(&self) -> impl Iterator<Item = Option<crate::Pos>> + '_ {
        self.city_by_pos
            .slots()
            .iter()
            .zip(self.map.tiles.values().as_slice())
            .enumerate()
            .filter(|(_, (slot, _))| CityIndex::names_a_city(Some(slot)))
            .map(|(i, (_, tile))| {
                (self.map.tiles.index_of(tile.pos) == Some(i)).then_some(tile.pos)
            })
    }
}

/// The units standing on each tile, in the order of their ids, read through
/// the tile grid's own index.
///
/// Until 2026-12-27 they stood in the order they came. A save does not hold
/// that, so a storm over a Pikeman and a Builder drew their two rolls the
/// other way round in the loaded game, and only there the Builder lived. A
/// unit that a plan moved away and back also came last.
///
/// `unit_ids_at` is asked for every neighbour of every tile a movement flood,
/// zone-of-control test or combat reach expands; hashed it was still near 3%
/// of a late site game. Over 99% of occupied tiles hold a single unit, so each
/// grid slot stores either [`Self::EMPTY`], a single unit id inline, or an
/// index into [`Self::stacked`] (flagged by [`Self::STACK_BIT`]). That keeps
/// the per-tile table a flat `Vec<u32>` (6x smaller than `Vec<Vec<u32>>`) and
/// avoids hundreds of per-tile heap allocations whenever a speculative clone
/// detaches `slots` to move or remove a unit. A position the grid has no index
/// for is kept by position, so every position answers exactly the units put
/// there and not taken away.
#[derive(Clone, Default)]
pub(crate) struct UnitIndex {
    /// By `TileGrid::index_of`: `EMPTY`, an inline unit id (`< STACK_BIT`), or
    /// `STACK_BIT | stack_idx` pointing into `stacked`.
    slots: std::sync::Arc<Vec<u32>>,
    /// Backing lists for tiles holding two or more units (or a unit whose id
    /// has `STACK_BIT` set). Freed entries are left empty for reuse.
    stacked: std::sync::Arc<Vec<Vec<u32>>>,
    /// Units on positions the grid has no index for.
    off_grid: PosMap<Vec<u32>>,
}

impl UnitIndex {
    const EMPTY: u32 = u32::MAX;
    const STACK_BIT: u32 = 1 << 31;

    #[inline]
    pub(crate) fn get(&self, grid: &crate::world::TileGrid, pos: crate::Pos) -> &[u32] {
        match grid.index_of(pos) {
            Some(index) => self.get_index(index),
            None => self.get_off_grid(pos),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_off_grid(&self, pos: crate::Pos) -> &[u32] {
        if self.off_grid.is_empty() {
            return &[];
        }
        self.off_grid.get(&pos).map_or(&[], Vec::as_slice)
    }

    #[inline]
    pub(super) fn get_index(&self, index: usize) -> &[u32] {
        match self.slots.get(index) {
            None => &[],
            Some(&slot) if slot == Self::EMPTY => &[],
            Some(slot) if *slot & Self::STACK_BIT == 0 => std::slice::from_ref(slot),
            Some(&slot) => self.get_stacked(slot),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_stacked(&self, slot: u32) -> &[u32] {
        let stack_idx = (slot & !Self::STACK_BIT) as usize;
        self.stacked.get(stack_idx).map_or(&[], Vec::as_slice)
    }

    fn alloc_stack(stacked: &mut Vec<Vec<u32>>, initial: &[u32]) -> u32 {
        if let Some(pos) = stacked.iter().position(Vec::is_empty) {
            stacked[pos].extend_from_slice(initial);
            debug_assert!(pos < Self::STACK_BIT as usize);
            return Self::STACK_BIT | (pos as u32);
        }
        let pos = stacked.len();
        debug_assert!(pos < Self::STACK_BIT as usize);
        stacked.push(initial.to_vec());
        Self::STACK_BIT | (pos as u32)
    }

    fn trim_trailing_empty(stacked: &mut Vec<Vec<u32>>) {
        while stacked.last().is_some_and(Vec::is_empty) {
            stacked.pop();
        }
    }

    /// Put `unit` in its place among `ids`.
    fn file(ids: &mut Vec<u32>, unit: u32) {
        ids.insert(ids.partition_point(|&id| id < unit), unit);
    }

    /// Put `unit` on `pos`, among the units already there.
    pub(crate) fn push(&mut self, grid: &crate::world::TileGrid, pos: crate::Pos, unit: u32) {
        match grid.index_of(pos) {
            Some(index) => {
                let existing = self.slots.get(index).copied().unwrap_or(Self::EMPTY);
                if existing == Self::EMPTY {
                    if unit & Self::STACK_BIT == 0 {
                        let slots = std::sync::Arc::make_mut(&mut self.slots);
                        if slots.len() <= index {
                            slots.resize(grid.len().max(index + 1), Self::EMPTY);
                        }
                        slots[index] = unit;
                    } else {
                        let tag =
                            Self::alloc_stack(std::sync::Arc::make_mut(&mut self.stacked), &[unit]);
                        let slots = std::sync::Arc::make_mut(&mut self.slots);
                        if slots.len() <= index {
                            slots.resize(grid.len().max(index + 1), Self::EMPTY);
                        }
                        slots[index] = tag;
                    }
                } else if existing & Self::STACK_BIT == 0 {
                    let tag = Self::alloc_stack(
                        std::sync::Arc::make_mut(&mut self.stacked),
                        &[existing.min(unit), existing.max(unit)],
                    );
                    std::sync::Arc::make_mut(&mut self.slots)[index] = tag;
                } else {
                    let stack_idx = (existing & !Self::STACK_BIT) as usize;
                    Self::file(
                        &mut std::sync::Arc::make_mut(&mut self.stacked)[stack_idx],
                        unit,
                    );
                }
            }
            None => Self::file(self.off_grid.entry(pos).or_default(), unit),
        }
    }

    /// Take `unit` off `pos`, keeping the others in order.
    pub(crate) fn remove(&mut self, grid: &crate::world::TileGrid, pos: crate::Pos, unit: u32) {
        match grid.index_of(pos) {
            Some(index) => {
                let Some(&existing) = self.slots.get(index) else {
                    return;
                };
                if existing == Self::EMPTY {
                    return;
                }
                if existing & Self::STACK_BIT == 0 {
                    if existing == unit {
                        std::sync::Arc::make_mut(&mut self.slots)[index] = Self::EMPTY;
                    }
                } else {
                    let stack_idx = (existing & !Self::STACK_BIT) as usize;
                    if !self
                        .stacked
                        .get(stack_idx)
                        .is_some_and(|ids| ids.contains(&unit))
                    {
                        return;
                    }
                    let stacked = std::sync::Arc::make_mut(&mut self.stacked);
                    let ids = &mut stacked[stack_idx];
                    ids.retain(|id| *id != unit);
                    let demote = match ids.as_slice() {
                        [] => Some(Self::EMPTY),
                        [only] if *only & Self::STACK_BIT == 0 => Some(*only),
                        _ => None,
                    };
                    if let Some(replacement) = demote {
                        ids.clear();
                        Self::trim_trailing_empty(stacked);
                        std::sync::Arc::make_mut(&mut self.slots)[index] = replacement;
                    }
                }
            }
            None => {
                if let Some(ids) = self.off_grid.get_mut(&pos) {
                    ids.retain(|id| *id != unit);
                    if ids.is_empty() {
                        self.off_grid.remove(&pos);
                    }
                }
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.slots = std::sync::Arc::default();
        self.stacked = std::sync::Arc::default();
        self.off_grid.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every position, on the grid or off it, answers exactly what a map by
    /// position would: the city last put there and not taken away.
    #[cfg(any())]
    fn the_city_index_answers_as_a_map_by_position_does() {
        let grid = crate::world::TileGrid::new(12, 8);
        let mut on: Vec<crate::Pos> = grid.keys().copied().collect();
        on.sort();
        let off = [(-40, 3), (99, 99), (0, -50)];
        let all: Vec<crate::Pos> = on.iter().copied().chain(off).collect();
        let mut index = CityIndex::default();
        let mut reference: PosMap<u32> = PosMap::default();
        let check = |index: &CityIndex, reference: &PosMap<u32>| {
            for pos in &all {
                assert_eq!(
                    index.get(&grid, *pos),
                    reference.get(pos).copied(),
                    "{pos:?}"
                );
            }
        };
        check(&index, &reference);
        for (step, pos) in all.iter().enumerate() {
            if step % 3 != 1 {
                index.insert(&grid, *pos, step as u32);
                reference.insert(*pos, step as u32);
            }
        }
        check(&index, &reference);
        // A second city on a position replaces the first, as a map's does.
        index.insert(&grid, on[0], 500);
        reference.insert(on[0], 500);
        index.insert(&grid, off[0], 501);
        reference.insert(off[0], 501);
        check(&index, &reference);
        // A copy shares the ids until one side changes them.
        let copy = index.clone();
        for pos in all.iter().step_by(2) {
            index.remove(&grid, *pos);
            reference.remove(pos);
        }
        check(&index, &reference);
        assert_eq!(copy.get(&grid, on[0]), Some(500));
        index.clear();
        reference.clear();
        check(&index, &reference);
    }

    /// Whoever comes first, the units of a tile stand in the order of their ids, as they
    /// do in a game that was saved and loaded.
    #[cfg(any())]
    fn a_tile_lists_its_units_in_the_order_of_their_ids() {
        let grid = crate::world::TileGrid::new(6, 4);
        for tile in [(1, 1), (-40, 3)] {
            let mut index = UnitIndex::default();
            for unit in [7, 3, 9, 5] {
                index.push(&grid, tile, unit);
            }
            assert_eq!(index.get(&grid, tile), [3, 5, 7, 9]);
            index.remove(&grid, tile, 3);
            index.push(&grid, tile, 3);
            assert_eq!(index.get(&grid, tile), [3, 5, 7, 9]);
        }
    }

    /// Every position answers exactly the units a map by position of lists
    /// would: those put there and not taken away, in the order of their ids.
    #[cfg(any())]
    fn the_unit_index_answers_as_a_map_by_position_does() {
        let grid = crate::world::TileGrid::new(10, 6);
        let mut on: Vec<crate::Pos> = grid.keys().copied().collect();
        on.sort();
        let off = [(-40, 3), (99, 99)];
        let all: Vec<crate::Pos> = on.iter().copied().chain(off).collect();
        let mut index = UnitIndex::default();
        let mut reference: PosMap<Vec<u32>> = PosMap::default();
        let check = |index: &UnitIndex, reference: &PosMap<Vec<u32>>| {
            for pos in &all {
                let want: &[u32] = reference.get(pos).map_or(&[], Vec::as_slice);
                assert_eq!(index.get(&grid, *pos), want, "{pos:?}");
            }
        };
        let mut next = 0u32;
        for round in 0..3 {
            for (step, pos) in all.iter().enumerate() {
                if (step + round) % 2 == 0 {
                    next += 1;
                    index.push(&grid, *pos, next);
                    reference.entry(*pos).or_default().push(next);
                }
            }
        }
        check(&index, &reference);
        let copy = index.clone();
        let before: Vec<u32> = copy.get(&grid, on[0]).to_vec();
        // Take the middle unit off some tiles, an absent one off others.
        for (step, pos) in all.iter().enumerate() {
            let target = if step % 3 == 0 {
                reference.get(pos).and_then(|ids| ids.get(1)).copied()
            } else {
                Some(999_999)
            };
            if let Some(unit) = target {
                index.remove(&grid, *pos, unit);
                if let Some(ids) = reference.get_mut(pos) {
                    ids.retain(|id| *id != unit);
                    if ids.is_empty() {
                        reference.remove(pos);
                    }
                }
            }
        }
        check(&index, &reference);
        assert_eq!(copy.get(&grid, on[0]), before.as_slice());
        index.clear();
        reference.clear();
        check(&index, &reference);
    }

    /// Single-unit tiles stay inline with no stack storage; promoting,
    /// demoting, reusing freed stacks, and handling high-bit unit ids all
    /// preserve exact order and clone isolation.
    #[cfg(any())]
    fn unit_index_inlines_single_units_and_demotes_stacks() {
        let grid = crate::world::TileGrid::new(6, 4);
        let a = (0, 0);
        let b = (1, 0);
        let c = (2, 0);
        let mut index = UnitIndex::default();

        index.push(&grid, a, 10);
        index.push(&grid, b, 20);
        assert_eq!(index.get(&grid, a), &[10]);
        assert_eq!(index.get(&grid, b), &[20]);
        assert!(index.stacked.is_empty(), "single-unit tiles use no stack");

        // Promoting a tile allocates one stack; cloning isolates it.
        index.push(&grid, a, 11);
        index.push(&grid, b, 21);
        assert_eq!(index.get(&grid, a), &[10, 11]);
        assert_eq!(index.get(&grid, b), &[20, 21]);
        assert_eq!(index.stacked.len(), 2);

        let snapshot = index.clone();
        // Removing back to one unit demotes to inline and trims/reuses stacks.
        index.remove(&grid, a, 10);
        assert_eq!(index.get(&grid, a), &[11]);
        assert_eq!(snapshot.get(&grid, a), &[10, 11]);
        index.remove(&grid, b, 21);
        assert_eq!(index.get(&grid, b), &[20]);
        assert!(index.stacked.is_empty(), "demoted stacks are trimmed");

        // High-bit ids (including u32::MAX) stay valid via the overflow stack.
        let high_a = UnitIndex::STACK_BIT;
        let high_b = u32::MAX;
        index.push(&grid, c, high_a);
        assert_eq!(index.get(&grid, c), &[high_a]);
        index.push(&grid, c, high_b);
        assert_eq!(index.get(&grid, c), &[high_a, high_b]);
        index.remove(&grid, c, high_a);
        assert_eq!(index.get(&grid, c), &[high_b]);
        index.remove(&grid, c, high_b);
        assert_eq!(index.get(&grid, c), &[] as &[u32]);
        assert!(index.stacked.is_empty());
    }
}
