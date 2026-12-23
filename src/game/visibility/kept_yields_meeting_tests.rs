//! A seat's deferred sight is published after its last action, outside any
//! `Game::apply`. A meeting it records hands out a city-state's first envoy,
//! and the yields the board kept must not answer from before it.
use super::*;

/// Seat 1's capital and a city-state, not yet met, with a city-state warrior
/// standing two tiles from the capital that nobody's sight has taken in yet.
/// The city-state's first envoy changes the capital's yields.
fn an_unseen_warrior_beside_an_unmet_capital() -> (Game, u32, usize) {
    for seed in 91_031_u64..91_131 {
        let mut game = Game::new_full(2, 28, 18, seed, 120, 1, false);
        let Some(minor) = game
            .players
            .iter()
            .find(|player| player.is_minor && !player.is_barbarian)
            .map(|player| player.id)
        else {
            continue;
        };
        let mut capital = None;
        for pid in [1, minor] {
            let Some(settler) = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
            else {
                continue;
            };
            let cid = game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
            if pid == 1 {
                capital = Some(cid);
            }
        }
        let Some(capital) = capital else {
            continue;
        };
        if game.players[1].met.contains(&minor) || game.player_city_ids(minor).is_empty() {
            continue;
        }
        let centre = game.cities[&capital].pos;
        let Some(beside) =
            game.wdisk(centre, 2)
                .into_iter()
                .filter(|&pos| game.wdist(centre, pos) == 2)
                .find(|&pos| {
                    game.map.get(pos).is_some_and(|tile| {
                        !game.rules.is_water(tile) && tile.terrain != "mountain"
                    }) && game.unit_ids_at(pos).is_empty()
                })
        else {
            continue;
        };
        game.visibility_suppressed = true;
        game.spawn_unit("warrior", minor, beside);
        game.visibility_suppressed = false;
        if game.players[1].met.contains(&minor) {
            continue;
        }
        let mut met = game.clone();
        met.record_contact(minor, 1);
        if met.envoys_at(1, minor) == 1 && met.city_yields(capital) != game.city_yields(capital) {
            return (game, capital, minor);
        }
    }
    panic!("no seed gives a city-state whose first envoy changes the capital");
}

/// ★ Seat 1's capital yields are kept; then a turn whose sight is published
/// at its end takes in the warrior beside it. The flush records the meeting
/// and the first envoy, and the kept yields must not outlive it.
#[cfg(any())]
fn a_meeting_at_the_turns_end_drops_the_yields_kept_before_it() {
    let (mut game, capital, minor) = an_unseen_warrior_beside_an_unmet_capital();
    game.keep_rival_yields(true);
    game.audit_rival_yields(true);
    let before = game.city_yields(capital);

    game.with_deferred_visibility(|game| {
        game.defer_or_refresh_visibility(minor, true);
        assert!(!game.players[1].met.contains(&minor), "not met yet");
        assert_eq!(game.city_yields(capital), before, "kept while sight waits");
    });

    assert!(game.players[1].met.contains(&minor), "the flush met them");
    assert_eq!(game.envoys_at(1, minor), 1, "with the first envoy");
    let after = game.city_yields(capital);
    assert_ne!(after, before, "the envoy changes the capital");
    game.audit_rival_yields(false);
    game.keep_rival_yields(false);
    assert_eq!(
        after,
        game.city_yields(capital),
        "a fresh derivation agrees"
    );
}
