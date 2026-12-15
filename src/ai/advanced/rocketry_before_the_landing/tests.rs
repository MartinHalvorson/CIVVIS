use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Science seat at war with Cuirassiers whose Tank waits on Combustion
/// (`missing` beyond the Rocketry chain), in the Industrial era, with no
/// rival landing and no rival pad. The rival knows every technology.
fn board(missing_army: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.players[0].civ = "Rome".to_string();
    g.players[1].civ = "Brazil".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
    let mut missing = vec!["sanitation", "chemistry", "rocketry"];
    missing.extend_from_slice(missing_army);
    g.players[0].techs = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !missing.contains(&tech.as_str()))
        .collect();
    g.players[1].techs = g.rules.techs.keys().copied().collect();
    g.players[0].research = None;
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    for _ in 0..3 {
        g.spawn_test_unit("cuirassier", 0, home);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.world_era = 5;
    g.turn = 120;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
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

const TANK_CHAIN: [&str; 4] = ["rifling", "refining", "steel", "combustion"];

fn researched(ai: &mut AdvancedAi, g: &mut Game, plan: &StrategicPlan) -> String {
    g.players[0].research = None;
    ai.advanced_research(g, 0, plan);
    g.players[0]
        .research
        .as_deref()
        .unwrap_or_default()
        .to_string()
}

/// Seat 1's public technology count, as a live board reports it.
fn public_techs(g: &mut Game, seat: usize, techs: usize) {
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(seat)
        .or_default()
        .techs = Some(techs);
}

#[cfg(any())]
fn ships_off() {
    opt_in_off_in_both_controllers("rocketry-before-the-landing", |ai| {
        ai.rocketry_before_the_landing
    });
}

#[cfg(any())]
fn a_technology_lead_takes_the_slot_from_the_tank_chain_before_any_landing() {
    let (mut g, mut ai, mut plan) = board(&TANK_CHAIN);
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0).as_deref(),
        Some("combustion")
    );
    assert_eq!(
        AdvancedAi::rocketry_race_signal(&g, 0),
        Some(RocketryRaceSignal::TechLead(1, 7))
    );
    // Off, and with only the landing gene on: the live behaviour, the tank
    // chain first (no rival has landed).
    let off = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &off, "combustion") && !ai.tech_leads_to(&g, &off, "rocketry"),
        "off researches {off}"
    );
    ai.enable_rival_launch_outranks_the_army_upgrade();
    let landing_only = researched(&mut ai, &mut g, &plan);
    assert!(
        !ai.tech_leads_to(&g, &landing_only, "rocketry"),
        "the landing gene alone waits for a landing: {landing_only}"
    );
    ai.disable_rival_launch_outranks_the_army_upgrade();
    ai.enable_rocketry_before_the_landing();
    for strategy in [GrandStrategy::Science, GrandStrategy::Recovery] {
        plan.strategy = strategy;
        assert_eq!(researched(&mut ai, &mut g, &plan), "sanitation");
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        None
    );
}

#[cfg(any())]
fn the_host_public_count_reads_the_lead_and_the_era_gates_it() {
    let (mut g, mut ai, _) = board(&TANK_CHAIN);
    ai.enable_rocketry_before_the_landing();
    let ours = g.players[0].techs.len();
    // A live board redacts the rival's identities: its public count rules.
    public_techs(&mut g, 1, ours + SCIENCE_THREAT_TECH_LEAD - 1);
    assert_eq!(AdvancedAi::rocketry_race_signal(&g, 0), None);
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        None
    );
    public_techs(&mut g, 1, ours + SCIENCE_THREAT_TECH_LEAD);
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        Some("rocketry")
    );
    // Before the Industrial era a lead is not yet a space race.
    g.world_era = ROCKETRY_RACE_WORLD_ERA - 1;
    assert_eq!(AdvancedAi::rocketry_race_signal(&g, 0), None);
    // Another lane, or no Science victory, never opens it.
    g.world_era = ROCKETRY_RACE_WORLD_ERA;
    g.victory_conditions.science = false;
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        None
    );
    g.victory_conditions.science = true;
    ai.retarget(VictoryTarget::Culture);
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        None
    );
}

#[cfg(any())]
fn a_one_step_upgrade_keeps_its_slot_until_a_rival_lands() {
    let (mut g, mut ai, plan) = board(&["combustion"]);
    ai.enable_rocketry_before_the_landing();
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0).as_deref(),
        Some("combustion")
    );
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        None
    );
    assert_eq!(researched(&mut ai, &mut g, &plan), "combustion");
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert_eq!(
        AdvancedAi::rocketry_race_signal(&g, 0),
        Some(RocketryRaceSignal::Landed(1, 1))
    );
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        Some("rocketry")
    );
    assert_eq!(researched(&mut ai, &mut g, &plan), "sanitation");
}

#[cfg(any())]
fn a_seen_rival_pad_opens_the_race_without_a_lead() {
    let (mut g, mut ai, _) = board(&TANK_CHAIN);
    ai.enable_rocketry_before_the_landing();
    g.players[1].techs = g.players[0].techs.clone();
    g.world_era = 3;
    assert_eq!(AdvancedAi::rocketry_race_signal(&g, 0), None);
    let rival_home = g.units[&g.player_unit_ids(1)[0]].pos;
    let cid = g.found_city_for(1, rival_home, None);
    let centre = g.cities[&cid].pos;
    let pad = g
        .wdisk(centre, 1)
        .into_iter()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city has a free land neighbour");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    // Unseen, the pad is no signal.
    assert_eq!(AdvancedAi::rocketry_race_signal(&g, 0), None);
    g.players[0].explored.insert(pad);
    assert_eq!(
        AdvancedAi::rocketry_race_signal(&g, 0),
        Some(RocketryRaceSignal::SeenPad(1))
    );
    assert_eq!(
        ai.rocketry_before_the_landing_goal(&g, 0, Some("combustion")),
        Some("rocketry")
    );
}

#[cfg(any())]
fn the_bombers_yield_only_their_advanced_flight_slot() {
    let flight = super::super::air_surge::AIR_SURGE_GOAL_TECH;
    assert!(AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (None, Some(flight))
    ));
    // Off (no goal), another air step, or a ground recovery hand-off keep it.
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        None,
        (None, Some(flight))
    ));
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (None, Some("industrialization"))
    ));
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (Some(crate::name!("ballistics")), Some("ballistics"))
    ));
}
