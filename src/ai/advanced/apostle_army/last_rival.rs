//! The last rival at war gets the whole corps at once.
//!
//! `corps-comes-home-alive` keeps every religious unit out of the reach of a
//! soldier at war with us, one unit at a time. That is right for a lone
//! Apostle and wrong for a corps standing round the last civilization it
//! needs, because the last holdout is the one that stays at war: a war is
//! what lets it condemn us.
//!
//! **Why (Hot Seat, December 24, 2026, `rhai5-ffa-20261224T133025Z`).** From
//! t127 the Religion seat held four of its five rivals and needed only Mali,
//! at war with it since t122. By t148 it had 22 spreaders with 67 charges
//! within six tiles of Mali's cities, and five of Mali's soldiers were in
//! sight. The units walked in on one turn and out on the next: of the 24
//! there at t147, 12 closed in; of the 22 at t148, 17 left. Over 13 turns the
//! boards ordered about eight spreads, and Mali went from none to one of
//! eleven cities. The seat stood one rival at war short of winning for 16 and
//! 22 turns in two earlier matches (`051110Z`, `020803Z`).
//!
//! A condemned unit costs its charges and 250 pressure in each city within
//! six tiles, so a few at a time lose ground and a wave does not: a city
//! flips on our turn, before the soldiers move. So the soldiers of the last
//! rival are no longer steered round while the spreaders within
//! [`PRESS_REACH`] tiles can give, in [`PRESS_TURNS`] turns, at least
//! [`PRESS_COVER`] times the charges that its majority still asks. Below that
//! the corps gathers out of reach as before. Barbarians, rival Apostles and
//! the walk home of a wounded unit keep their rules.

use super::*;
use crate::ai::advanced::adaptive_early_victory::CRUSADE_MAJORS;
use crate::ai::advanced::religion_seat_counts_the_pressure::FlipRows;

/// The spreaders that count toward the wave stand this near a city it needs:
/// two turns' walk.
const PRESS_REACH: i32 = 6;

/// A spreader gives one charge a turn, and the wave has this many turns
/// before the soldiers have thinned it.
const PRESS_TURNS: i32 = 2;

/// Charges the wave can give for each one the majority asks.
const PRESS_COVER: u32 = 2;

/// Minimum two-turn charge wave needed to punch into an under-charted at-war
/// final holdout (`open.len() < owed`), breaking the deadlock where spreaders
/// stay outside enemy border soldiers and neither flip visible cities nor
/// reveal the rest of the rival's interior.
const BREAKTHROUGH_WAVE_MIN: i32 = 12;

/// TRIAL: how far from a unit a person's land is read, and from their cities the corps.
const LAND_RADIUS: i32 = 8;

/// TRIAL: the turns the gathered corps has to turn the majority.
const BLITZ_TURNS: i32 = 3;

/// An unpromoted Apostle's spread (`data/units.json`): its pressure and the
/// share of every other faith's it removes.
const SPREAD: (f64, f64) = (220.0, 0.25);

impl AdvancedAi {
    /// The rival whose soldiers the corps no longer steers round: the only
    /// living major left to convert, at war with us, with a wave of ours
    /// beside it. See the module.
    pub(super) fn last_rival_to_press(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.religion_finishes_majorities
            || !g.victory_conditions.religious
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
        {
            return None;
        }
        let faith = g.players[pid].religion.as_deref()?;
        let mut left = g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.same_team(pid, rival.id)
                && !self.religion_campaign_releases_civ(g, rival.id, faith)
        });
        let rival = left.next()?.id;
        if left.next().is_some() || !g.is_at_war(pid, rival) {
            return None;
        }
        let known: Vec<&crate::game::City> = g
            .cities
            .values()
            .filter(|city| city.owner == rival)
            .collect();
        let held = known
            .iter()
            .filter(|city| g.city_religion(city) == Some(faith))
            .count();
        let count = g
            .observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.city_count)
            .map_or(known.len(), |count| count.max(known.len()));
        let owed = (count / 2 + 1).saturating_sub(held);
        let mut open: Vec<(u32, Pos)> = known
            .iter()
            .filter(|city| g.city_religion(city) != Some(faith))
            .filter_map(|city| {
                let rows = FlipRows::read(g, city, faith)?;
                Some((rows.charges(SPREAD.0, SPREAD.1), city.pos))
            })
            .collect();
        if owed == 0 || open.is_empty() {
            return None;
        }
        let full_majority_visible = open.len() >= owed;
        open.sort_unstable();
        if full_majority_visible {
            open.truncate(owed);
        }
        let asked: u32 = open.iter().map(|(charges, _)| *charges).sum();
        let wave: i32 = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && matches!(unit.kind.as_str(), "missionary" | "apostle")
                    && unit.charges > 0
                    && unit.religion.as_deref() == Some(faith)
                    && open
                        .iter()
                        .any(|(_, city)| g.wdist(unit.pos, *city) <= PRESS_REACH)
            })
            .map(|unit| unit.charges.min(PRESS_TURNS))
            .sum();
        let ready = if full_majority_visible {
            wave as u32 >= PRESS_COVER * asked
        } else {
            wave >= BREAKTHROUGH_WAVE_MIN && wave as u32 >= PRESS_COVER * asked
        };
        ready.then_some(rival)
    }

    /// TRIAL, not for merging. The land of a person we convert that `uid` keeps out of for
    /// now, as if a soldier reached every tile of it: at war unless the corps presses them. At peace
    /// too while the corps still gathers for the last one left.
    fn is_closed_to_us(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if g.is_at_war(pid, rival) {
            return self.last_rival_to_press(g, pid) != Some(rival);
        }
        self.gathers_for(g, pid, rival)
    }

    pub(super) fn closed_land(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<BarbarianCaptureThreat> {
        if !self.corps_comes_home_alive
            || g.players.iter().filter(|p| p.is_major()).count() > CRUSADE_MAJORS
        {
            return None;
        }
        let origin = g.units.get(&uid)?.pos;
        let rival = (g.players.iter())
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .find(|rival| self.converts_a_person(g, pid, rival.id))?
            .id;
        if !self.is_closed_to_us(g, pid, rival) {
            return None;
        }
        let theirs = |pos: &Pos| {
            (g.map.get(*pos).and_then(|tile| tile.owner_city))
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| city.owner == rival)
        };
        let capture_tiles: Vec<Pos> = g
            .map
            .disk(origin, LAND_RADIUS)
            .into_iter()
            .filter(theirs)
            .collect();
        (!capture_tiles.is_empty()).then_some(BarbarianCaptureThreat {
            capture_tiles,
            sea: false,
        })
    }

    /// Whether the corps round `rival`, the last one left and at peace with us, still lacks the
    /// charges to turn its majority within [`BLITZ_TURNS`] turns. Not while too few of its
    /// cities are known: somebody has to find them.
    fn gathers_for(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let Some(faith) = g.players[pid].religion.as_deref() else {
            return false;
        };
        let others_left = g.players.iter().any(|other| {
            other.id != pid
                && other.id != rival
                && other.alive
                && other.is_major()
                && !g.same_team(pid, other.id)
                && !self.religion_campaign_releases_civ(g, other.id, faith)
        });
        if others_left || self.religion_campaign_releases_civ(g, rival, faith) {
            return false;
        }
        let cities = || g.cities.values().filter(|city| city.owner == rival);
        let held = cities()
            .filter(|city| g.city_religion(city) == Some(faith))
            .count();
        let owed = (cities().count() / 2 + 1).saturating_sub(held);
        let mut open: Vec<(u32, Pos)> = cities()
            .filter(|city| g.city_religion(city) != Some(faith))
            .filter_map(|city| {
                let rows = FlipRows::read(g, city, faith)?;
                Some((rows.charges(SPREAD.0, SPREAD.1), city.pos))
            })
            .collect();
        if owed == 0 || open.len() < owed {
            return false;
        }
        open.sort_unstable();
        open.truncate(owed);
        let asked: u32 = open.iter().map(|(charges, _)| *charges).sum();
        let wave: i32 = (g.units.values())
            .filter(|unit| {
                unit.owner == pid
                    && matches!(unit.kind.as_str(), "missionary" | "apostle")
                    && unit.charges > 0
                    && unit.religion.as_deref() == Some(faith)
                    && open
                        .iter()
                        .any(|(_, city)| g.wdist(unit.pos, *city) <= LAND_RADIUS)
            })
            .map(|unit| unit.charges.min(BLITZ_TURNS))
            .sum();
        let wave = wave as u32 * if held > 0 { 2 } else { 1 };
        wave < asked
    }
}

#[cfg(test)]
mod tests;
