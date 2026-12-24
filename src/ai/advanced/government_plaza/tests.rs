use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::game::{Action, Item};

fn board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("PLAZARESERVE", 91_770),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("state_workforce"));
    // Its buildings wait for a government of their tier.
    g.players[0]
        .past_governments
        .insert("democracy".to_string());
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 5.0;
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 7;
    city.queue.clear();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

fn place_district(g: &mut Game, cid: u32, district: crate::name::Name) {
    let center = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != center
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = Some(district);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(district, site);
}

fn quote_plaza(g: &mut Game, cid: u32, building: &str, turns: f64) {
    let item = Item::Building {
        building: building.into(),
    };
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: Some(75.0),
                turns: Some(turns),
            },
        );
}

#[cfg(any())]
fn peaceful_native_culture_builds_the_quoted_economic_plaza_tiers() {
    let (mut g, cid, _) = board();
    place_district(&mut g, cid, crate::name!("government_plaza"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let tier = |ai: &AdvancedAi, g: &Game| match ai.base.plaza_tier_item(g, 0, cid) {
        Some(Item::Building { building }) => building.to_string(),
        other => panic!("no Plaza tier: {other:?}"),
    };
    quote_plaza(&mut g, cid, "ancestral_hall", 5.0);
    assert!(ai.native_culture_plaza_economy(&g, 0));
    ai.base.plaza_serves_science = true;
    assert_eq!(tier(&ai, &g), "ancestral_hall");
    // The actual archived second-tier case already had the conquest tier one.
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("warlords_throne"));
    g.players[0].civics.insert(crate::name!("medieval_faires"));
    std::sync::Arc::make_mut(&mut g.host_buildable).clear();
    quote_plaza(&mut g, cid, "intelligence_agency", 4.0);
    assert!(ai.native_culture_plaza_economy(&g, 0));
    assert_eq!(tier(&ai, &g), "intelligence_agency");
}

#[cfg(any())]
fn culture_plaza_preference_requires_positive_native_quote_and_peace() {
    let (mut g, cid, _) = board();
    place_district(&mut g, cid, crate::name!("government_plaza"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!ai.native_culture_plaza_economy(&g, 0));
    for turns in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        quote_plaza(&mut g, cid, "ancestral_hall", turns);
        assert!(!ai.native_culture_plaza_economy(&g, 0));
    }
    quote_plaza(&mut g, cid, "ancestral_hall", 5.0);
    assert!(ai.native_culture_plaza_economy(&g, 0));
    ai.lane_lost = true;
    assert!(!ai.native_culture_plaza_economy(&g, 0));
    ai.lane_lost = false;
    g.players[1].alive = true;
    g.players[1].is_minor = false;
    g.players[1].is_barbarian = false;
    g.at_war.insert((0, 1));
    assert!(!ai.native_culture_plaza_economy(&g, 0));
    g.at_war.clear();
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Religion,
        VictoryTarget::Domination,
    ] {
        ai.victory_target = Some(target);
        assert!(!ai.native_culture_plaza_economy(&g, 0));
    }
}
