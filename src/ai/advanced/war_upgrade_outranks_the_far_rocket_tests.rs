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
