//! The parts of eight leaders' and civilizations' traits that were still
//! missing after the rest of each was in.
//!
//! - **Tamar** and **Gorgo**: half a dead unit's Combat Strength as Faith and
//!   as Culture, when a unit of theirs kills it. The league pays Tamar all of it,
//!   and Alexander 40% as Science. Tamar also earns Faith from her Envoys.
//! - **Matthias Corvinus**: two Envoys with a city-state whose military he
//!   levies, and a quarter of the bill to upgrade what he levied.
//! - **Philip II**: an Inquisitor has one more charge and leaves nothing of
//!   the other religions. The league also discounts his Missionaries.
//! - **Suleiman**: a Janissary costs the city that trains it a citizen.
//! - **Kupe**: Sailing and Shipbuilding from the start, and a unit on a Pā
//!   heals after acting.
//! - **Trajan**, not Rome, has the free Monument; **Pericles**, not Greece,
//!   the Culture of his city-states.
//! - **Qin Shi Huang**, not China, has Builders with one more charge, and a
//!   charge pays 15% of an Ancient or Classical Wonder.
//!
//! `docs/FIDELITY.md`, "The rest of eight leaders' abilities", has the logged
//! games each was read from.

use super::*;

/// `UNIQUE_LEADER_CULTURE_KILLS`. Tamar's is in `data/abilities.json`.
const CULTURE_KILL_PCT: f64 = 50.0;
/// What `LEVY_UNITUPGRADEDISCOUNT` leaves of an upgrade's price.
const RAVEN_KING_UPGRADE_SHARE: f64 = 0.25;
/// The base Remove Heresy's `ReligionEvictPercent`, 75, as what is left.
const HERESY_LEFT: f64 = 0.25;
/// `TRAIT_BUILDER_WONDER_PERCENT`: what a Builder's charge pays of a Wonder.
pub(super) const FIRST_EMPEROR_PCT: f64 = 15.0;
/// The Classical Era, the last whose Wonders it pays for. The command's
/// `MaxEra`, 2, counts eras from 1.
const FIRST_EMPEROR_LAST_ERA: usize = 1;
/// The smallest city a Janissary takes a citizen from.
const JANISSARY_SPARES_BELOW: i32 = 3;

impl Game {
    /// `leader` of `civ` plays `pid`; `by_default` where no leader was seen.
    fn played_by(&self, pid: usize, civ: &str, leader: &str, by_default: bool) -> bool {
        self.owns_civ_unique(pid, civ)
            && match self.observed_leader_types.get(&pid) {
                Some(observed) => observed == leader,
                None => by_default,
            }
    }

    /// Faith for Tamar and Culture for Gorgo, for a unit one of theirs killed.
    /// A city's or an Encampment's shot pays neither.
    pub(super) fn pay_leader_for_a_kill(&mut self, pid: usize, strength: f64) {
        let abilities = &self.rules.abilities;
        let (faith_pct, science_pct) = (
            abilities.trait_leader_faith_kills,
            abilities.bbg_science_on_kills,
        );
        if self.played_by(pid, "Georgia", "LEADER_TAMAR", true) {
            let catalog_faith = self.civ_effect(pid, "faith_on_kill_strength_pct");
            let effective_faith_pct = if (faith_pct - 50.0).abs() > f64::EPSILON {
                faith_pct
            } else if catalog_faith > 0.0 {
                catalog_faith
            } else {
                faith_pct
            };
            self.players[pid].faith += self.one_time_yield(strength * effective_faith_pct / 100.0);
        } else if self.played_by(pid, "Greece", "LEADER_GORGO", false) {
            self.players[pid].civic_overflow +=
                self.one_time_yield(strength * CULTURE_KILL_PCT / 100.0);
        } else if science_pct > 0.0 && self.played_by(pid, "Macedon", "LEADER_ALEXANDER", true) {
            self.players[pid].research_overflow +=
                self.one_time_yield(strength * science_pct / 100.0);
        }
    }

    fn led_by_the_raven_king(&self, pid: usize) -> bool {
        self.played_by(pid, "Hungary", "LEADER_MATTHIAS_CORVINUS", true)
    }

    /// BBG_GEORGIA_FAITH_PER_ENVOY is independent of the city-state's religion.
    pub(super) fn earns_envoy_faith(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg() && self.played_by(pid, "Georgia", "LEADER_TAMAR", true)
    }

    /// The Envoys a levy brings. Like every Envoy that is not sent by hand,
    /// they claim no tile.
    pub(super) fn raven_king_envoys(&mut self, pid: usize, minor: usize) {
        if !self.led_by_the_raven_king(pid) {
            return;
        }
        for _ in 0..self.rules.abilities.levy_military_two_free_envoys as usize {
            self.envoy_arrives(pid, minor);
        }
    }

    /// The share of an upgrade's price that `unit`'s owner pays.
    pub(super) fn leader_upgrade_share(&self, unit: &Unit) -> f64 {
        if unit.levied_from.is_some() && self.led_by_the_raven_king(unit.owner) {
            RAVEN_KING_UPGRADE_SHARE
        } else {
            1.0
        }
    }

    fn led_by_philip(&self, pid: usize) -> bool {
        self.played_by(pid, "Spain", "LEADER_PHILIP_II", true)
    }

    /// BBG gives El Escorial the same Missionary modifier as Holy Order,
    /// directly on Philip. A religion he adopts cannot give him Holy Order.
    pub(super) fn philip_missionary_discount(&self, pid: usize) -> f64 {
        if self.base_ruleset.uses_bbg() && self.led_by_philip(pid) {
            self.belief_effect(
                crate::name!("holy_order"),
                crate::name!("religious_unit_faith_discount_pct"),
            )
        } else {
            0.0
        }
    }

    /// Charges an Inquisitor of `pid` has beyond its own.
    pub(super) fn leader_inquisitor_charges(&self, pid: usize, kind: &str) -> i32 {
        i32::from(kind == "inquisitor" && self.led_by_philip(pid))
    }

    /// What Remove Heresy leaves of every other religion's pressure.
    pub(super) fn heresy_left(&self, pid: usize) -> f64 {
        if self.led_by_philip(pid) {
            0.0
        } else {
            HERESY_LEFT
        }
    }

    /// `JANISSARY_LOSE_POPULATION_IN_FOUNDED_CITIES`: trained or bought, in a
    /// city its owner founded. A city of two keeps both.
    pub(super) fn janissary_takes_a_citizen(&mut self, pid: usize, cid: u32, unit: &str) {
        if unit != "janissary" || !self.owns_civ_unique(pid, "Ottomans") {
            return;
        }
        let city = self.cities.get_mut(&cid).unwrap();
        if city.original_owner == pid && city.pop >= JANISSARY_SPARES_BELOW {
            city.pop -= 1;
        }
    }

    /// Premier practice uses Kupe's land opening. The separate BBG profile
    /// still deals his party an Ocean start, so it needs the voyage rules.
    #[inline]
    pub(crate) fn kupe_opens_on_land(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && self.players[pid].civ == "Maori"
            && !crate::mapgen::starts_at_sea(&self.rules, "Maori")
    }

    /// Mana's head start, once the start era has dealt its technologies.
    pub(super) fn maori_know_the_sea(&mut self) {
        for pid in 0..self.players.len() {
            if self.has_ability(pid, "mana") && !self.kupe_opens_on_land(pid) {
                self.players[pid]
                    .techs
                    .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
            }
        }
    }

    /// `TRAIT_MAORI_PA`: `unit` stands on a Pā and heals though it has acted.
    pub(super) fn rests_on_a_pa(&self, unit: &Unit, tile: Option<&crate::world::Tile>) -> bool {
        tile.is_some_and(|tile| {
            !tile.pillaged && tile.improvement == Some(crate::name!("maori_pa"))
        }) && self.has_ability(unit.owner, "mana")
    }

    /// `TRAJANS_COLUMN_TRAIT`: a city `pid` founds has a Monument.
    pub(super) fn founds_with_a_monument(&self, pid: usize) -> bool {
        self.has_ability(pid, "trajans_column")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_TRAJAN")
    }

    /// First Emperor is Qin's: China's other leaders have traits of their own.
    pub(super) fn led_by_the_first_emperor(&self, pid: usize) -> bool {
        self.played_by(pid, "China", "LEADER_QIN", true)
    }

    /// The site of the Wonder `cid` is building now, if a Builder of `pid` can
    /// spend a charge on it.
    pub fn first_emperor_site(&self, pid: usize, cid: u32) -> Option<Pos> {
        if !self.led_by_the_first_emperor(pid) {
            return None;
        }
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        let Some(Item::Wonder { wonder, pos }) = city.queue.first() else {
            return None;
        };
        // A mirror can know the queue without knowing the foundation. Its
        // City Center placeholder cannot take a charge. Also require the
        // observed Qin persona before directing a live Builder to the site.
        if pid == crate::game::MIRRORED_SEAT
            && !self.host_observed.is_empty()
            && (self.observed_leader_types.get(&pid).map(String::as_str) != Some("LEADER_QIN")
                || *pos == city.pos
                || !self.host_observed.contains(pos))
        {
            return None;
        }
        (self.map.get(*pos)?.owner_city == Some(cid)
            && self.wonder_era(wonder) <= FIRST_EMPEROR_LAST_ERA)
            .then_some(*pos)
    }

    /// Surrounded by Glory is Pericles's.
    pub(super) fn surrounded_by_glory(&self, pid: usize) -> bool {
        self.observed_leader_types
            .get(&pid)
            .is_none_or(|leader| leader == "LEADER_PERICLES")
    }
}

#[cfg(test)]
mod tests;
