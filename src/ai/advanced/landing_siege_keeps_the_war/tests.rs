//! Focused tests for the peace kept back by a siege about to land.

use super::*;
use std::sync::Arc;

/// We are at war with player 1, whose one city the forecast takes from turn 100.
fn board() -> (Game, AdvancedAi, Pos) {
    let mut g = Game::new_full(2, 40, 26, 71_204, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.turn = 100;
    power(&mut g, [200.0, 100.0]);
    let pos = g.cities[&g.player_city_ids(1)[0]].pos;
    let mut ai = AdvancedAi::new();
    ai.enable_siege_goes_on_the_forecast();
    ai.note_landing_siege(100, pos);
    (g, ai, pos)
}

fn power(g: &mut Game, of: [f64; 2]) {
    Arc::make_mut(&mut g.observed_military_power).extend(of.into_iter().enumerate());
}

#[cfg(any())]
fn a_siege_about_to_land_keeps_the_war() {
    let (mut g, ai, _) = board();
    assert!(ai.landing_siege_keeps_the_war(&g, 0, 1));
    for turn in 101..=100 + LANDING_GAP {
        g.turn = turn;
        assert!(
            ai.landing_siege_keeps_the_war(&g, 0, 1),
            "turn {turn}: a forecast swings, and the desk still remembers it"
        );
    }
    g.turn += 1;
    assert!(
        !ai.landing_siege_keeps_the_war(&g, 0, 1),
        "the forecast has gone quiet"
    );
}

#[cfg(any())]
fn it_does_not_keep_these_wars() {
    let kept = |change: fn(&mut Game, &mut AdvancedAi)| {
        let (mut g, mut ai, _) = board();
        change(&mut g, &mut ai);
        ai.landing_siege_keeps_the_war(&g, 0, 1)
    };
    assert!(!kept(|_, ai| ai.disable_siege_goes_on_the_forecast()));
    assert!(!kept(|g, _| power(g, [99.0, 100.0])), "they are stronger");
    assert!(
        !kept(|g, _| {
            let city = g.player_city_ids(1)[0];
            g.cities.get_mut(&city).unwrap().owner = 0;
        }),
        "the city is ours"
    );
    assert!(
        !kept(|g, _| {
            let city = g.player_city_ids(0)[0];
            let turn = g.turn;
            let city = g.cities.get_mut(&city).unwrap();
            city.last_attacked = turn;
            city.hp = 1;
        }),
        "a city of ours is falling"
    );
    assert!(
        !kept(|g, ai| {
            let pos = g.cities[&g.player_city_ids(1)[0]].pos;
            let run = ai.siege_forecast_hopeless.entry(pos).or_default();
            run.down_until = g.turn + 1;
        }),
        "the forecast has stood the siege down"
    );
}

#[cfg(any())]
fn one_promise_keeps_the_war_only_so_long() {
    let (mut g, mut ai, pos) = board();
    for turn in 101..100 + LANDING_PATIENCE {
        g.turn = turn;
        ai.note_landing_siege(turn, pos);
        assert!(ai.landing_siege_keeps_the_war(&g, 0, 1), "turn {turn}");
    }
    g.turn += 1;
    ai.note_landing_siege(g.turn, pos);
    assert!(!ai.landing_siege_keeps_the_war(&g, 0, 1), "it never fell");
    g.turn += LANDING_GAP + 1;
    ai.note_landing_siege(g.turn, pos);
    assert!(ai.landing_siege_keeps_the_war(&g, 0, 1), "a new promise");
}

#[cfg(any())]
fn outgunned_two_front_war_releases_secondary_siege_and_accepts_peace() {
    let mut g = Game::new_full(3, 40, 26, 71_204, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    for other in [1, 2] {
        g.record_contact(0, other);
        g.at_war.insert((0, other));
    }
    g.turn = 125;
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 800.0), (1, 280.0), (2, 2500.0)]);
    let pos = g.cities[&g.player_city_ids(1)[0]].pos;

    let mut ai = AdvancedAi::new();
    ai.enable_siege_goes_on_the_forecast();
    ai.note_landing_siege(125, pos);
    assert!(
        !ai.landing_siege_keeps_the_war(&g, 0, 1),
        "planning releases secondary siege hold when a stronger major is attacking on another front"
    );

    let plan = crate::ai::advanced::StrategicPlan {
        strategy: crate::ai::advanced::GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 125,
    };
    let offer = crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: true,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: 130,
    };
    assert!(
        ai.incoming_deal_value(&g, 0, &offer, &plan) > 0.0,
        "planning accepts secondary rival's peace offer during an outgunned two-front Recovery war"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.landing_siege_keeps_the_war(&g, 0, 1),
        "frozen rival chair preserves pre-fix siege hold"
    );
    assert!(
        frozen.incoming_deal_value(&g, 0, &offer, &plan) < 0.0,
        "frozen rival chair preserves pre-fix denied_partner peace refusal"
    );
}

#[cfg(any())]
fn outmatched_recovery_mobilizes_modern_defenders_over_culture_buildings() {
    let mut g = Game::new_full(2, 24, 16, 7_961, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.turn = 120;
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 400.0), (1, 1600.0)]);
    let cid = g.player_city_ids(0)[0];
    let cap_pos = g.cities[&cid].pos;
    if let Some(second_site) = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            g.wdist(**pos, cap_pos) >= 4
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && g.city_at(**pos).is_none()
        })
        .map(|(pos, _)| *pos)
        .min()
    {
        g.found_city_for(0, second_site, None);
    }
    assert!(
        g.player_city_ids(0).len() >= 2,
        "fixture: multi-city empire"
    );
    crate::game::install_test_district(&mut g, cid, "theater_square");
    let swordsman = crate::game::Item::Unit {
        unit: crate::name!("swordsman"),
    };
    let amphitheater = crate::game::Item::Building {
        building: crate::name!("amphitheater"),
    };
    let plan = crate::ai::advanced::StrategicPlan {
        strategy: crate::ai::advanced::GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 120,
    };

    let ai = AdvancedAi::new();
    let counts = ai.counts(&g, 0);
    let live_unit = ai.production_value(&g, 0, cid, &swordsman, &plan, &counts);
    let live_amp = ai.production_value(&g, 0, cid, &amphitheater, &plan, &counts);

    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    let frozen_unit = frozen.production_value(&g, 0, cid, &swordsman, &plan, &counts);

    assert!(
        live_unit > frozen_unit + 20.0,
        "planning adds outmatched Recovery defense premium ({live_unit:.1} vs frozen {frozen_unit:.1})"
    );
    assert!(
        live_unit > live_amp,
        "planning mobilizes land defender ({live_unit:.1}) ahead of Amphitheater ({live_amp:.1}) during 4:1 Recovery"
    );
}
