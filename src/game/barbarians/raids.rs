//! A camp's operations against a city, as the shipped files describe them.
//!
//! `Operations.xml` runs a `Barbarian
//! Attack` on the "Raid City" tree of `BehaviorTrees.xml`: recruit the party,
//! for at most ten turns; march to the target together; attack units near it and
//! pillage, for about ten turns; walk home; report the operation over. A
//! `Barbarian City Assault` runs on "Barbarian City Attack": a larger party
//! with siege units, up to fifteen turns to raise it, and no way home.
//!
//! Which of them a camp starts, and when, is in the game's own library, not in
//! its files. A camp keeps two lists of cities. A Scout that gets home puts its
//! city on the first, and a raid that gets home puts it on the second. A camp
//! draws on the second at a boldness of 25 and on the first at 10, the last
//! city listed first. Boldness (`GlobalParameters.xml`) is two a turn, less ten
//! for each soldier lost, the guard included, and five for a Scout, plus
//! fifteen for a kill. `BARBARIAN_BOLDNESS_PER_CAMP_ATTACK`, -30, is shipped and
//! read by nothing: a blow that kills nobody leaves a camp as bold as it was.
//! `docs/FIDELITY.md`, "What a Barbarian camp does with a report", has the
//! addresses and the live games.

use super::*;

/// `BARBARIAN_BOLDNESS_PER_TURN`.
const BOLDNESS_PER_TURN: i32 = 2;
/// `BARBARIAN_BOLDNESS_PER_UNIT_LOST`.
const BOLDNESS_PER_RAIDER_LOST: i32 = -10;
/// `BARBARIAN_BOLDNESS_PER_SCOUT_LOST`.
const BOLDNESS_PER_SCOUT_LOST: i32 = -5;
/// `BARBARIAN_BOLDNESS_PER_KILL`.
const BOLDNESS_PER_KILL: i32 = 15;
/// `BarbarianTribes.RaidingBoldness`, the same for every tribe.
pub(crate) const RAIDING_BOLDNESS: i32 = 10;
/// `BarbarianTribes.CityAttackBoldness`, the same for every tribe.
pub(crate) const CITY_ATTACK_BOLDNESS: i32 = 25;
/// The recruiting `Turn Limiter` of the "Raid City" tree, at Standard speed.
/// Of 14 logged raids on Online, 11 left after five turns with whom they had and
/// three sooner with the whole party; of 7 on Standard, two left short after ten.
pub(crate) const RAID_GATHER_TURNS: u32 = 10;
/// The same of the "Barbarian City Attack" tree.
pub(crate) const ASSAULT_GATHER_TURNS: u32 = 15;
/// Turns between two recruits of a raid, at Standard speed: the "Barbarian
/// Spawn Change" of both trees, at every level.
pub(super) const RAID_SPAWN_RATE: u32 = 2;
/// The level (`DifficultySpec::order`) from which a raid attacks the city
/// itself: `In Difficulty Range` of the "Raid City" tree says Immortal.
const RAIDS_TAKE_CITIES_FROM: usize = 6;
/// How long a party may be on the road. The tree has no limit; without one a
/// party that cannot reach its target would never be called home.
pub(crate) const RAID_MARCH_TURNS: u32 = 15;
/// The `Turn Limiter` at the target. `Limit Is Min` makes it a least time, and
/// the library then reads it as it stands, whatever the speed: a raid leaves on
/// the turn after its tenth.
pub(crate) const RAID_TARGET_TURNS: u32 = 10;
/// The `Score` of "Barbarian Raid Check": with this much a raid goes home early.
const RAID_SCORE_WANTED: u32 = 10;
/// What one act of pillage scores.
const RAID_SCORE_PER_PILLAGE: u32 = 5;
/// `Range to goal` at the target: this near, the party has arrived.
const RAID_ARRIVAL_RANGE: i32 = 3;
/// `Range to goal` and `Unit distance` of the walk home.
const RAID_HOME_RANGE: i32 = 1;
const RAID_HOME_SPREAD: i32 = 4;

/// Where a raid has got to. A camp under alert with no stage recorded is
/// still gathering its party.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarbRaidStage {
    Marching,
    AtTarget,
    /// A raid that has done its time walks back to report.
    GoingHome,
}

/// What one camp has in mind, and who is out on it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarbCampPlans {
    /// Cities its Scout has reported and nobody has raided yet: where each
    /// stands and whose it was. The last one is raided first.
    pub to_raid: Vec<(Pos, usize)>,
    /// Cities a raid has come home from.
    pub to_assault: Vec<(Pos, usize)>,
    /// Whether the operation on hand is an assault.
    pub assaulting: bool,
    /// The level (`DifficultySpec::order`) the operation on hand is sized for.
    /// `None` in a save from before each city had its owner's.
    pub level: Option<usize>,
    /// The soldiers on the operation on hand. The camp's others stay with it.
    pub party: Vec<u32>,
    /// What the raid on hand has pillaged for.
    pub score: u32,
    /// Turns the camp has waited for a new Scout.
    pub scoutless: u32,
}

impl Game {
    /// Where the party of `home` is sent: its target, once it has set out.
    /// `None` holds it at the camp, or calls it back to it.
    pub(crate) fn barbarian_raid_objective(&self, home: Pos) -> Option<Pos> {
        matches!(
            self.barb_raid_stages.get(&home),
            Some(BarbRaidStage::Marching | BarbRaidStage::AtTarget)
        )
        .then(|| self.barb_camp_targets.get(&home).copied())
        .flatten()
    }

    /// Whether `unit` is on its camp's operation, and not one of the soldiers
    /// left with the camp.
    pub(crate) fn is_on_a_barbarian_operation(&self, unit: u32, home: Pos) -> bool {
        self.barb_plans
            .get(&home)
            .is_some_and(|plans| plans.party.contains(&unit))
    }

    /// Whether `camp` is still raising the party of its operation.
    pub(super) fn barbarian_raid_gathers(&self, camp: Pos) -> bool {
        self.barb_alerted_until.contains_key(&camp) && !self.barb_raid_stages.contains_key(&camp)
    }

    /// The level the Barbarians treat `owner` at, as a `DifficultySpec::order`.
    ///
    /// The game asks the handicap of the player whose land or city it is, and
    /// no other: a person's is the one they chose, a computer player's the
    /// game's, a seat dealt its own cheat level has that. Two tables have one
    /// level for everybody instead, [`Game::barbarian_spec`]: a measured one
    /// (`Game::fixed_barbarian_level`), and a game nobody sits at and nobody
    /// was dealt a level in, whose seats play Prince whatever it is called.
    pub(crate) fn barbarian_level_against(&self, owner: usize) -> usize {
        if self.one_barbarian_level() {
            return self.barbarian_spec().order;
        }
        self.seat_cheat_level(owner)
            .and_then(|level| self.rules.cheat_rung(level))
            .unwrap_or_else(|| self.difficulty_spec())
            .order
    }

    fn one_barbarian_level(&self) -> bool {
        self.fixed_barbarian_level
            || (self.human_seats.is_empty() && self.seat_cheat_levels.is_empty())
    }

    /// The level a raid is sized for when it starts on the Scout's word alone:
    /// the owner's, but Prince if a computer player owns the city. A raid or an
    /// assault off a camp's lists takes the owner's either way.
    fn level_of_a_raid_at_once(&self, owner: usize) -> usize {
        if self.one_barbarian_level() || self.is_human_seat(owner) {
            self.barbarian_level_against(owner)
        } else {
            self.rules
                .difficulties
                .get("prince")
                .map_or(3, |spec| spec.order)
        }
    }

    /// The level of whoever owns the city `camp` is after.
    fn level_of_the_target(&self, camp: Pos) -> usize {
        self.barb_camp_targets
            .get(&camp)
            .and_then(|city| self.city_at(*city))
            .map_or_else(
                || self.barbarian_spec().order,
                |cid| self.barbarian_level_against(self.cities[&cid].owner),
            )
    }

    /// `BarbarianAttackForces` is banded by level; `barb_force_scale` carries
    /// the bands. A level past Deity is Deity's.
    fn force_scale_at(&self, level: usize) -> f64 {
        self.rules
            .difficulties
            .values()
            .filter(|spec| spec.order <= level)
            .max_by_key(|spec| spec.order)
            .map_or(1.0, |spec| spec.barb_force_scale)
    }

    /// Whether the party of `home` attacks the city itself: an assault does,
    /// and so does a raid on a city whose owner plays Immortal or higher.
    pub(crate) fn barbarians_assault_cities(&self, home: Pos) -> bool {
        self.barbarian_camp_assaults(home)
            || self.level_of_the_target(home) >= RAIDS_TAKE_CITIES_FROM
    }

    fn barbarian_camp_assaults(&self, camp: Pos) -> bool {
        self.barb_plans
            .get(&camp)
            .is_some_and(|plans| plans.assaulting)
    }

    /// Every soldier `camp` has raised and not lost.
    pub(super) fn barbarian_soldiers(&self, camp: Pos) -> Vec<u32> {
        self.barb_raider_homes
            .iter()
            .filter_map(|(unit, home)| (*home == camp).then_some(*unit))
            .collect()
    }

    /// The soldiers of `camp` that are on its operation.
    pub(super) fn barbarian_party(&self, camp: Pos) -> Vec<u32> {
        let Some(plans) = self.barb_plans.get(&camp) else {
            return Vec::new();
        };
        let alive = |unit: &u32| self.barb_raider_homes.get(unit) == Some(&camp);
        plans.party.iter().copied().filter(alive).collect()
    }

    /// The rows of `BarbarianAttackForces` for the operation on hand: how many
    /// of each class the party has.
    pub(in crate::game) fn barbarian_party_wanted(&self, camp: Pos) -> [(BarbarianRole, usize); 4] {
        let assault = self.barbarian_camp_assaults(camp);
        let ram = self.barbarian_camp_tribe(camp) == BarbarianTribe::Melee;
        let level = self
            .barb_plans
            .get(&camp)
            .and_then(|plans| plans.level)
            .unwrap_or_else(|| self.level_of_the_target(camp));
        let [melee, ranged, siege, support] = match (assault, self.force_scale_at(level)) {
            (false, scale) if scale <= 0.5 => [1, 0, 0, 0],
            (false, scale) if scale <= 1.0 => [2, 1, 0, 0],
            (false, _) => [3, 2, 0, 0],
            (true, scale) if scale <= 0.5 => [2, 1, 1, 0],
            (true, scale) if scale <= 1.0 => [3, 2, 1, usize::from(ram)],
            (true, _) => [4, 3, 2, usize::from(ram)],
        };
        [
            (BarbarianRole::Melee, melee),
            (BarbarianRole::Ranged, ranged),
            (BarbarianRole::Siege, siege),
            (BarbarianRole::Support, support),
        ]
    }

    /// Who of `camp`'s soldiers fills which place of the party, and the roles
    /// still short of somebody it could raise. A class the Barbarians have no
    /// unit of is left out of the party.
    pub(super) fn muster_the_party(&self, camp: Pos) -> (Vec<u32>, Vec<BarbarianRole>) {
        let tribe = self.barbarian_camp_tribe(camp);
        let mut soldiers = self.barbarian_soldiers(camp);
        let mut party = Vec::new();
        let mut short = Vec::new();
        for (role, wanted) in self.barbarian_party_wanted(camp) {
            let mut have = 0;
            soldiers.retain(|unit| {
                let fits = have < wanted && self.barbarian_unit_fills(tribe, role, *unit);
                if fits {
                    have += 1;
                    party.push(*unit);
                }
                !fits
            });
            if have < wanted && !self.barbarian_tribe_pool(tribe, role).is_empty() {
                short.push(role);
            }
        }
        (party, short)
    }

    fn move_barbarian_boldness(&mut self, camp: Pos, by: i32) {
        if self.barb_camps.contains_key(&camp) {
            let now = self.barb_boldness.get(&camp).copied().unwrap_or(0);
            self.barb_boldness.insert(camp, now + by);
        }
    }

    /// A Barbarian unit is about to leave the board: its camp takes the loss,
    /// of its guard as of any other soldier.
    pub(in crate::game) fn note_barbarian_loss(&mut self, unit: u32) {
        let loss = if self.barb_scout_homes.contains_key(&unit) {
            BOLDNESS_PER_SCOUT_LOST
        } else {
            BOLDNESS_PER_RAIDER_LOST
        };
        if let Some(home) = self.barbarian_unit_home(unit) {
            self.move_barbarian_boldness(home, loss);
        }
    }

    /// A kill by any unit of a camp makes it bolder.
    pub(in crate::game) fn note_barbarian_kill(&mut self, unit: u32) {
        if let Some(home) = self.barbarian_unit_home(unit) {
            self.move_barbarian_boldness(home, BOLDNESS_PER_KILL);
        }
    }

    /// A soldier's pillage counts toward its camp's raid.
    pub(in crate::game) fn note_barbarian_pillage(&mut self, unit: u32) {
        if let Some(home) = self.barb_raider_homes.get(&unit).copied() {
            self.barbarian_plans(home).score += RAID_SCORE_PER_PILLAGE;
        }
    }

    pub(super) fn barbarian_plans(&mut self, camp: Pos) -> &mut BarbCampPlans {
        self.barb_plans.entry(camp).or_default()
    }

    fn raid_gather_turns(&self, camp: Pos) -> u32 {
        let standard = if self.barbarian_camp_assaults(camp) {
            ASSAULT_GATHER_TURNS
        } else {
            RAID_GATHER_TURNS
        };
        standard * self.game_speed.cost_percent() / 100
    }

    /// `camp` starts to gather a party, one unit a `RAID_SPAWN_RATE`.
    pub(in crate::game) fn open_barbarian_raid(&mut self, camp: Pos) {
        let until = self.turn + self.raid_gather_turns(camp) + RAID_MARCH_TURNS + RAID_TARGET_TURNS;
        self.at_the_camps_new_rate(camp, |game| {
            game.barb_alerted_until.insert(camp, until);
        });
    }

    fn send_a_party_against(&mut self, camp: Pos, city: Pos, assault: bool, level: usize) {
        let plans = self.barbarian_plans(camp);
        plans.assaulting = assault;
        plans.level = Some(level);
        plans.score = 0;
        plans.party.clear();
        self.barb_camp_targets.insert(camp, city);
        self.open_barbarian_raid(camp);
    }

    /// The camp's Scout is home with news of the city at `city`: a camp bold
    /// enough and with nobody out raids it at once, any other lists it.
    pub(super) fn hear_the_scout(&mut self, camp: Pos, city: Pos) {
        let Some(owner) = self.city_at(city).map(|cid| self.cities[&cid].owner) else {
            return;
        };
        let bold = self.barb_boldness.get(&camp).copied().unwrap_or(0) >= RAIDING_BOLDNESS;
        if bold && !self.barb_alerted_until.contains_key(&camp) {
            let level = self.level_of_a_raid_at_once(owner);
            self.send_a_party_against(camp, city, false, level);
        } else {
            self.barbarian_plans(camp).to_raid.push((city, owner));
        }
    }

    /// A camp with nobody out turns to its lists. While a city waits for an
    /// assault, none of the other list is raided.
    fn turn_to_the_lists(&mut self, camp: Pos) {
        let boldness = self.barb_boldness.get(&camp).copied().unwrap_or(0);
        let Some(plans) = self.barb_plans.get(&camp) else {
            return;
        };
        let assault = !plans.to_assault.is_empty();
        let needed = if assault {
            CITY_ATTACK_BOLDNESS
        } else {
            RAIDING_BOLDNESS
        };
        if boldness < needed || (!assault && plans.to_raid.is_empty()) {
            return;
        }
        let plans = self.barbarian_plans(camp);
        let list = if assault {
            &mut plans.to_assault
        } else {
            &mut plans.to_raid
        };
        let Some((city, owner)) = list.pop() else {
            return;
        };
        if self.city_is_still(city, owner) {
            let level = self.barbarian_level_against(owner);
            self.send_a_party_against(camp, city, assault, level);
        }
    }

    fn city_is_still(&self, city: Pos, owner: usize) -> bool {
        self.city_at(city)
            .is_some_and(|cid| self.cities[&cid].owner == owner)
    }

    fn end_barbarian_raid(&mut self, camp: Pos) {
        self.at_the_camps_new_rate(camp, |game| {
            game.barb_alerted_until.remove(&camp);
            game.barb_raid_stages.remove(&camp);
        });
        self.barb_camp_targets.remove(&camp);
        if let Some(plans) = self.barb_plans.get_mut(&camp) {
            plans.party.clear();
            plans.assaulting = false;
            plans.level = None;
            plans.score = 0;
        }
    }

    /// The raid is back and reports: its city is one to take now.
    fn the_raid_is_home(&mut self, camp: Pos) {
        let target = self.barb_camp_targets.get(&camp).copied();
        self.end_barbarian_raid(camp);
        if let Some(city) = target {
            if let Some(cid) = self.city_at(city) {
                let owner = self.cities[&cid].owner;
                self.barbarian_plans(camp).to_assault.push((city, owner));
            }
        }
    }

    /// One turn of every camp's boldness and operation.
    pub(in crate::game) fn advance_barbarian_raids(&mut self) {
        let camps = &self.barb_camps;
        self.barb_boldness
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_raid_stages
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_camp_targets
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_alerted_until
            .retain(|camp, _| camps.contains_key(camp));
        self.barb_plans.retain(|camp, _| camps.contains_key(camp));
        for camp in self.barb_camps.keys().copied().collect::<Vec<_>>() {
            self.move_barbarian_boldness(camp, BOLDNESS_PER_TURN);
            match self.barb_alerted_until.get(&camp).copied() {
                Some(until) => self.advance_an_operation(camp, until),
                None => self.turn_to_the_lists(camp),
            }
        }
    }

    fn advance_an_operation(&mut self, camp: Pos, until: u32) {
        let Some(stage) = self.barb_raid_stages.get(&camp).copied() else {
            let (party, short) = self.muster_the_party(camp);
            if !short.is_empty() && self.turn + RAID_MARCH_TURNS + RAID_TARGET_TURNS < until {
                return;
            }
            if party.is_empty() {
                self.end_barbarian_raid(camp);
                return;
            }
            self.barbarian_plans(camp).party = party;
            self.at_the_camps_new_rate(camp, |game| {
                game.barb_raid_stages.insert(camp, BarbRaidStage::Marching);
            });
            self.barb_alerted_until
                .insert(camp, self.turn + RAID_MARCH_TURNS + RAID_TARGET_TURNS);
            return;
        };
        let party = self.barbarian_party(camp);
        let target = self.barb_camp_targets.get(&camp).copied();
        let (Some(target), false) = (target, party.is_empty()) else {
            self.end_barbarian_raid(camp);
            return;
        };
        let within = |place: Pos, range: i32| {
            let near = |unit: &u32| {
                let at = self.units.get(unit).map(|soldier| soldier.pos);
                at.is_some_and(|at| self.wdist(at, place) <= range)
            };
            party.iter().filter(|unit| near(unit)).count()
        };
        match stage {
            BarbRaidStage::Marching => {
                if within(target, RAID_ARRIVAL_RANGE) > 0 {
                    self.barb_raid_stages.insert(camp, BarbRaidStage::AtTarget);
                    self.barb_alerted_until
                        .insert(camp, self.turn + RAID_TARGET_TURNS);
                } else if self.turn + RAID_TARGET_TURNS >= until {
                    self.end_barbarian_raid(camp);
                }
            }
            // An assault has no other end than the city's or its own.
            BarbRaidStage::AtTarget if self.barbarian_camp_assaults(camp) => {
                if self.city_at(target).is_some() {
                    self.barb_alerted_until
                        .insert(camp, self.turn + RAID_TARGET_TURNS);
                } else {
                    self.end_barbarian_raid(camp);
                }
            }
            BarbRaidStage::AtTarget => {
                let scored = self
                    .barb_plans
                    .get(&camp)
                    .is_some_and(|plans| plans.score >= RAID_SCORE_WANTED);
                if scored || self.turn > until {
                    self.barb_raid_stages.insert(camp, BarbRaidStage::GoingHome);
                    self.barb_alerted_until
                        .insert(camp, self.turn + RAID_MARCH_TURNS);
                }
            }
            BarbRaidStage::GoingHome => {
                if within(camp, RAID_HOME_RANGE) > 0
                    && within(camp, RAID_HOME_SPREAD) == party.len()
                {
                    self.the_raid_is_home(camp);
                } else if self.turn >= until {
                    self.end_barbarian_raid(camp);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "raid_tests.rs"]
mod tests;
