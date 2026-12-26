//! `free-capture-comes-first`: at war, a soldier beside an unguarded enemy
//! Settler or Builder takes it before its post, its healing or its scouting,
//! when no enemy soldier is near.
//!
//! **Why.** Walking onto an enemy civilian that no soldier stands on takes
//! it: no fight, no damage, and the unit is ours. In 43 live six-player
//! Deity games against RHAI v5 (2026-12-16 to 12-24, the first state frame
//! of each turn, which is the board the decider reads) an enemy Builder
//! stood alone on its tile next to a soldier of ours that could move, at war
//! with its owner, with no enemy soldier in sight within two tiles and more
//! than two tiles from a city of its owner, 23 times. We took 9. Four of the
//! other 14 stood beside a ship of ours, which cannot walk onto land, so the
//! seat left about ten Builders in 43 games.
//!
//! The capture was always in the soldier's turn, but late in it
//! (`units/military_turn.rs`): a unit the battle planner has claimed, one
//! holding a post, the keeper of a City Center, a wounded unit on its way to
//! heal and a Scout with fog to chart are each given their order before
//! `takes_what_is_near` is asked, and that is where
//! `BasicAi::capture_adjacent_civilian` is called.
//!
//! **What it does.** With the gene on, before any of those, a military unit
//! with [`FREE_CAPTURE_MIN_HP`] health or more walks onto an enemy Settler
//! or Builder one step away when the step is legal and the tile is clear:
//!
//! - no City Center or Encampment at war with us can fire on it;
//! - no soldier at war with us that we can see stands within
//!   [`FREE_CAPTURE_CLEAR_TILES`] of it;
//! - and when the unit is the only soldier in a city of ours, none stands
//!   within [`GARRISON_CLEAR_TILES`] of that city.
//!
//! A Settler we would decline (no site of ours for it) is left, as before. A
//! unit bound to one of our own civilians, a siege's taker and a member of a
//! siege keep their duty. Anything else, a prize with an enemy near
//! included, goes through the turn as it did. Off, nothing here runs.

use super::last_orders::OrderStep;
use super::{AdvancedAi, BasicAi};
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

/// Below this a unit keeps its turn for healing.
pub(super) const FREE_CAPTURE_MIN_HP: i32 = 50;

/// A soldier at war with us this near the prize makes the step a fight, not
/// a pickup: two tiles is a melee unit's walk and a shooter's range.
pub(super) const FREE_CAPTURE_CLEAR_TILES: i32 = 2;

/// The only soldier of a city leaves it for the step when no enemy soldier
/// could reach the city before it is back.
pub(super) const GARRISON_CLEAR_TILES: i32 = 3;

impl AdvancedAi {
    /// Take a free enemy Settler or Builder one step away, ahead of every
    /// other order. `None` with the gene off, at peace, and whenever no such
    /// prize is clear; `Some(true)` when the unit has taken one.
    pub(super) fn free_capture_first_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        decline_settlers: bool,
    ) -> Option<bool> {
        if !self.free_capture_comes_first || g.war_mask_cached(pid) == Some(0) {
            return None;
        }
        let unit = &g.units[&uid];
        if g.rules.units[unit.kind].class != "military"
            || unit.hp < FREE_CAPTURE_MIN_HP
            || unit.moves_left <= 0.0
        {
            return None;
        }
        if self.guard_is_reserved_for_civilian(uid)
            || self.unit_is_reserved(uid)
            || self.assigned_to_a_siege(g, pid, uid)
        {
            return None;
        }
        let origin = unit.pos;
        let (_, std::cmp::Reverse(to)) = g
            .nbrs(origin)
            .into_iter()
            .filter_map(|position| {
                let value = self.free_prize_at(g, pid, position, decline_settlers)?;
                (g.can_move(uid, position) && free_capture_is_clear(g, pid, origin, position))
                    .then_some((value, std::cmp::Reverse(position)))
            })
            .max()?;
        let kind = g.units[&uid].kind.as_str();
        think!(self.journal(), Military, Decision,
               "{kind} {uid} takes the free civilian beside it first";
               "free-capture-comes-first: an enemy Settler or Builder with no soldier on its \
                tile is taken by walking onto it, no enemy soldier we can see stands within \
                {FREE_CAPTURE_CLEAR_TILES} tiles, and the unit's other order waits one step";
               to);
        g.apply(pid, &Action::Move { unit: uid, to }).ok()?;
        self.ordering(OrderStep::CivilianCapture);
        Some(true)
    }

    /// What the best enemy civilian standing at `position` is worth to take:
    /// a Settler above a Builder, as `BasicAi::capture_adjacent_civilian`
    /// ranks them. `None` when there is none we are at war with, or only a
    /// Settler the seat declines.
    fn free_prize_at(
        &self,
        g: &Game,
        pid: usize,
        position: Pos,
        decline_settlers: bool,
    ) -> Option<u8> {
        g.unit_ids_at(position)
            .iter()
            .filter_map(|other| {
                let other = &g.units[other];
                if other.owner == pid || !g.is_at_war(pid, other.owner) {
                    return None;
                }
                match other.kind.as_str() {
                    "settler" => {
                        let from_barbarians =
                            self.base.barbarian_settler_capture && g.barb_pid == Some(other.owner);
                        let wanted = !decline_settlers
                            || (g.players[other.owner].is_major()
                                && self.base.has_practical_settle_site(g, pid));
                        (from_barbarians || wanted).then_some(3)
                    }
                    "builder" => Some(2),
                    _ => None,
                }
            })
            .max()
    }
}

/// Whether stepping from `origin` onto `to` is a pickup and not a fight. See
/// the module for the three conditions.
fn free_capture_is_clear(g: &Game, pid: usize, origin: Pos, to: Pos) -> bool {
    if g.cities.values().any(|city| {
        BasicAi::city_centre_strikes(g, pid, city, to)
            || BasicAi::city_encampment_strikes(g, pid, city, to)
    }) {
        return false;
    }
    let only_soldier_of_a_city = g
        .city_at(origin)
        .is_some_and(|cid| g.cities[&cid].owner == pid)
        && g.unit_ids_at(origin)
            .iter()
            .filter(|other| {
                let other = &g.units[other];
                other.owner == pid && g.rules.units[other.kind].class == "military"
            })
            .count()
            <= 1;
    let sight = g.player_vision_frame(pid);
    !g.units.values().any(|other| {
        other.owner != pid
            && g.is_at_war(pid, other.owner)
            && g.rules.units[other.kind].class == "military"
            && g.sees(&sight, other.pos)
            && (g.wdist(other.pos, to) <= FREE_CAPTURE_CLEAR_TILES
                || (only_soldier_of_a_city && g.wdist(other.pos, origin) <= GARRISON_CLEAR_TILES))
    })
}

#[cfg(test)]
mod tests;
