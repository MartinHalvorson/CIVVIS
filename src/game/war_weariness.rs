//! War Weariness: what fighting costs a people, and which cities pay.
//!
//! Points, Amenities and decay are the shipped `WAR_WEARINESS_*` parameters.
//! How they combine is not in the data, so it was measured on 342 live games
//! (`docs/FIDELITY.md`, "War Weariness"):
//!
//! * a fight this side starts adds
//!   `(16 + Eras.WarmongerPoints x WarmongerPercent) x place`, where the
//!   percentage is that of the casus belli the war was declared under;
//! * being attacked, and losing a unit, add nothing;
//! * every 400 points take one Amenity from the empire, not from each city:
//!   captured cities pay first, then the most populous, each up to what it
//!   needs.
use super::*;

#[cfg(test)]
mod tests;

/// `WAR_WEARINESS_POINTS_FOR_AMENITY_LOSS`.
const POINTS_PER_AMENITY: f64 = 400.0;
/// `WAR_WEARINESS_WARMONGER_BASE`.
const WARMONGER_BASE: f64 = 16.0;
/// `WAR_WEARINESS_PER_COMBAT_IN_ALLIED_LANDS`: one's own land or an ally's.
const PER_COMBAT_AT_HOME: f64 = 1.0;
/// `WAR_WEARINESS_PER_COMBAT_IN_FOREIGN_LANDS`. A city's or an Encampment's
/// own shot weighs this much wherever it lands.
const PER_COMBAT_ABROAD: f64 = 2.0;
/// `WAR_WEARINESS_PER_UNIT_KILLED`: in place of the 2, for a fight abroad
/// that kills. A kill on one's own land weighs no more than any other fight.
const PER_KILL_ABROAD: f64 = 3.0;
/// `WAR_WEARINESS_PER_WMD_LAUNCHED`.
const PER_WMD_LAUNCHED: f64 = 10.0;
/// `WAR_WEARINESS_DECAY_TURN_AT_WAR`, while at war with a civilization.
const DECAY_AT_WAR: f64 = 50.0;
/// `WAR_WEARINESS_DECAY_TURN_AT_PEACE`. A war on a city-state alone is peace.
const DECAY_AT_PEACE: f64 = 200.0;
/// `WAR_WEARINESS_DECAY_PEACE_DECLARED`.
const DECAY_PEACE_DECLARED: f64 = 2_000.0;

/// One blow about to be struck. Read it before the blow lands: that may leave
/// no one to say who was fought, or on whose land.
#[derive(Clone, Copy, Debug)]
pub(super) struct Blow {
    foe: usize,
    defender: Option<u32>,
    /// On this side's own land, which is where Defense of the Motherland works.
    own_land: bool,
    /// On this side's land or an ally's.
    home: bool,
}

impl Game {
    /// Who `pid` would be fighting at `target`, if anyone a war is on with.
    /// Barbarians are not at war with anyone, and no one tires of them.
    pub(super) fn blow_at(&self, pid: usize, target: Pos) -> Option<Blow> {
        let fights =
            |foe: usize| foe != pid && !self.players[foe].is_barbarian && self.is_at_war(pid, foe);
        let mut defender = None;
        for &uid in self.unit_ids_at(target) {
            let unit = &self.units[&uid];
            if fights(unit.owner) {
                let military = self.rules.units[unit.kind].class == "military";
                if military || defender.is_none() {
                    defender = Some((uid, unit.owner));
                }
                if military {
                    break;
                }
            }
        }
        let land = self
            .map
            .get(target)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| self.cities.get(&cid))
            .map(|city| city.owner);
        let foe = defender
            .map(|(_, owner)| owner)
            .or_else(|| land.filter(|&owner| fights(owner)))?;
        Some(Blow {
            foe,
            defender: defender.map(|(uid, _)| uid),
            own_land: land == Some(pid),
            home: land.is_some_and(|owner| owner == pid || self.are_allied(pid, owner)),
        })
    }

    /// Charge `pid` for a blow one of its units struck.
    pub(super) fn weary_of_blow(&mut self, pid: usize, blow: Option<Blow>) {
        let Some(blow) = blow else { return };
        let killed = blow
            .defender
            .is_some_and(|uid| !self.units.contains_key(&uid));
        let weight = match (blow.home, killed) {
            (true, _) => PER_COMBAT_AT_HOME,
            (false, false) => PER_COMBAT_ABROAD,
            (false, true) => PER_KILL_ABROAD,
        };
        self.weary(pid, blow, weight);
    }

    /// Charge `pid` for a shot from a city or an Encampment.
    pub(super) fn weary_of_city_shot(&mut self, pid: usize, blow: Option<Blow>) {
        if let Some(blow) = blow {
            self.weary(pid, blow, PER_COMBAT_ABROAD);
        }
    }

    /// Charge `pid` for launching a nuclear weapon.
    pub(super) fn weary_of_launch(&mut self, pid: usize, blow: Option<Blow>) {
        match blow {
            Some(blow) => self.weary(pid, blow, PER_WMD_LAUNCHED),
            None => self.add_war_weariness(
                pid,
                WARMONGER_BASE * PER_WMD_LAUNCHED * self.war_weariness_multiplier(pid, false),
            ),
        }
    }

    /// Charge `pid` for a mass driver slug, which is CIVVIS's own weapon: as
    /// tiring as any other blow struck far from home.
    pub(super) fn weary_of_slug(&mut self, pid: usize) {
        self.add_war_weariness(pid, WARMONGER_BASE * PER_COMBAT_ABROAD);
    }

    fn weary(&mut self, pid: usize, blow: Blow, weight: f64) {
        let points = (WARMONGER_BASE + self.war_weight(pid, blow.foe))
            * weight
            * self.leader_enemy_weariness(blow.foe)
            * self.war_weariness_multiplier(pid, blow.own_land);
        self.add_war_weariness(pid, points);
    }

    /// The era's `WarmongerPoints` at the casus belli's `WarmongerPercent`:
    /// 150 for a Surprise War, 100 for a Formal War, 0 for a city-state's.
    /// It counts the same for the side that was declared on.
    fn war_weight(&self, pid: usize, foe: usize) -> f64 {
        if self.players[foe].is_minor {
            return 0.0;
        }
        let percent = self
            .wars
            .get(&pair(pid, foe))
            .and_then(|war| war.casus_belli.as_deref())
            .and_then(casus_belli_profile)
            .map_or(1.0, |profile| profile.declaration_multiplier);
        let points = ERA_NAMES
            .get(self.world_era)
            .and_then(|era| self.rules.eras.get(era))
            .map_or(0.0, |era| era.warmonger_points);
        percent * points
    }

    pub(super) fn add_war_weariness(&mut self, pid: usize, points: f64) {
        if points > 0.0 && self.is_never_war_weary(pid) {
            return;
        }
        let player = &mut self.players[pid];
        player.war_weariness = (player.war_weariness + points).max(0.0);
    }

    /// A peace treaty forgives a large block of weariness outright.
    pub(super) fn relieve_war_weariness(&mut self, pid: usize) {
        self.add_war_weariness(pid, -DECAY_PEACE_DECLARED);
    }

    /// One turn's decay.
    pub(super) fn decay_war_weariness(&mut self, pid: usize) {
        if self.players[pid].war_weariness <= 0.0 {
            return;
        }
        let at_war = self.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && self.is_at_war(pid, other.id)
        });
        self.add_war_weariness(
            pid,
            if at_war {
                -DECAY_AT_WAR
            } else {
                -DECAY_AT_PEACE
            },
        );
    }

    /// The share of a blow's weariness that policies, Great People and the
    /// government leave standing.
    pub fn war_weariness_multiplier(&self, pid: usize, home_territory: bool) -> f64 {
        let reduction = self.policy_effect(pid, crate::name!("war_weariness_reduction_pct"))
            + self.great_person_bonus(pid, "great_person:war_weariness_reduction_pct")
            + self.gov_effects(pid).war_weariness_reduction_pct
            + if home_territory {
                self.policy_effect(pid, crate::name!("home_war_weariness_reduction_pct"))
            } else {
                0.0
            };
        (1.0 - reduction / 100.0).max(0.0)
    }

    /// How many Amenities `pid`'s weariness takes from its cities together.
    pub fn war_weariness_amenity_loss(&self, pid: usize) -> i64 {
        (self.players[pid].war_weariness / POINTS_PER_AMENITY).floor() as i64
    }

    /// What each city that pays anything loses.
    pub(super) fn war_weariness_losses<'a>(
        &self,
        pid: usize,
        cities: impl Iterator<Item = &'a City>,
    ) -> Vec<(u32, i64)> {
        let mut left = self.war_weariness_amenity_loss(pid);
        if left <= 0 {
            return Vec::new();
        }
        // `WAR_WEARINESS_LOSS_OVER_REQ_AMENITIES_*`: what a city can lose
        // beyond the Amenities it needs, by how it came to be owned.
        let mut order: Vec<(i64, i32, u32, i64)> = cities
            .map(|city| {
                let over = if city.original_owner == pid {
                    0
                } else if self.is_at_war(pid, city.original_owner) {
                    3
                } else {
                    1
                };
                let most = Self::city_amenities_required(city) + over;
                (-over, -city.pop, city.id, most)
            })
            .collect();
        order.sort_unstable();
        let mut losses = Vec::with_capacity(order.len());
        for (_, _, cid, most) in order {
            let loss = left.min(most);
            losses.push((cid, loss));
            left -= loss;
            if left == 0 {
                break;
            }
        }
        losses
    }

    /// What `city` loses. `city` may be a what-if copy: it stands in for the
    /// stored one, and joins the empire if there is none.
    pub(super) fn war_weariness_city_loss(&self, city: &City) -> i64 {
        if self.war_weariness_amenity_loss(city.owner) <= 0 {
            return 0;
        }
        let losses = self.cities.with_ids_for_owner(city.owner, |cids| {
            let others = cids
                .iter()
                .filter(|&&cid| cid != city.id)
                .map(|cid| &self.cities[cid]);
            self.war_weariness_losses(city.owner, others.chain(std::iter::once(city)))
        });
        loss_of(&losses, city.id)
    }

    /// What a city founded now would lose: it is the last to pay.
    pub(super) fn war_weariness_new_city_loss(&self, pid: usize) -> i64 {
        let total = self.war_weariness_amenity_loss(pid);
        if total <= 0 {
            return 0;
        }
        let paid: i64 = self.cities.with_ids_for_owner(pid, |cids| {
            self.war_weariness_losses(pid, cids.iter().map(|cid| &self.cities[cid]))
                .iter()
                .map(|&(_, loss)| loss)
                .sum()
        });
        (total - paid).min(1)
    }

    /// Changes whenever any city's loss does, and only then. Every cache that
    /// keeps a city's Amenities across a write folds this in: one city's
    /// growth can move another's loss.
    pub(super) fn war_weariness_stamp(&self, pid: usize) -> u64 {
        if self.war_weariness_amenity_loss(pid) <= 0 {
            return 0;
        }
        let losses = self.cities.with_ids_for_owner(pid, |cids| {
            self.war_weariness_losses(pid, cids.iter().map(|cid| &self.cities[cid]))
        });
        losses
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |stamp, &(cid, loss)| {
                (stamp ^ (u64::from(cid) << 32) ^ loss as u64).wrapping_mul(0x0000_0100_0000_01b3)
            })
    }
}

/// `cid`'s entry in what [`Game::war_weariness_losses`] returned.
pub(super) fn loss_of(losses: &[(u32, i64)], cid: u32) -> i64 {
    losses
        .iter()
        .find(|&&(id, _)| id == cid)
        .map_or(0, |&(_, loss)| loss)
}
