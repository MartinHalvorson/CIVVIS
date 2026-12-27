use super::*;
use crate::game::Game;

fn test_plan(g: &Game, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

fn fleet_board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 6161, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None);
    let center = g.cities[&cid].pos;
    let nbrs: Vec<_> = g.nbrs(center).into_iter().collect();
    let p1 = nbrs[0];
    let p2 = *nbrs
        .iter()
        .find(|&&p| p != p1 && g.wdist(p1, p) == 1)
        .expect("adjacent ring tile to p1");
    let p3 = *nbrs
        .iter()
        .find(|&&p| p != p1 && p != p2)
        .expect("third ring tile");
    for pos in [p1, p2, p3] {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.hills = false;
        }
    }
    // Spain unlocks naval Fleets at Mercantilism before Nationalism!
    g.players[0].civ = "Spain".to_string();
    g.players[0].civics.insert(crate::name!("mercantilism"));
    let u1 = g.spawn_unit("frigate", 0, p1);
    let u2 = g.spawn_unit("frigate", 0, p2);
    let u3 = g.spawn_unit("frigate", 0, p3);
    if let Some(u) = g.units.get_mut(&u1) {
        u.promotions.insert(crate::name!("helmsman"));
        u.level = 2;
    }
    (g, u1, u2, u3)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, u1, u2, u3) = fleet_board();
    let plan = test_plan(&g, GrandStrategy::Conquest);

    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!off.formations_combine_fleets_corps_and_veterans);
    off.combine_fleets_corps_and_veterans(&mut g, 0, &plan);
    assert!(g.units.contains_key(&u1) && g.units.contains_key(&u2) && g.units.contains_key(&u3));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.enable_formations_combine_fleets_corps_and_veterans();
    frozen.rival_rules_frozen = true;
    frozen.combine_fleets_corps_and_veterans(&mut g, 0, &plan);
    assert!(g.units.contains_key(&u1) && g.units.contains_key(&u2) && g.units.contains_key(&u3));
}

#[test]
fn forms_mercantilism_fleet_before_nationalism() {
    let (mut g, u1, _, _) = fleet_board();
    assert!(!g.players[0].civics.contains(&crate::name!("nationalism")));
    let plan = test_plan(&g, GrandStrategy::Conquest);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_formations_combine_fleets_corps_and_veterans();
    ai.combine_fleets_corps_and_veterans(&mut g, 0, &plan);

    let fleets = g
        .units
        .values()
        .filter(|u| u.owner == 0 && u.kind == "frigate" && u.formation == 1)
        .count();
    assert_eq!(
        fleets, 1,
        "must combine adjacent Frigates into a Fleet at Mercantilism"
    );
    let veteran_fleet = g.units.values().any(|u| {
        u.owner == 0 && u.formation == 1 && u.promotions.contains(&crate::name!("helmsman"))
    });
    assert!(
        veteran_fleet,
        "Fleet should inherit promotion from veteran unit {u1}"
    );
}
