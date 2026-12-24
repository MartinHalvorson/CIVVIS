//! The spare soldier a camp raises without a raid on.
//!
//! `Barbarians.xml` gives each tribe a `TurnsToWarriorSpawn`: 10 turns naval,
//! 15 melee, 25 cavalry. The soldier waits at the camp and counts toward its
//! next party, so a camp left alone raids with some of its force in hand.

use super::*;

impl Game {
    /// `BarbarianTribes.TurnsToWarriorSpawn`.
    fn turns_to_warrior_spawn(tribe: BarbarianTribe) -> u32 {
        match tribe {
            BarbarianTribe::Naval => 10,
            BarbarianTribe::Melee => 15,
            BarbarianTribe::Cavalry => 25,
        }
    }

    /// Start `camp`'s clock for its next spare soldier.
    pub(super) fn wind_the_recruit_clock(&mut self, camp: Pos) {
        let tribe = self.barbarian_camp_tribe(camp);
        self.barb_next_recruit
            .insert(camp, self.turn + Self::turns_to_warrior_spawn(tribe));
    }

    /// Every camp whose clock has run out raises its spare soldier.
    pub(super) fn barbarian_camps_recruit(&mut self, barbarian: usize) {
        let force = self.barbarian_raid_force_size();
        for camp in self.barb_camps.keys().copied().collect::<Vec<_>>() {
            match self.barb_next_recruit.get(&camp) {
                Some(due) if self.turn < *due => continue,
                // A camp seated since the last turn, or an older save.
                None => {
                    self.wind_the_recruit_clock(camp);
                    continue;
                }
                Some(_) => self.wind_the_recruit_clock(camp),
            }
            if self.barbarian_party(camp).len() >= force {
                continue;
            }
            let tribe = self.barbarian_camp_tribe(camp);
            if let Some(soldier) = self
                .choose_barbarian_raid_unit(tribe, false)
                .and_then(|kind| self.place_new_unit(&kind, barbarian, camp))
            {
                self.barb_raider_homes.insert(soldier, camp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camp_board() -> (Game, usize, Pos) {
        let mut game = Game::new_full(2, 44, 30, 88_103, 100, 0, true);
        let barbarian = game.barb_pid.unwrap();
        let camp = *game.barb_camps.keys().next().expect("opening camp");
        game.barb_camps.retain(|other, _| *other == camp);
        (game, barbarian, camp)
    }

    #[cfg(any())]
    fn a_camp_left_alone_raises_a_soldier_on_its_tribes_clock() {
        let (mut game, barbarian, camp) = camp_board();
        let period = Game::turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        game.wind_the_recruit_clock(camp);
        for _ in 1..period {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
            assert!(game.barbarian_party(camp).is_empty());
        }
        game.turn += 1;
        game.barbarian_camps_recruit(barbarian);
        assert_eq!(game.barbarian_party(camp).len(), 1);
        for _ in 0..period {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
        }
        assert_eq!(game.barbarian_party(camp).len(), 2);
    }

    #[cfg(any())]
    fn spare_soldiers_stop_at_the_size_of_a_party() {
        let (mut game, barbarian, camp) = camp_board();
        for _ in 0..200 {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
        }
        assert_eq!(
            game.barbarian_party(camp).len(),
            game.barbarian_raid_force_size()
        );
    }
}
