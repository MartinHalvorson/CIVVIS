//! `siege-guns-take-a-reachable-post`: a gun an Observation Balloon or a Drone
//! of ours is about to join takes its firing post from the range it will have
//! beside it, out of the city's own reach.
//!
//! **Why.** A Bombard reaches two tiles and a City Center strikes back over
//! the same two; beside a Balloon the Bombard reaches three. The train read a
//! gun's range on the tile it stood on, so a gun whose Balloon was a step
//! behind took a post two tiles from the city, walked out from under the
//! Balloon to reach it, and could not fire on the turn it arrived. Over 57
//! filmed free-for-all seats (`rhai5-ffa-*`, 2026-12-22 to 26):
//! - A gun spent 27 turns two tiles from an enemy city and fired on five of
//!   them; a Balloon stood within five tiles of it on 17. With none near it
//!   lost 32 health a turn.
//! - A gun spent 23 turns three tiles out with a Balloon beside it, fired on
//!   eight, and lost no health on any of them.
//! - `rhai5-ffa-20261225T120025Z`, Malinalco: a Bombard walked in to one and
//!   two tiles on turns 145 and 149, was at 60 and 40 health the next turn and
//!   went home to heal, and the walls lost 9 points in fourteen turns. From
//!   three tiles beside a Balloon the walls went 355, 240, 106 on turns
//!   172-174.
//!
//! **What it does.** While the walls stand, a siege gun with no spotter beside
//! it and one of ours within [`SPOTTER_JOINS_WITHIN`] tiles is posted as if it
//! were there: it stays where it already has the longer shot, else it takes a
//! post at that distance. `BasicAi::siege_support_step` walks the Balloon to
//! the gun nearest the front, so only that gun, or one beside it, counts on
//! it. A gun too far out for either keeps the old search.

use super::*;

/// How far a Balloon may be from the gun it is walking to: its two moves and
/// the tile beside the gun.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SPOTTER_JOINS_WITHIN() -> i32 { crate::ai::knobs::i(1642, 3) }

/// The longer range a gun will have, and the tile its Balloon is walking to
/// when that is another gun's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpottedRange {
    pub(super) range: i32,
    beside: Option<Pos>,
}

impl SpottedRange {
    /// Whether a gun on `pos` will have the Balloon beside it.
    pub(super) fn covers(&self, g: &Game, pos: Pos) -> bool {
        self.beside.is_none_or(|ward| g.wdist(ward, pos) <= 1)
    }
}

/// The range `uid` will have once the Balloon walking to it, or to a gun it can
/// stand beside, arrives. `None` for a gun that has its Balloon already, one
/// with none near, and a city whose walls are down (the Balloon stays put).
pub(super) fn spotted_range(
    g: &Game,
    pid: usize,
    uid: u32,
    city: &CityView,
    posts: &BTreeMap<u32, Pos>,
) -> Option<SpottedRange> {
    let siege_gun = |id: u32| g.rules.units[g.units[&id].kind].promotion_class == "siege";
    if city.wall_hp <= 0 || !siege_gun(uid) {
        return None;
    }
    let here = g.units[&uid].pos;
    let now = g.unit_attack_range(uid).max(1);
    let gives = |id: u32| {
        g.rules.units[g.units[&id].kind]
            .effects
            .get("adjacent_siege_range")
            .map_or(0, |bonus| *bonus as i32)
    };
    let units = g.player_unit_ids(pid);
    let spotters: Vec<u32> = units.iter().copied().filter(|id| gives(*id) > 0).collect();
    if spotters
        .iter()
        .any(|id| g.wdist(g.units[id].pos, here) <= 1)
    {
        return None;
    }
    spotters
        .into_iter()
        .filter_map(|spotter| {
            let from = g.units[&spotter].pos;
            // The gun `siege_support_step` walks this one to.
            let ward = units
                .iter()
                .copied()
                .filter(|id| siege_gun(*id))
                .min_by_key(|id| {
                    let pos = g.units[id].pos;
                    (2 * g.wdist(pos, city.pos) + g.wdist(from, pos), *id)
                })?;
            let ward_pos = posts.get(&ward).copied().unwrap_or(g.units[&ward].pos);
            let beside = (ward != uid).then_some(ward_pos);
            (g.wdist(from, beside.unwrap_or(here)) <= SPOTTER_JOINS_WITHIN()
                && beside.is_none_or(|ward| g.wdist(ward, here) <= SPOTTER_JOINS_WITHIN()))
            .then_some(SpottedRange {
                range: now + gives(spotter),
                beside,
            })
        })
        .max_by_key(|spotted| (spotted.range, spotted.beside.is_none()))
}
