//! A Eureka pays when earned, even if its technology changes price later.

use super::*;
use crate::setup::GameSpeed;

fn board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 727_801, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game.game_speed = GameSpeed::Online;
    game.world_era = 0;
    game
}

fn observe(game: &mut Game, tech: Name, cost: f64, progress: f64) {
    Arc::make_mut(&mut game.host_research_quotes)
        .entry(0)
        .or_default()
        .insert(
            tech,
            HostResearchQuote {
                cost: Some(cost),
                progress: Some(progress),
            },
        );
}

#[cfg(any())]
fn meeting_a_civilization_banks_writing_at_the_old_price_through_a_save() {
    let mut game = board();
    let writing = crate::name!("writing");
    game.players[0].techs.insert(crate::name!("pottery"));
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    game.found_city_for(1, pos, None);
    game.players[0].explored.insert(pos);
    assert_eq!(game.tech_cost("writing"), 25.0);
    game.check_boosts(0);
    assert_eq!(game.players[0].banked_eurekas[&writing], 9.0);
    assert_eq!(game.players[0].research_progress, 0.0);

    let mut next: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    next.world_era = 1;
    assert_eq!(next.tech_cost("writing"), 20.0);
    assert_eq!(next.science_left(0, writing), 11.0);
    next.check_boosts(0);
    next.players[0].research_overflow = 1.25;
    next.apply(0, &Action::Research { tech: writing }).unwrap();
    assert_eq!(next.players[0].research_progress, 10.25);
    assert_eq!(next.players[0].research_overflow, 0.0);
    assert!(!next.players[0].banked_eurekas.contains_key(&writing));
    next.grant_eureka(0, writing);
    assert_eq!(next.players[0].research_progress, 10.25);
}

#[cfg(any())]
fn active_and_waiting_eurekas_pay_the_same_price_and_respect_the_recipient() {
    let tech = crate::name!("education");
    for (civ, amount) in [("Rome", 92.0), ("China", 115.0)] {
        let mut game = board();
        game.players[0].civ = civ.into();
        assert_eq!(game.tech_cost("education"), 234.0);
        let mut active = game.clone();
        active.begin_research(0, "education");
        active.grant_eureka(0, tech);
        assert_eq!(active.players[0].research_progress, amount);
        assert!(active.players[0].banked_eurekas.is_empty());
        game.grant_eureka(0, tech);
        game.world_era = game.rules.techs[&tech].era + 1;
        assert_ne!(game.node_boost_credit(0, tech, true), amount);
        game.begin_research(0, "education");
        assert_eq!(game.players[0].research_progress, amount);
        assert!(game.players[1].banked_eurekas.is_empty());
    }
}

#[cfg(any())]
fn free_inquiry_boosts_only_science_earned_in_the_golden_or_heroic_age() {
    let writing = crate::name!("writing");
    for (age, credit) in [
        ("golden", 12.0),
        ("heroic", 12.0),
        ("normal", 9.0),
        ("dark", 9.0),
    ] {
        let mut game = board();
        game.players[0].age = age.into();
        game.players[0].dedications.insert("free_inquiry".into());
        assert_eq!(
            game.node_boost_credit(0, crate::name!("recorded_history"), false),
            41.0
        );
        game.grant_eureka(0, writing);
        game.players[0].age = "normal".into();
        game.players[0].dedications.clear();
        game.world_era += 1;
        game.begin_research(0, "writing");
        assert_eq!(game.players[0].research_progress, credit);
    }
}

#[cfg(any())]
fn idle_research_reads_the_science_already_quoted_including_earned_boosts() {
    let mut game = board();
    let tech = crate::name!("pottery");
    for (boosted, progress) in [(false, 11.0), (true, 9.0), (true, 0.0)] {
        let mut branch = game.clone();
        if boosted {
            branch.players[0].boosted_techs.insert(tech);
        }
        observe(&mut branch, tech, 12.0, progress);
        branch.players[0].research_overflow = 0.5;
        assert_eq!(branch.science_left(0, tech), 12.0 - progress);
        branch.apply(0, &Action::Research { tech }).unwrap();
        assert_eq!(branch.players[0].research_progress, progress + 0.5);
        assert_eq!(branch.science_left(0, tech), 11.5 - progress);
    }
    // A T11 Online quote after the world moved past the Information era.
    let nano = crate::name!("nanotechnology");
    game.players[0].boosted_techs.insert(nano);
    observe(&mut game, nano, 862.0, 515.0);
    assert_eq!(game.science_left(0, nano), 347.0);
    game.begin_research(0, "nanotechnology");
    assert_eq!(game.science_left(0, nano), 347.0);
    assert_eq!(game.players[0].research_progress, 515.0);
}

#[cfg(any())]
fn a_rollout_can_add_an_eureka_to_partial_research_then_select_or_switch_to_it() {
    let mut original = board();
    let mining = crate::name!("mining");
    let pottery = crate::name!("pottery");
    observe(&mut original, mining, 12.0, 2.0);
    observe(&mut original, pottery, 12.0, 1.0);
    let mut game = original.clone();
    game.grant_eureka(0, mining);
    game.grant_eureka(0, mining);
    assert_eq!(original.host_research_progress(0, mining), Some(2.0));
    assert_eq!(game.host_research_progress(0, mining), Some(5.0));
    let mut switched = game.clone();
    switched
        .apply(0, &Action::Research { tech: pottery })
        .unwrap();
    for branch in [&mut game, &mut switched] {
        branch.apply(0, &Action::Research { tech: mining }).unwrap();
        assert_eq!(branch.players[0].research_progress, 5.0);
    }
}

#[cfg(any())]
fn older_saves_and_invalid_quotes_keep_the_discount_and_free_techs_spend_it() {
    let mut game = board();
    let tech = crate::name!("mining");
    game.players[0].boosted_techs.insert(tech);
    let old = serde_json::to_string(&game).unwrap();
    assert!(!old.contains("banked_eurekas"));
    let mut restored: Game = serde_json::from_str(&old).unwrap();
    observe(&mut restored, tech, 12.0, f64::NAN);
    restored.apply(0, &Action::Research { tech }).unwrap();
    assert_eq!(restored.players[0].research_progress, 3.0);

    let writing = crate::name!("writing");
    game.grant_eureka(0, writing);
    game.players[0].techs.insert(writing);
    game.apply_tree_completion(0, true, "writing", true);
    game.grant_eureka(0, writing);
    assert!(!game.players[0].banked_eurekas.contains_key(&writing));
}

#[cfg(any())]
fn the_base_grant_uses_whole_points_then_256ths_of_the_cost() {
    let mut g = board();
    g.world_era = 5;
    let theory = crate::name!("scientific_theory");
    assert_eq!(g.tech_cost("scientific_theory"), 372.0);
    g.grant_eureka(0, theory);
    assert_eq!(g.players[0].banked_eurekas[&theory], 146.0);

    // civvis-t11-20261211T023755Z t40. Bronze Working at 32, mid-research.
    let bronze = crate::name!("bronze_working");
    g.begin_research(0, "bronze_working");
    g.players[0].research_progress = 15.6171875;
    g.grant_eureka(0, bronze);
    assert_eq!(g.players[0].research_progress, 27.6171875);
}

#[cfg(any())]
fn bonus_points_stack_after_the_base_and_the_future_price_comes_from_the_host() {
    let mut g = board();
    g.world_era = 2;
    g.players[0].civ = "China".into();
    g.players[0].age = "golden".into();
    g.players[0].dedications.insert("free_inquiry".into());
    let buttress = crate::name!("buttress");
    g.grant_eureka(0, buttress);
    assert_eq!(g.players[0].banked_eurekas[&buttress], 89.0);

    g.world_era = 8;
    g.players[0].civ = "Rome".into();
    g.players[0].dedications.clear();
    let systems = crate::name!("predictive_systems");
    observe(&mut g, systems, 1_150.0, 4.5);
    g.grant_eureka(0, systems);
    assert_eq!(g.host_research_progress(0, systems), Some(462.5));
}
