use super::*;

const FAITHS: [&str; 2] = ["Buddhism", "Catholicism"];

/// A Swordsman each, side by side and at war, and what each has in the fight.
fn strengths(set: impl Fn(&mut Game)) -> (f64, f64) {
    let mut game = Game::new_full(2, 20, 14, 591_208, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    game.at_war.insert((0, 1));
    set(&mut game);
    let ours = game.spawn_test_unit("swordsman", 0, (6, 4));
    let theirs = game.spawn_test_unit("swordsman", 1, (7, 4));
    game.melee_exchange_strengths(ours, theirs).unwrap()
}

fn founds(game: &mut Game, player: usize, faith: &str) {
    game.players[player].religion = Some(faith.to_string());
}

fn follows(game: &mut Game, player: usize, faith: &str) {
    Arc::make_mut(&mut game.observed_majority_religion).insert(player, faith.to_string());
}

#[cfg(any())]
fn a_religion_is_the_one_founded_or_the_one_most_cities_follow() {
    type Set = fn(&mut Game);
    let plain = strengths(|_| {});
    let rows: [(&str, Set, f64); 6] = [
        ("neither has one", |_| {}, 0.0),
        ("only we have one", |game| founds(game, 0, FAITHS[0]), 0.0),
        (
            "both founded",
            |game| {
                founds(game, 0, FAITHS[0]);
                founds(game, 1, FAITHS[1]);
            },
            4.0,
        ),
        (
            "theirs founded, ours followed",
            |game| {
                follows(game, 0, FAITHS[0]);
                founds(game, 1, FAITHS[1]);
            },
            4.0,
        ),
        (
            "both followed",
            |game| {
                follows(game, 0, FAITHS[0]);
                follows(game, 1, FAITHS[1]);
            },
            4.0,
        ),
        (
            "one faith",
            |game| {
                follows(game, 0, FAITHS[1]);
                founds(game, 1, FAITHS[1]);
            },
            0.0,
        ),
    ];
    for (what, set, bonus) in rows {
        let (ours, theirs) = strengths(|game| {
            set(game);
            game.observed_rival_cards = Arc::new([(1, PreviewedCard::WarsOfReligion)].into());
        });
        assert_eq!((ours - plain.0, theirs - plain.1), (0.0, bonus), "{what}");
        // The same card in our own deck.
        let (ours, theirs) = strengths(|game| {
            set(game);
            game.players[0]
                .policies
                .insert(crate::name!("wars_of_religion"));
        });
        assert_eq!((ours - plain.0, theirs - plain.1), (bonus, 0.0), "{what}");
    }
}

#[cfg(any())]
fn a_planning_view_keeps_the_cards_and_no_unit_has_them_twice() {
    let mut game = Game::new_full(2, 20, 14, 591_209, 250, 0, false);
    let cards = BTreeSet::from([
        (1, PreviewedCard::OligarchicLegacy),
        (1, PreviewedCard::WarsOfReligion),
    ]);
    game.observed_rival_cards = Arc::new(cards.clone());
    assert_eq!(*game.player_decision_view(0).observed_rival_cards, cards);

    let plain = strengths(|_| {});
    let led = strengths(|game| {
        founds(game, 0, FAITHS[0]);
        founds(game, 1, FAITHS[1]);
        game.players[1]
            .policies
            .insert(crate::name!("wars_of_religion"));
        game.observed_rival_cards = Arc::new(cards.clone());
    });
    assert_eq!((led.0 - plain.0, led.1 - plain.1), (0.0, 8.0));
}
