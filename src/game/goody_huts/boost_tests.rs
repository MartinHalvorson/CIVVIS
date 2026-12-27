//! Which Eurekas and Inspirations a tribal village teaches, and from which
//! turn a reward appears.
use super::*;

#[cfg(any())]
fn a_village_teaches_the_earliest_era_that_has_a_boost_left() {
    for techs in [true, false] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        let of_era = |game: &Game, era: usize| -> BTreeSet<Name> {
            let (tree, learned) = if techs {
                (&game.rules.techs, &game.players[0].techs)
            } else {
                (&game.rules.civics, &game.players[0].civics)
            };
            tree.iter()
                .filter(|(name, node)| {
                    node.era == era
                        && !learned.contains(*name)
                        && !NEVER_BOOSTED.contains(&name.as_str())
                })
                .map(|(name, _)| *name)
                .collect()
        };
        let boosted = |game: &Game| -> BTreeSet<Name> {
            let p = &game.players[0];
            let set = if techs {
                &p.boosted_techs
            } else {
                &p.boosted_civics
            };
            set.iter().copied().collect()
        };
        let (ancient, classical) = (of_era(&game, 0), of_era(&game, 1));
        assert!(ancient.len() > 3 && classical.len() > 3);
        // One village at a time empties the Ancient era, then moves on.
        for taught in 1..=ancient.len() {
            game.grant_earliest_boosts(0, 1, techs);
            assert_eq!(boosted(&game).len(), taught);
            assert!(boosted(&game).is_subset(&ancient), "{:?}", boosted(&game));
        }
        // Two from one village: the second is drawn after the first is given.
        game.grant_earliest_boosts(0, 2, techs);
        let later: BTreeSet<Name> = boosted(&game).difference(&ancient).copied().collect();
        assert_eq!(later.len(), 2);
        assert!(later.is_subset(&classical), "{later:?}");
    }
}

#[cfg(any())]
fn the_nodes_without_a_shipped_boost_have_no_trigger_here_either() {
    let game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
    for name in NEVER_BOOSTED {
        let node = game.rules.techs.get(name).or(game.rules.civics.get(name));
        assert!(node.expect(name).boost.is_none(), "{name}");
    }
}

#[cfg(any())]
fn a_reward_opens_at_its_turn_for_this_game_speed() {
    // Every Faith reward waits for a turn, the smallest for 20 on Standard.
    for (speed, opens) in [
        (GameSpeed::Online, 10),
        (GameSpeed::Standard, 20),
        (GameSpeed::Marathon, 60),
    ] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        game.game_speed = speed;
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.found_city_for(0, pos, None);
        for (turn, pays) in [(opens - 1, false), (opens, true)] {
            game.turn = turn;
            let before = game.players[0].faith;
            assert_eq!(
                game.roll_category_reward(0, Some(settler), pos, "faith"),
                pays,
                "{speed:?} on turn {turn}"
            );
            assert_eq!(game.players[0].faith > before, pays);
        }
    }
}
