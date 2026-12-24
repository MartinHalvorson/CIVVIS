//! The soldiers a camp raises, and the plot they appear on.
//!
//! **Where.** A recruit appears on the camp's own plot. Whoever held it walks
//! out into the party first, so the plot stands open for a turn. In 28 live
//! games a watched holder walked out on 30 of 280 turns, and a soldier nobody
//! had seen before stood there one turn later. A ship has no such plot: it is
//! launched beside its camp.
//!
//! **When.** `Barbarians.xml` gives each tribe a `TurnsToWarriorSpawn`: 10
//! turns naval, 15 melee, 25 cavalry. The spare soldier waits at the camp and
//! counts toward its next party, so a camp left alone raids with some of its
//! force in hand.

use super::*;

/// What a camp did about a recruit this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CampRecruit {
    /// The holder of the plot walked out. The recruit comes next turn, whether
    /// or not the party has set off by then.
    MadeRoom,
    /// The recruit stands on the plot and holds it.
    Landed,
    /// A ship, beside the camp.
    Launched,
    Blocked,
}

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
            // An empty plot is filled whatever the party has: its holder made
            // room for this recruit, or was killed. A ship fills no plot.
            let tribe = self.barbarian_camp_tribe(camp);
            let open = tribe != BarbarianTribe::Naval && !self.barb_camp_guards.contains_key(&camp);
            if !open && self.barbarian_party(camp).len() >= force {
                continue;
            }
            let want_ranged =
                self.barbarian_raid_gathers(camp) && self.barbarian_party_wants_ranged(camp);
            if let Some(kind) = self.choose_barbarian_raid_unit(tribe, want_ranged) {
                self.raise_barbarian(camp, &kind, barbarian);
            }
        }
    }

    /// Whether the next of `camp`'s party is one of its ranged units: they
    /// come after the melee ones.
    pub(super) fn barbarian_party_wants_ranged(&self, camp: Pos) -> bool {
        let party = self.barbarian_party(camp);
        let ranged = party
            .iter()
            .filter(|unit| {
                self.units
                    .get(unit)
                    .is_some_and(|raider| self.rules.units[raider.kind].has_ranged_attack())
            })
            .count();
        let ranged_size = self.barbarian_raid_ranged_size();
        ranged < ranged_size
            && party.len() - ranged >= self.barbarian_raid_force_size() - ranged_size
    }

    /// `camp` raises one `kind`, or makes room for it.
    pub(super) fn raise_barbarian(
        &mut self,
        camp: Pos,
        kind: &str,
        barbarian: usize,
    ) -> CampRecruit {
        if self.rules.units[kind].domain.as_deref() == Some("sea") {
            let Some(ship) = self.place_new_unit(kind, barbarian, camp) else {
                return CampRecruit::Blocked;
            };
            self.barb_raider_homes.insert(ship, camp);
            return CampRecruit::Launched;
        }
        if let Some(guard) = self.barb_camp_guards.get(&camp).copied() {
            return self.guard_walks_out(camp, guard);
        }
        let held = self
            .unit_ids_at(camp)
            .iter()
            .any(|unit| self.unit_kind_is_military(self.units[unit].kind));
        if held {
            return CampRecruit::Blocked;
        }
        let recruit = self.spawn_unit(kind, barbarian, camp);
        self.barb_camp_guards.insert(camp, recruit);
        CampRecruit::Landed
    }

    /// The guard steps to a free tile beside its camp and joins the party.
    fn guard_walks_out(&mut self, camp: Pos, guard: u32) -> CampRecruit {
        let beside = self.nbrs(camp).into_iter().find(|at| {
            self.unit_ids_at(*at).is_empty()
                && self.city_at(*at).is_none()
                && self
                    .map
                    .get(*at)
                    .is_some_and(|tile| self.rules.is_passable(tile) && !self.rules.is_water(tile))
        });
        let Some(beside) = beside else {
            return CampRecruit::Blocked;
        };
        self.barb_camp_guards.remove(&camp);
        if let Some(unit) = self.units.get_mut(&guard) {
            unit.fortified = false;
            unit.fortify_turns = 0;
        }
        self.relocate(guard, beside);
        self.barb_raider_homes.insert(guard, camp);
        self.barb_next_recruit.insert(camp, self.turn + 1);
        CampRecruit::MadeRoom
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

    /// Runs `turns` turns of the camp's own clock.
    fn wait(game: &mut Game, barbarian: usize, turns: u32) {
        for _ in 0..turns {
            game.turn += 1;
            game.barbarian_camps_recruit(barbarian);
        }
    }

    /// A camp on open land, whatever the map put around it.
    fn open_land_around(game: &mut Game, camp: Pos) {
        for at in std::iter::once(camp).chain(game.nbrs(camp)) {
            let tile = game.map.tiles.get_mut(&at).unwrap();
            tile.terrain = Name::new("plains");
            tile.feature = None;
            tile.hills = false;
        }
        game.barb_naval_camps.remove(&camp);
    }

    #[test]
    fn a_camp_left_alone_raises_a_soldier_on_its_tribes_clock() {
        let (mut game, barbarian, camp) = camp_board();
        open_land_around(&mut game, camp);
        let period = Game::turns_to_warrior_spawn(game.barbarian_camp_tribe(camp));
        game.wind_the_recruit_clock(camp);
        wait(&mut game, barbarian, period - 1);
        assert!(game.barbarian_party(camp).is_empty());
        wait(&mut game, barbarian, 1);
        assert_eq!(game.barbarian_party(camp).len(), 1);
        wait(&mut game, barbarian, period + 1);
        assert_eq!(game.barbarian_party(camp).len(), 2);
    }

    #[test]
    fn a_recruit_appears_on_the_plot_its_holder_leaves_open_for_a_turn() {
        let (mut game, barbarian, camp) = camp_board();
        open_land_around(&mut game, camp);
        let guard = game.barb_camp_guards[&camp];
        game.barb_next_recruit.insert(camp, game.turn + 1);

        wait(&mut game, barbarian, 1);
        assert_eq!(game.wdist(game.units[&guard].pos, camp), 1);
        assert_eq!(game.barb_raider_homes.get(&guard), Some(&camp));
        assert!(game.unit_ids_at(camp).is_empty(), "the plot stands open");

        wait(&mut game, barbarian, 1);
        let recruit = game.barb_camp_guards[&camp];
        assert_ne!(recruit, guard);
        assert_eq!(game.units[&recruit].pos, camp);
        assert_eq!(game.barbarian_party(camp), vec![guard]);
    }

    #[test]
    fn a_ship_is_launched_beside_its_camp_and_the_guard_stays() {
        let (mut game, barbarian, camp) = camp_board();
        open_land_around(&mut game, camp);
        let shore = game.nbrs(camp)[0];
        game.map.tiles.get_mut(&shore).unwrap().terrain = Name::new("coast");
        for unit in game.unit_ids_at(shore).to_vec() {
            game.remove_unit(unit);
        }
        let guard = game.barb_camp_guards[&camp];
        assert_eq!(
            game.raise_barbarian(camp, "galley", barbarian),
            CampRecruit::Launched
        );
        assert_eq!(game.barb_camp_guards[&camp], guard);
        assert_eq!(game.units[&guard].pos, camp);
        let party = game.barbarian_party(camp);
        assert_eq!(party.len(), 1);
        assert_eq!(game.units[&party[0]].pos, shore);
    }

    #[test]
    fn spare_soldiers_stop_at_the_size_of_a_party() {
        let (mut game, barbarian, camp) = camp_board();
        open_land_around(&mut game, camp);
        // The board has nobody to walk them off the camp's doorstep.
        for _ in 0..200 {
            wait(&mut game, barbarian, 1);
        }
        assert_eq!(
            game.barbarian_party(camp).len(),
            game.barbarian_raid_force_size()
        );
    }
}
