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

impl AdvancedAi {
    /// Read-only siege reading for our original capital without journalling.
    /// Returns `(capital_id, threat_reading, hp)` when the gene is on and our
    /// original capital stands besieged this turn.
    pub(super) fn capital_siege_reading(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(u32, CapitalThreat, i32)> {
        if !self.besieged_capital_holds_the_chest || self.base.minor || self.base.barb {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        if g.cities[&capital].owner != pid {
            return None;
        }
        let reading = Self::capital_threat_reading(g, pid, capital).unwrap_or_default();
        let crowded = reading.soldiers + reading.engines >= SIEGE_SOLDIERS;
        let city = &g.cities[&capital];
        let health = city.hp;
        let struck = health <= SIEGE_HEALTH
            && !city.center_pillaged
            && Self::besieged_capital_at_war(g, pid);
        (crowded || struck).then_some((capital, reading, health))
    }

    /// Whether a planning seat in a losing defensive major war holds back
    /// peacetime growth and economy queue claims (Granaries, Aqueducts,
    /// idle-route Traders, and Campus buildings) so cities outside the single
    /// named threatened city can train defenders instead of infrastructure.
    ///
    /// Gated on `plays_planning_rules()` so frozen rival chairs and stock
    /// non-planning unit tests stay bit-identical.
    pub(super) fn recovery_siege_holds_peacetime_claims(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.plays_planning_rules()
            && plan.strategy == GrandStrategy::Recovery
            && g.at_war_with_a_major(pid)
            && (plan.threatened_city.is_some() || self.capital_siege_reading(g, pid).is_some())
    }

    /// With the gene on, whether our original capital stands besieged this
    /// turn (see the module). Journals the hold. `false` with the gene off.
    pub(super) fn besieged_capital_holds_the_chest(&self, g: &Game, pid: usize) -> bool {
        let Some((capital, reading, health)) = self.capital_siege_reading(g, pid) else {
            return false;
        };
        let CapitalThreat { soldiers, engines } = reading;
        think!(self.journal(), Economy, Detail,
            "The treasury holds while {} stands besieged", g.cities[&capital].name;
            "besieged-capital-holds-the-chest: {soldiers} enemy soldier(s) and {engines} engine(s) \
             in sight at its door, {health} of 200 health; no Builder, Trader, Settler, building or \
             tile is bought, {:.0} Gold is kept for the war",
            g.players[pid].gold);
        true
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
