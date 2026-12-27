//! A war we are winning goes on: Bombers finish the city they opened, a
//! treaty suspends a standing wing's plan, and a stalled war at one and a half
//! times the rival's army is not offered peace.
use super::*;

/// Two cities each, a two-Bomber wing and two Cuirassiers of ours, and a plan
/// against rival 1's nearer city, on a board that keeps the live clock.
fn fixture(target: VictoryTarget) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 40, 24, 936_078, 650, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (12, 12), None);
    g.found_city_for(0, (12, 18), None);
    let city = g.found_city_for(1, (20, 12), None);
    g.found_city_for(1, (26, 16), None);
    g.record_contact(0, 1);
    g.players[0].techs.extend(
        g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 400.0);
    g.at_war.clear();
    g.current = 0;
    g.turn = 170;
    for pos in [(12, 12), (11, 12)] {
        g.spawn_test_unit("bomber", 0, pos);
    }
    for pos in [(18, 12), (18, 13)] {
        g.spawn_test_unit("cuirassier", 0, pos);
    }
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_air_surge_2();
    ai.keeps_its_assignment = true;
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: city,
        objective_pos: g.cities[&city].pos,
        body_unit: crate::name!("cuirassier"),
        body_is_cavalry: true,
        opened_at_war: true,
        phase: AirSurgePhase::Exploit,
        appointed_turn: 150,
        tech_turn: Some(160),
        declared_turn: None,
        last_reviewed_turn: 170,
        recovery_assessments: 0,
    });
    (g, ai, city)
}

fn campaign(g: &Game, city: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

fn at_war(g: &mut Game) {
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
}

#[test]
fn a_bomber_finishes_the_city_the_siege_has_opened() {
    let (mut g, planning, city) = fixture(VictoryTarget::Diplomacy);
    at_war(&mut g);
    let bomber = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "bomber")
        .unwrap();
    let mut frozen = planning.clone();
    frozen.rival_rules_frozen = true;
    let at = g.cities[&city].pos;
    let extra = |g: &Game| {
        let plan = campaign(g, city);
        planning.air_strike_value(g, 0, bomber, at, &plan)
            - frozen.air_strike_value(g, 0, bomber, at, &plan)
    };
    assert_eq!(extra(&g), 0.0, "an untouched city is worth its damage");

    let full = g.city_max_wall_hp(&g.cities[&city]) + g.cities[&city].hp;
    {
        let struck = g.cities.get_mut(&city).unwrap();
        struck.wall_hp = 0;
        struck.hp = 80;
    }
    let gone = 1.0 - 80.0 / f64::from(full);
    assert!((extra(&g) - 600.0 * gone).abs() < 1e-6, "{}", extra(&g));

    let mut at_home = campaign(&g, city);
    at_home.strategy = GrandStrategy::Recovery;
    at_home.threatened_city = g.player_city_ids(0).first().copied();
    assert_eq!(
        planning.air_strike_value(&g, 0, bomber, at, &at_home),
        frozen.air_strike_value(&g, 0, bomber, at, &at_home),
        "a home in danger comes first"
    );

    for unit in g.player_unit_ids(0) {
        if g.units[&unit].kind == "cuirassier" {
            g.units.get_mut(&unit).unwrap().hp = 40;
        }
    }
    assert_eq!(extra(&g), 0.0, "nobody near is fit to walk in");
}

#[test]
fn a_treaty_suspends_the_plan_of_a_standing_wing() {
    // Diplomacy: `surge_outlasts_a_setback` and the re-aim serve Domination.
    let after_peace = |change: &dyn Fn(&mut Game, &mut AdvancedAi)| {
        let (mut g, mut ai, _) = fixture(VictoryTarget::Diplomacy);
        g.peace_treaties.insert((0, 1), g.turn + 10);
        change(&mut g, &mut ai);
        ai.maintain_air_surge(&g, 0);
        (g, ai)
    };
    let (_, ai) = after_peace(&|_, _| {});
    let kept = ai.air_surge_plan.as_ref().expect("the wing outlives it");
    assert_eq!(kept.appointed_turn, 150, "its clocks are kept");
    assert!(!kept.opened_at_war && kept.declared_turn.is_none());

    let (_, ai) = after_peace(&|g, _| g.peace_treaties.clear());
    assert!(
        ai.air_surge_plan.is_some(),
        "and waits until it can declare"
    );

    let (_, ai) = after_peace(&|_, ai| ai.keeps_its_assignment = false);
    assert!(ai.air_surge_plan.is_none(), "off the live clock, as before");

    let (_, ai) = after_peace(&|g, _| {
        for unit in g.player_unit_ids(0) {
            if g.units[&unit].kind == "bomber" {
                g.remove_unit(unit);
            }
        }
    });
    assert!(ai.air_surge_plan.is_none(), "no wing, nothing to keep");
}

#[test]
fn a_science_culture_or_religion_seat_keeps_its_own_race() {
    let presses = |target| {
        let (g, ai, _) = fixture(target);
        ai.presses_its_wars(&g)
    };
    assert!(presses(VictoryTarget::Domination) && presses(VictoryTarget::Diplomacy));
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
    ] {
        assert!(!presses(target), "{}", target.as_str());
    }
    let (g, mut ai, _) = fixture(VictoryTarget::Domination);
    ai.victory_target = None;
    assert!(ai.presses_its_wars(&g), "a seat that picks its own victory");
    ai.rival_rules_frozen = true;
    assert!(!ai.presses_its_wars(&g), "never a simulated rival");

    let (mut g, mut ai, _) = fixture(VictoryTarget::Science);
    g.peace_treaties.insert((0, 1), g.turn + 10);
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_plan.is_none(), "a treaty ends its plan");
}

#[test]
fn a_stalled_war_we_are_winning_is_not_offered_peace() {
    let offers = |live_clock: bool, their_soldiers: usize| {
        let (mut g, mut ai, city) = fixture(VictoryTarget::Diplomacy);
        at_war(&mut g);
        for pos in [(36, 20), (36, 21), (35, 20), (35, 21), (34, 20), (34, 21)]
            .into_iter()
            .take(their_soldiers)
        {
            g.spawn_test_unit("cuirassier", 1, pos);
        }
        g.players[0].gold = 0.0;
        g.players[0].gold_per_turn = -11.0;
        ai.keeps_its_assignment = live_clock;
        ai.air_surge_plan = None;
        ai.air_surge_status = AirSurgeStatus::default();
        ai.major_war_since = Some(g.turn - 40);
        ai.last_campaign_progress = g.turn - 40;
        let edge = g.military_power(0) / g.military_power(1).max(1.0);
        let plan = campaign(&g, city);
        ai.advanced_diplomacy(&mut g, 0, &plan);
        (edge >= 1.5, ai.peace_offers.contains(&1))
    };
    assert_eq!(offers(false, 2), (true, true), "off the live clock");
    assert_eq!(offers(true, 2), (true, false), "winning: the war goes on");
    assert_eq!(offers(true, 6), (false, true), "not winning: as before");
}
