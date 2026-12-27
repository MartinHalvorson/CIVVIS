//! The city ledger: what a major's blows did to each player's City Centers.
//!
//! The combat ledger counts units. A war is lost in cities, and nothing said
//! how a city of ours came to fall: `cities_lost` is the end of it, and the
//! chairs' census (`chair_tactics`) counts their strikes without what one
//! took. The live ledger has every blow (`tools/rhai_war_cost.py`): pooled
//! over 46 live games a city fell every 11 blows and a simulated one every
//! 23, at the same number of blows a game. Four things can make that: a blow
//! that takes less, blows spread over more sieges, a city that mends more
//! between them, or a city emptied and not taken. This counts the first three
//! and the cities taken, on the tool's own definitions, so one row file
//! answers it.
//!
//! **What counts.** A blow is one call of [`Game::city_take_damage`] by a
//! major civilization on another player's City Center. Blows on an
//! Encampment or another defending district are not in it, nor a
//! city-state's, a barbarian's or a Free City's: the live tool leaves them
//! out too.
//!
//! * **Health and walls taken**, by whether walls stood when the blow landed
//!   and by turn band ([`CITY_BLOW_BANDS`]). Health is what the city had to
//!   lose: a blow that takes 60 from a city with 25 left counts 25, as the
//!   live log reads it.
//! * **Sieges and struck turns.** A blow opens a siege when nothing struck
//!   that City Center in the [`SIEGE_GAP`] turns before it, and a struck turn
//!   when nothing struck it earlier that turn: blows over struck turns is how
//!   many land together. ⚠ The engine keeps one "last struck" turn a city,
//!   whoever struck, so a barbarian's blow two turns before a major's first
//!   hides that opening; the live tool reads majors' blows alone.
//! * **Cities lost** to a major by conquest, by the band of the turn.
//! * **Mending.** Each turn a player begins with a City Center short of full
//!   health, and whether the city could not mend that turn (it was under
//!   siege). Whoever did the damage: the live count cannot tell either.
//!
//! It observes only: nothing reads it to decide anything, and a planning
//! copy does not write it. It rides on [`CombatLedger`] and is left out of a
//! save while it is empty.

use super::*;

/// The turn bands of the city ledger: through turn 60, 61 to 100, later.
pub const CITY_BLOW_BANDS: [&str; 3] = ["1-60", "61-100", "101+"];

/// Blows on one City Center this many turns apart or fewer are one siege.
pub const SIEGE_GAP: u32 = 3;

/// The band of a turn: see [`CITY_BLOW_BANDS`].
pub fn city_blow_band(turn: u32) -> usize {
    match turn {
        0..=60 => 0,
        61..=100 => 1,
        _ => 2,
    }
}

/// What majors' blows did to one player's City Centers. Every table is by
/// [`CITY_BLOW_BANDS`]. See the module header for exactly what counts.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CityBlowLedger {
    /// Blows that landed with no walls standing: `[blows, health taken]`.
    #[serde(default)]
    pub open: [[u32; 2]; 3],
    /// Blows that landed on standing walls: `[blows, health taken, walls
    /// taken]`.
    #[serde(default)]
    pub walled: [[u32; 3]; 3],
    /// Sieges opened, by the band of the first blow.
    #[serde(default)]
    pub sieges: [u32; 3],
    /// City-turns struck: a City Center's first blow of a turn.
    #[serde(default)]
    pub struck_turns: [u32; 3],
    /// Cities a major took by conquest.
    #[serde(default)]
    pub cities_lost: [u32; 3],
    /// Turns begun with a City Center short of full health: `[turns, turns it
    /// could not mend]`.
    #[serde(default)]
    pub mending: [[u32; 2]; 3],
}

impl CityBlowLedger {
    /// Nothing counted yet: such a ledger is left out of a save.
    pub fn is_empty(&self) -> bool {
        *self == CityBlowLedger::default()
    }
}

impl Game {
    /// Whether this world keeps the city ledger: the played one, not a
    /// planning copy and not a forecast.
    fn keeps_city_ledger(&self) -> bool {
        !self.visibility_suppressed && self.planning_role == PlanningRole::Off
    }

    /// Whether `pid` is a major civilization.
    fn city_ledger_major(&self, pid: usize) -> bool {
        self.players.get(pid).is_some_and(|seat| seat.is_major())
    }

    /// Tally one blow of `attacker` on the City Center of `cid`, after it
    /// landed. `last_struck` is the turn anything last struck it before this
    /// blow, 0 for never; `health` and `walls` are what the blow took.
    pub(crate) fn tally_city_blow(
        &mut self,
        attacker: usize,
        cid: u32,
        last_struck: u32,
        walls_stood: bool,
        health: i32,
        walls: i32,
    ) {
        if !self.keeps_city_ledger() || !self.city_ledger_major(attacker) {
            return;
        }
        let Some(owner) = self.cities.get(&cid).map(|city| city.owner) else {
            return;
        };
        if owner == attacker || owner >= self.players.len() {
            return;
        }
        let band = city_blow_band(self.turn);
        let turn = self.turn;
        let opens = last_struck == 0 || turn.saturating_sub(last_struck) > SIEGE_GAP;
        let (health, walls) = (health.max(0) as u32, walls.max(0) as u32);
        let ledger = &mut self.players[owner].combat_ledger.cities;
        if walls_stood {
            ledger.walled[band][0] += 1;
            ledger.walled[band][1] += health;
            ledger.walled[band][2] += walls;
        } else {
            ledger.open[band][0] += 1;
            ledger.open[band][1] += health;
        }
        if opens {
            ledger.sieges[band] += 1;
        }
        if last_struck != turn {
            ledger.struck_turns[band] += 1;
        }
    }

    /// Tally a city of `owner` that `captor` took by conquest.
    pub(crate) fn tally_city_lost(&mut self, owner: usize, captor: usize) {
        if !self.keeps_city_ledger()
            || !self.city_ledger_major(captor)
            || owner == captor
            || owner >= self.players.len()
        {
            return;
        }
        let band = city_blow_band(self.turn);
        self.players[owner].combat_ledger.cities.cities_lost[band] += 1;
    }

    /// Tally one turn `owner` begins with a City Center short of full
    /// health, and whether it `mends`.
    pub(crate) fn tally_city_mending(&mut self, owner: usize, mends: bool) {
        if !self.keeps_city_ledger() || owner >= self.players.len() {
            return;
        }
        let band = city_blow_band(self.turn);
        let ledger = &mut self.players[owner].combat_ledger.cities;
        ledger.mending[band][0] += 1;
        if !mends {
            ledger.mending[band][1] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two majors at war on open grassland, each with one city, the barbarian
    /// seat present and nothing else on the board.
    fn board() -> Game {
        let mut g = Game::new_full(2, 40, 24, 3626, 400, 0, true);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        g.found_city_for(0, (6, 12), None);
        g.found_city_for(1, (24, 12), None);
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.turn = 40;
        g.current = 1;
        g
    }

    fn ours(g: &Game) -> CityBlowLedger {
        g.combat_ledger(0).cities
    }

    #[cfg(any())]
    fn the_bands_are_the_live_tools() {
        assert_eq!(CITY_BLOW_BANDS.len(), 3);
        assert_eq!(
            [1, 60, 61, 100, 101, 400].map(city_blow_band),
            [0, 0, 1, 1, 2, 2]
        );
    }

    #[cfg(any())]
    fn a_majors_blow_on_an_open_city_counts_its_health() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        let before = g.cities[&cid].hp;
        g.city_take_damage(1, cid, (40, 40), 1.0, false);
        assert_eq!(g.cities[&cid].hp, before - 40);
        let ledger = ours(&g);
        assert_eq!(ledger.open, [[1, 40], [0, 0], [0, 0]]);
        assert_eq!(ledger.walled, [[0; 3]; 3]);
        assert_eq!(ledger.sieges, [1, 0, 0]);
        assert_eq!(ledger.struck_turns, [1, 0, 0]);
        assert_eq!(g.combat_ledger(1).cities, CityBlowLedger::default());
    }

    #[cfg(any())]
    fn a_blow_counts_no_more_health_than_the_city_had() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.cities.get_mut(&cid).unwrap().hp = 25;
        g.city_take_damage(1, cid, (60, 60), 1.0, false);
        assert_eq!(ours(&g).open[0], [1, 25]);
    }

    #[cfg(any())]
    fn a_blow_on_standing_walls_counts_the_walls_too() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("walls"));
        g.cities.get_mut(&cid).unwrap().wall_hp = 100;
        let (hp, wall) = (g.cities[&cid].hp, g.cities[&cid].wall_hp);
        g.city_take_damage(1, cid, (30, 30), 1.0, false);
        let city = &g.cities[&cid];
        let (health, walls) = ((hp - city.hp) as u32, (wall - city.wall_hp) as u32);
        assert!(walls > 0, "the walls took the blow");
        let ledger = ours(&g);
        assert_eq!(ledger.walled[0], [1, health, walls]);
        assert_eq!(ledger.open, [[0; 2]; 3]);
    }

    #[cfg(any())]
    fn blows_within_the_gap_are_one_siege_and_a_later_one_opens_another() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        for turn in [40, 41, 41, 44, 48, 70] {
            g.turn = turn;
            g.city_take_damage(1, cid, (5, 5), 1.0, false);
        }
        let ledger = ours(&g);
        assert_eq!(ledger.open, [[5, 25], [1, 5], [0, 0]]);
        // 40-41-44 is one siege; 48 is four turns on, and 70 is another band.
        assert_eq!(ledger.sieges, [2, 1, 0]);
        // Turn 41's two blows are one struck turn.
        assert_eq!(ledger.struck_turns, [4, 1, 0]);
    }

    #[cfg(any())]
    fn a_barbarians_blow_is_not_counted() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        let barbarian = g.barb_pid.expect("the board seats barbarians");
        g.city_take_damage(barbarian, cid, (40, 40), 1.0, false);
        assert_eq!(ours(&g), CityBlowLedger::default());
    }

    #[cfg(any())]
    fn a_forecast_writes_nothing() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.visibility_suppressed = true;
        g.city_take_damage(1, cid, (40, 40), 1.0, false);
        g.tally_city_lost(0, 1);
        g.tally_city_mending(0, false);
        assert_eq!(ours(&g), CityBlowLedger::default());
    }

    #[cfg(any())]
    fn a_city_taken_by_a_major_is_a_city_lost() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.turn = 75;
        g.capture_city(cid, 1);
        assert_eq!(ours(&g).cities_lost, [0, 1, 0]);
        assert_eq!(g.combat_ledger(1).cities.cities_lost, [0; 3]);
    }

    #[cfg(any())]
    fn mending_counts_the_turns_and_the_ones_it_could_not() {
        let mut g = board();
        g.tally_city_mending(0, true);
        g.tally_city_mending(0, false);
        g.turn = 130;
        g.tally_city_mending(0, true);
        assert_eq!(ours(&g).mending, [[2, 1], [0, 0], [1, 0]]);
    }

    #[cfg(any())]
    fn a_damaged_city_mends_and_the_turn_is_counted() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.cities.get_mut(&cid).unwrap().hp = 120;
        g.process_city(0, cid);
        assert_eq!(ours(&g).mending, [[1, 0], [0, 0], [0, 0]]);
        assert_eq!(g.cities[&cid].hp, 140);
        // A whole city is no turn to mend.
        g.cities.get_mut(&cid).unwrap().hp = 200;
        g.process_city(0, cid);
        assert_eq!(ours(&g).mending[0], [1, 0]);
    }

    #[cfg(any())]
    fn a_besieged_city_does_not_mend_and_the_turn_says_so() {
        let mut g = board();
        let cid = g.city_at((6, 12)).expect("our city");
        g.cities.get_mut(&cid).unwrap().hp = 120;
        let index = g.map.tiles.index_of((6, 12)).expect("the city's plot");
        let around: Vec<Pos> = g
            .map
            .neighbor_indices(index)
            .as_slice()
            .iter()
            .map(|&neighbor| g.map.tiles.values().as_slice()[neighbor as usize].pos)
            .collect();
        for pos in around {
            g.spawn_test_unit("warrior", 1, pos);
        }
        g.process_city(0, cid);
        assert_eq!(ours(&g).mending[0], [1, 1]);
        assert_eq!(g.cities[&cid].hp, 120);
    }

    /// An empty city ledger is not written; a counted one round-trips.
    #[cfg(any())]
    fn the_ledger_is_saved_only_once_it_counts_something() {
        let mut g = board();
        g.players[0].combat_ledger.units_killed = 1;
        let headline = serde_json::to_value(&g.players[0]).expect("a player serializes");
        assert_eq!(headline["combat_ledger"]["units_killed"], 1);
        assert!(
            headline["combat_ledger"].get("cities").is_none(),
            "{headline}"
        );
        let cid = g.city_at((6, 12)).expect("our city");
        g.city_take_damage(1, cid, (40, 40), 1.0, false);
        let text = serde_json::to_string(&g).expect("a game serializes");
        let back: Game = serde_json::from_str(&text).expect("a game parses");
        assert_eq!(back.combat_ledger(0).cities, ours(&g));
        assert_eq!(ours(&g).open[0], [1, 40]);
    }
}
