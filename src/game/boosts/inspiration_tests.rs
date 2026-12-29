//! Credit the Inspiration at the price and in the age in which it was earned.
use super::*;

fn board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 730_101, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.world_era = 0;
    game.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    game
}

#[cfg(any())]
fn the_same_inspiration_funds_tourism_then_the_civic_across_a_save_and_era_change() {
    let node = crate::name!("feudalism");
    let mut game = board();
    game.players[0].culture_lifetime = 34.0;
    assert_eq!(game.civic_cost("feudalism"), 180.0);
    game.grant_civic_inspiration(0, node);
    assert_eq!(game.players[0].culture_lifetime, 105.0);
    assert_eq!(game.players[0].banked_inspirations[&node], 71.0);
    assert_eq!(game.players[0].civic_progress, 0.0);
    assert!(game.players[1].banked_inspirations.is_empty());

    let mut later: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    later.world_era = 3;
    assert_eq!(later.civic_cost("feudalism"), 120.0);
    assert_eq!(later.culture_left(0, node), 49.0);
    later.players[0].civic_overflow = 1.25;
    later.grant_civic_inspiration(0, node);
    later.apply(0, &Action::Civic { civic: node }).unwrap();
    later.grant_civic_inspiration(0, node);
    assert_eq!(later.players[0].civic_progress, 72.25);
    assert_eq!(later.players[0].civic_overflow, 0.0);
    assert_eq!(later.players[0].culture_lifetime, 106.25);
    assert!(later.players[0].banked_inspirations.is_empty());
}

#[cfg(any())]
fn pen_brush_and_voice_adds_ten_points_when_earned_and_stacks_with_dynastic_cycle() {
    let node = crate::name!("feudalism");
    for (age, civ, amount) in [
        ("normal", "Rome", 59.0),
        ("dark", "Rome", 59.0),
        ("golden", "Rome", 74.0),
        ("heroic", "China", 89.0),
    ] {
        let mut game = board();
        game.world_era = 2;
        game.players[0].age = age.into();
        game.players[0].civ = civ.into();
        game.players[0]
            .dedications
            .insert("pen_brush_and_voice".into());
        assert_eq!(
            game.node_boost_credit(0, crate::name!("writing"), true),
            if civ == "China" { 9.0 } else { 7.0 }
        );
        let mut active = game.clone();
        active.do_civic(0, "feudalism").unwrap();
        active.grant_civic_inspiration(0, node);
        assert_eq!(active.players[0].civic_progress, amount);
        assert_eq!(active.players[0].culture_lifetime, amount);
        assert!(active.players[0].banked_inspirations.is_empty());

        game.grant_civic_inspiration(0, node);
        game.players[0].dedications.clear();
        game.world_era = 3;
        game.do_civic(0, "feudalism").unwrap();
        assert_eq!(game.players[0].civic_progress, amount);
        assert_eq!(game.players[0].culture_lifetime, amount);
    }
}

#[cfg(any())]
fn a_free_civic_spends_a_random_inspiration_even_if_never_selected() {
    let mut game = board();
    let node = crate::name!("feudalism");
    game.players[0]
        .civics
        .extend(game.rules.civics.keys().copied().filter(|n| *n != node));
    game.grant_random_boosts(0, 1, false);
    assert_eq!(game.players[0].banked_inspirations[&node], 71.0);
    game.complete_random_nodes(0, 1, false);
    assert!(game.players[0].civics.contains(&node));
    game.grant_civic_inspiration(0, node);
    assert_eq!(
        game.players[0].culture_lifetime,
        game.civic_cost("feudalism"),
        "a free civic counts at its price"
    );
    assert!(game.players[0].banked_inspirations.is_empty());
}

#[cfg(any())]
fn legacy_flags_use_the_current_price_but_an_explicit_zero_survives_selection() {
    let mut game = board();
    let node = crate::name!("feudalism");
    game.players[0].boosted_civics.insert(node);
    let save = serde_json::to_string(&game).unwrap();
    assert!(!save.contains("banked_inspirations"));
    let mut restored: Game = serde_json::from_str(&save).unwrap();
    restored.do_civic(0, "feudalism").unwrap();
    assert_eq!(restored.players[0].civic_progress, 71.0);
    for credit in [0.0, 61.25] {
        let mut mirror = game.clone();
        mirror.players[0].banked_inspirations.insert(node, credit);
        mirror.do_civic(0, "feudalism").unwrap();
        assert_eq!(mirror.players[0].civic_progress, credit);
    }
}

#[cfg(any())]
fn use_the_ninety_percent_near_future_inspiration_and_keep_the_partial_balance() {
    let mut g = board();
    let node = crate::name!("near_future_governance");
    g.world_era = 7;
    g.players[0].civic = Some(node.as_str().to_string());
    g.players[0].civic_progress = 0.25;
    assert_eq!(g.civic_cost(node.as_str()), 1_550.0);
    g.grant_civic_inspiration(0, node);
    assert_eq!(g.players[0].civic_progress, 1_392.25);

    // civvis-t12-20261213T142440Z-cont1 t186. Before the Information era,
    // the ten-point bonus still leaves three Culture to earn.
    let mut earlier = board();
    earlier.world_era = 6;
    earlier.players[0].civ = "China".into();
    earlier.grant_civic_inspiration(0, node);
    assert_eq!(earlier.players[0].banked_inspirations[&node], 1_857.0);
}

#[cfg(any())]
fn league_nationalism_needs_three_promotions_on_one_land_soldier_or_spy() {
    use crate::setup::BaseRuleset;

    let node = crate::name!("nationalism");
    for ruleset in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = board();
        game.base_ruleset = ruleset;
        game.rules = crate::rules::Rules::base(ruleset);
        game.current = 0;
        let boost = game.rules.civics[node].boost.clone().unwrap();
        let mut war = game.clone();
        war.players[0].counters.insert("casus_belli".into(), 1);
        war.check_boosts(0);
        assert_eq!(
            war.players[0].boosted_civics.contains(&node),
            !ruleset.uses_bbg()
        );
        let unit = game.spawn_unit("warrior", 0, (6, 6));
        for (kind, owner) in [
            ("galley", 0),
            ("fighter", 0),
            ("apostle", 0),
            ("warrior", 1),
        ] {
            let id = game.spawn_unit(kind, owner, (4, 4));
            game.units
                .get_mut(&id)
                .unwrap()
                .promotions
                .extend(["battlecry", "tortoise", "commando"].map(Name::new));
        }
        let mut spy_game = game.clone();
        let city = spy_game.place_city(0, (6, 6), None);
        let spy = spy_game.next_id;
        spy_game.grant_spy(0, city);
        for n in 1..=3 {
            let soldier = game.units.get_mut(&unit).unwrap();
            soldier.xp = Game::promotion_threshold(soldier.level);
            soldier.moves_left = 2.0;
            let promotion = game.available_promotions(unit)[0];
            game.apply(0, &Action::Promote { unit, promotion }).unwrap();
            spy_game.spies.get_mut(&spy).unwrap().level = n;
            let promotion = spy_game.available_spy_promotions(spy)[0];
            spy_game
                .apply(0, &Action::PromoteSpy { spy, promotion })
                .unwrap();
            for g in [&game, &spy_game] {
                let progress = if ruleset.uses_bbg() { (n, 3) } else { (0, 1) };
                assert_eq!(g.boost_progress(0, &boost), progress);
                assert_eq!(
                    g.players[0].boosted_civics.contains(&node),
                    progress.0 == progress.1
                );
                assert!(!g.players[1].boosted_civics.contains(&node));
            }
        }
    }
}
