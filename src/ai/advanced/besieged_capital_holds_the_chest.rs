//! `besieged-capital-holds-the-chest` (opt-in): while our original capital
//! stands besieged, the treasury buys no Builder, Trader, Settler, building
//! or tile, so the Gold is left for the war: this turn's unit upgrades, and
//! the defender the city-saving buyers can purchase wherever a slot opens.
//!
//! **Why (live Emperor, Immortal and Deity runs of 2026-12-12..13).** In the
//! eight turns before each of 14 original-capital falls (eight standard
//! games, six duels, where the fall is the loss), the seat bought **no**
//! defender, apart from one Line Infantry in another city on the final
//! turn. It bought about 20 other things instead. Builders and Traders were
//! bought into the besieged capital itself 9 times, plus a Library, two
//! Madrasas, a Workshop, a Market, a Granary and two Water Mills elsewhere,
//! while 200-700 Gold sat in the bank:
//! - `civvis-t12-20261213T083022Z` t176: Madrid at 20 of 200 health with
//!   fallen walls, 10 Spanish-front enemy soldiers within three tiles,
//!   437 Gold. The seat bought a Builder in Madrid. It fell at t179.
//! - `civvis-t12-20261213T112237Z` t189 and t192: two Builders bought in a
//!   capital at 20 health behind broken walls. It fell at t197.
//! - `civvis-t12-20261213T151020Z` t133-t137: a Builder and a Trader in the
//!   capital and a Market next door, while Kongo's soldiers closed in, with
//!   306-430 Gold. It fell at t138.
//!
//! The defender buyers could not answer. Civilization VI refuses a
//! land-combat purchase while one of our land soldiers holds the City
//! Center and no free Encampment stands beside it (`Game::purchase_slot_open`).
//! On all 112 of those siege turns the capital's host menu sold no land
//! soldier. So the peacetime buyers, and the baseline buyer's civil and
//! building branches, took the treasury the turn it mattered. Civilians
//! bought into a city ringed by the enemy are captured when they step out,
//! or when the city falls.
//!
//! **What the gene does.** With the gene on, in a turn where our original
//! capital (still ours) reads besieged:
//! - at least [`SIEGE_SOLDIERS`] soldiers or engines of a power at war
//!   with us, barbarians excepted, stand in sight within the capital watch
//!   of `threatened-capital-trains-its-shooters` (soldiers within three
//!   tiles, engines within four); or
//! - the capital has lost health (at most [`SIEGE_HEALTH`] of 200) while
//!   we are at war with a major or city-state, the attackers perhaps out of
//!   sight. A capital whose City Center lies in ruins is not read this way.
//!
//! **A ruined capital (2026-12-23).** A nuclear strike leaves a city at no
//! health, and it heals nothing until its center is repaired, 9 turns later at
//! the earliest. In 15 of 60 logged games the capital stood so for 362 turns
//! in all, and the rule read a siege on each: on 40 of 40 replayed turns the
//! seat held 150 to 1,645 Gold. Without that reading it bought 27 times
//! instead of 13, mostly Builders, which clean the fallout, and Traders. Lost
//! health there tells of the strike, not of an army. Soldiers in sight at its
//! door still hold the chest.
//!
//! In that turn:
//! 1. The peacetime buyers stand down: the opening and backlog Builders,
//!    the idle route's Trader, the Acropolis and production tiles, the
//!    Campus Library and the Archaeologist. The capital watch's Slinger
//!    upgrade still runs.
//! 2. The baseline buyer (`spend_gold`) keeps its barbarian-gap and
//!    wartime military purchases. It skips its Builder, Trader, Settler,
//!    building and tile branches.
//! 3. The worked backlog's Builder purchase (`builders-cover-the-worked-
//!    backlog`, armed live) stands down too. In the replays of `083022Z` t176
//!    and `151020Z` t133 it was the buyer that put the Builder in the
//!    besieged capital.
//!
//! Nothing else changes: the city-saving purchases run before this gate,
//! and the upgrade passes after it read the same bank. Off, nothing
//! changes. Grep the journal for `besieged-capital-holds-the-chest:`.

use super::threatened_capital_trains_its_shooters::CapitalThreat;
use super::*;

/// Enemy soldiers and engines in sight at the capital's door that read
/// as a siege on their own. A lone scout-like passer-by does not.
pub(super) const SIEGE_SOLDIERS: usize = 2;

/// Capital health (of 200) at or below which a war reads as a siege
/// even with the attackers out of sight: bombers and artillery strike from
/// beyond our vision (`civvis-t12-20261213T112237Z` t191-t196: 20 health,
/// broken walls, no enemy soldier in sight).
pub(super) const SIEGE_HEALTH: i32 = 150;

/// At-war major military power ratio above which an outgunned empire saves
/// its wartime Gold chest for defenders instead of leaking it on civil buys.
const WARTIME_CHEST_OUTGUN_RATIO: f64 = 1.15;

/// Surplus multiplier above the strongest legal land defender's Gold price
/// (on top of the wartime reserve) below which an outgunned empire holds
/// civil Gold purchases so the treasury reaches defender/upgrade prices.
const WARTIME_CHEST_DEFENDER_BUFFER: f64 = 1.25;

impl AdvancedAi {
    /// With `besieged-capital-holds-the-chest` or
    /// `wartime-chest-saves-for-defenders` on, whether civil Gold purchases
    /// should stand down this turn so Gold stays available for defenders and
    /// upgrades. `false` with both genes off.
    pub(super) fn besieged_capital_holds_the_chest(&self, g: &Game, pid: usize) -> bool {
        if self.base.minor || self.base.barb {
            return false;
        }
        if self.besieged_capital_holds_the_chest && self.original_capital_besieged(g, pid) {
            return true;
        }
        self.wartime_chest_holds_for_defenders(g, pid)
    }

    fn original_capital_besieged(&self, g: &Game, pid: usize) -> bool {
        let Some(capital) = Self::capital_watch_city(g, pid) else {
            return false;
        };
        if g.cities[&capital].owner != pid {
            return false;
        }
        let reading = Self::capital_threat_reading(g, pid, capital).unwrap_or_default();
        let crowded = reading.soldiers + reading.engines >= SIEGE_SOLDIERS;
        let city = &g.cities[&capital];
        let health = city.hp;
        let struck = health <= SIEGE_HEALTH
            && !city.center_pillaged
            && Self::besieged_capital_at_war(g, pid);
        if !crowded && !struck {
            return false;
        }
        let CapitalThreat { soldiers, engines } = reading;
        think!(self.journal(), Economy, Detail,
            "The treasury holds while {} stands besieged", g.cities[&capital].name;
            "besieged-capital-holds-the-chest: {soldiers} enemy soldier(s) and {engines} engine(s) \
             in sight at its door, {health} of 200 health; no Builder, Trader, Settler, building or \
             tile is bought, {:.0} Gold is kept for the war",
            g.players[pid].gold);
        true
    }

    /// `wartime-chest-saves-for-defenders`: during a major war, hold civil
    /// Gold buys (Builders, Traders, Settlers, buildings, plots) while either
    /// any of our cities stands actively besieged/struck or an at-war major
    /// outguns our army while our treasury is still accumulating toward a
    /// modern defender's price. Military purchases and upgrades remain open.
    fn wartime_chest_holds_for_defenders(&self, g: &Game, pid: usize) -> bool {
        if !self.wartime_chest_saves_for_defenders || !g.at_war_with_a_major(pid) {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.is_empty() {
            return false;
        }
        let besieged_city = city_ids.iter().copied().find(|&cid| {
            let city = &g.cities[&cid];
            let struck = !city.center_pillaged
                && (city.hp <= SIEGE_HEALTH
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 2));
            let crowded = Self::capital_threat_reading(g, pid, cid)
                .is_some_and(|r| r.soldiers + r.engines >= SIEGE_SOLDIERS);
            struck || crowded
        });
        if let Some(cid) = besieged_city {
            think!(self.journal(), Economy, Detail,
                "The wartime treasury holds while {} is under siege", g.cities[&cid].name;
                "wartime-chest-saves-for-defenders: holding civil Gold buys so {:.0} Gold stays \
                 available for defenders and upgrades",
                g.players[pid].gold);
            return true;
        }

        let our_power = g.military_power(pid).max(1.0);
        let strongest_foe = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            })
            .map(|other| g.military_power(other.id))
            .fold(0.0_f64, f64::max);
        let military = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.rules.units[&g.units[uid].kind].class == "military")
            .count();
        if strongest_foe < our_power * WARTIME_CHEST_OUTGUN_RATIO || military >= 2 * city_ids.len()
        {
            return false;
        }
        let Some(defender_price) = Self::strongest_land_defender_gold_price(g, pid, &city_ids)
        else {
            return false;
        };
        let reserve = 40.0 + 10.0 * city_ids.len() as f64;
        if g.players[pid].gold < reserve + defender_price * WARTIME_CHEST_DEFENDER_BUFFER {
            think!(self.journal(), Economy, Detail,
                "The wartime treasury saves for a defender against a stronger foe";
                "wartime-chest-saves-for-defenders: foe power {strongest_foe:.0} vs ours \
                 {our_power:.0}, {:.0} Gold below {:.0} target; holding civil Gold buys",
                g.players[pid].gold,
                reserve + defender_price * WARTIME_CHEST_DEFENDER_BUFFER);
            return true;
        }
        false
    }

    fn strongest_land_defender_gold_price(g: &Game, pid: usize, city_ids: &[u32]) -> Option<f64> {
        let mut best: Option<(f64, f64)> = None;
        for (&name, spec) in &g.rules.units {
            if spec.class != "military"
                || spec.siege
                || spec.promotion_class == "recon"
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            {
                continue;
            }
            let power = spec.strength.max(spec.ranged_attack_strength());
            let item = Item::Unit { unit: name };
            let min_price = city_ids
                .iter()
                .filter(|&&cid| g.can_produce(pid, cid, &item))
                .filter_map(|&cid| g.unit_purchase_cost(pid, cid, &name, "gold"))
                .fold(f64::INFINITY, f64::min);
            if !min_price.is_finite() {
                continue;
            }
            let replace = match best {
                None => true,
                Some((bp, bc)) => {
                    power > bp + 1e-9 || ((power - bp).abs() < 1e-9 && min_price < bc - 1e-9)
                }
            };
            if replace {
                best = Some((power, min_price));
            }
        }
        best.map(|(_, price)| price)
    }

    /// At war with a living major or city-state (the barbarians and free
    /// cities excepted): the war a capital's lost health can come from.
    fn besieged_capital_at_war(g: &Game, pid: usize) -> bool {
        g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_free_city
                && g.is_at_war(pid, other.id)
        })
    }
}

#[cfg(test)]
mod tests;
