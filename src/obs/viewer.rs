//! Whose eyes an observation is written for.

use super::*;
use crate::game::Player;
use std::cell::OnceCell;

/// The seat an observation is about, and what it is told of the world.
pub(super) struct Viewer<'a> {
    pub(super) g: &'a Game,
    pub(super) pid: usize,
    /// A spectator above the world, told everything, rather than a seat in it.
    pub(super) omniscient: bool,
    /// Whether somebody plays from this observation, and so wants to know
    /// where each unit could go.
    pub(super) interactive: bool,
    /// The seats this one sees and remembers with, itself among them. Empty
    /// for a spectator.
    watchers: Vec<usize>,
    /// The tiles in sight now. Empty for a spectator: ask [`Self::sees`].
    pub(super) in_sight: BTreeSet<Pos>,
    /// Every tile a seat has ever seen. `None` for a spectator.
    pub(super) explored: Option<BTreeSet<Pos>>,
    /// The board its moves are planned on where that is another: see
    /// [`Self::planning_board`].
    as_seen: OnceCell<Box<Game>>,
}

impl<'a> Viewer<'a> {
    pub(super) fn new(g: &'a Game, pid: usize, omniscient: bool, interactive: bool) -> Self {
        let mut viewer = Self {
            g,
            pid,
            omniscient,
            interactive,
            watchers: Vec::new(),
            in_sight: BTreeSet::new(),
            explored: None,
            as_seen: OnceCell::new(),
        };
        if !omniscient {
            viewer.watchers = g.visibility_viewers(pid).into_iter().collect();
            viewer.in_sight = g.player_visibility(pid);
            let mut explored = g.players[pid].explored.to_btree();
            for seat in viewer.watching_seats().filter(|seat| seat.id != pid) {
                explored.extend(seat.explored.iter().copied());
            }
            viewer.explored = Some(explored);
        }
        viewer
    }

    /// The board that says where `unit`, one of the seat's own, could go. It leaves out
    /// whom the seat does not see: a shorter reach would tell of them.
    pub(super) fn planning_board(&self, unit: u32) -> &Game {
        if self.omniscient || !self.g.unseen_units_hem_in(unit) {
            return self.g;
        }
        self.as_seen
            .get_or_init(|| Box::new(self.g.without_unseen_units(self.pid)))
    }

    /// The seat itself.
    pub(super) fn player(&self) -> &'a Player {
        &self.g.players[self.pid]
    }

    /// Whether this viewer sees `pos` as it is now.
    pub(super) fn sees(&self, pos: &Pos) -> bool {
        self.omniscient || self.in_sight.contains(pos)
    }

    /// Whether this viewer has ever seen `pos`.
    pub(super) fn has_explored(&self, pos: &Pos) -> bool {
        self.explored
            .as_ref()
            .is_none_or(|explored| explored.contains(pos))
    }

    /// The seats this one sees and remembers with, itself among them.
    pub(super) fn watching_seats(&self) -> impl Iterator<Item = &'a Player> + '_ {
        let g = self.g;
        self.watchers.iter().map(move |&seat| &g.players[seat])
    }

    /// Whether any seat this one sees with can make the unit out.
    pub(super) fn makes_out(&self, unit: u32) -> bool {
        self.watchers
            .iter()
            .any(|&seat| self.g.unit_visible_to(unit, seat))
    }

    /// The document's two sight lists: the tiles in sight, and those with the
    /// ground seen earlier this turn.
    pub(super) fn sight_lists(&self) -> (Value, Value) {
        let (g, pid) = (self.g, self.pid);
        let coordinate = |&(x, y): &Pos| Value::Array(vec![x.into(), y.into()]);
        // The spectator set comes straight from the tile keys. A player's
        // remembered positions still need to be clipped to the current map.
        if self.omniscient {
            let visible = Value::Array(g.map.tiles.keys().map(coordinate).collect());
            return (visible.clone(), visible);
        }
        let on_map = |pos: &&Pos| g.map.tiles.contains_key(pos);
        let visible = Value::Array(
            self.in_sight
                .iter()
                .filter(on_map)
                .map(coordinate)
                .collect(),
        );
        // The sight perimeter uses exact visibility. Until End Turn the acting
        // player also keeps the ground seen earlier this turn, in map order.
        let earlier = &self.player().turn_visible;
        let turn_visible = if g.current == pid && !earlier.is_empty() {
            let both = self.in_sight.union(earlier);
            Value::Array(both.filter(on_map).map(coordinate).collect())
        } else {
            visible.clone()
        };
        (visible, turn_visible)
    }
}
