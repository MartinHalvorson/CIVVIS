//! The units a computer player gets for the difficulty (`MajorStartingUnits`).
//!
//! The extra soldiers stand on the map before turn 1, one to a tile around the
//! Settler, and so does the Warrior every player opens with (docs/FIDELITY.md,
//! "Warriors start beside the Settler"). The table marks the extra
//! Settlers and Builders `OnDistrictCreated`: each city the player founds brings
//! one of each, until it has had as many as its level gives. The Settler stands
//! in the city and the Builder beside it, and neither moves that turn. Counted
//! at Deity on 88 first, 86 second and 81 third cities of live games
//! (docs/FIDELITY.md, "Extra Settlers and Builders come with the cities").

use super::start_era::Place;
use super::*;

/// The kinds a new city may bring, in any start era. Placed in this order: a tile holds one
/// civilian, and the Settler has the city's.
const WITH_A_CITY: [&str; 7] = [
    "settler",
    "builder",
    "trader",
    "spearman",
    "pikeman",
    "pike_and_shot",
    "at_crew",
];

/// The counter of the units of a `kind` still to come with cities: `start_settlers_owed`.
fn owed(kind: &str) -> String {
    format!("start_{kind}s_owed")
}

/// The headings (`hex::DIRS`) a starting soldier tries: west, north-west,
/// south-west, north-east, south-east, east.
const ABOUT_THE_START: [usize; 6] = [3, 4, 2, 5, 1, 0];

impl Game {
    /// A soldier, the player's own kind of it, on the first free tile about the
    /// start `pos`. Past the six tiles beside it the order is not measured. On
    /// an island too small for them all, the rest stand on the nearest tile that
    /// will have them.
    pub(super) fn place_start_soldier(&mut self, kind: &str, pid: usize, pos: Pos) {
        let kind = self.player_unit_replacement(pid, Name::new(kind));
        let ground = |spot: Pos| {
            let tile = self.map.get(spot)?;
            (self.rules.is_passable(tile)).then(|| self.rules.is_water(tile))
        };
        let same = ground(pos);
        let beside = ABOUT_THE_START
            .iter()
            .filter_map(|heading| self.map.step(pos, *heading));
        let free = beside
            .chain((2..=3).flat_map(|radius| self.wring(pos, radius)))
            .find(|spot| ground(*spot) == same && self.unit_ids_at(*spot).is_empty());
        let soldier = self.spawn_unit(&kind, pid, free.unwrap_or(pos));
        if free.is_none() {
            let fits =
                |uid, spot, moving: &BTreeSet<u32>| self.fits_when_displaced(uid, spot, moving);
            if let Some(spot) = self.nearest_displacement(soldier, fits) {
                self.relocate(soldier, spot);
            }
        }
    }

    /// The same on the start tile itself, unless a unit of its class has that.
    fn place_start_unit(&mut self, kind: &str, pid: usize, pos: Pos) {
        let kind = self.player_unit_replacement(pid, Name::new(kind));
        let class = &self.rules.units[kind].class;
        let taken = self.unit_ids_at(pos).iter().any(|unit| {
            let unit = &self.units[unit];
            self.rules.units[unit.kind].class == *class
        });
        if taken {
            self.place_start_soldier(&kind, pid, pos);
        } else {
            self.spawn_unit(&kind, pid, pos);
        }
    }

    fn owe_start_units(&mut self, pid: usize, kind: &str, count: usize) {
        debug_assert!(WITH_A_CITY.contains(&kind), "no city brings a {kind}");
        *self.players[pid].counters.entry(owed(kind)).or_insert(0) += count as i64;
    }

    /// At setup: what every player of this start era has, and what a computer player has on
    /// top for its difficulty. Those that come with cities are only noted.
    pub(super) fn deal_start_units(&mut self, pid: usize, pos: Pos) {
        self.arming_no_city(pid, |game| game.place_start_units(pid, pos));
    }

    fn place_start_units(&mut self, pid: usize, pos: Pos) {
        let era = self.opening_era();
        for &(kind, count, place) in era.units {
            let kind = self.opening_kind(kind);
            if place == Place::City {
                self.owe_start_units(pid, kind, count);
                continue;
            }
            for _ in 0..count {
                match place {
                    Place::Beside => self.place_start_soldier(kind, pid, pos),
                    _ => self.place_start_unit(kind, pid, pos),
                }
            }
        }
        let bonus = self
            .ai_handicap_spec(pid)
            .map(|spec| spec.ai_bonus_units.clone())
            .unwrap_or_default();
        for (kind, count) in bonus {
            if WITH_A_CITY.contains(&kind.as_str()) {
                self.owe_start_units(pid, &kind, count);
                continue;
            }
            // The table has the same number of every era's own soldier.
            let kind = if kind == "warrior" {
                self.opening_kind(era.soldier)
            } else {
                &kind
            };
            for _ in 0..count {
                self.place_start_soldier(kind, pid, pos);
            }
        }
    }

    /// A city-state's, about its city: from Emperor up one more soldier for each level.
    pub(super) fn deal_city_state_start_units(&mut self, pid: usize, pos: Pos) {
        let era = self.opening_era();
        let extra = self.difficulty_spec().order.saturating_sub(4);
        let soldiers = std::iter::repeat_n(&era.city_state_soldier, extra);
        self.arming_no_city(pid, |game| {
            for kind in era.city_state_units.iter().chain(soldiers) {
                let kind = game.opening_kind(kind);
                game.place_city_state_starting_unit(kind, pid, pos);
            }
        });
    }

    /// A city `pid` has just founded at `pos` brings the next of them, one of each kind.
    pub(super) fn start_units_with_a_city(&mut self, pid: usize, pos: Pos) {
        for kind in WITH_A_CITY {
            let owed = owed(kind);
            let left = self.players[pid].counters.get(&owed).copied().unwrap_or(0);
            if left == 0 {
                continue;
            }
            self.players[pid].counters.insert(owed, left - 1);
            let kind = self.player_unit_replacement(pid, Name::new(kind));
            if let Some(unit) = self.place_new_unit(&kind, pid, pos) {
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

    #[cfg(any())]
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

    #[cfg(any())]
    fn starting_warriors_stand_about_the_settler_in_the_games_order() {
        let mut game = Game::new_full(1, 24, 16, 88_105, 100, 0, false);
        let start = (8, 8);
        for spot in game.wdisk(start, 2) {
            let mut tile = crate::world::Tile::new(spot);
            tile.terrain = crate::name!("plains");
            *game.map.tiles.get_mut(&spot).unwrap() = tile;
            for unit in game.units_at(spot) {
                game.remove_unit(unit);
            }
        }
        // A Deity start with water to its north-east, as logged.
        game.map.tiles.get_mut(&(8, 9)).unwrap().terrain = crate::name!("coast");
        let before: Vec<u32> = game.units.keys().copied().collect();
        for _ in 0..5 {
            game.place_start_soldier("warrior", 0, start);
        }
        let stands: Vec<Pos> = game
            .units
            .values()
            .filter(|unit| !before.contains(&unit.id))
            .map(|unit| unit.pos)
            .collect();
        assert_eq!(stands, [(7, 8), (7, 9), (8, 7), (9, 7), (9, 8)]);
    }

    #[cfg(any())]
    fn warriors_too_many_for_their_island_stand_on_the_next_one() {
        let mut game = Game::new_full(1, 24, 16, 88_105, 100, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.hills = false;
        }
        let (start, beside, far) = ((8, 8), (9, 8), (14, 8));
        for spot in [start, beside, far] {
            game.map.tiles.get_mut(&spot).unwrap().terrain = crate::name!("plains");
        }
        for _ in 0..3 {
            game.place_start_soldier("warrior", 0, start);
        }
        let stands: Vec<Pos> = game.units.values().map(|unit| unit.pos).collect();
        assert_eq!(stands, [beside, start, far]);
    }

    #[cfg(any())]
    fn the_aztecs_and_gaul_open_with_their_own_warriors() {
        let mut options = GameOptions::new(3, 44, 30, 88_106, 100, 0);
        options.civs = ["Aztec", "Gaul", "Rome"].map(str::to_string).to_vec();
        options.difficulty = "king".to_string();
        options.barbarians = false;
        let game = Game::new_with(options);
        assert_eq!(units(&game, 0, "eagle_warrior"), 2);
        assert_eq!(units(&game, 1, "gaesatae"), 2);
        assert_eq!(units(&game, 2, "warrior"), 2);
        assert_eq!(units(&game, 0, "warrior") + units(&game, 1, "warrior"), 0);
    }

    /// The first Aztec city of 48 logged games: 13 on its banner until another
    /// Eagle Warrior is trained, and then 21.
    #[cfg(any())]
    fn the_units_one_starts_with_arm_no_city() {
        let mut options = GameOptions::new(2, 44, 30, 88_106, 100, 0);
        options.civs = ["Aztec", "Rome"].map(str::to_string).to_vec();
        options.barbarians = false;
        let mut game = Game::new_with(options);
        assert_eq!(units(&game, 0, "eagle_warrior"), 1);
        found(&mut game, 0);
        let city = game.player_city_ids(0)[0];
        let at = game.cities[&city].pos;
        for unit in game.units_at(at) {
            game.remove_unit(unit);
        }
        assert_eq!(game.city_banner_strength(city), 13.0);
        game.arming_no_city(0, |game| game.spawn_unit("swordsman", 0, at));
        for unit in game.units_at(at) {
            game.remove_unit(unit);
        }
        assert_eq!(game.city_banner_strength(city), 13.0, "nor does a prisoner");
        let trained = game.spawn_unit("eagle_warrior", 0, at);
        game.remove_unit(trained);
        assert_eq!(game.city_banner_strength(city), 21.0);
    }

    #[cfg(any())]
    fn a_new_game_has_one_unit_of_a_kind_to_a_tile() {
        let game = deity();
        for unit in game.units.values() {
            let same = |other: &&Unit| other.pos == unit.pos && other.kind == unit.kind;
            assert_eq!(game.units.values().filter(same).count(), 1);
        }
    }

    #[cfg(any())]
    fn a_persons_city_brings_nothing() {
        let mut game = deity();
        found(&mut game, 0);
        assert_eq!(units(&game, 0, "settler"), 0);
        assert_eq!(units(&game, 0, "builder"), 0);
    }
}
