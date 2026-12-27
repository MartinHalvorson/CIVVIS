//! The spare soldier a camp raises without a raid on.
//!
//! `Barbarians.xml` gives each tribe a `TurnsToWarriorSpawn`: 10 turns naval,
//! 15 melee, 25 cavalry, at Standard speed. The soldier waits at the camp and
//! counts toward its next party, so a camp left alone raids with some of its
//! force in hand. The turns, the ranged share and the limit of five are read
//! from `Barbarians_Units.csv` and `RandCalls.csv` of four games
//! (docs/FIDELITY.md, "Barbarian camps and soldiers, as logged").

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

    /// Start `camp`'s clock for its next spare soldier.
    pub(super) fn wind_the_recruit_clock(&mut self, camp: Pos) {
        let turns = self.turns_to_warrior_spawn(self.barbarian_camp_tribe(camp));
        self.barb_next_recruit.insert(camp, self.turn + turns);
    }

    /// A new camp's first soldier comes a turn early: a camp of turn 1 raises
    /// it on turn 7 on Online.
    pub(super) fn wind_the_first_recruit_clock(&mut self, camp: Pos) {
        let turns = self.turns_to_warrior_spawn(self.barbarian_camp_tribe(camp));
        self.barb_next_recruit
            .insert(camp, self.turn + turns.saturating_sub(1));
    }

    /// Every camp whose clock has run out raises its spare soldier. The camps
    /// whose clock did are returned.
    pub(super) fn barbarian_camps_recruit(&mut self, barbarian: usize) -> BTreeSet<Pos> {
        let mut due = BTreeSet::new();
        for camp in self.barb_camps.keys().copied().collect::<Vec<_>>() {
            match self.barb_next_recruit.get(&camp) {
                Some(due) if self.turn < *due => continue,
                // An older save.
                None => {
                    self.wind_the_recruit_clock(camp);
                    continue;
                }
                Some(_) => self.wind_the_recruit_clock(camp),
            }
            due.insert(camp);
            if self.barbarian_soldiers(camp).len() >= MOST_SPARE_SOLDIERS {
                continue;
            }
            let tribe = self.barbarian_camp_tribe(camp);
            let ranged = self.rng.below(100) < PERCENT_RANGED_UNITS;
            if let Some(soldier) = self
                .choose_barbarian_raid_unit(tribe, ranged)
                .and_then(|kind| self.place_new_unit(&kind, barbarian, camp))
            {
                self.barb_raider_homes.insert(soldier, camp);
            }
        }
        due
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

    #[cfg(any())]
    fn a_camp_left_alone_raises_a_soldier_on_its_tribes_clock() {
        let (mut game, barbarian, camp) = camp_board();
        let period = game.turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        game.wind_the_recruit_clock(camp);
        for _ in 1..period {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
            assert!(game.barbarian_soldiers(camp).is_empty());
        }
        game.turn += 1;
        game.barbarian_camps_recruit(barbarian);
        assert_eq!(game.barbarian_soldiers(camp).len(), 1);
        for _ in 0..period {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
        }
        assert_eq!(game.barbarian_soldiers(camp).len(), 2);
    }

    #[cfg(any())]
    fn five_spare_soldiers_are_the_most_at_every_level() {
        for difficulty in ["prince", "deity"] {
            let (mut game, barbarian, camp) = camp_board();
            game.set_barbarian_difficulty(difficulty).unwrap();
            for _ in 0..200 {
                game.turn += 1;
                game.barbarian_camps_recruit(barbarian);
            }
            let party = game.barbarian_soldiers(camp);
            assert_eq!(party.len(), 5, "{difficulty}");
            // One dies, and the camp raises another.
            game.remove_unit(party[0]);
            for _ in 0..30 {
                game.turn += 1;
                game.barbarian_camps_recruit(barbarian);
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
            game.barb_next_recruit.insert(camp, game.turn);
            game.barbarian_camps_recruit(barbarian);
            for soldier in game.barbarian_soldiers(camp) {
                let kind = game.units[&soldier].kind;
                ranged += usize::from(game.rules.units[kind].has_ranged_attack());
                game.remove_unit(soldier);
            }
        }
        // The game's logged share is 25 in 100; three standard errors is 6.5.
        assert!((74..=126).contains(&ranged), "{ranged} of {raised}");
    }
}
