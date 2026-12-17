use super::*;
use crate::game::{HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource};

fn fixture() -> (Game, AdvancedAi, u32) {
    let seed = crate::rng::fixture_seed("CAPITALWATCHSLINGER", 59006401);
    let mut g = Game::new_full(2, 24, 16, seed, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 20;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].techs.extend([
        crate::name!("mining"),
        crate::name!("animal_husbandry"),
        crate::name!("archery"),
    ]);
    g.players[0].gold = 38.0;
    g.players[0].gold_per_turn = 6.0;
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 250.0)]);
    g.host_observed = Arc::new(g.wdisk((4, 4), 9).into_iter().collect());
    g.spawn_test_unit("warrior", 1, (7, 4));
    let uid = slinger(&mut g, (4, 4));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    (g, ai, uid)
}

fn slinger(g: &mut Game, at: Pos) -> u32 {
    let uid = g.spawn_test_unit("slinger", 0, at);
    Arc::make_mut(&mut g.host_unit_facts).insert(
        uid,
        HostUnitFacts {
            maintenance: Some(0.0),
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("archer")),
                cost: Some(30.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: None,
                    cost: 0.0,
                }),
                blocked: None,
            }),
            ..Default::default()
        },
    );
    uid
}

fn expansion(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    }
}

#[test]
fn real_observed_turn_dispatch_reaches_the_new_upgrade_lane() {
    let (mut g, mut ai, uid) = fixture();
    ai.plan = Some(expansion(&g));
    ai.plan_observed_turn(&mut g, 0);
    assert!(g
        .log
        .iter()
        .any(|(_, action)| matches!(action, Action::UpgradeUnit { unit } if *unit == uid)));
    assert_eq!(g.units[&uid].kind, "archer");
}
