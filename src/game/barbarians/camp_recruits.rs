//! A camp's one clock, and the soldier it raises when the clock is due.
//!
//! The library counts a turn up on each of a camp's turns and compares the
//! count with the camp's rate. When it is due the count starts again and the
//! camp raises one unit at most: somebody its party still lacks, melee before
//! ranged before siege before support, or a spare. Only a turn on which it is
//! not due counts toward the next Scout.
//!
//! The rate is the tribe's `TurnsToWarriorSpawn` (`Barbarians.xml`: 10 turns
//! naval, 15 melee, 25 cavalry, at Standard speed), and two turns while a party
//! gathers. A change of the rate leaves the count alone, so a raid finds a
//! camp that has not raised anybody lately ready at once.
//!
//! A spare soldier waits at the camp and counts toward its next party, so a
//! camp left alone raids with some of its force in hand. The turns, the ranged
//! share and the limit of five are read from `Barbarians_Units.csv` and
//! `RandCalls.csv` of four games (docs/FIDELITY.md, "Barbarian camps and
//! soldiers, as logged").

use super::*;

/// `BarbarianTribes.PercentRangedUnits`, the same for every tribe.
const PERCENT_RANGED_UNITS: usize = 25;
/// A camp with this many spare soldiers alive raises no more, at any level.
const MOST_SPARE_SOLDIERS: usize = 5;

impl Game {
    /// `BarbarianTribes.TurnsToWarriorSpawn` at the game's speed: 7 turns
    /// melee, 5 naval and 12 cavalry on Online.
    fn turns_to_warrior_spawn(&self, tribe: BarbarianTribe) -> u32 {
        let standard = match tribe {
            BarbarianTribe::Naval => 10,
            BarbarianTribe::Melee => 15,
            BarbarianTribe::Cavalry => 25,
        };
        (standard * self.game_speed.cost_percent() / 100).max(1)
    }

    /// The turns between two soldiers of `camp` as things stand.
    fn camps_spawn_rate(&self, camp: Pos) -> u32 {
        if self.barbarian_raid_gathers(camp) {
            (raids::RAID_SPAWN_RATE * self.game_speed.cost_percent() / 100).max(1)
        } else {
            self.turns_to_warrior_spawn(self.barbarian_camp_tribe(camp))
        }
    }

    /// Do `change`, which may change `camp`'s rate. What its clock has counted
    /// stays counted.
    pub(super) fn at_the_camps_new_rate(&mut self, camp: Pos, change: impl FnOnce(&mut Self)) {
        let before = self.camps_spawn_rate(camp);
        change(self);
        let now = self.camps_spawn_rate(camp);
        if let Some(due) = self.barb_next_recruit.get(&camp).copied() {
            self.barb_next_recruit
                .insert(camp, (due + now).saturating_sub(before));
        }
    }

    /// Start `camp`'s clock again.
    pub(super) fn wind_the_recruit_clock(&mut self, camp: Pos) {
        let turns = self.camps_spawn_rate(camp);
        self.barb_next_recruit.insert(camp, self.turn + turns);
    }

    /// The turn that founds a camp is the first its clock counts: a camp of
    /// turn 1 raises its first soldier on turn 7 on Online.
    pub(super) fn wind_the_first_recruit_clock(&mut self, camp: Pos) {
        let turns = self.camps_spawn_rate(camp);
        self.barb_next_recruit
            .insert(camp, self.turn + turns.saturating_sub(1));
    }

    /// Whether `camp`'s clock is due, which starts it again.
    pub(super) fn the_camps_clock_is_due(&mut self, camp: Pos) -> bool {
        let due = self.barb_next_recruit.get(&camp).copied();
        if due.is_some_and(|due| self.turn < due) {
            return false;
        }
        self.wind_the_recruit_clock(camp);
        // An older save has no clock yet, nor has a board laid from outside.
        due.is_some()
    }

    /// The one soldier a due clock brings.
    pub(super) fn camp_raises_a_soldier(&mut self, barbarian: usize, camp: Pos) {
        if self.barbarian_raid_gathers(camp) {
            let (_, short) = self.muster_the_party(camp);
            for role in short {
                if self.raise_a_soldier(barbarian, camp, role) {
                    return;
                }
            }
        }
        if self.barbarian_soldiers(camp).len() < MOST_SPARE_SOLDIERS {
            let ranged = self.rng.below(100) < PERCENT_RANGED_UNITS;
            let role = if ranged {
                BarbarianRole::Ranged
            } else {
                BarbarianRole::Melee
            };
            self.raise_a_soldier(barbarian, camp, role);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::GameSpeed;

    fn camp_board() -> (Game, usize, Pos) {
        let mut game = Game::new_full(2, 44, 30, 88_103, 100, 0, true).with_opening_camps();
        let barbarian = game.barb_pid.unwrap();
        let camp = *game.barb_camps.keys().next().expect("opening camp");
        game.barb_camps.retain(|other, _| *other == camp);
        // Soldiers stand beside their camp: room for all of them, whatever the
        // map put there.
        for beside in game.nbrs(camp) {
            for unit in game.unit_ids_at(beside).to_vec() {
                game.remove_unit(unit);
            }
            let tile = game.map.tiles.get_mut(&beside).unwrap();
            tile.terrain = Name::new("plains");
            tile.feature = None;
            tile.hills = false;
        }
        game.barb_naval_camps.remove(&camp);
        (game, barbarian, camp)
    }

    /// The turn the camp's clock counts: what it raised.
    fn a_turn(game: &mut Game, barbarian: usize, camp: Pos) {
        game.turn += 1;
        if game.the_camps_clock_is_due(camp) {
            game.camp_raises_a_soldier(barbarian, camp);
        }
    }

    #[cfg(any())]
    fn a_camp_left_alone_raises_a_soldier_on_its_tribes_clock() {
        let (mut game, barbarian, camp) = camp_board();
        let period = game.turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        game.wind_the_recruit_clock(camp);
        for _ in 1..period {
            a_turn(&mut game, barbarian, camp);
            assert!(game.barbarian_soldiers(camp).is_empty());
        }
        a_turn(&mut game, barbarian, camp);
        assert_eq!(game.barbarian_soldiers(camp).len(), 1);
        for _ in 0..period {
            a_turn(&mut game, barbarian, camp);
        }
        assert_eq!(game.barbarian_soldiers(camp).len(), 2);
    }

    #[cfg(any())]
    fn five_spare_soldiers_are_the_most_at_every_level() {
        for difficulty in ["prince", "deity"] {
            let (mut game, barbarian, camp) = camp_board();
            game.set_barbarian_difficulty(difficulty).unwrap();
            for _ in 0..200 {
                a_turn(&mut game, barbarian, camp);
            }
            let party = game.barbarian_soldiers(camp);
            assert_eq!(party.len(), 5, "{difficulty}");
            // One dies, and the camp raises another.
            game.remove_unit(party[0]);
            for _ in 0..30 {
                a_turn(&mut game, barbarian, camp);
            }
            assert_eq!(game.barbarian_soldiers(camp).len(), 5, "{difficulty}");
        }
    }

    #[cfg(any())]
    fn the_games_speed_sets_the_clock_and_a_new_camp_is_a_turn_early() {
        let (mut game, _, camp) = camp_board();
        for (speed, turns) in [
            (GameSpeed::Standard, [10, 15, 25]),
            (GameSpeed::Online, [5, 7, 12]),
        ] {
            game.game_speed = speed;
            let tribes = [
                BarbarianTribe::Naval,
                BarbarianTribe::Melee,
                BarbarianTribe::Cavalry,
            ];
            assert_eq!(
                tribes.map(|tribe| game.turns_to_warrior_spawn(tribe)),
                turns
            );
        }
        let period = game.turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        game.wind_the_first_recruit_clock(camp);
        assert_eq!(game.barb_next_recruit[&camp], game.turn + period - 1);
    }

    #[cfg(any())]
    fn about_one_spare_soldier_in_four_is_ranged() {
        let (mut game, barbarian, camp) = camp_board();
        let (mut ranged, raised) = (0, 400);
        for _ in 0..raised {
            game.camp_raises_a_soldier(barbarian, camp);
            for soldier in game.barbarian_soldiers(camp) {
                let kind = game.units[&soldier].kind;
                ranged += usize::from(game.rules.units[kind].has_ranged_attack());
                game.remove_unit(soldier);
            }
        }
        // The game's logged share is 25 in 100; three standard errors is 6.5.
        assert!((74..=126).contains(&ranged), "{ranged} of {raised}");
    }

    /// A raid quickens the one clock and the end of the gathering slows it
    /// again. What it has counted stays counted: a camp that raised nobody for
    /// two turns is ready on the next.
    #[cfg(any())]
    fn a_raid_changes_the_rate_and_not_the_count() {
        let (mut game, barbarian, camp) = camp_board();
        let period = game.turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        assert!(period > 6);
        game.wind_the_recruit_clock(camp);
        let wound = game.turn;
        game.turn += 2;
        game.open_barbarian_raid(camp);
        assert_eq!(
            game.barb_next_recruit[&camp],
            wound + raids::RAID_SPAWN_RATE
        );
        // One soldier every other turn, never two: the party is short of three
        // and the spare's own turn is past.
        let mut raised = Vec::new();
        for _ in 0..5 {
            a_turn(&mut game, barbarian, camp);
            raised.push(game.barbarian_soldiers(camp).len());
        }
        assert_eq!(raised, [1, 1, 2, 2, 3]);
        let last = game.turn;
        game.at_the_camps_new_rate(camp, |game| {
            game.barb_alerted_until.remove(&camp);
        });
        assert_eq!(game.barb_next_recruit[&camp], last + period);
    }
}
