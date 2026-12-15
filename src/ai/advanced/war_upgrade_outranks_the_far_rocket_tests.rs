use super::war_upgrade_outranks_the_far_rocket::{
    FarRocketSignal, FAR_ROCKET_ATTACK_MEMORY, FAR_ROCKET_MIN_TURNS, FAR_ROCKET_UPGRADE_TURNS,
};
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// The two technologies the Archers' Crossbowman waits on in this board.
const UPGRADE_PATH: [&str; 2] = ["iron_working", "machinery"];

/// A Medieval Science seat at war with Brazil, which has landed a space
/// project: three Archers wait on Machinery (and Iron Working), every
/// Renaissance or later technology is unknown, and the capital was attacked
/// last turn. Our Science is set to half the upgrade path a turn.
fn board() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.players[0].civ = "Rome".to_string();
    g.players[1].civ = "Brazil".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    let cid = g.found_city_for(0, home, None);
    let missing = |tech: &Name| {
        let spec = &g.rules.techs[tech];
        spec.era >= 3
            || UPGRADE_PATH.contains(&tech.as_str())
            || g.rules
                .tech_ancestors
                .get(tech.as_str())
                .is_some_and(|ancestors| {
                    ancestors
                        .iter()
                        .any(|ancestor| UPGRADE_PATH.contains(&ancestor.as_str()))
                })
    };
    let known: BTreeSet<Name> = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !missing(tech))
        .collect();
    g.players[0].techs = known;
    g.players[0].research = None;
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    for _ in 0..3 {
        g.spawn_test_unit("archer", 0, home);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    g.world_era = 3;
    g.turn = 100;
    g.cities.get_mut(&cid).unwrap().last_attacked = 99;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_rival_launch_outranks_the_army_upgrade();
    let upgrade = AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("machinery"));
    set_science(&mut g, upgrade / 2.0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 0,
        rush: false,
    };
    (g, ai, plan)
}

/// Set our empire Science to `science` a turn through the mirror's
/// observed adjustment.
fn set_science(g: &mut Game, science: f64) {
    Arc::make_mut(&mut g.observed_yield_adjustments).remove(&0);
    let base = AdvancedAi::empire_science(g, 0);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        0,
        crate::rules::Yields {
            science: science - base,
            ..Default::default()
        },
    );
}

fn capital(g: &Game) -> u32 {
    g.player_city_ids(0)[0]
}

fn researched(ai: &mut AdvancedAi, g: &mut Game, plan: &StrategicPlan) -> String {
    g.players[0].research = None;
    ai.advanced_research(g, 0, plan);
    g.players[0]
        .research
        .as_deref()
        .unwrap_or_default()
        .to_string()
}

fn quiet_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 0,
        rush: false,
    }
}

fn pick(ai: &AdvancedAi, g: &Game) -> Option<Name> {
    pick_with(ai, g, &quiet_plan())
}

fn pick_with(ai: &AdvancedAi, g: &Game, plan: &StrategicPlan) -> Option<Name> {
    ai.war_upgrade_before_the_far_rocket(
        g,
        0,
        plan,
        ai.rival_launch_rocketry_goal(g, 0),
        ai.wartime_modernization_tech(g, 0),
    )
    .map(|pick| pick.tech)
}

#[cfg(any())]
fn ships_off() {
    opt_in_off_in_both_controllers("war-upgrade-outranks-the-far-rocket", |ai| {
        ai.war_upgrade_outranks_the_far_rocket
    });
}

#[cfg(any())]
fn the_cheap_upgrade_takes_the_far_rocket_slot_while_a_city_is_attacked() {
    let (mut g, mut ai, plan) = board();
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), Some("rocketry"));
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0).as_deref(),
        Some("machinery")
    );
    // Off: the live behaviour, the Rocketry beeline.
    let off = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &off, "rocketry") && !ai.tech_leads_to(&g, &off, "machinery"),
        "off researches {off}"
    );
    ai.enable_war_upgrade_outranks_the_far_rocket();
    ai.base.journal = crate::reasoning::Journal::recording();
    assert_eq!(pick(&ai, &g).as_deref(), Some("machinery"));
    let on = researched(&mut ai, &mut g, &plan);
    assert!(
        on == "machinery" || ai.tech_leads_to(&g, &on, "machinery"),
        "on researches {on}"
    );
    let lines = ai
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| {
            thought
                .detail
                .contains("war-upgrade-outranks-the-far-rocket:")
        })
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("toward machinery") && lines[0].contains("attacked on turn 99"),
        "{lines:?}"
    );
    // Once the upgrade is known the modernization reads no further
    // generation the Archers wait on, and the beeline resumes.
    for tech in UPGRADE_PATH {
        g.players[0].techs.insert(Name::new(tech));
    }
    assert_eq!(pick(&ai, &g), None);
    let after = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &after, "rocketry"),
        "with Machinery known the beeline resumes: {after}"
    );
}

#[cfg(any())]
fn no_attack_a_dear_upgrade_or_a_near_rocket_keeps_the_beeline() {
    let (mut g, mut ai, _) = board();
    ai.enable_war_upgrade_outranks_the_far_rocket();
    assert!(pick(&ai, &g).is_some());
    let cid = capital(&g);
    // The attack is older than the memory.
    g.cities.get_mut(&cid).unwrap().last_attacked = 100 - FAR_ROCKET_ATTACK_MEMORY - 1;
    assert_eq!(pick(&ai, &g), None);
    g.cities.get_mut(&cid).unwrap().last_attacked = 0;
    assert_eq!(pick(&ai, &g), None);
    g.cities.get_mut(&cid).unwrap().last_attacked = 100 - FAR_ROCKET_ATTACK_MEMORY;
    assert!(pick(&ai, &g).is_some());
    // The upgrade costs more than its turns of Science.
    let upgrade = AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("machinery"));
    set_science(&mut g, upgrade / (FAR_ROCKET_UPGRADE_TURNS + 0.5));
    assert_eq!(pick(&ai, &g), None);
    set_science(&mut g, upgrade / (FAR_ROCKET_UPGRADE_TURNS - 0.5));
    assert!(pick(&ai, &g).is_some());
    // Rocketry is nearer than the floor.
    let rocket = AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("rocketry"));
    set_science(&mut g, rocket / (FAR_ROCKET_MIN_TURNS - 1.0));
    assert!(upgrade <= FAR_ROCKET_UPGRADE_TURNS * rocket / (FAR_ROCKET_MIN_TURNS - 1.0));
    assert_eq!(pick(&ai, &g), None);
}

#[cfg(any())]
fn no_rocketry_goal_or_no_war_answers_none() {
    let (mut g, mut ai, _) = board();
    ai.enable_war_upgrade_outranks_the_far_rocket();
    let modernization = ai.wartime_modernization_tech(&g, 0);
    assert_eq!(
        ai.war_upgrade_before_the_far_rocket(&g, 0, &quiet_plan(), None, modernization),
        None
    );
    g.players[1].science_projects.clear();
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), None);
    assert_eq!(pick(&ai, &g), None);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(pick(&ai, &g).is_some());
    g.at_war.clear();
    assert_eq!(ai.wartime_modernization_tech(&g, 0), None);
    assert_eq!(pick(&ai, &g), None);
}

#[cfg(any())]
fn a_threatened_or_damaged_city_reads_the_war_from_one_board() {
    let (mut g, mut ai, _) = board();
    ai.enable_war_upgrade_outranks_the_far_rocket();
    let cid = capital(&g);
    g.cities.get_mut(&cid).unwrap().last_attacked = 0;
    assert_eq!(pick(&ai, &g), None);
    // The plan names the capital threatened.
    let mut threatened = quiet_plan();
    threatened.threatened_city = Some(cid);
    assert_eq!(
        AdvancedAi::far_rocket_war_at_our_city(&g, 0, &threatened),
        Some((cid, FarRocketSignal::Threatened))
    );
    assert_eq!(
        pick_with(&ai, &g, &threatened).as_deref(),
        Some("machinery")
    );
    // A rival's city named threatened is not ours.
    threatened.threatened_city = Some(cid + 1_000);
    assert_eq!(pick_with(&ai, &g, &threatened), None);
    // The capital stands damaged.
    g.cities.get_mut(&cid).unwrap().hp = 150;
    assert_eq!(
        AdvancedAi::far_rocket_war_at_our_city(&g, 0, &quiet_plan()),
        Some((cid, FarRocketSignal::Damaged))
    );
    assert_eq!(pick(&ai, &g).as_deref(), Some("machinery"));
}
