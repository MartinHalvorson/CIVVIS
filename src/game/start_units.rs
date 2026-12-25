//! The units a computer player gets for the difficulty (`MajorStartingUnits`).
//!
//! The extra soldiers stand on the map before turn 1. The table marks the extra
//! Settlers and Builders `OnDistrictCreated`: each city the player founds brings
//! one of each, until it has had as many as its level gives. The Settler stands
//! in the city and the Builder beside it, and neither moves that turn. Counted
//! at Deity on 88 first, 86 second and 81 third cities of live games
//! (docs/FIDELITY.md, "Extra Settlers and Builders come with the cities").

use super::*;

/// Placed in this order: a tile holds one civilian, and the Settler has the city's.
const WITH_A_CITY: [(&str, &str); 2] = [
    ("settler", "start_settlers_owed"),
    ("builder", "start_builders_owed"),
];

impl Game {
    /// At setup: the soldiers now, the others noted for the cities to come.
    pub(super) fn deal_start_units(&mut self, pid: usize, pos: Pos) {
        let bonus = self
            .ai_handicap_spec(pid)
            .map(|spec| spec.ai_bonus_units.clone())
            .unwrap_or_default();
        for (kind, count) in bonus {
            match WITH_A_CITY.iter().find(|(civilian, _)| *civilian == kind) {
                Some((_, owed)) => {
                    self.players[pid]
                        .counters
                        .insert(owed.to_string(), count as i64);
                }
                None => {
                    for _ in 0..count {
                        self.spawn_unit(&kind, pid, pos);
                    }
                }
            }
        }
    }

    /// A city `pid` has just founded at `pos` brings the next of them.
    pub(super) fn start_units_with_a_city(&mut self, pid: usize, pos: Pos) {
        for (kind, owed) in WITH_A_CITY {
            let left = self.players[pid].counters.get(owed).copied().unwrap_or(0);
            if left == 0 {
                continue;
            }
            self.players[pid]
                .counters
                .insert(owed.to_string(), left - 1);
            if let Some(unit) = self.place_new_unit(kind, pid, pos) {
                self.units.get_mut(&unit).unwrap().moves_left = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(game: &Game, pid: usize, kind: &str) -> usize {
        game.units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == kind)
            .count()
    }

    /// Found a city with `pid`'s first Settler, moved clear of the others.
    fn found(game: &mut Game, pid: usize) -> Pos {
        let settler = *game
            .player_unit_ids(pid)
            .iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("a Settler to found with");
        if !game.can_found_city(settler) {
            let tiles: Vec<Pos> = game.map.tiles.values().map(|tile| tile.pos).collect();
            let room = tiles.into_iter().any(|pos| {
                game.relocate(settler, pos);
                game.can_found_city(settler)
            });
            assert!(room, "room for a city");
        }
        game.units.get_mut(&settler).unwrap().moves_left = 2.0;
        let pos = game.units[&settler].pos;
        game.do_found_city(pid, settler).unwrap();
        pos
    }

    fn deity() -> Game {
        let mut options = GameOptions::new(2, 44, 30, 88_104, 100, 0);
        options.difficulty = "deity".to_string();
        options.barbarians = false;
        options.human_seats.insert(0);
        Game::new_with(options)
    }

    #[test]
    fn a_deity_players_first_two_cities_bring_a_settler_and_a_builder_each() {
        let mut game = deity();
        // Soldiers at once, one Settler, and no Builder.
        assert_eq!(units(&game, 1, "warrior"), 5);
        assert_eq!(units(&game, 1, "settler"), 1);
        assert_eq!(units(&game, 1, "builder"), 0);
        for city in 1..=2 {
            let pos = found(&mut game, 1);
            assert_eq!(units(&game, 1, "settler"), 1, "city {city}");
            assert_eq!(units(&game, 1, "builder"), city);
            let settler = game
                .units
                .values()
                .find(|unit| unit.owner == 1 && unit.kind == "settler")
                .unwrap();
            assert_eq!(settler.pos, pos, "the Settler stands in the city");
            assert_eq!(settler.moves_left, 0.0, "and waits a turn");
        }
        found(&mut game, 1);
        assert_eq!(units(&game, 1, "settler"), 0, "the third brings nothing");
        assert_eq!(units(&game, 1, "builder"), 2);
    }

    #[test]
    fn a_persons_city_brings_nothing() {
        let mut game = deity();
        found(&mut game, 0);
        assert_eq!(units(&game, 0, "settler"), 0);
        assert_eq!(units(&game, 0, "builder"), 0);
    }
}
