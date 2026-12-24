//! A Rock Band leaves the land of an enemy for last.
//!
//! A soldier that walks onto a band sends it home
//! (`CanRetreatWhenCaptured`), and the tour did not know. Live Deity
//! 20261224T214233Z, a Culture seat at war with Kongo from turn 104: four
//! bands walked into Kongo again and again and stood in our own cities the
//! turn after. They played 4 concerts in turns 108 to 125 while the other
//! Culture seat, at peace with Kongo, played 23. The game offered them stages
//! in lands at peace on most of those turns: 12 to 16 in Ethiopia to turn 116,
//! 8 to 16 in Nubia from turn 114 to 120, 7 or 8 in England to turn 118.
//!
//! Over all recorded games of that day, by where a band ended its turn:
//!
//! | | band-turns | played | back in our city next turn |
//! |---|---:|---:|---:|
//! | land at peace | 112 | 35 | 0 |
//! | enemy land | 24 | 2 | 11 |
//!
//! Only the real game offers a stage in enemy land; the simulator never does,
//! so this changes live play alone.
//!
//! So stages at peace are tried first, in the tour's own order. A stage in
//! enemy land keeps its place only if the band can walk there and play this
//! turn, past the soldiers in its way: they stopped those bands after a tile or
//! two, beside a stage two or three tiles off. With no other stage left the
//! band goes there as before.

use crate::ai::BasicAi;
use crate::game::Game;
use crate::Pos;
use std::collections::BTreeSet;

impl BasicAi {
    /// `ranked`, with the stages in enemy land the band cannot play this turn
    /// moved behind all the others.
    pub(crate) fn rock_band_enemy_land_last(
        g: &Game,
        pid: usize,
        uid: u32,
        ranked: Vec<Pos>,
    ) -> Vec<Pos> {
        let last = Self::rock_band_enemy_stages_out_of_reach(g, pid, uid, &ranked);
        if last.is_empty() {
            return ranked;
        }
        let (mut open, enemy): (Vec<Pos>, Vec<Pos>) =
            ranked.into_iter().partition(|stage| !last.contains(stage));
        open.extend(enemy);
        open
    }

    /// The stages in enemy land where the band cannot arrive this turn with
    /// movement left, which a concert needs.
    pub(crate) fn rock_band_enemy_stages_out_of_reach(
        g: &Game,
        pid: usize,
        uid: u32,
        stages: &[Pos],
    ) -> BTreeSet<Pos> {
        let mut enemy: BTreeSet<Pos> = stages
            .iter()
            .copied()
            .filter(|stage| {
                Self::band_venue_host(g, *stage).is_some_and(|host| g.is_at_war(pid, host))
            })
            .collect();
        if enemy.is_empty() {
            return enemy;
        }
        if let Some(band) = g.units.get(&uid).filter(|unit| unit.moves_left > 0.0) {
            enemy.remove(&band.pos);
        }
        for (stage, left) in g.approach_arrivals(uid) {
            if left > 0.0 {
                enemy.remove(&stage);
            }
        }
        enemy
    }
}

#[cfg(test)]
mod tests;
