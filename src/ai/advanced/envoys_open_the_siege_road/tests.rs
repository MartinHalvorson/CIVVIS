use super::super::siege_train::StageMarch;
use super::super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game};

fn blocked_road() -> (Game, AdvancedAi, usize, usize, u32, u32) {
    let mut g = Game::new_full(3, 40, 12, 931_036, 300, 2, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.clear_mirror_cities();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = if (4..=8).contains(&tile.pos.1) && (2..=36).contains(&tile.pos.0) {
            crate::name!("grassland")
        } else {
            crate::name!("ocean")
        };
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    let minors: Vec<_> = g
        .players
        .iter()
        .filter(|p| p.is_minor && !p.is_barbarian)
        .map(|p| p.id)
        .collect();
    let (kumasi, fez) = (minors[0], minors[1]);
    g.players[kumasi].civ = "Kumasi".into();
    g.players[fez].civ = "Fez".into();
    g.players[0].civ = "Gran Colombia".into();
    g.players[1].civ = "Portugal".into();
    for pid in 0..3 {
        for &minor in &minors {
            g.record_contact(pid, minor);
        }
    }
    for y in 4..=6 {
        for x in [4, 7, 10] {
            let cid = g.found_city_for(0, (x, y), None);
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(crate::name!("campus"), (x, y));
            city.buildings.push(crate::name!("library"));
            city.buildings.push(crate::name!("university"));
        }
    }
    let screen = g.found_city_for(kumasi, (18, 6), None);
    g.found_city_for(fez, (3, 8), None);
    let target = g.found_city_for(2, (32, 6), None);
    for tile in g.map.tiles.values_mut() {
        if (14..=22).contains(&tile.pos.0) && (4..=8).contains(&tile.pos.1) {
            tile.owner_city = Some(screen);
        }
    }
    g.players[kumasi].borders_enforced = Some(true);
    g.players[0].envoys = vec![(kumasi, 9), (fez, 5)];
    g.players[1].envoys = vec![(kumasi, 10), (fez, 5)];
    g.players[0].envoys_free = 2;
    g.at_war.insert((0, 2));
    g.at_war.insert((2, 0));
    g.turn = 168;
    g.current = 0;
    let soldier = g.spawn_test_unit("bombard", 0, (11, 6));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_price_the_suzerainty();
    ai.enable_siege_target_needs_a_road();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(2),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: 168,
        rush: false,
    });
    assert_eq!(g.suzerain_of(kumasi), Some(1));
    assert!(g
        .route_step_dry(soldier, g.cities[&target].pos, 5, 128)
        .is_none());
    assert_eq!(
        ai.note_stage_march(&g, soldier, target, &StageMarch::Hold { wet: 13 })
            .as_deref(),
        Some("Kumasi")
    );
    (g, ai, kumasi, fez, target, soldier)
}

fn envoys(g: &Game, from: usize) -> Vec<usize> {
    g.log
        .since(from)
        .filter_map(|(_, action)| match action {
            Action::SendEnvoy { player } => Some(*player),
            _ => None,
        })
        .collect()
}
