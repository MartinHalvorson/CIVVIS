//! ⭐ `--rival-mahabodhi PCT:FROM-TO` (2026-12-26): a rival chair finishes the
//! Mahabodhi Temple as soon as a live RHAI v5 rival does.
//!
//! **Why.** The wonder is two of the twenty Diplomatic points. Live, our seat
//! was offered it in 14 six-player Deity games against RHAI: it built it in
//! six (turns 85 to 122), and a rival finished it first in seven, on turns 82,
//! 82, 101, 106, 106, 116 and 173. With our own builds as games still open, a
//! rival has it by turn 90 in 14% of games, by 110 in 51% and by 120 in 63%
//! (`python3 tools/mahabodhi_race.py`). The chairs build it too, but late:
//! where our seat had a religion and left the wonder alone, it stood unbuilt
//! at turn 130 in 65 of 70 simulated games. So the seat had two points with
//! no race, and a rule that built the wonder at turn 100 was worth as much as
//! one that built it at 80.
//!
//! **What it does.** The harness draws one turn a game, the same for every
//! chair. On its first turn from then on, the chair best placed for the
//! wonder ([`Game::rival_to_finish_wonder`]: a religion of its own, a legal
//! site first) holds it as finished, with its points and its Apostles
//! ([`Game::rival_finishes_wonder`]). It pays nothing: this is a pace, not a
//! build. If the wonder already stands, or no chair has a religion, nothing
//! happens. A city of ours that was building it gives it up as it would live,
//! with half the work left over.
use crate::game::Game;

/// The wonder's name in the rules.
pub const WONDER: &str = "mahabodhi_temple";

/// On chair `pid`'s turn: hold the Mahabodhi Temple as finished if the game
/// has reached raw turn `from`, nobody has it and this is the chair for it.
/// Whether it did. See the module.
pub fn keep(g: &mut Game, pid: usize, from: u32) -> bool {
    g.turn >= from
        && g.rival_to_finish_wonder(WONDER) == Some(pid)
        && g.rival_finishes_wonder(pid, WONDER).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;

    /// Three majors with a capital each on raw `turn`; seat 0 is measured.
    fn field(turn: u32) -> Game {
        let mut g = Game::new_full(3, 40, 30, 44_810_002, 250, 0, false);
        g.handicap_exempt.insert(0);
        for pid in 0..3 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .expect("fixture: a settler");
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler })
                .expect("fixture: a city");
        }
        g.turn = turn;
        g
    }

    #[test]
    fn the_chair_with_a_religion_holds_it_from_the_drawn_turn() {
        let mut g = field(89);
        g.players[2].religion = Some("Faith of seat 2".into());
        assert!(!keep(&mut g, 2, 90), "a turn early");
        g.turn = 90;
        assert!(!keep(&mut g, 1, 90), "seat 1 has no religion");
        assert!(!g.wonder_built(WONDER));
        let points = g.players[2].dvp;
        assert!(keep(&mut g, 2, 90));
        assert!(g.wonder_built(WONDER));
        assert_eq!(g.players[2].dvp, points + 2);
        assert!(!keep(&mut g, 2, 90), "once");
    }

    #[test]
    fn nothing_happens_where_no_chair_preaches_or_it_stands() {
        let mut g = field(120);
        g.players[0].religion = Some("Ours".into());
        for pid in 0..3 {
            assert!(!keep(&mut g, pid, 90), "seat {pid}");
        }
        assert!(
            !g.wonder_built(WONDER),
            "left to the seat that can build it"
        );
        // Ours stands: a chair that comes to a religion later takes nothing.
        let mut g = field(120);
        g.players[0].religion = Some("Ours".into());
        g.rival_finishes_wonder(0, WONDER)
            .expect("fixture: it stands in our city");
        g.players[1].religion = Some("Theirs".into());
        let points = g.players[1].dvp;
        assert!(!keep(&mut g, 1, 90));
        assert_eq!(g.players[1].dvp, points);
    }
}
