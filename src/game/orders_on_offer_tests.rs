//! Every order the game offers works.
//!
//! `legal_actions` is the menu: the page draws its buttons from it and every
//! controller picks from it. `apply` asks again when the order is given. Where
//! the two disagree a player presses a button and is refused.
//!
//! So players who pick anything play whole games here. Each step one order of
//! every kind on offer is given on a copy of the board, and then one of them for
//! good. Gifts of Gold, Faith, technologies and civics bring the later ages and
//! their orders into a short game.

use super::*;
use crate::action_space::kind_name;

/// Orders tried, and each refusal by the kind of the order: how often it came
/// and the first one, with its game and turn.
#[derive(Default)]
struct Tried {
    orders: BTreeMap<&'static str, usize>,
    refused: BTreeMap<(&'static str, String), (usize, String)>,
}

impl Tried {
    fn play(&mut self, seed: u64, turns: u32, steps: usize) {
        let mut game = Game::new_full(4, 44, 26, seed, 400, 6, true);
        let mut dice = Rng::new(seed ^ 0x5eed);
        while game.turn < turns && !game.is_finished() {
            let pid = game.current;
            let player = &game.players[pid];
            if player.is_major() && player.alive {
                gifts(&mut game, &mut dice, pid);
                for _ in 0..steps {
                    if game.is_finished() || game.current != pid || !self.step(&mut game, &mut dice)
                    {
                        break;
                    }
                }
            }
            if !game.is_finished() && game.current == pid {
                self.give(&mut game, &Action::EndTurn, seed);
            }
        }
    }

    /// Try one of each kind on a copy, then do one of them. False when only the
    /// end of the turn is left.
    fn step(&mut self, game: &mut Game, dice: &mut Rng) -> bool {
        let pid = game.current;
        let mut kinds: BTreeMap<&'static str, Vec<Action>> = BTreeMap::new();
        for action in game.legal_actions(pid) {
            if action != Action::EndTurn {
                kinds.entry(kind_name(&action)).or_default().push(action);
            }
        }
        if kinds.is_empty() {
            return false;
        }
        let picked: Vec<Action> = kinds
            .into_values()
            .map(|of_a_kind| of_a_kind[dice.below(of_a_kind.len())].clone())
            .collect();
        let seed = game.seed;
        for action in &picked {
            self.give(&mut game.clone(), action, seed);
        }
        let _ = game.apply(pid, &picked[dice.below(picked.len())]);
        true
    }

    fn give(&mut self, game: &mut Game, action: &Action, seed: u64) {
        let (pid, turn) = (game.current, game.turn);
        let kind = kind_name(action);
        *self.orders.entry(kind).or_default() += 1;
        if let Err(why) = game.apply(pid, action) {
            let words: String = why
                .chars()
                .map(|c| if c.is_ascii_digit() { '#' } else { c })
                .collect();
            let first = format!("game {seed}, turn {turn}, player {pid}: {action:?}: {why}");
            self.refused.entry((kind, words)).or_insert((0, first)).0 += 1;
        }
    }

    fn report(&self) -> String {
        self.refused
            .values()
            .map(|(times, first)| format!("{times} times, first {first}\n"))
            .collect()
    }
}

fn gifts(game: &mut Game, dice: &mut Rng, pid: usize) {
    game.players[pid].gold += 60.0;
    game.players[pid].faith += 60.0;
    for technology in [true, false] {
        if !dice.chance(0.5) {
            continue;
        }
        let player = &game.players[pid];
        let (tree, held) = if technology {
            (&game.rules.techs, &player.techs)
        } else {
            (&game.rules.civics, &player.civics)
        };
        let next: Vec<Name> = tree
            .iter()
            .filter(|(name, node)| {
                !held.contains(*name) && node.requires.iter().all(|before| held.contains(before))
            })
            .map(|(name, _)| *name)
            .collect();
        if next.is_empty() {
            continue;
        }
        let node = next[dice.below(next.len())];
        let player = &mut game.players[pid];
        if technology {
            player.techs.insert(node);
        } else {
            player.civics.insert(node);
        }
        game.apply_tree_completion(pid, technology, node.as_str(), true);
    }
}

#[cfg(any())]
fn every_order_on_offer_is_taken() {
    let mut tried = Tried::default();
    for seed in [41_001, 41_002] {
        tried.play(seed, 40, 6);
    }
    assert!(tried.refused.is_empty(), "{}", tried.report());
}

/// `CIVVIS_ORDER_GAMES=first,count,turns,steps`, for a longer look.
#[cfg(any())]
#[ignore = "a longer look, by hand"]
fn every_order_on_offer_is_taken_in_long_games() {
    let asked = std::env::var("CIVVIS_ORDER_GAMES").unwrap_or_else(|_| "1,4,150,8".to_string());
    let asked: Vec<u64> = asked.split(',').map(|n| n.parse().unwrap()).collect();
    let mut tried = Tried::default();
    for seed in asked[0]..asked[0] + asked[1] {
        tried.play(seed, asked[2] as u32, asked[3] as usize);
        println!("game {seed}: {} kinds of refusal", tried.refused.len());
    }
    println!("{:#?}\n{}", tried.orders, tried.report());
    assert!(tried.refused.is_empty());
}
