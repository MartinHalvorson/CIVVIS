//! War Weariness: what fighting costs a people, and which cities pay.
//!
//! Points, Amenities and decay are the shipped `WAR_WEARINESS_*` parameters.
//! How they combine is not in the data. It was measured on 342 live games and
//! then read, entry by entry, from the host's own `Player_WarWeariness.csv`
//! (`docs/FIDELITY.md`, "War Weariness"):
//!
//! * each enemy civilization wearies its foe on an account of its own;
//! * a fight this side starts adds
//!   `(16 + Eras.WarmongerPoints x WarmongerPercent) x place`, where the
//!   percentage is that of the casus belli the war was declared under, and 3
//!   more to the place if the attacker dies of it;
//! * being attacked, killing, and fighting anyone but a civilization add
//!   nothing;
//! * every 400 points on one account take one Amenity from the empire, not
//!   from each city: the cities taken from that enemy pay first, then other
//!   captured ones, then our own, the most populous before the rest and each
//!   up to what it needs;
//! * an enemy that is gone wearies nobody.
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
/// `WAR_WEARINESS_PER_UNIT_KILLED`: on top of the place, when the unit that
/// struck the blow dies of it. Killing the other side's adds nothing.
const PER_ATTACKER_LOST: f64 = 3.0;
/// `WAR_WEARINESS_PER_WMD_LAUNCHED`.
const PER_WMD_LAUNCHED: f64 = 10.0;
/// `WAR_WEARINESS_DECAY_TURN_AT_WAR`, on the account of an enemy.
const DECAY_AT_WAR: f64 = 50.0;
/// `WAR_WEARINESS_DECAY_TURN_AT_PEACE`, on that of an enemy no longer fought,
/// whatever other wars go on.
const DECAY_AT_PEACE: f64 = 200.0;
/// `WAR_WEARINESS_DECAY_PEACE_DECLARED`, on that of the enemy peace is made with.
const DECAY_PEACE_DECLARED: f64 = 2_000.0;
/// `WAR_WEARINESS_LOSS_OVER_REQ_AMENITIES_AT_WAR_CITY`: what a city can lose
/// beyond the Amenities it needs while its first owner is an enemy.
const OVER_REQUIRED_AT_WAR: i64 = 3;
/// `WAR_WEARINESS_LOSS_OVER_REQ_AMENITIES_NONFOUNDED_CITY`. For one we founded it
/// is 0.
const OVER_REQUIRED_NOT_FOUNDED: i64 = 1;

/// One blow about to be struck. Read it before the blow lands: that may leave
/// no one to say who was fought, or on whose land.
#[derive(Clone, Copy, Debug)]
pub(super) struct Blow {
    foe: usize,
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
                    defender = Some(unit.owner);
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
        let foe = defender.or_else(|| land.filter(|&owner| fights(owner)))?;
        Some(Blow {
            foe,
            own_land: land == Some(pid),
            home: land.is_some_and(|owner| owner == pid || self.are_allied(pid, owner)),
        })
    }

    /// Charge `pid` for the blow its unit `attacker` struck, which it may not
    /// have survived.
    pub(super) fn weary_of_blow(&mut self, pid: usize, attacker: u32, blow: Option<Blow>) {
        let Some(blow) = blow else { return };
        let place = if blow.home {
            PER_COMBAT_AT_HOME
        } else {
            PER_COMBAT_ABROAD
        };
        let lost = if self.units.contains_key(&attacker) {
            0.0
        } else {
            PER_ATTACKER_LOST
        };
        self.weary(pid, blow, place + lost);
    }

    /// Charge `pid` for a shot from a city or an Encampment.
    pub(super) fn weary_of_city_shot(&mut self, pid: usize, blow: Option<Blow>) {
        if let Some(blow) = blow {
            self.weary(pid, blow, PER_COMBAT_ABROAD);
        }
    }

    /// Charge `pid` for launching a nuclear weapon.
    pub(super) fn weary_of_launch(&mut self, pid: usize, blow: Option<Blow>) {
        if let Some(blow) = blow {
            self.weary(pid, blow, PER_WMD_LAUNCHED);
        }
    }

    /// Charge `pid` for a mass driver slug that hit `foe`. It is CIVVIS's own
    /// weapon: as tiring as any other blow struck far from home.
    pub(super) fn weary_of_slug(&mut self, pid: usize, foe: usize) {
        self.add_war_weariness(pid, foe, WARMONGER_BASE * PER_COMBAT_ABROAD);
    }

    fn weary(&mut self, pid: usize, blow: Blow, weight: f64) {
        let points = (WARMONGER_BASE + self.war_weight(pid, blow.foe))
            * weight
            * self.leader_enemy_weariness(blow.foe)
            * self.war_weariness_multiplier(pid, blow.own_land);
        self.add_war_weariness(pid, blow.foe, points);
    }

    /// The era's `WarmongerPoints` at the casus belli's `WarmongerPercent`:
    /// 150 for a Surprise War, 100 for a Formal War. It counts the same for
    /// the side that was declared on.
    fn war_weight(&self, pid: usize, foe: usize) -> f64 {
        let percent = self
            .wars
            .get(&pair(pid, foe))
            .and_then(|war| war.casus_belli.as_deref())
            .and_then(casus_belli_profile)
            .map_or(1.0, |profile| {
                self.war_profile_of(pid, profile).declaration_multiplier
            });
        let points = ERA_NAMES
            .get(self.world_era)
            .and_then(|era| self.rules.eras.get(era))
            .map_or(0.0, |era| era.warmonger_points);
        percent * points
    }

    /// Add `points` to what `pid` holds against `foe`. No one tires of
    /// fighting a city-state or the Free Cities.
    pub(super) fn add_war_weariness(&mut self, pid: usize, foe: usize, points: f64) {
        if !self.players[foe].is_major() || self.is_never_war_weary(pid) {
            return;
        }
        *self.players[pid]
            .war_weariness_by_enemy
            .entry(foe)
            .or_insert(0.0) += points;
    }

    /// Take `points` off what `pid` holds against `foe`, down to nothing.
    fn ease_war_weariness(&mut self, pid: usize, foe: usize, points: f64) {
        let held = &mut self.players[pid].war_weariness_by_enemy;
        let left = held.get(&foe).copied().unwrap_or(0.0) - points;
        if left > 0.0 {
            held.insert(foe, left);
        } else {
            held.remove(&foe);
        }
    }

    /// A peace treaty with `foe` forgives a large block of the weariness its
    /// war brought.
    pub(super) fn relieve_war_weariness(&mut self, pid: usize, foe: usize) {
        self.ease_war_weariness(pid, foe, DECAY_PEACE_DECLARED);
    }

    /// One turn's decay, enemy by enemy.
    pub(super) fn decay_war_weariness(&mut self, pid: usize) {
        let foes: Vec<usize> = self.players[pid]
            .war_weariness_by_enemy
            .keys()
            .copied()
            .collect();
        for foe in foes {
            let points = if self.is_at_war(pid, foe) {
                DECAY_AT_WAR
            } else {
                DECAY_AT_PEACE
            };
            self.ease_war_weariness(pid, foe, points);
        }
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
            }
            - self.betrayer_weariness_pct(pid);
        (1.0 - reduction / 100.0).max(0.0)
    }

    /// Put on `pid` the weariness its cities pay, `(city, Amenities)`, as a live
    /// game reports it. The report does not say which war it is from. What cities
    /// taken from a living enemy pay is of the war with that enemy; the rest goes
    /// to an enemy we fight and hold no city of, or else to `pid` itself, which
    /// counts as nobody's. Nor does it say how far it is to the next Amenity, so
    /// each account stands halfway.
    pub(crate) fn observe_war_weariness(&mut self, pid: usize, paid: &[(u32, i64)]) {
        let mut accounts: BTreeMap<usize, i64> = BTreeMap::new();
        for city in self.player_city_ids(pid) {
            let from = self.cities[&city].original_owner;
            if from != pid && self.is_a_living_major(from) {
                accounts.insert(from, 0);
            }
        }
        let unnamed = (0..self.players.len())
            .find(|foe| {
                !accounts.contains_key(foe)
                    && self.is_a_living_major(*foe)
                    && self.is_at_war(pid, *foe)
            })
            .unwrap_or(pid);
        for &(city, amenities) in paid {
            let from = self.cities.get(&city).map(|city| city.original_owner);
            let from = from.filter(|from| accounts.contains_key(from));
            *accounts.entry(from.unwrap_or(unnamed)).or_insert(0) += amenities;
        }
        let someone_pays = accounts.values().any(|amenities| *amenities > 0);
        self.players[pid].war_weariness_by_enemy.clear();
        for (foe, amenities) in accounts.into_iter().filter(|_| someone_pays) {
            let points = (amenities as f64 + 0.5) * POINTS_PER_AMENITY;
            let held = &mut self.players[pid].war_weariness_by_enemy;
            held.insert(foe, points);
        }
    }

    fn is_a_living_major(&self, pid: usize) -> bool {
        let player = self.players.get(pid);
        player.is_some_and(|player| player.alive && player.is_major())
    }

    /// What `pid` holds against each enemy, and the Amenities each account takes,
    /// rounded down by itself. The library goes through the living civilizations,
    /// so the day the last city of one falls its whole account is gone: from 16 to
    /// 0, 14 to 0 and 13 to 4 in the logs.
    fn weary_accounts(&self, pid: usize) -> impl Iterator<Item = (usize, f64, i64)> + '_ {
        let held = &self.players[pid].war_weariness_by_enemy;
        held.keys().filter_map(move |&foe| {
            let points = held.get(&foe).copied().unwrap_or(0.0);
            let counts = foe == pid || self.players.get(foe).is_some_and(|foe| foe.alive);
            (counts && points >= 1.0)
                .then(|| (foe, points, (points / POINTS_PER_AMENITY).floor() as i64))
        })
    }

    /// How many Amenities `pid`'s weariness takes from its cities together.
    pub fn war_weariness_amenity_loss(&self, pid: usize) -> i64 {
        self.weary_accounts(pid).map(|(_, _, lost)| lost).sum()
    }

    /// What each of `cities`, all of `pid`'s, pays of
    /// [`Game::war_weariness_amenity_loss`]: only those that pay, in the order
    /// they do.
    ///
    /// The library (`91a7d8`) goes enemy by enemy, those at war first and the
    /// heaviest account first. The cities taken from an enemy pay that account, up
    /// to what they need and 3 more, or 1 more in peace. What is left of all of
    /// them falls on cities taken from anybody else, up to 1 more than they need,
    /// and then on our own. Among several the most populous pays first.
    pub(super) fn war_weariness_losses<'a>(
        &self,
        pid: usize,
        cities: impl Iterator<Item = &'a City>,
    ) -> Vec<(u32, i64)> {
        if self.war_weariness_amenity_loss(pid) <= 0 {
            return Vec::new();
        }
        let mut left = 0;
        let mut enemies: Vec<(bool, f64, usize, i64)> = Vec::new();
        for (foe, points, lost) in self.weary_accounts(pid) {
            if foe == pid {
                left += lost;
            } else {
                enemies.push((self.is_at_war(pid, foe), points, foe, lost));
            }
        }
        enemies.sort_by_shared(|left, right| {
            (right.0.cmp(&left.0))
                .then(right.1.total_cmp(&left.1))
                .then(left.2.cmp(&right.2))
        });
        let mut order: Vec<&City> = cities.collect();
        order.sort_by_key_shared(|city| (-city.pop, city.id));
        let mut losses = Vec::with_capacity(order.len());
        let mut pay = |whose: &dyn Fn(usize) -> bool, over: i64, mut left: i64| {
            for city in order.iter().filter(|city| whose(city.original_owner)) {
                if left <= 0 {
                    break;
                }
                let loss = left.min(Self::city_amenities_required(city) + over);
                losses.push((city.id, loss));
                left -= loss;
            }
            left
        };
        for &(at_war, _, foe, lost) in &enemies {
            let over = if at_war {
                OVER_REQUIRED_AT_WAR
            } else {
                OVER_REQUIRED_NOT_FOUNDED
            };
            left += pay(&|from| from == foe, over, lost);
        }
        let named = |from: usize| enemies.iter().any(|enemy| enemy.2 == from);
        left = pay(
            &|from| from != pid && !named(from),
            OVER_REQUIRED_NOT_FOUNDED,
            left,
        );
        pay(&|from| from == pid, 0, left);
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
