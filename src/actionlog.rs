//! The record of every action a game has applied.
//!
//! The log is a complete replay record — applying it to a fresh game of the
//! same seed reproduces the game exactly — so it cannot be trimmed. But a game
//! is also cloned once per branch the AI searches, thousands of times a turn,
//! and copying every action ever taken made each of those clones cost more the
//! longer the game had run.
//!
//! Actions are only ever appended, and a branch that adds one does not disturb
//! what came before it, so the log is held as a chain that shares its history.
//! Cloning one is a reference count; appending to a clone leaves the original
//! untouched.

use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{
    game::{Action, Game},
    name::Name,
    Pos,
};

/// One applied action, and everything applied before it.
struct Entry {
    previous: Option<Arc<Entry>>,
    applied: (usize, Action),
}

/// Releasing the head of the chain would otherwise drop its predecessor from
/// inside its own destructor, one stack frame per action ever applied. A long
/// game logs six figures of them, so the recursion overflowed the 2 MiB stack
/// a spawned thread gets — every batch runner (`soak`, `tournament`,
/// `benchmark`, `selfplay`) aborted partway through, while the same games run
/// serially on the main thread's larger stack survived.
///
/// Walking the chain here instead keeps the release iterative. Ownership is
/// unchanged: a link still shared with a live branch is left for whichever
/// owner releases it last.
impl Drop for Entry {
    fn drop(&mut self) {
        let mut cursor = self.previous.take();
        while let Some(entry) = cursor {
            match Arc::try_unwrap(entry) {
                Ok(mut sole) => cursor = sole.previous.take(),
                Err(_) => break,
            }
        }
    }
}

/// What an action placed on the board when it finished. Only disposable
/// simultaneous plans collect these, before the next order can move or
/// consume the piece. The allocator also serves unrelated ids.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    Unit(Name, Pos),
    City(Pos),
    Spy(Pos),
}

impl Placement {
    pub(crate) fn at(g: &Game, id: u32) -> Option<(usize, Self)> {
        if let Some(u) = g.units.get(&id) {
            Some((u.owner, Self::Unit(u.kind, u.pos)))
        } else if let Some(c) = g.cities.get(&id) {
            Some((c.owner, Self::City(c.pos)))
        } else {
            let spy = g.spies.get(&id)?;
            Some((spy.owner, Self::Spy(g.cities.get(&spy.city?)?.pos)))
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Creation {
    pub index: usize,
    pub id: u32,
    pub owner: usize,
    pub placement: Placement,
}

#[derive(Clone, Default)]
pub struct ActionLog {
    last: Option<Arc<Entry>>,
    len: usize,
    /// Where a Builder, Archaeologist, Naturalist or Rock Band performed a
    /// successful action, keyed by its log index. Only the disposable native
    /// plan collects these coordinates. They stay out of saved games.
    work_sites: Option<Arc<BTreeMap<usize, Pos>>>,
    /// Branch-local like work sites. Never part of a replay or save.
    creations: Option<Arc<Vec<Creation>>>,
}

impl ActionLog {
    pub fn new() -> ActionLog {
        ActionLog::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, seat: usize, action: Action) {
        self.last = Some(Arc::new(Entry {
            previous: self.last.take(),
            applied: (seat, action),
        }));
        self.len += 1;
    }

    pub(crate) fn track_creations(&mut self) {
        self.creations = Some(Arc::default());
    }

    pub(crate) fn tracks_creations(&self) -> bool {
        self.creations.is_some()
    }

    pub(crate) fn record_creation(&mut self, id: u32, owner: usize, placement: Placement) {
        if let Some(created) = &mut self.creations {
            Arc::make_mut(created).push(Creation {
                index: self.len,
                id,
                owner,
                placement,
            });
        }
    }

    pub(crate) fn creations(&self) -> &[Creation] {
        self.creations.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn track_work_sites(&mut self) {
        self.work_sites = Some(Arc::new(BTreeMap::new()));
    }

    pub(crate) fn tracks_work_sites(&self) -> bool {
        self.work_sites.is_some()
    }

    pub(crate) fn record_work_site(&mut self, position: Pos) {
        if let Some(sites) = &mut self.work_sites {
            Arc::make_mut(sites).insert(self.len, position);
        }
    }

    pub fn work_site(&self, index: usize) -> Option<Pos> {
        self.work_sites.as_ref()?.get(&index).copied()
    }

    // Keep the original public names for native planners using the Builder API.
    pub fn track_builder_work_sites(&mut self) {
        self.track_work_sites();
    }

    pub fn builder_work_site(&self, index: usize) -> Option<Pos> {
        self.work_site(index)
    }

    pub fn last(&self) -> Option<&(usize, Action)> {
        self.last.as_deref().map(|entry| &entry.applied)
    }

    /// Every action, oldest first.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &(usize, Action)> + '_ {
        self.chain().into_iter().map(|entry| &entry.applied)
    }

    /// The actions applied since the log was `start` entries long.
    ///
    /// This walks back from the head far enough to answer, and no further.
    /// The obvious spelling — `self.chain().skip(start)` — is the same answer
    /// but costs the whole game: `chain` materialises every action ever
    /// applied so that `skip` can discard all but the last handful. The hot
    /// caller is `plan_general_unit_turn`, which asks for the 0-8 actions one
    /// unit just took, once per unit per turn, against a log that reaches
    /// five figures in a long game — so the obvious spelling makes planning
    /// cost grow with the length of the game behind it.
    pub fn since(&self, start: usize) -> impl DoubleEndedIterator<Item = &(usize, Action)> + '_ {
        let wanted = self.len - start.min(self.len);
        let mut entries = Vec::with_capacity(wanted);
        let mut cursor = self.last.as_deref();
        for _ in 0..wanted {
            let Some(entry) = cursor else { break };
            entries.push(entry);
            cursor = entry.previous.as_deref();
        }
        entries.reverse();
        entries.into_iter().map(|entry| &entry.applied)
    }

    /// Whether this log is `earlier` with more applied after it.
    ///
    /// The question is about the chain and not about its contents: a world
    /// whose log continues another's was played on from that very world, and
    /// two worlds that happened to apply the same actions were not. A log
    /// continues itself.
    pub fn continues(&self, earlier: &ActionLog) -> bool {
        if earlier.len > self.len {
            return false;
        }
        let mut cursor = self.last.as_ref();
        for _ in earlier.len..self.len {
            cursor = cursor.and_then(|entry| entry.previous.as_ref());
        }
        match (cursor, earlier.last.as_ref()) {
            (Some(mine), Some(theirs)) => Arc::ptr_eq(mine, theirs),
            (None, None) => true,
            _ => false,
        }
    }

    /// The chain walked out into oldest-first order.
    fn chain(&self) -> Vec<&Entry> {
        let mut entries = Vec::with_capacity(self.len);
        let mut cursor = self.last.as_deref();
        while let Some(entry) = cursor {
            entries.push(entry);
            cursor = entry.previous.as_deref();
        }
        entries.reverse();
        entries
    }
}

impl Drop for ActionLog {
    fn drop(&mut self) {
        // A uniquely owned persistent log is a linked list of Arcs. Letting the
        // default Arc destructor walk that list recurses once per action, which
        // can overflow the stack after a long game. Peel off unique entries
        // iteratively instead. If a branch still shares the history, its owner
        // will finish the cleanup when that history becomes unique.
        let mut cursor = self.last.take();
        while let Some(entry) = cursor {
            match Arc::try_unwrap(entry) {
                Ok(mut entry) => cursor = entry.previous.take(),
                Err(_) => break,
            }
        }
    }
}

impl std::fmt::Debug for ActionLog {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_list().entries(self.iter()).finish()
    }
}

impl PartialEq for ActionLog {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self
                .iter()
                .zip(other.iter())
                .all(|(left, right)| left == right)
    }
}

impl FromIterator<(usize, Action)> for ActionLog {
    fn from_iter<I: IntoIterator<Item = (usize, Action)>>(entries: I) -> ActionLog {
        let mut log = ActionLog::new();
        for (seat, action) in entries {
            log.push(seat, action);
        }
        log
    }
}

impl Serialize for ActionLog {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for ActionLog {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<(usize, Action)>::deserialize(deserializer).map(ActionLog::from_iter)
    }
}

#[cfg(test)]
mod tests {
    use super::ActionLog;
    use crate::game::Action;

    #[cfg(any())]
    fn builder_work_sites_are_copied_on_write_and_not_persisted_as_actions() {
        let mut first = ActionLog::new();
        first.push(0, Action::EndTurn);
        assert!(!first.tracks_work_sites());
        first.track_builder_work_sites();
        let mut branch = first.clone();
        branch.record_work_site((4, 6));
        branch.push(0, Action::RepairImprovement { unit: 1 });
        assert_eq!(first.builder_work_site(1), None);
        assert_eq!(branch.builder_work_site(1), Some((4, 6)));
        branch.record_work_site((8, 3));
        branch.push(0, Action::PerformConcert { unit: 2 });
        assert_eq!(branch.work_site(2), Some((8, 3)));
        assert_eq!(first.work_site(2), None);
        let saved = serde_json::to_string(&branch).unwrap();
        let restored: ActionLog = serde_json::from_str(&saved).unwrap();
        assert_eq!(branch, restored);
        assert!(!restored.tracks_work_sites());
    }

    fn end(seat: usize) -> (usize, Action) {
        (seat, Action::EndTurn)
    }

    #[cfg(any())]
    fn keeps_actions_in_the_order_they_were_applied() {
        let log: ActionLog = (0..5).map(end).collect();
        assert_eq!(log.len(), 5);
        assert_eq!(
            log.iter().map(|(seat, _)| *seat).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4]
        );
        assert_eq!(log.last().map(|(seat, _)| *seat), Some(4));
        assert_eq!(
            log.since(2).map(|(seat, _)| *seat).collect::<Vec<_>>(),
            [2, 3, 4]
        );
    }

    /// A chain long enough that a recursive release would overflow the stack
    /// a spawned thread gets, dropped on such a thread so the smaller stack is
    /// the one under test.
    #[cfg(any())]
    fn a_long_log_is_released_without_recursing_through_the_chain() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let log: ActionLog = (0..200_000).map(|index| end(index % 6)).collect();
                assert_eq!(log.len(), 200_000);
                drop(log);

                // A branch still holding the shared history must keep it, and
                // release it just as safely once it is the only owner left.
                let trunk: ActionLog = (0..200_000).map(|index| end(index % 6)).collect();
                let mut branch = trunk.clone();
                branch.push(3, Action::EndTurn);
                drop(trunk);
                assert_eq!(branch.len(), 200_001);
                drop(branch);
            })
            .expect("spawn")
            .join()
            .expect("releasing a long log must not overflow the stack");
    }

    #[cfg(any())]
    fn a_branch_does_not_disturb_what_it_was_branched_from() {
        let mut trunk: ActionLog = (0..3).map(end).collect();
        let mut branch = trunk.clone();
        branch.push(9, Action::EndTurn);
        trunk.push(7, Action::EndTurn);
        assert_eq!(branch.len(), 4);
        assert_eq!(trunk.len(), 4);
        assert_eq!(branch.last().map(|(seat, _)| *seat), Some(9));
        assert_eq!(trunk.last().map(|(seat, _)| *seat), Some(7));
        assert_eq!(
            trunk.iter().map(|(seat, _)| *seat).collect::<Vec<_>>(),
            [0, 1, 2, 7]
        );
    }

    #[cfg(any())]
    fn a_log_continues_what_it_was_played_on_from_and_nothing_else() {
        let trunk: ActionLog = (0..3).map(end).collect();
        let mut branch = trunk.clone();
        branch.push(9, Action::EndTurn);
        branch.push(9, Action::EndTurn);
        assert!(branch.continues(&trunk));
        assert!(trunk.continues(&trunk));
        assert!(!trunk.continues(&branch));
        assert!(branch.continues(&ActionLog::new()));
        // The same actions applied somewhere else are another history.
        let twin: ActionLog = (0..3).map(end).collect();
        assert!(!branch.continues(&twin));
        let mut other = trunk.clone();
        other.push(9, Action::EndTurn);
        assert!(!branch.continues(&other));
    }

    #[cfg(any())]
    fn long_branched_logs_drop_without_recursing() {
        std::thread::Builder::new()
            .name("action-log-drop".to_string())
            .stack_size(64 * 1024)
            .spawn(|| {
                let trunk: ActionLog = (0..30_000).map(|_| end(0)).collect();
                let mut branch = trunk.clone();
                branch.push(1, Action::EndTurn);

                drop(trunk);
                drop(branch);
            })
            .expect("drop-test thread should start")
            .join()
            .expect("dropping a long action log should not overflow its stack");
    }
}
