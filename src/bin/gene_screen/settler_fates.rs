//! What became of each of a seat's Settlers, for its row.
//!
//! Live, in 37 six-player Deity games against RHAI v5 (2026-12-20..24,
//! `tools/civ6_settler_captures.py --fates`), the seat fielded 210 Settlers
//! after its founder: 157 founded a city, a median 7 turns after they were
//! first on the board; 32 were taken by a rival, a median 24 turns after, 18
//! of them as the city they stood in fell; 7 were taken by barbarians; 14
//! were lost or never founded. One in four built no city. No column of a row
//! could say whether a simulated seat does the same: `settlers_captured` is
//! what the seat took from others, `settlers_lost_to_barbarians` is one of
//! the five fates, and the rest sat inside `civilians_lost` with every other
//! kind of civilian.
//!
//! The tally reads the board as each turn opens, as the live tool reads one
//! state frame a turn, and keeps the live tool's definitions, so the two
//! tables can be laid side by side (`civ6_settler_captures.py --rows`):
//!
//! - A Settler is followed from the first opening that shows it. Those on
//!   the board at the first opening of the game are the founders and are not
//!   counted. Neither is one bought and spent inside a single turn: no
//!   opening ever showed it.
//! - Its turns are the turn its fate fell in less the turn it was first seen.
//! - **Founded**: it is gone and a new city of its owner stands. Of several
//!   gone in one turn, the city goes to the nearest.
//! - **Taken**: the unit is another seat's. By barbarians if that seat is the
//!   barbarians'; by a rival otherwise, a city-state included. "With a city"
//!   when a city of its owner changed hands or was razed that same turn.
//! - **Lost**: gone, with no city to show for it.
//! - **Never founded**: still on the board when the game ended, or gone with
//!   an owner that did not live to the next opening.
//!
//! A Settler taken is from then on the captor's, and is followed again as
//! one the captor fielded.

use civvis::game::Game;
use civvis::Pos;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The turns each of a seat's Settlers was on the board, by what became of
/// it. The module's head gives each fate.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SettlerFates {
    pub(super) founded: Vec<u32>,
    pub(super) taken_by_rivals: Vec<u32>,
    /// How many of `taken_by_rivals` went as a city of the seat fell.
    pub(super) taken_with_city: u32,
    pub(super) taken_by_barbarians: Vec<u32>,
    pub(super) lost: Vec<u32>,
    pub(super) never_founded: Vec<u32>,
}

/// What one opening shows of Settlers and cities.
#[derive(Clone, Debug, Default)]
pub(super) struct Board {
    pub(super) turn: u32,
    /// Each Settler's owner and tile, by unit id.
    pub(super) settlers: BTreeMap<u32, (usize, Pos)>,
    /// Each city's owner, founder and tile, by city id.
    pub(super) cities: BTreeMap<u32, (usize, usize, Pos)>,
    /// The barbarian seat. The Free Cities are not it.
    pub(super) barbarians: BTreeSet<usize>,
    /// The seats that are out of the game.
    pub(super) dead: BTreeSet<usize>,
}

impl Board {
    pub(super) fn of(game: &Game) -> Board {
        let seats = || game.players.iter().enumerate();
        Board {
            turn: game.turn,
            settlers: game
                .units
                .iter()
                .filter(|(_, unit)| unit.kind.as_str() == "settler")
                .map(|(uid, unit)| (*uid, (unit.owner, unit.pos)))
                .collect(),
            cities: game
                .cities
                .values()
                .map(|city| (city.id, (city.owner, city.original_owner, city.pos)))
                .collect(),
            barbarians: seats()
                .filter(|(_, player)| player.is_barbarian && !player.is_free_city)
                .map(|(pid, _)| pid)
                .collect(),
            dead: seats()
                .filter(|(_, player)| !player.alive)
                .map(|(pid, _)| pid)
                .collect(),
        }
    }
}

/// One Settler being followed.
struct Life {
    owner: usize,
    first_seen: u32,
    at: Pos,
}

/// Every seat's Settlers through one game.
#[derive(Default)]
pub(super) struct Tally {
    /// The turn of the last opening read, `None` before the first.
    turn: Option<u32>,
    founders: BTreeSet<u32>,
    lives: BTreeMap<u32, Life>,
    /// Each city's owner at the last opening.
    cities: BTreeMap<u32, usize>,
    fates: BTreeMap<usize, SettlerFates>,
    closed: bool,
}

impl Tally {
    /// Read the board as a turn opens. `distance` is the board's own.
    pub(super) fn note(&mut self, board: &Board, distance: impl Fn(Pos, Pos) -> i32) {
        match self.turn {
            None => self.founders = board.settlers.keys().copied().collect(),
            Some(happened) => self.settle(board, happened, distance),
        }
        for (&uid, &(owner, at)) in &board.settlers {
            if self.founders.contains(&uid) || board.barbarians.contains(&owner) {
                continue;
            }
            let life = self.lives.entry(uid).or_insert(Life {
                owner,
                first_seen: board.turn,
                at,
            });
            life.at = at;
        }
        self.cities = board
            .cities
            .iter()
            .map(|(&cid, &(owner, _, _))| (cid, owner))
            .collect();
        self.turn = Some(board.turn);
    }

    /// Give every Settler that left its owner since the last opening its
    /// fate. `happened` is the turn that opening began.
    fn settle(&mut self, board: &Board, happened: u32, distance: impl Fn(Pos, Pos) -> i32) {
        let fell: BTreeSet<usize> = self
            .cities
            .iter()
            .filter(|(cid, owner)| board.cities.get(*cid).is_none_or(|now| now.0 != **owner))
            .map(|(_, owner)| *owner)
            .collect();
        let left: Vec<u32> = self
            .lives
            .iter()
            .filter(|(uid, life)| {
                board
                    .settlers
                    .get(*uid)
                    .is_none_or(|now| now.0 != life.owner)
            })
            .map(|(uid, _)| *uid)
            .collect();
        let mut gone = Vec::new();
        for uid in left {
            let Some(life) = self.lives.remove(&uid) else {
                continue;
            };
            let turns = happened.saturating_sub(life.first_seen);
            let Some(&(captor, _)) = board.settlers.get(&uid) else {
                gone.push((uid, life, turns));
                continue;
            };
            let fates = self.fates.entry(life.owner).or_default();
            if board.barbarians.contains(&captor) {
                fates.taken_by_barbarians.push(turns);
            } else {
                fates.taken_by_rivals.push(turns);
                fates.taken_with_city += u32::from(fell.contains(&life.owner));
            }
        }
        for (cid, &(_, founder, at)) in &board.cities {
            if self.cities.contains_key(cid) {
                continue;
            }
            let nearest = gone
                .iter()
                .enumerate()
                .filter(|(_, (_, life, _))| life.owner == founder)
                .min_by_key(|(_, (uid, life, _))| (distance(life.at, at), *uid))
                .map(|(index, _)| index);
            if let Some(index) = nearest {
                let (_, life, turns) = gone.remove(index);
                self.fates
                    .entry(life.owner)
                    .or_default()
                    .founded
                    .push(turns);
            }
        }
        for (_, life, turns) in gone {
            let fates = self.fates.entry(life.owner).or_default();
            if board.dead.contains(&life.owner) {
                fates.never_founded.push(turns);
            } else {
                fates.lost.push(turns);
            }
        }
    }

    /// Read the finished game once: what the last turn did, and the Settlers
    /// still waiting.
    pub(super) fn close(&mut self, board: &Board, distance: impl Fn(Pos, Pos) -> i32) {
        let Some(happened) = self.turn else {
            return;
        };
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        self.settle(board, happened, distance);
        for life in std::mem::take(&mut self.lives).into_values() {
            let turns = happened.saturating_sub(life.first_seen);
            self.fates
                .entry(life.owner)
                .or_default()
                .never_founded
                .push(turns);
        }
    }

    /// The fates of `seat`'s Settlers so far.
    pub(super) fn of(&self, seat: usize) -> SettlerFates {
        self.fates.get(&seat).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: usize = 0;
    const RIVAL: usize = 1;
    const BARBARIANS: usize = 7;

    fn steps(a: Pos, b: Pos) -> i32 {
        (a.0 - b.0).abs() + (a.1 - b.1).abs()
    }

    /// A board of `settlers` (id, owner, tile) and `cities` (id, owner,
    /// founder, tile) as `turn` opens.
    fn board(
        turn: u32,
        settlers: &[(u32, usize, Pos)],
        cities: &[(u32, usize, usize, Pos)],
    ) -> Board {
        Board {
            turn,
            settlers: settlers
                .iter()
                .map(|&(uid, owner, at)| (uid, (owner, at)))
                .collect(),
            cities: cities
                .iter()
                .map(|&(cid, owner, founder, at)| (cid, (owner, founder, at)))
                .collect(),
            barbarians: BTreeSet::from([BARBARIANS]),
            dead: BTreeSet::new(),
        }
    }

    const CAPITAL: (u32, usize, usize, Pos) = (1, US, US, (5, 5));

    /// A game that opens with the founder, which founds the capital.
    fn opened() -> Tally {
        let mut tally = Tally::default();
        tally.note(&board(1, &[(10, US, (5, 5))], &[]), steps);
        tally.note(&board(2, &[], &[CAPITAL]), steps);
        tally
    }

    #[test]
    fn the_founder_is_not_counted() {
        let tally = opened();
        assert_eq!(tally.of(US), SettlerFates::default());
    }

    #[test]
    fn a_settler_that_founds_is_counted_with_its_turns_on_the_board() {
        let mut tally = opened();
        tally.note(&board(20, &[(11, US, (5, 5))], &[CAPITAL]), steps);
        tally.note(&board(26, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(27, &[], &[CAPITAL, (2, US, US, (9, 5))]), steps);
        assert_eq!(
            tally.of(US),
            SettlerFates {
                founded: vec![6],
                ..SettlerFates::default()
            }
        );
    }

    #[test]
    fn of_two_settlers_gone_in_one_turn_the_new_city_goes_to_the_nearest() {
        let mut tally = opened();
        tally.note(&board(20, &[(11, US, (30, 5))], &[CAPITAL]), steps);
        tally.note(
            &board(24, &[(11, US, (30, 5)), (12, US, (8, 5))], &[CAPITAL]),
            steps,
        );
        tally.note(&board(25, &[], &[CAPITAL, (2, US, US, (9, 5))]), steps);
        let fates = tally.of(US);
        assert_eq!(fates.founded, vec![0]);
        assert_eq!(fates.lost, vec![4]);
    }

    #[test]
    fn a_settler_another_seat_holds_was_taken_by_a_rival_or_by_barbarians() {
        let mut tally = opened();
        let ours = [(11, US, (8, 5)), (12, US, (3, 9))];
        tally.note(&board(30, &ours, &[CAPITAL]), steps);
        tally.note(&board(40, &ours, &[CAPITAL]), steps);
        let taken = [(11, RIVAL, (8, 5)), (12, BARBARIANS, (3, 9))];
        tally.note(&board(41, &taken, &[CAPITAL]), steps);
        let fates = tally.of(US);
        assert_eq!(fates.taken_by_rivals, vec![10]);
        assert_eq!(fates.taken_by_barbarians, vec![10]);
        assert_eq!(fates.taken_with_city, 0);
        assert!(fates.founded.is_empty() && fates.lost.is_empty());
    }

    #[test]
    fn a_settler_taken_as_a_city_of_its_owner_falls_went_with_the_city() {
        let mut tally = opened();
        let second = (2, US, US, (9, 5));
        tally.note(&board(30, &[(11, US, (9, 5))], &[CAPITAL, second]), steps);
        let fallen = (2, RIVAL, US, (9, 5));
        tally.note(
            &board(31, &[(11, RIVAL, (9, 5))], &[CAPITAL, fallen]),
            steps,
        );
        let fates = tally.of(US);
        assert_eq!(fates.taken_by_rivals, vec![0]);
        assert_eq!(fates.taken_with_city, 1);
    }

    #[test]
    fn a_taken_settler_is_then_one_its_captor_fielded() {
        let mut tally = opened();
        tally.note(&board(30, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(31, &[(11, RIVAL, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(33, &[(11, RIVAL, (8, 5))], &[CAPITAL]), steps);
        let theirs = (3, RIVAL, RIVAL, (8, 5));
        tally.note(&board(34, &[], &[CAPITAL, theirs]), steps);
        assert_eq!(tally.of(US).taken_by_rivals, vec![0]);
        assert!(tally.of(US).founded.is_empty());
        assert_eq!(tally.of(RIVAL).founded, vec![2]);
    }

    #[test]
    fn a_settler_the_barbarians_hold_is_not_followed_until_it_is_taken_back() {
        let mut tally = opened();
        tally.note(&board(30, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(31, &[(11, BARBARIANS, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(35, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(39, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.close(&board(39, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        assert_eq!(tally.of(BARBARIANS), SettlerFates::default());
        let fates = tally.of(US);
        assert_eq!(fates.taken_by_barbarians, vec![0]);
        assert_eq!(fates.never_founded, vec![4]);
    }

    #[test]
    fn a_settler_gone_with_no_city_is_lost_and_one_gone_with_its_owner_never_founded() {
        let mut tally = opened();
        tally.note(&board(30, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(32, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(33, &[], &[CAPITAL]), steps);
        assert_eq!(tally.of(US).lost, vec![2]);

        let mut tally = opened();
        tally.note(&board(30, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        tally.note(&board(32, &[(11, US, (8, 5))], &[CAPITAL]), steps);
        let mut ended = board(33, &[], &[(1, RIVAL, US, (5, 5))]);
        ended.dead.insert(US);
        tally.note(&ended, steps);
        let fates = tally.of(US);
        assert!(fates.lost.is_empty());
        assert_eq!(fates.never_founded, vec![2]);
    }

    #[test]
    fn the_close_reads_the_last_turn_and_the_settlers_still_waiting_once() {
        let mut tally = opened();
        let two = [(11, US, (8, 5)), (12, US, (3, 9))];
        tally.note(&board(90, &two, &[CAPITAL]), steps);
        tally.note(&board(100, &two, &[CAPITAL]), steps);
        let last = board(100, &[(12, US, (3, 9))], &[CAPITAL, (2, US, US, (8, 5))]);
        tally.close(&last, steps);
        tally.close(&last, steps);
        let fates = tally.of(US);
        assert_eq!(fates.founded, vec![10]);
        assert_eq!(fates.never_founded, vec![10]);
    }

    /// The reader on a real board. Every major opens a game with its
    /// founder; two turns in, no row counts that Settler or its capital.
    #[test]
    fn a_real_game_opens_with_each_founder_and_no_row_counts_it() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let play = || {
            let profile = crate::Profile {
                players: 4,
                width: 44,
                height: 26,
                city_states: 2,
                turns: 2,
                ..crate::Profile::screen()
            };
            let genes = crate::gene_table();
            let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
            let genomes = vec![genome; profile.players];
            let boards: Rc<RefCell<Vec<Board>>> = Rc::default();
            let seen = Rc::clone(&boards);
            crate::GAME_OBSERVER.with(|observer| {
                *observer.borrow_mut() = Some(Box::new(move |game: &Game| {
                    seen.borrow_mut().push(Board::of(game));
                }));
            });
            let rows = crate::one_game::play_game(&profile, &genes, 0, 26_122_600, &genomes);
            crate::GAME_OBSERVER.with(|observer| *observer.borrow_mut() = None);
            let boards = boards.borrow();
            let opening = boards.first().expect("the first opening");
            assert!(opening
                .cities
                .values()
                .all(|city| city.0 >= profile.players));
            assert_eq!(opening.barbarians.len(), 1);
            assert_eq!(rows.len(), profile.players);
            for row in &rows {
                let founders = opening.settlers.values();
                assert_eq!(founders.filter(|unit| unit.0 == row.seat).count(), 1);
                assert!(!opening.barbarians.contains(&row.seat));
                assert_eq!(row.settler_fates, Some(SettlerFates::default()));
            }
        };
        // A game needs more stack than a test's thread has.
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(play)
            .expect("a thread")
            .join()
            .expect("the game");
    }

    #[test]
    fn a_tally_that_never_saw_a_turn_closes_empty() {
        let mut tally = Tally::default();
        tally.close(&board(1, &[(10, US, (5, 5))], &[]), steps);
        assert_eq!(tally.of(US), SettlerFates::default());
    }
}
