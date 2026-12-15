use super::super::air_surge::{AirSurgePhase, AIR_SURGE_GOAL_TECH};
use super::*;

/// Two majors at war, turn 200. Player 0 holds two cities, the Bomber, two
/// bombers and two cuirassiers; player 1 holds two cities and four
/// cuirassiers, short of crushed. The surge declared on player 1 at
/// `declared`, the war began then, and the campaign last advanced at
/// `progress`.
fn fixture(declared: u32, progress: u32) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 40, 24, 936077, 650, 0, false);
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
    let target = g.found_city_for(1, (20, 12), None);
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
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;
    g.turn = 200;
    for pos in [(12, 12), (11, 12)] {
        g.spawn_test_unit("bomber", 0, pos);
    }
    for pos in [(13, 12), (13, 13)] {
        g.spawn_test_unit("cuirassier", 0, pos);
    }
    for pos in [(36, 20), (36, 21), (35, 20), (35, 21)] {
        g.spawn_test_unit("cuirassier", 1, pos);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: g.cities[&target].pos,
        body_unit: crate::name!("cuirassier"),
        body_is_cavalry: true,
        opened_at_war: false,
        phase: AirSurgePhase::Exploit,
        appointed_turn: declared.saturating_sub(20),
        tech_turn: Some(declared.saturating_sub(10)),
        declared_turn: Some(declared),
        last_reviewed_turn: g.turn,
        recovery_assessments: 0,
    });
    ai.air_surge_status = ai.air_surge_status(&g, 0, ai.air_surge_plan.as_ref().unwrap());
    ai.major_war_since = Some(declared);
    ai.last_campaign_progress = progress;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

#[cfg(any())]
fn stalled_surge_takes_the_peace_is_opt_in() {
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!ai.stalled_surge_takes_the_peace, "the gene ships off");
}

/// Live Immortal 043304Z: the surge declared on Canada at t157 and the war
/// ran to t219 with no city taken; the first peace offer was accepted the
/// same turn. Off, the wing's front keeps the war; on, the stalled war is
/// offered peace and the journal says why.
#[cfg(any())]
fn a_stalled_surge_war_is_offered_peace() {
    let offers = |gene: bool| {
        let (mut g, mut ai, plan) = fixture(160, 160);
        assert!(
            ai.air_surge_holds_front(&g, 0, 1),
            "fixture: the wing holds the front"
        );
        if gene {
            ai.enable_stalled_surge_takes_the_peace();
        }
        let journal = crate::reasoning::Journal::recording();
        ai.attach_journal(journal.handle());
        ai.advanced_diplomacy(&mut g, 0, &plan);
        let lines: Vec<String> = journal
            .since(0)
            .thoughts
            .iter()
            .map(|thought| format!("{} | {}", thought.headline, thought.detail))
            .collect();
        (ai.peace_offers.contains(&1), lines)
    };
    let (off, _) = offers(false);
    assert!(!off, "off, the surge's own front keeps its war");
    let (on, lines) = offers(true);
    assert!(on, "on, the stalled surge war is offered peace");
    assert!(
        lines.iter().any(|line| line.contains("Offering peace")
            && line.contains("stalled-surge-takes-the-peace")
            && line.contains("40 turns ago")),
        "the journal names the stall; journal:\n{}",
        lines.join("\n")
    );
}

/// The reading needs both clocks: a war the surge declared under
/// `SURGE_STALL_WAR_TURNS` ago, or one whose campaign advanced within
/// `SURGE_STALL_PROGRESS_TURNS`, still holds the front.
#[cfg(any())]
fn a_young_or_advancing_surge_war_keeps_the_front() {
    let read = |declared: u32, progress: u32| {
        let (g, mut ai, plan) = fixture(declared, progress);
        ai.enable_stalled_surge_takes_the_peace();
        ai.stalled_surge_front(&g, 0, 1, &plan)
    };
    let young = 200 - SURGE_STALL_WAR_TURNS + 1;
    assert_eq!(read(young, young), None, "a young war");
    assert_eq!(
        read(200 - SURGE_STALL_WAR_TURNS, 200 - SURGE_STALL_WAR_TURNS),
        Some(SURGE_STALL_WAR_TURNS)
    );
    let fresh = 200 - SURGE_STALL_PROGRESS_TURNS + 1;
    assert_eq!(read(160, fresh), None, "the campaign advanced lately");
    assert_eq!(read(160, 200 - SURGE_STALL_PROGRESS_TURNS), Some(40));
}

/// A war the rival opened is not the surge's: the front keeps its war.
#[cfg(any())]
fn a_war_the_rival_opened_is_left_to_the_wing() {
    let (g, mut ai, plan) = fixture(160, 160);
    ai.enable_stalled_surge_takes_the_peace();
    {
        let surge = ai.air_surge_plan.as_mut().unwrap();
        surge.declared_turn = None;
        surge.opened_at_war = true;
    }
    assert!(ai.air_surge_holds_front(&g, 0, 1));
    assert_eq!(ai.stalled_surge_front(&g, 0, 1, &plan), None);
}
