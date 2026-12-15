use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn head(g: &Game, city: u32) -> Option<String> {
    match g.cities[&city].queue.first() {
        Some(Item::District { district, .. }) => Some(g.district_family(*district).to_string()),
        Some(Item::Building { building }) => Some(building.to_string()),
        Some(Item::Unit { unit }) => Some(unit.to_string()),
        _ => None,
    }
}

/// Open ground around `city`: a fresh game knows no technology, so a forest,
/// jungle or marsh would take every district site.
fn clear_ground(g: &mut Game, city: u32) {
    for position in g.cities[&city].owned_tiles.clone() {
        let tile = g.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
}

fn free_site(g: &Game, city: u32) -> Pos {
    g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != g.cities[&city].pos
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap()
}

fn place(g: &mut Game, city: u32, district: Name) {
    let site = free_site(g, city);
    g.map.tiles.get_mut(&site).unwrap().district = Some(district);
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(district, site);
}

/// A capital of ours (population 7, no Campus, so the Plaza looks elsewhere)
/// and a second city of `pop` on open ground, both with a Builder at the head.
fn capital_and_second_city(pop: i32) -> (Game, u32, u32) {
    let mut g = Game::new_full(1, 24, 16, 91_770, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.cities.get_mut(&capital).unwrap().pop = 7;
    g.cities.get_mut(&capital).unwrap().queue = vec![builder()];
    let pos = g
        .map
        .tiles
        .values()
        .filter(|tile| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile.owner_city.is_none()
                && tile.district.is_none()
                && tile.wonder.is_none()
                && (4..=6).contains(&g.wdist(g.cities[&capital].pos, tile.pos))
        })
        .map(|tile| tile.pos)
        .min()
        .expect("room for a second city");
    let second = g.found_city_for(0, pos, None);
    g.cities.get_mut(&second).unwrap().pop = pop;
    g.cities.get_mut(&second).unwrap().queue = vec![builder()];
    clear_ground(&mut g, second);
    (g, capital, second)
}

fn v3(keeps: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_plaza_serves_the_scientist_3();
    if keeps {
        ai.enable_plaza_keeps_the_campus_slot();
    }
    ai
}

/// Live `civvis-t11-20261205T032806Z` t34: the capital owed its Campus, so
/// the Plaza went to Faro (one slot, 2 Production, no Campus).
#[cfg(any())]
fn the_plaza_leaves_a_one_slot_city_its_campus_slot() {
    // Control: version 3 alone puts the Plaza in the one-slot city.
    let (mut g, capital, second) = capital_and_second_city(1);
    assert!(BasicAi::plaza_site_item(&g, 0, second).is_some());
    v3(false).claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head(&g, second).as_deref(), Some("government_plaza"));

    // On: the one slot stays the Campus's, and no other city takes it.
    let (mut g, capital_on, second) = capital_and_second_city(1);
    assert_eq!(capital_on, capital);
    v3(true).claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head(&g, second).as_deref(), Some("builder"));
    assert_eq!(head(&g, capital).as_deref(), Some("builder"));
    assert_eq!(g.players[0].counters.get("plaza_district_claims"), None);

    // Two free slots: room for both, so the Plaza goes there as before.
    let (mut g, _, second) = capital_and_second_city(4);
    v3(true).claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head(&g, second).as_deref(), Some("government_plaza"));

    // One slot but its Campus already stands: nothing to keep.
    let (mut g, _, second) = capital_and_second_city(4);
    place(&mut g, second, crate::name!("campus"));
    g.cities.get_mut(&second).unwrap().pop = 4;
    assert_eq!(AdvancedAi::plaza_city_free_specialty_slots(&g, second), 1);
    v3(true).claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head(&g, second).as_deref(), Some("government_plaza"));
}

/// Live `civvis-t11-20261205T063058Z`: Indrapura, its one slot holding the
/// Plaza, built the Ancestral Hall (t52-t83) and the Intelligence Agency
/// (t86-t123) before any Campus.
#[cfg(any())]
fn the_tier_building_waits_for_the_plaza_citys_campus() {
    let (mut g, _, city) = capital_and_second_city(1);
    place(&mut g, city, crate::name!("government_plaza"));
    let mut v2 = AdvancedAi::targeting(VictoryTarget::Science);
    v2.enable_plaza_serves_the_scientist_2();

    // Control: version 2 alone takes the Hall over the Builder.
    let mut control = g.clone();
    v2.claim_queue_for_the_plaza_tier(&mut control, 0, &plan());
    assert_eq!(head(&control, city).as_deref(), Some("ancestral_hall"));

    // On, the slot full and no Campus: the Hall waits.
    let mut keeps = v2.clone();
    keeps.enable_plaza_keeps_the_campus_slot();
    keeps.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("builder"));
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), None);

    // Grown to a free slot with a Campus site open: still waits.
    g.cities.get_mut(&city).unwrap().pop = 4;
    keeps.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("builder"));

    // The Campus stands: the Hall goes ahead as before.
    place(&mut g, city, crate::name!("campus"));
    keeps.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("ancestral_hall"));
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), Some(&1));
}
