//! A camp's raid, as the shipped files describe it.
//!
//! `Operations.xml` runs a `Barbarian Attack` on the "Raid City" tree of
//! `BehaviorTrees.xml`: recruit the party, for at most ten turns; march to the
//! target together; attack units near it and pillage, for about ten turns;
//! walk home; report the operation over. Whether a camp raids at all is its
//! boldness (`GlobalParameters.xml`): two a turn, less ten for each raider
//! lost, five for a Scout and thirty for an attack on the camp, plus fifteen
//! for a kill. All three tribes raid from ten (`RaidingBoldness`).
//!
//! CIVVIS had none of this. A Scout's report opened a fifteen-turn alert in
//! which the camp replaced every raider it lost, the next report opened
//! another, and no raider was ever called home, so at Deity a seat's cities
//! stood under siege from turn 8 on. `docs/FIDELITY.md`, "A Barbarian raid
//! ends", has the live games this was measured against.

use super::*;

/// `BARBARIAN_BOLDNESS_PER_TURN`.
const BOLDNESS_PER_TURN: i32 = 2;
/// `BARBARIAN_BOLDNESS_PER_UNIT_LOST`.
const BOLDNESS_PER_RAIDER_LOST: i32 = -10;
/// `BARBARIAN_BOLDNESS_PER_SCOUT_LOST`.
const BOLDNESS_PER_SCOUT_LOST: i32 = -5;
/// `BARBARIAN_BOLDNESS_PER_KILL`.
const BOLDNESS_PER_KILL: i32 = 15;
/// `BARBARIAN_BOLDNESS_PER_CAMP_ATTACK`.
const BOLDNESS_PER_CAMP_ATTACK: i32 = -30;
/// `BarbarianTribes.RaidingBoldness`, the same for every tribe.
pub(crate) const RAIDING_BOLDNESS: i32 = 10;
/// The recruiting `Turn Limiter` of the "Raid City" tree, at Standard speed.
/// Of 14 logged raids on Online, 11 left after five turns with whom they had and
/// three sooner with the whole party; of 7 on Standard, two left short after ten.
pub(crate) const RAID_GATHER_TURNS: u32 = 10;
/// Turns between two recruits of a raid, at Standard speed.
pub(crate) const RAID_SPAWN_RATE: u32 = 2;
/// How long a party may be on the road. The tree has no limit; without one a
/// party that cannot reach its target would never be called home.
pub(crate) const RAID_MARCH_TURNS: u32 = 15;
/// The `Turn Limiter` at the target.
pub(crate) const RAID_TARGET_TURNS: u32 = 10;
/// `Range to goal` at the target: this near, the party has arrived.
const RAID_ARRIVAL_RANGE: i32 = 3;

/// Where a raid has got to. A camp under alert with no stage recorded is
/// still gathering its party.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarbRaidStage {
    Marching,
    AtTarget,
}

impl Game {
    /// Where the raiders of `home` are sent: its target, once the party has
    /// set out. `None` holds them at the camp, or calls them back to it.
    pub(crate) fn barbarian_raid_objective(&self, home: Pos) -> Option<Pos> {
        self.barb_raid_stages
            .contains_key(&home)
            .then(|| self.barb_camp_targets.get(&home).copied())
            .flatten()
    }

    /// Whether `camp` is still raising the party of its raid.
    pub(super) fn barbarian_raid_gathers(&self, camp: Pos) -> bool {
        self.barb_alerted_until.contains_key(&camp) && !self.barb_raid_stages.contains_key(&camp)
    }

    /// Whether a raid attacks the city itself: the tree's `In Difficulty Range`
    /// admits `Operation Attack City` from Immortal up, the rungs that raise
    /// the larger party.
    pub(crate) fn barbarians_assault_cities(&self) -> bool {
        self.barbarian_spec().barb_force_scale > 1.0
    }

    pub(super) fn barbarian_party(&self, camp: Pos) -> Vec<u32> {
        self.barb_raider_homes
            .iter()
            .filter_map(|(unit, home)| (*home == camp).then_some(*unit))
            .collect()
    }

    fn move_barbarian_boldness(&mut self, camp: Pos, by: i32) {
        if self.barb_camps.contains_key(&camp) {
            let now = self.barb_boldness.get(&camp).copied().unwrap_or(0);
            self.barb_boldness.insert(camp, now + by);
        }
    }

    /// A Barbarian unit is about to leave the board: its camp takes the loss.
    pub(in crate::game) fn note_barbarian_loss(&mut self, unit: u32) {
        if let Some(home) = self.barb_raider_homes.get(&unit).copied() {
            self.move_barbarian_boldness(home, BOLDNESS_PER_RAIDER_LOST);
        } else if let Some(home) = self.barb_scout_homes.get(&unit).copied() {
            self.move_barbarian_boldness(home, BOLDNESS_PER_SCOUT_LOST);
        }
    }

    /// A raider's kill makes its camp bolder.
    pub(in crate::game) fn note_barbarian_kill(&mut self, unit: u32) {
        if let Some(home) = self.barb_raider_homes.get(&unit).copied() {
            self.move_barbarian_boldness(home, BOLDNESS_PER_KILL);
        }
    }

    /// A blow on the guard of a camp is an attack on the camp.
    pub(in crate::game) fn note_blow_on_a_camp(&mut self, defender: u32) {
        let struck = self
            .units
            .get(&defender)
            .map(|unit| unit.pos)
            .filter(|pos| self.barb_camp_guards.get(pos) == Some(&defender));
        if let Some(camp) = struck {
            self.move_barbarian_boldness(camp, BOLDNESS_PER_CAMP_ATTACK);
        }
    }

    fn raid_gather_turns(&self) -> u32 {
        RAID_GATHER_TURNS * self.game_speed.cost_percent() / 100
    }

    /// `camp` starts to gather a party, one unit a `RAID_SPAWN_RATE`.
    pub(in crate::game) fn open_barbarian_raid(&mut self, camp: Pos) {
        self.barb_alerted_until.insert(
            camp,
            self.turn + self.raid_gather_turns() + RAID_MARCH_TURNS + RAID_TARGET_TURNS,
        );
        self.barb_camps.insert(camp, self.turn + 1);
    }

    fn end_barbarian_raid(&mut self, camp: Pos) {
        self.barb_alerted_until.remove(&camp);
        self.barb_raid_stages.remove(&camp);
        self.barb_camp_targets.remove(&camp);
    }

    /// One turn of every camp's boldness and raid.
    pub(in crate::game) fn advance_barbarian_raids(&mut self) {
        let camps = &self.barb_camps;
        self.barb_boldness
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_next_recruit
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_raid_stages
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_camp_targets
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_alerted_until
            .retain(|camp, _| camps.contains_key(camp));
        let force = self.barbarian_raid_force_size();
        for camp in self.barb_camps.keys().copied().collect::<Vec<_>>() {
            self.move_barbarian_boldness(camp, BOLDNESS_PER_TURN);
            let Some(until) = self.barb_alerted_until.get(&camp).copied() else {
                if self.barb_boldness[&camp] >= RAIDING_BOLDNESS
                    && self.barb_camp_targets.contains_key(&camp)
                {
                    self.open_barbarian_raid(camp);
                }
                continue;
            };
            let party = self.barbarian_party(camp);
            match self.barb_raid_stages.get(&camp) {
                None => {
                    let gathered = party.len() >= force
                        || self.turn + RAID_MARCH_TURNS + RAID_TARGET_TURNS >= until;
                    if gathered && party.is_empty() {
                        self.end_barbarian_raid(camp);
                    } else if gathered {
                        self.barb_raid_stages.insert(camp, BarbRaidStage::Marching);
                        self.barb_alerted_until
                            .insert(camp, self.turn + RAID_MARCH_TURNS + RAID_TARGET_TURNS);
                    }
                }
                Some(_) if party.is_empty() || self.turn >= until => self.end_barbarian_raid(camp),
                Some(BarbRaidStage::Marching) => {
                    let target = self.barb_camp_targets.get(&camp).copied();
                    let arrived = target.is_some_and(|target| {
                        party.iter().any(|unit| {
                            self.units.get(unit).is_some_and(|raider| {
                                self.wdist(raider.pos, target) <= RAID_ARRIVAL_RANGE
                            })
                        })
                    });
                    if arrived {
                        self.barb_raid_stages.insert(camp, BarbRaidStage::AtTarget);
                        self.barb_alerted_until
                            .insert(camp, self.turn + RAID_TARGET_TURNS);
                    } else if self.turn + RAID_TARGET_TURNS >= until {
                        self.end_barbarian_raid(camp);
                    }
                }
                Some(BarbRaidStage::AtTarget) => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "raid_tests.rs"]
mod tests;
