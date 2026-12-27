//! `weather-damage-is-not-a-siege`: a city that lost health while nothing on
//! the board could have struck it is not under siege.
//!
//! **Why (hot seat `duel-dev-20261129T0248Z`, seat 1, Japan, 2026-11-29).**
//! Kyoto was founded on turn 2 beside the Tone River. Civilization VI's own
//! `Logs/Game_RandomEvents.csv` reads `3, FLOOD, Severity = 1, Tone River,
//! Floodplain at: (14 - 13)` and the same line on turn 5, and the seat's state
//! frames read the city at 0, 46, 26, 45, 25 and 5 damage on turns 2-7 and its
//! Warrior at 100, 55, then 32 hit points. On every one of those frames the
//! export's `hostiles` and `rivals` were empty: the seat had met nobody and was
//! at war with no one. `garrison-under-fire` takes lost city health as proof of
//! a siege "even when fog hides the attackers" (`BasicAi::besieged_city_item`),
//! so on turn 3 the decider wrote "Kyoto pauses scout for warrior | under fire
//! or facing a confirmed siege with 46 combined city/wall health missing", and
//! on turn 7, with 5 health missing, "Kyoto starts warrior". The river capital
//! lost its Scout and built two Warriors in its first eight turns because of
//! the weather.
//!
//! **The rule.** With the gene on, lost health stops proving a siege only
//! when every way the board knows of dealing it is absent:
//!
//! 1. the seat is at war with no major civilization and no city-state (a war
//!    keeps the old reading whatever is in sight: a siege piece, a ship or an
//!    aircraft can fire from fog, as Rome's t115 did);
//! 2. no foreign soldier of any owner, at war or not, stands within
//!    [`DAMAGE_WITNESS_RADIUS`] tiles of the city;
//! 3. no barbarian or Free Cities soldier (both are always at war with us)
//!    stands within [`HOME_THREAT_RADIUS`] tiles, and no barbarian camp, land
//!    or naval, is known within [`HOME_CAMP_RADIUS`].
//!
//! The original Uppsala siege (at war, attackers at range 1-2) and a hidden
//! range-3 gun in a real war both keep the defender: the war alone holds them.
//! Damaged walls keep their own proof (`walls_need_local_defense`: an armed
//! enemy within its reach). Every caller of `besieged_city_item` (the
//! production handoff, the emergency Gold purchase, the empty-queue pick, the
//! builder and sanctuary guards) reads the same answer. Off, nothing is read.

use super::{BasicAi, HOME_CAMP_RADIUS, HOME_THREAT_RADIUS};
use crate::game::Game;
use crate::think;

/// Any foreign soldier this close to a damaged city keeps the siege reading,
/// whatever the war state says: three tiles is the longest direct-fire reach
/// on the board (Artillery, Rocket Artillery, a Battleship), and every Ancient
/// and Classical attacker strikes from one or two.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn DAMAGE_WITNESS_RADIUS() -> i32 { crate::ai::knobs::i(400, 3) }

impl BasicAi {
    /// `weather-damage-is-not-a-siege`: whether the board holds anybody who
    /// could have taken this city's health. Always true with the gene off, so
    /// lost health keeps proving a siege exactly as before.
    pub(super) fn city_damage_has_a_possible_attacker(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        if !self.weather_damage_is_not_a_siege {
            return true;
        }
        let Some(city) = g.cities.get(&cid) else {
            return true;
        };
        let at_war = g
            .players
            .iter()
            .any(|player| player.id != pid && !player.is_barbarian && g.is_at_war(pid, player.id));
        if at_war {
            return true;
        }
        let soldier_near = g.units.values().any(|unit| {
            if unit.owner == pid
                || g.same_team(pid, unit.owner)
                || g.rules.units[unit.kind].class != "military"
            {
                return false;
            }
            let always_hostile = g
                .players
                .get(unit.owner)
                .is_some_and(|owner| owner.is_barbarian);
            let reach = if always_hostile {
                HOME_THREAT_RADIUS
            } else {
                DAMAGE_WITNESS_RADIUS()
            };
            g.wdist(unit.pos, city.pos) <= reach
        });
        if soldier_near {
            return true;
        }
        let camp_near = g
            .barb_camps
            .keys()
            .chain(g.barb_naval_camps.iter())
            .any(|camp| g.wdist(*camp, city.pos) <= HOME_CAMP_RADIUS);
        if camp_near {
            return true;
        }
        think!(self.journal, Economy, Detail,
               "{}'s lost health is not read as a siege", city.name;
               "weather-damage-is-not-a-siege: {} city health missing, but the seat is at war \
                with no major or city-state, no foreign soldier stands within {} tiles, no \
                barbarian or Free Cities soldier within {} and no barbarian camp is known within \
                {}; the queue keeps its item",
               200 - city.hp, DAMAGE_WITNESS_RADIUS(), HOME_THREAT_RADIUS, HOME_CAMP_RADIUS);
        false
    }
}

#[cfg(test)]
mod tests;
