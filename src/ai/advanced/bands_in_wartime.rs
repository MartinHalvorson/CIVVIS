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
//! enemy land the band can still play this turn keeps its place, and with no
//! other stage left the band goes there as before.

use crate::ai::BasicAi;
use crate::game::Game;
use crate::Pos;

impl BasicAi {
    /// `ranked`, with the stages in enemy land the band cannot reach and play
    /// this turn moved behind all the others.
    pub(crate) fn rock_band_enemy_land_last(
        g: &Game,
        pid: usize,
        uid: u32,
        ranked: Vec<Pos>,
    ) -> Vec<Pos> {
        let moves = g.units.get(&uid).map_or(0.0, |unit| unit.moves_left);
        let (mut open, enemy): (Vec<Pos>, Vec<Pos>) = ranked.into_iter().partition(|stage| {
            Self::band_venue_host(g, *stage).is_none_or(|host| !g.is_at_war(pid, host))
                || g.route_distance(uid, *stage, 0)
                    .is_some_and(|steps| (steps as f64) < moves)
        });
        open.extend(enemy);
        open
    }
}

#[cfg(test)]
mod tests;
