//! What four leaders are given for fighting, hiring and settling: the rows of
//! their own traits that pay on an event or change a bill.
//!
//! - **Julius Caesar**, `TRAIT_LEADER_CAESAR`: 300 Gold for a city conquered
//!   for the first time and for a Barbarian camp, 500 with Metal Casting and
//!   700 with Steel; +5 Combat Strength against Barbarians and no limit on the
//!   experience they give. BBG retains only the experience exemption and
//!   replaces the other traits with the ones in `caesar`.
//! - **Harald Hardrada of the Varangian Guard**, `TRAIT_LEADER_HARALD_ALT`: a
//!   levy 75% cheaper, 2 Gold off every unit's upkeep, Faith, Science and
//!   Culture for what a levied unit kills, each half of its Combat Strength,
//!   and 1 Influence a turn from each Stave Church.
//!   Thunderbolt of the North, the raids and their Science and Culture, is
//!   the other Harald's.
//! - **Victoria**, `TRAIT_LEADER_PAX_BRITANNICA` as Gathering Storm has it: the
//!   first city on each foreign continent brings a melee unit and a Trade
//!   Route, and a Royal Navy Dockyard the strongest ship.
//!
//! `docs/FIDELITY.md`, "Caesar, the Varangian Harald and Victoria", has what
//! was measured and what follows the rows alone.

use super::*;

mod caesar;

/// `HARALD_MAINTENANCE_DISCOUNT`.
const VARANGIAN_UPKEEP_DISCOUNT: f64 = 2.0;
/// `HARALD_LEVY_DISCOUNT`.
const VARANGIAN_LEVY_DISCOUNT_PCT: f64 = 75.0;
/// `HARALD_LEVIED_UNITS_FAITH`, `_SCIENCE` and `_CULTURE`.
const VARANGIAN_KILL_PCT: f64 = 50.0;
/// `TRAIT_CAESAR_BARB_COMBAT`.
const CAESAR_AGAINST_BARBARIANS: f64 = 5.0;

/// The counter of one continent Pax Britannica has paid for.
const PAX_BRITANNICA: &str = "pax_britannica:";

impl Game {
    /// Whether `pid` is led by `leader` of `civ`. A game that observed no
    /// leader plays the one `data/civs.json` names, which `by_default` says.
    fn led_by(&self, pid: usize, civ: &str, leader: &str, by_default: bool) -> bool {
        self.owns_civ_unique(pid, civ)
            && match self.observed_leader_types.get(&pid) {
                Some(observed) => observed == leader,
                None => by_default,
            }
    }

    fn led_by_caesar(&self, pid: usize) -> bool {
        self.led_by(pid, "Rome", "LEADER_JULIUS_CAESAR", false)
    }

    fn led_by_the_varangian(&self, pid: usize) -> bool {
        self.led_by(pid, "Norway", "LEADER_HARALD_ALT", false)
    }

    /// Influence a turn that no government, card or building pays by itself:
    /// 1 from each of the Varangian Harald's Stave Churches
    /// (`STAVE_CHURCH_INFLUENCEPOINTS`).
    pub(super) fn leader_influence(&self, pid: usize) -> f64 {
        if let Some(points) = self.crownlands_influence(pid) {
            return points;
        }
        if !self.led_by_the_varangian(pid) {
            return 0.0;
        }
        let stave = crate::name!("stave_church");
        self.cities
            .values()
            .filter(|city| city.owner == pid && city.buildings.contains(&stave))
            .filter(|city| !city.pillaged_buildings.contains(&stave))
            .filter(|city| self.building_district_is_active(city, stave))
            .count() as f64
    }

    fn led_by_victoria(&self, pid: usize) -> bool {
        self.led_by(pid, "England", "LEADER_VICTORIA", true)
    }

    /// Standard-speed Gold for a camp or a city Caesar takes. Metal Casting
    /// adds 200 only until Steel adds 400 in its place:
    /// `PLAYER_HAS_METAL_CASTING_REQUIREMENTS` also wants a player without it.
    pub(super) fn caesar_spoils(&self, pid: usize) -> f64 {
        if self.base_ruleset.uses_bbg() || !self.led_by_caesar(pid) {
            return 0.0;
        }
        let techs = &self.players[pid].techs;
        if techs.contains(&crate::name!("steel")) {
            700.0
        } else if techs.contains(&crate::name!("metal_casting")) {
            500.0
        } else {
            300.0
        }
    }

    /// `TRAIT_CAESAR_GOLD_CAPTURED_CITY`: once for each city.
    pub(super) fn pay_caesar_for_a_city(&mut self, pid: usize, cid: u32) {
        let gold = self.caesar_spoils(pid);
        if gold <= 0.0 {
            return;
        }
        let paid = format!("caesar_paid:{cid}");
        if self.players[pid].counters.contains_key(&paid) {
            return;
        }
        self.players[pid].counters.insert(paid, 1);
        self.players[pid].gold += self.one_time_yield(gold);
    }

    pub(super) fn caesar_strength_against_barbarians(&self, pid: usize) -> f64 {
        if !self.base_ruleset.uses_bbg() && self.led_by_caesar(pid) {
            CAESAR_AGAINST_BARBARIANS
        } else {
            0.0
        }
    }

    /// `TRAIT_CAESAR_NO_XP_LIMIT`.
    pub(super) fn learns_from_barbarians(&self, pid: usize) -> bool {
        self.led_by_caesar(pid)
    }

    /// Gold off each unit's upkeep from cards, the leader and the league
    /// Warlord's Throne. The host reports `unit_maintenance_discount`. Elite
    /// Forces is a discount of -2 (`ELITEFORCES_EXTRA_MAINTENANCE`), so the sum
    /// can be below zero. [`Self::upkeep_after`] applies it.
    pub(crate) fn unit_maintenance_discount(&self, pid: usize) -> f64 {
        let leader = if self.led_by_the_varangian(pid) {
            VARANGIAN_UPKEEP_DISCOUNT
        } else {
            0.0
        };
        self.policy_effect(pid, crate::name!("unit_maintenance_discount"))
            - self.policy_effect(pid, crate::name!("unit_maintenance_surcharge"))
            + leader
            + self.league_throne_effect(pid, crate::name!("unit_maintenance_discount"))
    }

    /// What a unit with a `bill` of its own costs a turn. The host passes over a
    /// type that costs less than 1 Gold (`a5504c`), so a free unit stays free
    /// under a card that adds to upkeep. Every other type pays, a Spy and a
    /// support unit too.
    pub(crate) fn upkeep_after(bill: f64, discount: f64) -> f64 {
        if bill > 0.0 {
            (bill - discount).max(0.0)
        } else {
            0.0
        }
    }

    pub(super) fn leader_levy_discount_pct(&self, pid: usize) -> f64 {
        if self.led_by_the_varangian(pid) {
            VARANGIAN_LEVY_DISCOUNT_PCT
        } else {
            0.0
        }
    }

    /// `ABILITY_LEVIED_HARALD`: what a hired unit's kill of `strength` pays.
    pub(super) fn pay_varangian_kill(&mut self, attacker: &Unit, strength: f64) {
        let pid = attacker.owner;
        if attacker.levied_from.is_none() || !self.led_by_the_varangian(pid) {
            return;
        }
        let paid = self.one_time_yield(strength * VARANGIAN_KILL_PCT / 100.0);
        let player = &mut self.players[pid];
        player.faith += paid;
        player.research_overflow += paid;
        player.civic_overflow += paid;
    }

    /// Thunderbolt of the North's raids, which `data/civs.json` files under
    /// Norway's ability: the Varangian Harald has the Knarr without them.
    pub(super) fn has_thunderbolt_raids(&self, pid: usize) -> bool {
        self.has_ability(pid, "knarr") && !self.led_by_the_varangian(pid)
    }

    /// `TRAIT_FOREIGN_CONTINENT_TRADE_ROUTE`.
    pub(super) fn pax_britannica_trade_routes(&self, pid: usize) -> i64 {
        if !self.led_by_victoria(pid) {
            return 0;
        }
        self.players[pid]
            .counters
            .rules()
            .keys()
            .filter(|key| key.starts_with(PAX_BRITANNICA))
            .count() as i64
    }

    /// Counts the Trade Route for a city of `pid`'s at `pos` when it is
    /// Victoria's first on a foreign continent, and says whether it is. The
    /// soldier (`TRAIT_FOREIGN_CONTINENT_MELEE_UNIT`) comes to whoever founds
    /// it and not to a board that is given a city already standing.
    pub(super) fn settle_for_pax_britannica(&mut self, pid: usize, pos: Pos) -> bool {
        if !self.led_by_victoria(pid) || !self.on_foreign_continent(pid, pos) {
            return false;
        }
        let Some(continent) = self.map.get(pos).and_then(|tile| tile.continent) else {
            return false;
        };
        let key = format!("{PAX_BRITANNICA}{continent}");
        // A board rebuilt from the host has no counters, but it has the cities.
        let settled = self.cities.values().any(|city| {
            city.pos != pos
                && city.original_owner == pid
                && self.map.get(city.pos).and_then(|tile| tile.continent) == Some(continent)
        });
        if settled || self.players[pid].counters.contains_key(&key) {
            return false;
        }
        self.players[pid].counters.insert(key, 1);
        true
    }

    /// `TRAIT_ROYAL_NAVY_DOCKYARD_NAVAL_UNIT`.
    pub(super) fn launch_from_dockyard(&mut self, pid: usize, district: &str, pos: Pos) {
        if district == "royal_navy_dockyard" && self.led_by_victoria(pid) {
            self.grant_strongest(pid, pos, |class| class.starts_with("naval_"));
        }
    }

    /// Puts the strongest unit `pid` can build, of a promotion class `wanted`
    /// takes, at `pos` or beside it.
    pub(super) fn grant_strongest(
        &mut self,
        pid: usize,
        pos: Pos,
        wanted: impl Fn(&str) -> bool,
    ) -> Option<u32> {
        let power = |name: &Name| {
            let spec = &self.rules.units[*name];
            spec.strength.max(spec.ranged_strength)
        };
        let kind = self
            .rules
            .units
            .iter()
            .filter(|(_, spec)| spec.buildable && wanted(spec.promotion_class.as_str()))
            .filter(|(_, spec)| self.unlocked(pid, &spec.tech, &spec.civic))
            .filter(|(_, spec)| {
                spec.unique_to
                    .as_deref()
                    .is_none_or(|civ| self.owns_civ_unique(pid, civ))
            })
            .map(|(name, _)| *name)
            .filter(|name| self.player_unit_replacement(pid, name) == *name)
            .max_by(|a, b| power(a).total_cmp(&power(b)).then_with(|| b.cmp(a)))?;
        self.place_new_unit(kind.as_str(), pid, pos)
    }
}

#[cfg(test)]
mod tests;
