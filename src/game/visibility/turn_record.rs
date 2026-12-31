//! What the seat that is acting has seen so far this turn.
//!
//! The page keeps that ground lit until End Turn, with the units of other seats as they were
//! last seen on it (`PlayerAside::turn_visible` and `turn_units`). Every action reports the
//! seat's whole sight again, and every step what the walker saw on the way. Nearly all of it is
//! written down already. So a pass leaves the ground it covered and what the board was like
//! then, and while that holds the next pass looks at new ground alone. Once it does not, all
//! ground is new.

use super::*;
use std::cell::{Cell, OnceCell};

/// The ground on which every unit of another seat is written down as it stands, and what has to
/// be as it was for that to hold.
#[derive(Clone, Default)]
pub(in crate::game) struct TurnRecord {
    ground: TileBits,
    /// The world turn of these passes, if there was one.
    pub(in crate::game) turn: Option<u32>,
    /// How many tiles the map had.
    tiles: usize,
    /// `Units::foreign_epoch_for` the seat.
    others: u64,
    /// `Game::detection_mark`, if a unit in sight of these passes has to be detected to be seen.
    detection: Option<u64>,
    /// Every tile where a unit on record was last seen, while there are `units` of them on
    /// record. Whoever else writes one down adds it.
    posts: TileBits,
    units: usize,
}

impl TurnRecord {
    pub(super) fn forget(&mut self) {
        self.turn = None;
    }
}

/// Where a unit is seen: an aircraft on patrol is over the tile that it guards.
#[inline]
fn seen_at(unit: &Unit) -> Pos {
    unit.air_patrol_pos.unwrap_or(unit.pos)
}

/// `CIVVIS_TURN_VIS_AUDIT=1` compares every pass with one over all units of the board.
fn audits_turn_records() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("CIVVIS_TURN_VIS_AUDIT").is_ok_and(|value| value != "0" && !value.is_empty())
    })
}

impl Game {
    /// Retain every visibility frame acquired by the player who is currently
    /// acting, including rival units that have since fallen back under fog.
    /// Other seats continue to expose only their exact current sight: their
    /// previous player turn has ended, even if the world turn has not.
    #[inline(never)]
    pub(super) fn record_turn_visibility(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
    ) {
        if !self.track_fog_memory
            || pid != self.current
            || pid >= self.players.len()
            || !self.players[pid].is_major()
        {
            return;
        }
        // On a disposable seat planning view (`PlanningRole::Seat`), no AI
        // pass or game rule ever reads `turn_units` (only spectator
        // observations read it). Keep `turn_visible` exact because opening
        // rules (`scout_first`, `monument_opens_the_city`) do consult it.
        if self.planning_role != PlanningRole::Seat {
            let anew = audits_turn_records().then(|| self.contacts_anew(pid, visible));
            self.record_contacts(pid, visible, span);
            assert!(
                anew.is_none_or(|anew| anew == self.players[pid].turn_units),
                "seat {pid} has other units on record than it sees on turn {}",
                self.turn
            );
        }
        self.record_ground(pid, visible, span);
    }

    /// Adds the ground in sight to what the seat has seen this turn.
    fn record_ground(&mut self, pid: usize, visible: &TileBits, span: (usize, usize)) {
        let seat = &self.players[pid];
        if seat.turn_visible_bits.len == seat.turn_visible.len()
            && visible.is_subset_of_span(&seat.turn_visible_bits.bits, span.0, span.1)
        {
            return;
        }
        let tiles = &self.map.tiles;
        let player = self.players.sight_mut(pid).memory();
        let (union, known) = (player.turn_visible, player.turn_visible_bits);
        if known.len != union.len() {
            known.bits = TileBits::with_capacity(tiles.len());
            // An empty set is not read: that would have it keep its order from then on.
            if !union.is_empty() {
                for index in union.iter().filter_map(|pos| tiles.index_of(*pos)) {
                    known.bits.insert(index);
                }
            }
        }
        union.extend(tiles.positions_except(visible, Some(&known.bits)));
        known.bits.union_with_span(visible, span.0, span.1);
        known.len = union.len();
    }

    /// Writes down the units of other seats on the ground in sight, and strikes out those that
    /// were last seen there and are not in sight any more.
    fn record_contacts(&mut self, pid: usize, visible: &TileBits, span: (usize, usize)) {
        let seat = &self.players[pid];
        // End Turn empties the record, which the size of the ground tells.
        let kept = seat.turn_visible_bits.len == seat.turn_visible.len();
        let last = (self.remembered_under.get(pid))
            .map(|under| &under.turn_record)
            .filter(|last| kept && self.turn_record_stands(pid, last));
        let known = last.map(|last| &last.ground);
        if known.is_some_and(|known| visible.is_subset_of_span(known, span.0, span.1)) {
            return;
        }
        let stood = last.is_some();
        let tiles = &self.map.tiles;
        let in_sight = |pos: Pos| (tiles.index_of(pos)).filter(|&index| visible.contains(index));
        let is_new = |pos: Pos| {
            in_sight(pos).is_some_and(|index| known.is_none_or(|known| !known.contains(index)))
        };
        let classes = UnitVisionTable::get(&self.rules);
        let detects = Cell::new(last.is_some_and(|last| last.detection.is_some()));
        let viewers = OnceCell::new();
        let made_out = |unit: &Unit| {
            if !classes.is_naval_raider(unit.kind) && !classes.promo_has_camouflage(unit) {
                return true;
            }
            detects.set(true);
            self.unit_detected_by(unit, pid)
                || (viewers.get_or_init(|| self.visibility_viewers(pid)).iter())
                    .any(|&viewer| viewer != pid && self.unit_detected_by(unit, viewer))
        };

        let mut changed: Vec<Unit> = Vec::new();
        let mut write_down = |unit: &Unit| {
            if unit.owner != pid && made_out(unit) && seat.turn_units.get(&unit.id) != Some(unit) {
                changed.push(unit.clone());
            }
        };
        let posts = last
            .filter(|last| last.units == seat.turn_units.len())
            .map(|last| &last.posts);
        let mut may_be_gone = posts.is_none();
        for index in visible.iter_except(known) {
            may_be_gone |= posts.is_some_and(|posts| posts.contains(index));
            let here = self.occ.get_index(index).iter();
            here.filter_map(|uid| self.units.get(uid))
                .filter(|unit| unit.air_patrol_pos.is_none())
                .for_each(&mut write_down);
        }
        if !self.air_patrols().is_empty() {
            (self.units.values())
                .filter(|unit| unit.air_patrol_pos.is_some_and(is_new))
                .for_each(&mut write_down);
        }
        let on_record = may_be_gone.then(|| seat.turn_units.iter());
        let gone: Vec<u32> = (on_record.into_iter().flatten())
            .filter(|(_, unit)| is_new(seen_at(unit)))
            .filter(|(id, _)| {
                !self.units.get(id).is_some_and(|unit| {
                    unit.owner != pid && in_sight(seen_at(unit)).is_some() && made_out(unit)
                })
            })
            .map(|(&id, _)| id)
            .collect();

        let detection = detects.get().then(|| self.detection_mark());
        let knows_posts = posts.is_some();
        let mut new_posts: Vec<usize> = (changed.iter())
            .filter_map(|unit| tiles.index_of(seen_at(unit)))
            .collect();
        if !changed.is_empty() || !gone.is_empty() {
            let units = self.players.sight_mut(pid).memory().turn_units;
            for id in &gone {
                units.remove(id);
            }
            units.extend(changed.into_iter().map(|unit| (unit.id, unit)));
        }
        if self.remembered_under.len() < self.players.len() {
            self.remembered_under
                .resize_with(self.players.len(), || Arc::new(MemoryUnder::default()));
        }
        let on_record = &self.players[pid].turn_units;
        if !knows_posts {
            let place = |unit: &Unit| self.map.tiles.index_of(seen_at(unit));
            new_posts = on_record.values().filter_map(place).collect();
        }
        let record = &mut Arc::make_mut(&mut self.remembered_under[pid]).turn_record;
        record.units = on_record.len();
        if !knows_posts {
            record.posts = TileBits::with_capacity(self.map.tiles.len());
        }
        for index in new_posts {
            record.posts.insert(index);
        }
        if stood {
            record.ground.union_with_span(visible, span.0, span.1);
        } else {
            record.ground.clone_from(visible);
        }
        record.turn = Some(self.turn);
        record.tiles = self.map.tiles.len();
        record.others = self.units.foreign_epoch_for(pid);
        record.detection = detection;
    }

    /// Whether the units on the ground of `last` are still as its passes found them.
    fn turn_record_stands(&self, pid: usize, last: &TurnRecord) -> bool {
        last.turn == Some(self.turn)
            && last.tiles == self.map.tiles.len()
            && last.others == self.units.foreign_epoch_for(pid)
            && (last.detection).is_none_or(|mark| mark == self.detection_mark())
    }

    /// All that tells whether a raider or a camouflaged unit is made out: where the seat's own
    /// units stand, whom it shares sight with, and what they see.
    fn detection_mark(&self) -> u64 {
        vision_key(&[
            self.map.tiles.epoch(),
            self.cities.generation(),
            self.players.epoch_beyond_sight(),
            self.host_observed.len() as u64,
            self.units.sight_epoch(),
        ])
    }

    /// The units on record after a pass over `visible`, worked out from every unit of the board.
    fn contacts_anew(&self, pid: usize, visible: &TileBits) -> BTreeMap<u32, Unit> {
        let in_sight = |unit: &Unit| {
            (self.map.tiles.index_of(seen_at(unit))).is_some_and(|index| visible.contains(index))
        };
        let viewers = self.visibility_viewers(pid);
        let made_out =
            |unit: &Unit| (viewers.iter()).any(|&viewer| self.unit_detected_by(unit, viewer));
        let under_fog = (self.players[pid].turn_units.values()).filter(|unit| !in_sight(unit));
        let seen = (self.units.values())
            .filter(|unit| unit.owner != pid && in_sight(unit) && made_out(unit));
        (under_fog.chain(seen))
            .map(|unit| (unit.id, unit.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests;
