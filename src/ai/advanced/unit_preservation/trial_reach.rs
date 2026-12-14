//! A retreat's trial stands share the enemy reaches the move cannot touch.
//!
//! `preserve_unit_actions` picks a withdrawn unit's stand by trying each one:
//! it copies the board, moves the unit (and a companion Settler) there, and
//! forecasts the replies. Each forecast flooded every visible hostile twice
//! over — its strike reach, then its strike reach again from every tile it
//! can reach (`DangerField::second_turn`) — and nothing carried from one
//! trial to the next, although a trial differs from the board it was taken
//! from only where our units moved. On a late production-genome screen that
//! was 9% of all samples (`preserve_unit_actions` 15.5%, `strike_reach_of`
//! 11.4%).
//!
//! [`TrialReach`] reads each hostile once on the loop's starting board and
//! records what the answer read: every tile its floods relaxed, and how far
//! past them its attack looks. A trial keeps the answer unless something it
//! read changed:
//!
//! - **a unit that differs** between the boards (moved, added, removed, or
//!   any field) on or next to a relaxed tile. The floods read other units
//!   only there: stacking on the tile itself, and from the ring around it,
//!   zone of control and the hostile's own support units. A melee target is a
//!   stand's neighbour, and its test reads only that tile. Units do not block
//!   line of sight.
//! - **a map write** (`TileGrid::writes_since`) within the farthest relaxed
//!   tile plus the attack range and one: tile costs, borders, cliffs and
//!   rivers along the floods and one step beyond, and line of sight out to
//!   the range — the radius the per-enemy envelopes use (#5361), one wider.
//! - **anything global**: the turn, the belligerence or city fingerprint the
//!   envelopes key on, a fighter's patrol (it blocks entry anywhere), or a map
//!   history that cannot be followed back. Then every hostile is read fresh.
//!
//! The second turn is kept by piece rather than whole (see [`SecondTurn`]):
//! where the hostile can stand on a fresh turn, and its strike reach from each
//! stand. A whole two-turn reach covers so much ground that a retreat near the
//! front touched it on nearly every trial; each piece reads a small patch, and
//! a trial re-reads only the pieces whose patch it touched. A hostile that
//! itself differs between the boards keeps no piece.
//!
//! Air units are always read fresh: their disk follows the operation origin,
//! not a flood. Nothing is kept on a mirrored board, whose strike reach is
//! the host's. `CIVVIS_TRIAL_REACH_AUDIT=1` re-reads every kept answer and
//! reports any that differ, which is how a missing read gets named.

use std::sync::{Arc, OnceLock};

use super::super::battle_planner::{
    fresh_turn_stands, hostile_in_field, mirrored_board, strike_reach_from,
    strike_reach_from_into_bits, strike_reach_of, strike_reach_reading, widen_to_the_second_turn,
    with_strike_bits, DangerField,
};
use crate::ai::BasicAi;
use crate::fast_map::FastMap;
use crate::game::Game;
use crate::Pos;

thread_local! {
    static READS_SCRATCH: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn audit_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_TRIAL_REACH_AUDIT").is_some())
}

/// What one reading of a hostile read off the board.
#[derive(Clone)]
struct Reads {
    /// Trimmed bitset slice over `TileGrid` indices (`base_word..base_word + words.len()`)
    /// marking every relaxed tile and its neighbours without allocating or sorting
    /// a `Vec<Pos>` per stand.
    base_word: usize,
    words: Box<[u64]>,
    /// Rare off-grid fallback for positions outside `TileGrid::index_of`.
    extra: Vec<Pos>,
    centre: Pos,
    /// How far from `centre` a map write can change the answer.
    radius: i32,
}

impl Reads {
    fn of(g: &Game, centre: Pos, relaxed: &[Pos], range: i32) -> Self {
        let mut farthest = 0i32;
        let word_count = g.map.tiles.len().div_ceil(64);
        let mut extra = Vec::new();
        let (base_word, words) = READS_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.len() < word_count {
                scratch.resize(word_count, 0);
            }
            let mut min_word = usize::MAX;
            let mut max_word = 0usize;
            let mut mark = |idx: usize| {
                let w = idx >> 6;
                scratch[w] |= 1u64 << (idx & 63);
                if w < min_word {
                    min_word = w;
                }
                if w > max_word {
                    max_word = w;
                }
            };
            for &tile in relaxed {
                let d = g.wdist(centre, tile);
                if d > farthest {
                    farthest = d;
                }
                if let Some(idx) = g.map.tiles.index_of(tile) {
                    mark(idx);
                    for &ni in g.map.neighbor_indices(idx).as_slice() {
                        mark(ni as usize);
                    }
                } else {
                    extra.push(tile);
                    for neighbor in g.nbrs(tile) {
                        if let Some(ni) = g.map.tiles.index_of(neighbor) {
                            mark(ni);
                        } else {
                            extra.push(neighbor);
                        }
                    }
                }
            }
            if min_word == usize::MAX {
                (0, Box::<[u64]>::default())
            } else {
                let slice = scratch[min_word..=max_word].to_vec().into_boxed_slice();
                scratch[min_word..=max_word].fill(0);
                (min_word, slice)
            }
        });
        Reads {
            base_word,
            words,
            extra,
            centre,
            radius: farthest + range.max(1) + 1,
        }
    }

    #[inline]
    fn contains(&self, g: &Game, tile: Pos) -> bool {
        if let Some(idx) = g.map.tiles.index_of(tile) {
            let w = idx >> 6;
            if w >= self.base_word {
                if let Some(&word) = self.words.get(w - self.base_word) {
                    if (word >> (idx & 63)) & 1 != 0 {
                        return true;
                    }
                }
            }
        }
        !self.extra.is_empty() && self.extra.contains(&tile)
    }

    fn hold(&self, g: &Game, change: &Change) -> bool {
        change.units.iter().all(|&tile| !self.contains(g, tile))
            && change
                .written
                .iter()
                .all(|tile| g.wdist(*tile, self.centre) > self.radius)
    }
}

/// How a trial board differs from the base board.
struct Change {
    /// Where a unit that differs stood on either board, ascending.
    units: Vec<Pos>,
    /// Every tile written since the base board, ascending.
    written: Vec<Pos>,
}

/// One hostile, read on the base board.
struct Hostile {
    /// `Game::attack_reach` and `strike_reach_of`: what `with_reach` reads.
    flood: Arc<[Pos]>,
    strike: Arc<[Pos]>,
    first: Reads,
    /// Its second turn, by piece. Filled the first time a trial asks.
    second: Option<SecondTurn>,
}

/// One hostile's second turn on the base board, kept by piece, because a
/// retreat trial moves one of our units and touches few of them: where the
/// hostile can stand on a fresh turn, and its strike reach from each of those
/// stands, each beside what it read. A hostile near the front sees a trial
/// touch some of its stands every time, and the rest are kept.
struct SecondTurn {
    /// `fresh_turn_stands` and what that flood read.
    stands: Vec<Pos>,
    stands_read: Reads,
    /// `strike_reach_from` each stand, and what it read.
    from: FastMap<Pos, (Vec<Pos>, Reads)>,
}

/// The hostiles' reaches on the board a retreat loop starts from, kept for
/// the trial boards it takes from that board. See the module header.
pub(super) struct TrialReach {
    pid: usize,
    base: Game,
    /// `base`, lazily cloned on the first second-turn query.
    probe: Option<Game>,
    stamp: (u32, u64, u64),
    chain: u64,
    keep: bool,
    /// `None` for a hostile that is read fresh on every trial (an air unit,
    /// or one the base board does not hold).
    hostiles: FastMap<u32, Option<Hostile>>,
    /// How many hostile reaches a trial kept (first and second turn).
    #[cfg(test)]
    pub(super) kept: usize,
}

impl TrialReach {
    pub(super) fn new(g: &Game, pid: usize) -> Self {
        Self {
            pid,
            base: g.speculative_clone(),
            probe: None,
            stamp: Self::stamp(g),
            chain: g.map.tiles.write_chain(),
            keep: !mirrored_board(g, pid),
            hostiles: FastMap::default(),
            #[cfg(test)]
            kept: 0,
        }
    }

    fn stamp(g: &Game) -> (u32, u64, u64) {
        (
            g.turn,
            BasicAi::envelope_belligerence_fingerprint(g),
            BasicAi::envelope_city_fingerprint(g),
        )
    }

    /// How `trial` differs from the base board, or `None` when that cannot be
    /// told or the difference can reach anything.
    fn change(&self, trial: &Game) -> Option<Change> {
        if !self.keep || Self::stamp(trial) != self.stamp {
            return None;
        }
        let mut written = trial.map.tiles.writes_since(self.chain)?;
        written.sort_unstable();
        written.dedup();
        let mut units = Vec::new();
        let mut matched = 0usize;
        for (id, now) in trial.units.iter() {
            match self.base.units.get(id) {
                Some(was) => {
                    matched += 1;
                    if std::ptr::eq(was, now) || was == now {
                        continue;
                    }
                    if was.air_patrol || now.air_patrol {
                        return None;
                    }
                    units.push(was.pos);
                    units.push(now.pos);
                }
                None => {
                    if now.air_patrol {
                        return None;
                    }
                    units.push(now.pos);
                }
            }
        }
        if matched != self.base.units.len() {
            for (id, was) in self.base.units.iter() {
                if !trial.units.contains_key(id) {
                    if was.air_patrol {
                        return None;
                    }
                    units.push(was.pos);
                }
            }
        }
        units.sort_unstable();
        units.dedup();
        Some(Change { units, written })
    }

    /// One hostile's first-turn reaches on the base board, read once.
    fn hostile(&mut self, id: u32) -> Option<&mut Hostile> {
        if !self.hostiles.contains_key(&id) {
            let read = self.read(id);
            self.hostiles.insert(id, read);
        }
        self.hostiles.get_mut(&id).and_then(Option::as_mut)
    }

    fn read(&self, id: u32) -> Option<Hostile> {
        let g = &self.base;
        let unit = g.units.get(&id)?;
        if g.rules.units[unit.kind].domain.as_deref() == Some("air") {
            return None;
        }
        let (flood, mut relaxed) = g.attack_reach_from_flood(id);
        relaxed.push(unit.pos);
        let strike = strike_reach_reading(g, self.pid, id, Some(&mut relaxed));
        Some(Hostile {
            flood: Arc::from(flood),
            strike: Arc::from(strike),
            first: Reads::of(g, unit.pos, &relaxed, g.unit_attack_range(id)),
            second: None,
        })
    }

    /// One hostile's second turn on the base board, read once, by piece.
    fn second(&mut self, id: u32) -> Option<&SecondTurn> {
        self.hostile(id)?;
        let Self {
            pid,
            base,
            probe,
            hostiles,
            ..
        } = self;
        let hostile = hostiles.get_mut(&id)?.as_mut()?;
        if hostile.second.is_none() {
            let probe = probe.get_or_insert_with(|| base.speculative_clone());
            let centre = base.units[&id].pos;
            let range = base.unit_attack_range(id);
            let mut relaxed = Vec::new();
            let stands = fresh_turn_stands(probe, id, Some(&mut relaxed));
            let stands_read = Reads::of(base, centre, &relaxed, range);
            let mut read = Vec::new();
            let mut from = FastMap::default();
            from.reserve(stands.len());
            for &stand in &stands {
                read.clear();
                let strike = strike_reach_from(probe, *pid, id, stand, Some(&mut read));
                from.insert(stand, (strike, Reads::of(base, stand, &read, range)));
            }
            hostile.second = Some(SecondTurn {
                stands,
                stands_read,
                from,
            });
        }
        hostile.second.as_ref()
    }

    /// `DangerField::with_reach(trial, pid, true)`, keeping each hostile's
    /// reaches where the trial cannot have changed them.
    pub(super) fn first_field(&mut self, trial: &Game) -> DangerField {
        let pid = self.pid;
        let change = self.change(trial);
        let ids: Vec<u32> = trial
            .units
            .values()
            .filter(|unit| hostile_in_field(trial, pid, unit))
            .map(|unit| unit.id)
            .collect();
        let mut hostiles = Vec::with_capacity(ids.len());
        for id in ids {
            let kept = change.as_ref().and_then(|change| {
                let hostile = self.hostile(id)?;
                hostile
                    .first
                    .hold(trial, change)
                    .then(|| (Arc::clone(&hostile.flood), Arc::clone(&hostile.strike)))
            });
            let fresh = || {
                (
                    Arc::<[Pos]>::from(trial.attack_reach(id)),
                    Arc::<[Pos]>::from(strike_reach_of(trial, pid, id)),
                )
            };
            let (flood, strike) = match kept {
                Some(kept) if audit_enabled() => {
                    let fresh = fresh();
                    if fresh.0.as_ref() != kept.0.as_ref() || fresh.1.as_ref() != kept.1.as_ref() {
                        eprintln!(
                            "trial-reach: STALE first-turn reach, seat {pid} hostile {id} turn {}: \
                             kept flood {} strike {}, fresh flood {} strike {}",
                            trial.turn,
                            kept.0.len(),
                            kept.1.len(),
                            fresh.0.len(),
                            fresh.1.len()
                        );
                    }
                    fresh
                }
                Some(kept) => {
                    #[cfg(test)]
                    {
                        self.kept += 1;
                    }
                    kept
                }
                None => fresh(),
            };
            hostiles.push((id, flood, Some(strike)));
        }
        DangerField::from_shared_hostiles(trial, pid, hostiles)
    }

    /// `DangerField::second_turn(trial, pid)`, from `first` (this trial's
    /// [`Self::first_field`]), keeping each hostile's second-turn reach where
    /// the trial cannot have changed it.
    pub(super) fn second_field(&mut self, first: &DangerField, trial: &Game) -> DangerField {
        let pid = self.pid;
        let change = self.change(trial);
        let mut probe: Option<Game> = None;
        DangerField::second_turn_from(first, trial, |id, reach| {
            // The pieces are read around each stand, not around the hostile,
            // so a hostile that itself differs keeps none of them.
            let unchanged = match (trial.units.get(&id), self.base.units.get(&id)) {
                (Some(now), Some(was)) => std::ptr::eq(now, was) || now == was,
                _ => false,
            };
            let kept = match change.as_ref().filter(|_| unchanged) {
                Some(change) => self
                    .second(id)
                    .map(|second| assemble(second, change, trial, &mut probe, pid, id, reach)),
                None => None,
            };
            match kept {
                Some((widened, _kept)) if audit_enabled() => {
                    widen_to_the_second_turn(trial_probe(&mut probe, trial), pid, id, reach);
                    if *reach != widened {
                        eprintln!(
                            "trial-reach: STALE second-turn reach, seat {pid} hostile {id} turn {}: \
                             kept {} tiles, fresh {}",
                            trial.turn,
                            widened.len(),
                            reach.len()
                        );
                    }
                }
                Some((widened, _kept)) => {
                    #[cfg(test)]
                    {
                        self.kept += _kept;
                    }
                    *reach = widened;
                }
                None => widen_to_the_second_turn(trial_probe(&mut probe, trial), pid, id, reach),
            }
        })
    }
}

/// The trial's own copy for whatever must be read fresh on it, made once.
fn trial_probe<'p>(probe: &'p mut Option<Game>, trial: &Game) -> &'p mut Game {
    probe.get_or_insert_with(|| trial.speculative_clone())
}

/// `widen_to_the_second_turn(trial, ..)` from `reach`, assembled from the
/// base board's pieces that the trial left alone and fresh reads of the rest:
/// the stands, if their flood held, and each stand's strike reach, if its read
/// held. Returns the widened reach and how many pieces were kept.
fn assemble(
    second: &SecondTurn,
    change: &Change,
    trial: &Game,
    probe: &mut Option<Game>,
    pid: usize,
    id: u32,
    reach: &[Pos],
) -> (Vec<Pos>, usize) {
    let fresh_stands;
    let stands: &[Pos] = if second.stands_read.hold(trial, change) {
        &second.stands
    } else {
        fresh_stands = fresh_turn_stands(trial_probe(probe, trial), id, None);
        &fresh_stands
    };
    let mut kept = usize::from(std::ptr::eq(stands, second.stands.as_slice()));
    let grid = &trial.map.tiles;
    let tiles = grid.values().as_slice();
    let mut off_grid = false;
    let mut widened = Vec::new();
    with_strike_bits(tiles.len(), |acc| {
        for &pos in reach {
            if let Some(idx) = grid.index_of(pos) {
                acc.mark(idx);
            } else {
                off_grid = true;
            }
        }
        if !off_grid {
            for stand in stands {
                match second
                    .from
                    .get(stand)
                    .filter(|(_, read)| read.hold(trial, change))
                {
                    Some((strike, _)) => {
                        kept += 1;
                        for &pos in strike {
                            if let Some(idx) = grid.index_of(pos) {
                                acc.mark(idx);
                            } else {
                                off_grid = true;
                                break;
                            }
                        }
                    }
                    None => {
                        if !strike_reach_from_into_bits(
                            trial_probe(probe, trial),
                            pid,
                            id,
                            *stand,
                            acc,
                        ) {
                            off_grid = true;
                        }
                    }
                }
                if off_grid {
                    break;
                }
            }
        }
        if !off_grid {
            acc.drain_positions(tiles, &mut widened);
        }
    });
    if !off_grid {
        return (widened, kept);
    }
    let mut kept = usize::from(std::ptr::eq(stands, second.stands.as_slice()));
    let mut widened = reach.to_vec();
    for stand in stands {
        match second
            .from
            .get(stand)
            .filter(|(_, read)| read.hold(trial, change))
        {
            Some((strike, _)) => {
                kept += 1;
                widened.extend_from_slice(strike);
            }
            None => widened.extend(strike_reach_from(
                trial_probe(probe, trial),
                pid,
                id,
                *stand,
                None,
            )),
        }
    }
    trial.map.tiles.sort_positions(&mut widened);
    (widened, kept)
}
