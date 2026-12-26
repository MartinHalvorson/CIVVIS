use super::*;
use crate::game::LiveGreatPersonActivationNeed;

fn fixture() -> (AdvancedAi, Game, Vec<u32>, crate::Pos) {
    let (mut g, cities) =
        crate::ai::industrial_zones::tests::producer_empire("ARTIFACTACTIVATION", 436_000, 2);
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    for cid in &cities {
        let position = g.cities[cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| *pos != g.cities[cid].pos && g.map.tiles[pos].district.is_none())
            .unwrap();
        g.map.tiles.get_mut(&position).unwrap().district = Some(crate::name!("theater_square"));
        let city = g.cities.get_mut(cid).unwrap();
        city.districts
            .insert(crate::name!("theater_square"), position);
        city.buildings.push(crate::name!("amphitheater"));
        city.queue.clear();
    }
    g.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    for tile in g.map.tiles.values_mut() {
        if matches!(
            tile.resource.as_deref(),
            Some("antiquity_site" | "shipwreck")
        ) {
            tile.resource = None;
        }
    }
    let site = g.cities[&cities[0]]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&cities[0]].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = None;
    tile.resource = Some(crate::name!("antiquity_site"));
    tile.improvement = None;
    tile.district_foundation = None;
    tile.wonder = None;
    tile.flooded = false;
    tile.submerged = false;
    g.players[0]
        .counters
        .insert("great_work:artifact".into(), 0);
    g.players[0].live_open_great_work_slots = Some(["artifact".into()].into_iter().collect());
    g.players[0]
        .live_great_person_activation_needs
        .push(LiveGreatPersonActivationNeed {
            kind: "scientist".into(),
            individual: Some("mary_leakey".into()),
            required_district: Some("theater_square".into()),
            required_great_work: Some("artifact".into()),
            ..Default::default()
        });
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(g.can_produce(0, cities[0], &digger()));
    assert!(!g.excavation_sites(0).is_empty());
    (ai, g, cities, site)
}

fn digger() -> Item {
    Item::Unit {
        unit: crate::name!("archaeologist"),
    }
}

#[cfg(any())]
fn artifact_activation_requires_authoritative_zero_and_a_physical_need() {
    let (ai, mut g, cities, _) = fixture();
    g.players[0].counters.remove("great_work:artifact");
    assert_eq!(
        ai.base
            .live_great_person_cultural_item(&g, 0, cities[0], "artifact"),
        None
    );
    g.players[0]
        .counters
        .insert("great_work:artifact".into(), 1);
    assert_eq!(
        ai.base
            .live_great_person_cultural_item(&g, 0, cities[0], "artifact"),
        None
    );
    g.players[0]
        .counters
        .insert("great_work:artifact".into(), 0);
    g.players[0].live_great_person_activation_needs.clear();
    assert!(!ai.base.prioritize_live_great_person_activation(&mut g, 0));
}

#[cfg(any())]
fn artifact_activation_respects_owned_land_digs_legal_builds_and_deadline() {
    let (ai, mut g, cities, site) = fixture();
    g.map.tiles.get_mut(&site).unwrap().owner_city = None;
    assert_eq!(
        ai.base
            .live_great_person_cultural_item(&g, 0, cities[0], "artifact"),
        None
    );
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(cities[0]);
    g.players[0].civics.remove(&crate::name!("natural_history"));
    assert_eq!(
        ai.base
            .live_great_person_cultural_item(&g, 0, cities[0], "artifact"),
        None
    );
    g.players[0].civics.insert(crate::name!("natural_history"));
    g.turn = g.max_turns - 1;
    assert_eq!(
        ai.base
            .live_great_person_cultural_item(&g, 0, cities[0], "artifact"),
        None
    );
}
