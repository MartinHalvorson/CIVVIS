use super::*;
use crate::ai::Controller;

fn setup_discounted_iz_game() -> (Game, u32, Pos, StrategicPlan) {
    let mut g = Game::new_with_seed(910_202, 2, 24, 16);
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0].underbuilt_districts = Some(vec![crate::name!("industrial_zone")]);
    let cid = g.player_city_ids(0)[0];
    let center = g.cities[&cid].pos;
    g.cities.get_mut(&cid).unwrap().pop = 4;
    let site = g
        .nbrs(center)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !t.is_water() && !t.mountain))
        .unwrap();
    // Place two Mines adjacent to `site` so the Industrial Zone has +2 adjacency.
    let mut mines = 0;
    for n in g.nbrs(site) {
        if n == center {
            continue;
        }
        if let Some(tile) = g.map.get_mut(n) {
            if !tile.is_water() && !tile.mountain {
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                mines += 1;
                if mines == 2 {
                    break;
                }
            }
        }
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cid, site, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cid, site, _) = setup_discounted_iz_game();
    let off = AdvancedAi::new();
    assert_eq!(
        off.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            false,
        ),
        0.0
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.enable_discounted_districts_lock_the_bargain();
    assert_eq!(
        frozen.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            false,
        ),
        0.0
    );
}

#[test]
fn prices_and_claims_discounted_industrial_zone_safely() {
    let (mut g, cid, site, plan) = setup_discounted_iz_game();
    let mut ai = AdvancedAi::new();
    ai.enable_discounted_districts_lock_the_bargain();
    let bonus = ai.discounted_district_production_bonus(
        &g,
        0,
        cid,
        crate::name!("industrial_zone"),
        site,
        false,
    );
    assert!(
        bonus >= 260.0,
        "expected strong discount bonus, got {bonus}"
    );
    assert_eq!(
        ai.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            true,
        ),
        0.0
    );

    // Must not displace a Settler in queue.
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    ai.claim_discounted_district(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("settler"),
        })
    );
}
