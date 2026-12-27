use super::*;
use std::collections::BTreeSet;

fn gov_place_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let cid = g.cities.values().find(|c| c.owner == 0).unwrap().id;
    let center = g.cities[&cid].pos;
    for pos in g.nbrs(center).into_iter().take(5) {
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.owner_city = Some(cid);
            tile.terrain = crate::name!("grassland");
            tile.district = None;
            tile.district_foundation = None;
            tile.improvement = None;
            tile.feature = Some(crate::name!("woods"));
        }
    }
    g.board_written();
    (g, cid)
}

#[test]
fn governors_seek_chops_adjacencies_and_builders_is_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.governors_seek_chops_adjacencies_and_builders);
    ai.enable_governors_seek_chops_adjacencies_and_builders();
    assert!(ai.governors_seek_chops_adjacencies_and_builders);
    ai.disable_governors_seek_chops_adjacencies_and_builders();
    assert!(!ai.governors_seek_chops_adjacencies_and_builders);
}

#[test]
fn magnus_liang_reyna_and_moksha_receive_board_payoff_bonuses_only_when_gene_on() {
    let (mut g, cid) = gov_place_board(93_301);
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let empty = BTreeSet::new();
    assert_eq!(
        off.governor_board_placement_bonus(
            &g,
            0,
            cid,
            "magnus",
            Some(&empty),
            GrandStrategy::Science
        ),
        0.0
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_governors_seek_chops_adjacencies_and_builders();

    // Magnus sees 5 unimproved Woods tiles for +50% chop yields.
    let magnus_score = on.governor_board_placement_bonus(
        &g,
        0,
        cid,
        "magnus",
        Some(&empty),
        GrandStrategy::Science,
    );
    assert!(
        magnus_score >= 100.0,
        "Magnus should strongly value 5 unimproved Woods tiles; got {magnus_score}"
    );

    // Liang sees unimproved tiles + active Builder training.
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("builder"),
    }];
    let liang_score = on.governor_board_placement_bonus(
        &g,
        0,
        cid,
        "liang",
        Some(&empty),
        GrandStrategy::Expansion,
    );
    assert!(
        liang_score >= 300.0,
        "Liang should strongly value city training a Builder with unimproved tiles; got {liang_score}"
    );

    // Reyna with Forestry Management values unimproved Woods in Culture lane.
    let mut reyna_promos = BTreeSet::new();
    reyna_promos.insert("forestry_management".to_string());
    let reyna_score = on.governor_board_placement_bonus(
        &g,
        0,
        cid,
        "reyna",
        Some(&reyna_promos),
        GrandStrategy::Culture,
    );
    assert!(
        reyna_score >= 200.0,
        "Forestry Management Reyna should value 5 unimproved Woods in Culture lane; got {reyna_score}"
    );

    // Moksha with Patron Saint strongly values a city with Holy Site + Temple.
    let hs_pos = g.cities[&cid].owned_tiles[0];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("holy_site"), hs_pos);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));
    let mut moksha_promos = BTreeSet::new();
    moksha_promos.insert("patron_saint".to_string());
    let moksha_score = on.governor_board_placement_bonus(
        &g,
        0,
        cid,
        "moksha",
        Some(&moksha_promos),
        GrandStrategy::Religion,
    );
    assert!(
        moksha_score >= 300.0,
        "Patron Saint Moksha should strongly value Holy Site + Temple city; got {moksha_score}"
    );
}
