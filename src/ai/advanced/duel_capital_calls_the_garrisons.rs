//! `duel-capital-calls-the-garrisons` (opt-in): in a duel at war, the
//! Anvil's one-blow rewrite at our original capital calls its members home.
//!
//! `anvil-spares-the-one-blow` trades a ring post where one enemy blow at the
//! top of its roll removes the soldier for the least dangerous open tile
//! within two of the city, or for the tile the soldier stands on. A soldier
//! standing in another city of ours, or far out in the field, reads no danger
//! where it stands, so it keeps its own tile: the board drew it for the
//! capital's Defend row, and it holds a quiet city 4 to 10 tiles away while
//! the capital falls. `spared-soldiers-come-to-the-capital` calls the field
//! soldiers in, but exempts every soldier standing in a city of ours.
//!
//! In a native two-player Domination and Score game the rival's Domination
//! needs exactly one city, our original capital, so the turn it falls is the
//! turn we lose. Every other city is expendable next to it.
//!
//! **Why (live T11/T12 Deity duels, 2026-12-05 00Z to 2026-12-06 17Z).**
//! - 21 of 23 duel losses by Conquest with a state row before the fall. At
//!   the last frame before each fall, a median of 2 of our soldiers stood on
//!   or beside the capital, 0 two to three tiles out, and 8 four or more out.
//!   Of 177 soldiers four or more out, 76 stood in another city of ours.
//! - In the last ten turns before those falls, the rewrite at the capital
//!   handed 271 posts to a member standing in another city of ours and 79 to
//!   one three or more tiles out in the field, against 135 within two.
//! - `civvis-t11-20261206T145517Z` t196-201, Angkor Thom (the duel guard
//!   ranked it first, "force #13 of 7-8"): the rewrite sent a Modern Armor to
//!   Vyadhapura (8 tiles out), another to Bhavapura (6), a Rocket Artillery
//!   to Nagara Jayasri (5) and an Artillery to Yaśodharapura (4), turn after
//!   turn. They sentried there; the capital's walls went from 359 to 106
//!   and it fell at t202.
//!
//! **What the gene does.** With the gene on, in a game
//! `DangerField::native_duel_city_trade` reads as a native duel, at our
//! original capital, while a major is at war with us:
//! 1. The rewrite's stand-off limit is [`CAPITAL_STAND_OFF`], as under
//!    `spared-soldiers-come-to-the-capital`: a member standing farther out is
//!    not offered its own tile, and takes the least dangerous open tile within
//!    two of the capital, or keeps its ring post.
//! 2. A member standing in another city of ours is called in too, unless an
//!    enemy soldier we see stands within [`CONTESTED_RADIUS`] of that city:
//!    then the city is in its own fight and keeps its garrison.
//!
//! The rewrite's other rules are unchanged: the City Center is still filled
//! first, and a member within two keeps its own tile as before. With
//! `anvil-spares-the-one-blow` off there is no rewrite, so nothing changes.
//! Off, nothing changes. Grep the journal for
//! `duel-capital-calls-the-garrisons:`.

use super::battle_planner::DangerField;
use super::*;

/// How near an enemy soldier stands to another city of ours for that city
/// to keep its garrison.
pub(super) const CONTESTED_RADIUS: i32 = 2;

impl AdvancedAi {
    /// With the gene on, at our original capital `cid` in a native duel at
    /// war: the tiles of our other cities that keep their garrison, because
    /// an enemy soldier we see stands within [`CONTESTED_RADIUS`] of them.
    /// `None` with the gene off and everywhere else (the rewrite as it was).
    pub(super) fn duel_garrisons_called(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<BTreeSet<Pos>> {
        if !self.duel_capital_calls_the_garrisons || !DangerField::native_duel_city_trade(g, pid) {
            return None;
        }
        let capital = g.cities.get(&cid)?;
        if !(capital.is_capital && capital.original_owner == pid && capital.owner == pid) {
            return None;
        }
        let at_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
                && g.is_at_war(pid, other.id)
        });
        if !at_war {
            return None;
        }
        let visible = g.player_vision_frame(pid);
        let enemies: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(|unit| g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid))
            .map(|unit| unit.pos)
            .collect();
        Some(
            g.player_city_ids(pid)
                .into_iter()
                .filter(|other| *other != cid)
                .map(|other| g.cities[&other].pos)
                .filter(|pos| {
                    enemies
                        .iter()
                        .any(|enemy| g.wdist(*enemy, *pos) <= CONTESTED_RADIUS)
                })
                .collect(),
        )
    }
}
