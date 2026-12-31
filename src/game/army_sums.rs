//! What each seat's units add up to in military strength.
//!
//! The war log reads every belligerent's strength after every action, and the
//! AI reads its rivals' over and over. The sum is kept on the unit roster until
//! one of the seat's units is hurt, healed, joined, changed or lost: a move
//! leaves it alone.

use super::*;
use std::cell::Cell;

/// Seats beyond these add their units up each time: city-states, which have few.
/// A board is copied and passed on whole hundreds of times a turn: this stays small.
const SEATS: usize = 16;

/// The sum holds whatever becomes of its seat's own record.
const WITHOUT_A_CORPS: u64 = u64::MAX;

#[derive(Clone)]
pub(super) struct ArmySums {
    /// The address of the rules the sums were read under.
    rules: Cell<usize>,
    /// Not a number where nothing is kept.
    sums: [Cell<f64>; SEATS],
    /// The state of the seat each sum was read under. What a Corps is worth
    /// follows from its owner's civics and civilization.
    seats: [Cell<u64>; SEATS],
}

impl Default for ArmySums {
    fn default() -> Self {
        Self {
            rules: Cell::new(0),
            sums: std::array::from_fn(|_| Cell::new(f64::NAN)),
            seats: std::array::from_fn(|_| Cell::new(WITHOUT_A_CORPS)),
        }
    }
}

impl ArmySums {
    pub(super) fn forget(&self, owner: usize) {
        if let Some(sum) = self.sums.get(owner) {
            sum.set(f64::NAN);
        }
    }

    pub(super) fn forget_all(&self) {
        for sum in &self.sums {
            sum.set(f64::NAN);
        }
    }

    fn of(&self, rules: usize, owner: usize, seat: u64) -> Option<f64> {
        let sum = self.sums.get(owner)?.get();
        let read_under = self.seats[owner].get();
        let holds = self.rules.get() == rules
            && !sum.is_nan()
            && (read_under == WITHOUT_A_CORPS || read_under == seat);
        holds.then_some(sum)
    }

    fn keep(&self, rules: usize, owner: usize, seat: u64, sum: f64) {
        if self.rules.replace(rules) != rules {
            self.forget_all();
        }
        if let Some(kept) = self.sums.get(owner) {
            kept.set(sum);
            self.seats[owner].set(seat);
        }
    }
}

impl Game {
    /// What the seat's units add up to in military strength, each by the
    /// health it has left.
    pub(super) fn army_strength(&self, pid: usize) -> f64 {
        let rules = Arc::as_ptr(&self.rules) as usize;
        let seat = self.players.seat_epoch(pid).unwrap_or(0);
        let sums = self.units.army_sums();
        if let Some(sum) = sums.of(rules, pid, seat) {
            debug_assert_eq!(
                sum.to_bits(),
                self.add_up_army(pid).0.to_bits(),
                "the kept strength of seat {pid}'s army went stale on turn {}",
                self.turn
            );
            return sum;
        }
        let (sum, has_corps) = self.add_up_army(pid);
        let read_under = if has_corps { seat } else { WITHOUT_A_CORPS };
        sums.keep(rules, pid, read_under, sum);
        sum
    }

    /// The sum itself, and whether a Corps or an Army is in it.
    fn add_up_army(&self, pid: usize) -> (f64, bool) {
        let power_table = UnitPowerTable::get(&self.rules);
        self.units.with_owner_ids(pid, |uids| {
            let (mut sum, mut has_corps) = (0.0, false);
            for &uid in uids {
                let unit = &self.units[&uid];
                sum += self.unit_military_power(power_table, unit);
                has_corps |= unit.formation != 0;
            }
            (sum, has_corps)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> (Game, u32) {
        let mut game = Game::new_full(2, 20, 14, 91_611, 40, 0, false);
        let at = game
            .units
            .values()
            .find(|unit| unit.owner == 0)
            .unwrap()
            .pos;
        let uid = game.spawn_test_unit("swordsman", 0, at);
        (game, uid)
    }

    /// The strength as it is kept, which has to be the strength added up anew.
    fn strength(game: &Game, pid: usize) -> f64 {
        let kept = game.army_strength(pid);
        assert_eq!(kept.to_bits(), game.add_up_army(pid).0.to_bits());
        kept
    }

    #[test]
    fn a_kept_strength_follows_every_change_to_the_army() {
        let (mut game, uid) = board();
        let whole = strength(&game, 0);
        assert!(whole > 0.0);
        let rival = strength(&game, 1);

        game.units.update_in_place(&uid, |unit| unit.hp = 40);
        let hurt = strength(&game, 0);
        assert!(hurt < whole);
        game.units.update_in_place(&uid, |unit| unit.hp = 100);
        assert_eq!(strength(&game, 0), whole);
        game.units
            .update_in_place(&uid, |unit| unit.kind = crate::name!("musketman"));
        assert!(strength(&game, 0) > whole);
        game.units.get_mut(&uid).unwrap().hp = 1;
        assert!(strength(&game, 0) < whole);
        game.units.update_in_place(&uid, |unit| unit.owner = 1);
        assert!(strength(&game, 1) > rival);
        assert!(strength(&game, 0) < hurt);
        game.units.remove(&uid);
        assert_eq!(strength(&game, 1), rival);
    }

    #[test]
    fn a_move_keeps_the_strength_and_a_copy_goes_its_own_way() {
        let (mut game, uid) = board();
        let whole = strength(&game, 0);
        let rules = Arc::as_ptr(&game.rules) as usize;
        let to = game.nbrs(game.units[&uid].pos).into_iter().next().unwrap();
        game.units.update_in_place(&uid, |unit| unit.pos = to);
        assert_eq!(game.units.army_sums().of(rules, 0, 0), Some(whole));

        let mut copy = game.clone();
        copy.units.update_in_place(&uid, |unit| unit.hp = 10);
        assert!(strength(&copy, 0) < whole);
        assert_eq!(strength(&game, 0), whole);
    }

    /// In the league the Zulu's Corps are worth more once they have Mobilization.
    #[test]
    fn the_strength_of_a_corps_follows_its_owners_civics() {
        let (mut game, uid) = board();
        game.base_ruleset = BaseRuleset::Bbg;
        game.players[0].civ = "Zulu".to_string();
        game.units.update_in_place(&uid, |unit| unit.formation = 1);
        let before = strength(&game, 0);
        game.players[0].civics.insert(crate::name!("mobilization"));
        assert!(strength(&game, 0) > before);
        game.players[0].civ = "Rome".to_string();
        assert_eq!(strength(&game, 0), before);
    }
}
