//! `falling-city-calls-the-field` (opt-in): a city of ours that can fall
//! within two enemy turns is held by every free soldier near enough to come,
//! not only by those already within three tiles.
//!
//! ## Why
//!
//! 76 live six-player games against RHAI v5 at Emperor to Deity, 2026-12-15
//! to 12-22, read from their ledger runs. Over the eight turns before a first
//! city fell the enemies within six tiles of it grew from 2 to 6 while our
//! fighters within three tiles stayed at 3. Six more stood four to eight
//! tiles away, healthy, most with no enemy within four tiles; counting them
//! we outnumbered the attackers in 79% of those sieges.
//!
//! Each siege's last three turns, replayed through `civvis_orders` (198
//! boards): the city hold read "can fall within two enemy turns" on 167, and
//! of 472 healthy idle fighters four to eight tiles out 14% were ordered
//! closer. `defend-force-holds-the-city-2` draws its soldiers from the city's
//! task force and from [`HOLD_RADIUS`] tiles around it. The board sizes that
//! force to the hostile strength in sight, so it is always the size of the
//! party already seen, and the rest of the army is nobody's.
//!
//! ## What the gene does
//!
//! While a held city's capture is near (`city_capture_soon`, the hold's own
//! reading), its candidates include our land soldiers within
//! [`FIELD_CALL_TILES`]. The hold posts those that arrive and marches the
//! rest, and the positions plan leaves them to it, as it does any candidate.
//! Not called:
//! - a soldier standing in another city of ours;
//! - one within [`HOLD_RADIUS`] of another held city, or in another city's
//!   Defend or Relieve force;
//! - one under [`FIELD_CALL_HP`] health;
//! - whoever the hold leaves alone already (`hold_candidate`: siege members,
//!   a civilian's guard, units another pass claimed).
//!
//! Reads only what the hold reads. `Kind::OptIn`; off, or without
//! `defend-force-holds-the-city-2`, nothing here runs.

use super::defend_force_holds_the_city::HOLD_RADIUS;
use super::*;

/// How far a soldier is called from: four turns' walk for foot on open
/// ground, half the median time from the first enemy in sight to the fall.
pub(crate) const FIELD_CALL_TILES: i32 = 8;
/// The health a called soldier needs.
pub(crate) const FIELD_CALL_HP: i32 = 60;

impl AdvancedAi {
    /// The soldiers called from the field to our city `cid` at `at`. `held`
    /// is every city held this turn. Empty with the gene off or while the
    /// city is safe for two enemy turns.
    pub(super) fn field_called_to(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        at: Pos,
        held: &[(u32, Pos)],
    ) -> BTreeSet<u32> {
        if !self.falling_city_calls_the_field || !self.city_capture_soon(g, pid, cid) {
            return BTreeSet::new();
        }
        let elsewhere: BTreeSet<u32> = held
            .iter()
            .filter(|(other, _)| *other != cid)
            .flat_map(|(other, _)| self.hold_force_members(*other))
            .collect();
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !elsewhere.contains(uid))
            .filter(|uid| {
                let unit = &g.units[uid];
                unit.hp >= FIELD_CALL_HP
                    && g.wdist(unit.pos, at) <= FIELD_CALL_TILES
                    && g.city_at(unit.pos).is_none_or(|home| home == cid)
                    && !held
                        .iter()
                        .any(|(other, pos)| *other != cid && g.wdist(unit.pos, *pos) <= HOLD_RADIUS)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
