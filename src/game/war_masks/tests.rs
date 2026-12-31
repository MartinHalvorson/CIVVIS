use super::*;
use crate::rng::Rng;

/// Wars, sides, Suzerains and a free city drawn anew each round: under one guard every
/// pair gets the answer that is worked out from the players, however often it is asked,
/// and a guard opened after a change knows the change.
#[test]
fn a_kept_answer_is_the_one_worked_out_from_the_players() {
    let mut g = Game::new_full(4, 30, 20, 40810051, 200, 4, true);
    let players = g.players.len();
    let mut rng = Rng::new(40810052);
    let mut draw = |below: usize| rng.below(below);
    let (mut at_war, mut at_peace, mut through_a_suzerain) = (0, 0, 0);
    for round in 0..60 {
        g.at_war.clear();
        for _ in 0..draw(5) {
            let (a, b) = (draw(4), draw(4));
            if a != b {
                g.at_war.insert((a.min(b), a.max(b)));
            }
        }
        for seat in 0..4 {
            let side = draw(6);
            g.players[seat].team = (round % 3 == 0 && side < 2).then_some(side);
        }
        for seat in 0..4 {
            g.players[seat].envoys.clear();
        }
        for minor in 4..players {
            if g.players[minor].is_city_state() {
                let friend = draw(4);
                g.players[friend].envoys.push((minor, 3 + draw(4) as i64));
            }
        }
        g.players[3].is_free_city = round % 7 == 6;

        let guard = g.query_memo();
        for _ in 0..3 {
            for a in 0..players + 1 {
                for b in 0..players + 1 {
                    let plain = a != b && g.is_at_war_uncached(a, b);
                    assert_eq!(g.is_at_war(a, b), plain, "{a} and {b}, round {round}");
                    if a < 4 && (4..players).contains(&b) && plain && !g.players[b].is_barbarian {
                        through_a_suzerain += 1;
                    }
                    *(if plain { &mut at_war } else { &mut at_peace }) += 1;
                }
            }
        }
        // The last players' answers are read off the others' masks.
        let kept = (0..players).filter(|&player| g.memo.wars.of(player).is_some());
        assert!(
            kept.count() * 2 > players,
            "few masks kept in round {round}"
        );
        drop(guard);
        assert!((0..players).all(|player| g.memo.wars.of(player).is_none()));
    }
    assert!(
        at_war > 1_000 && at_peace > 1_000,
        "{at_war} and {at_peace}"
    );
    assert!(through_a_suzerain > 100, "{through_a_suzerain}");
}

/// Without a guard nothing is kept, since the next line may change the board.
#[test]
fn without_a_guard_nothing_is_kept() {
    let mut g = Game::new_full(2, 24, 16, 40810053, 200, 0, false);
    g.at_war.clear();
    for _ in 0..50 {
        assert!(!g.is_at_war(0, 1));
    }
    g.at_war.insert((0, 1));
    assert!(g.is_at_war(0, 1) && g.is_at_war(1, 0));
}
