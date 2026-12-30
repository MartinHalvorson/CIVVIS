//! Tests for `magnus-chop-and-cluster-diamonds`.

use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name;

fn two_city_cluster_board() -> (Game, u32, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 22, 16, 91_401, 80, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
    }
    let c1_pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.wdisk(*p, 5).len() == 91)
        .expect("inland c1");
    let c2_pos = g
        .wdisk(c1_pos, 4)
        .into_iter()
        .find(|p| g.wdist(*p, c1_pos) == 4)
        .expect("c2 4 tiles away");
    let rival_pos = g
        .wdisk(c1_pos, 9)
        .into_iter()
        .find(|p| g.wdist(*p, c1_pos) >= 8 && g.wdist(*p, c2_pos) >= 7)
        .expect("rival pos");

    g.found_city_for(0, c1_pos, Some("Alpha".to_string()));
    g.found_city_for(0, c2_pos, Some("Beta".to_string()));
    g.found_city_for(1, rival_pos, Some("Rival".to_string()));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let c1 = g.city_at(c1_pos).unwrap();
    let c2 = g.city_at(c2_pos).unwrap();
    (g, c1, c2, c1_pos, c2_pos)
}

fn science_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: turn,
    }
}

#[test]
fn gene_ships_off_and_is_registered_in_genes_table() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.magnus_chop_and_cluster_diamonds);
    assert!(!AdvancedAi::legacy().magnus_chop_and_cluster_diamonds);
    let gene = super::super::GENES
        .iter()
        .find(|g| g.tag == "magnus-chop-and-cluster-diamonds")
        .expect("magnus-chop-and-cluster-diamonds registered");
    (gene.enable)(&mut ai);
    assert!(ai.magnus_chop_and_cluster_diamonds);
    (gene.disable)(&mut ai);
    assert!(!ai.magnus_chop_and_cluster_diamonds);
}

#[test]
fn public_works_builder_card_and_magnus_spaceport_chop_bonus_activate() {
    let (mut g, c1, _c2, c1_pos, _c2_pos) = two_city_cluster_board();
    g.players[0].techs.insert(name!("mining"));
    g.players[0].techs.insert(name!("rocketry"));
    g.players[0].civics.insert(name!("feudalism"));
    g.players[0].civics.insert(name!("civil_engineering"));

    // Place 3 choppable woods tiles owned by Alpha and queue a Spaceport.
    let ring: Vec<Pos> = g
        .wdisk(c1_pos, 1)
        .into_iter()
        .filter(|p| *p != c1_pos)
        .collect();
    for &p in ring.iter().take(3) {
        let t = g.map.tiles.get_mut(&p).unwrap();
        t.feature = Some(name!("forest"));
        t.owner_city = Some(c1);
        if !g.cities[&c1].owned_tiles.contains(&p) {
            g.cities.get_mut(&c1).unwrap().owned_tiles.push(p);
        }
    }
    let pad_pos = ring[4];
    g.cities.get_mut(&c1).unwrap().queue = vec![Item::District {
        district: name!("spaceport"),
        pos: pad_pos,
    }];

    let plan = science_plan(g.turn);
    let off = AdvancedAi::new();
    assert_eq!(
        off.magnus_chop_governor_bonus(&g, 0, c1, "magnus", &plan),
        0.0
    );

    let mut on = AdvancedAi::new();
    on.enable_magnus_chop_and_cluster_diamonds();
    let bonus = on.magnus_chop_governor_bonus(&g, 0, c1, "magnus", &plan);
    assert!(
        bonus >= 400.0,
        "Magnus receives high chop-wave bonus for a 3-forest Spaceport build, got {bonus}"
    );

    // Queue a nearly-finished Builder in Beta after Civil Engineering obsoleted Serfdom.
    let c2 = g
        .player_city_ids(0)
        .into_iter()
        .find(|&id| id != c1)
        .unwrap();
    let builder_item = Item::Unit {
        unit: name!("builder"),
    };
    let b_cost = g.item_cost_for_city(0, c2, &builder_item);
    g.cities.get_mut(&c2).unwrap().queue = vec![builder_item];
    g.cities.get_mut(&c2).unwrap().production = (b_cost - 2.0).max(0.0);

    assert_eq!(
        off.builder_charge_window_card(&g, 0),
        None,
        "without the gene, Civil Engineering obsoletes Serfdom and drops the charge window"
    );
    assert_eq!(
        on.builder_charge_window_card(&g, 0),
        Some("public_works"),
        "with the gene, Public Works slots for the completing Builder"
    );
    assert!(
        !on.builder_window_can_replace(&g, 0, &name!("rationalism")),
        "6-player builder charge window must never evict Rationalism"
    );
    assert!(
        on.builder_window_can_replace(&g, 0, &name!("urban_planning")),
        "6-player builder charge window still borrows Urban Planning"
    );
}

#[test]
fn government_plaza_prefers_multi_city_specialty_cluster_hub() {
    let (mut g, c1, c2, c1_pos, c2_pos) = two_city_cluster_board();
    // Find a shared hub hex at distance 2 from both Alpha and Beta, and an isolated hex far from Beta.
    let hub_pos = g
        .wdisk(c1_pos, 2)
        .into_iter()
        .find(|p| g.wdist(*p, c1_pos) == 2 && g.wdist(*p, c2_pos) == 2)
        .expect("shared midpoint hex");
    let isolated_pos = g
        .wdisk(c1_pos, 2)
        .into_iter()
        .find(|p| g.wdist(*p, c1_pos) == 2 && g.wdist(*p, c2_pos) >= 5 && g.wdist(*p, hub_pos) >= 3)
        .expect("isolated hex");

    // Place Alpha's Campus and Beta's Industrial Zone both adjacent to `hub_pos`.
    let hub_nbrs: Vec<Pos> = g
        .nbrs(hub_pos)
        .into_iter()
        .filter(|p| *p != c1_pos && *p != c2_pos)
        .collect();
    let campus_pos = hub_nbrs[0];
    let iz_pos = hub_nbrs[1];

    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(name!("campus"));
    g.map.tiles.get_mut(&campus_pos).unwrap().owner_city = Some(c1);
    g.cities
        .get_mut(&c1)
        .unwrap()
        .districts
        .insert(name!("campus"), campus_pos);

    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(name!("industrial_zone"));
    g.map.tiles.get_mut(&iz_pos).unwrap().owner_city = Some(c2);
    g.cities
        .get_mut(&c2)
        .unwrap()
        .districts
        .insert(name!("industrial_zone"), iz_pos);

    let plaza = name!("government_plaza");
    let mut on = AdvancedAi::new();
    on.enable_magnus_chop_and_cluster_diamonds();

    let hub_score =
        on.district_cluster_diamond_bonus(&g, 0, c1, plaza, hub_pos, GrandStrategy::Science);
    let iso_score =
        on.district_cluster_diamond_bonus(&g, 0, c1, plaza, isolated_pos, GrandStrategy::Science);
    assert!(
        hub_score > iso_score + 40.0,
        "Government Plaza strongly prefers the multi-city Campus+IZ hub ({hub_score:.1} vs {iso_score:.1})"
    );
}
