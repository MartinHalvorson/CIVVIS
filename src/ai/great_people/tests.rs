use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::{install_test_district, LiveGreatPersonActivationNeed};

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn fixture() -> (Game, u32, u32, BasicAi) {
    let (mut g, cities) = producer_empire("CULTURALACTIVATION", 471_701, 2);
    g.players[0]
        .civics
        .extend(["drama_poetry", "humanism"].map(Name::new));
    for cid in &cities {
        g.cities.get_mut(cid).unwrap().pop = 10;
        g.cities.get_mut(cid).unwrap().queue = vec![building("walls")];
    }
    for cid in &cities[..2] {
        install_test_district(&mut g, *cid, "theater_square");
        let city = g.cities.get_mut(cid).unwrap();
        city.buildings.push(crate::name!("amphitheater"));
        city.queue.clear();
    }
    g.players[0]
        .live_great_person_activation_needs
        .push(LiveGreatPersonActivationNeed {
            kind: "musician".into(),
            required_district: Some("theater_square".into()),
            ..Default::default()
        });
    let mut ai = BasicAi::new();
    ai.activation_keeps_its_building = true;
    (g, cities[0], cities[1], ai)
}

#[cfg(any())]
fn a_prepared_museum_waits_for_radio_without_forcing_more_museums() {
    let (g, first, other, ai) = fixture();
    for museum in ["art_museum", "archaeological_museum"] {
        let mut g = g.clone();
        g.cities
            .get_mut(&first)
            .unwrap()
            .buildings
            .push(Name::new(museum));
        assert!(g.can_produce(0, other, &building("art_museum")));
        assert!(ai
            .live_great_person_cultural_item(&g, 0, other, "music")
            .is_none());
        assert!(ai.live_great_person_activation_item(&g, 0, other).is_none());
        g.cities.get_mut(&other).unwrap().queue = vec![building("art_museum")];
        assert!(ai
            .live_great_person_activation_resume_item(&g, 0, other)
            .is_none());
        assert_eq!(
            BasicAi::live_great_person_tech_goal(&g, 0).as_deref(),
            Some("radio")
        );
    }
}

#[cfg(any())]
fn a_musician_still_prepares_its_first_museum_before_radio() {
    let (g, _, other, ai) = fixture();
    assert_eq!(
        ai.live_great_person_cultural_item(&g, 0, other, "music"),
        Some(building("art_museum"))
    );
}

#[cfg(any())]
fn an_unneeded_queued_museum_does_not_block_the_available_broadcast_center() {
    let (mut g, first, other, ai) = fixture();
    g.players[0].techs.insert(crate::name!("radio"));
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("art_museum"));
    g.cities.get_mut(&other).unwrap().queue = vec![building("art_museum")];
    assert!(g.can_produce(0, first, &building("broadcast_center")));
    assert_eq!(
        ai.live_great_person_cultural_item(&g, 0, first, "music"),
        Some(building("broadcast_center"))
    );
    assert_eq!(
        ai.live_great_person_activation_item(&g, 0, first),
        Some(building("broadcast_center"))
    );
}

#[cfg(any())]
fn another_music_slot_can_prepare_a_museum_after_the_first_center_is_complete() {
    let (g, first, other, ai) = fixture();
    for center in ["broadcast_center", "film_studio"] {
        let mut g = g.clone();
        let city = g.cities.get_mut(&first).unwrap();
        city.buildings
            .extend([crate::name!("art_museum"), Name::new(center)]);
        assert_eq!(
            ai.live_great_person_cultural_item(&g, 0, other, "music"),
            Some(building("art_museum"))
        );
    }
}

#[cfg(any())]
fn a_pillaged_museum_or_theater_is_not_a_prepared_music_path() {
    let (g, first, other, ai) = fixture();
    for district_pillaged in [false, true] {
        let mut g = g.clone();
        g.cities
            .get_mut(&first)
            .unwrap()
            .buildings
            .push(crate::name!("art_museum"));
        if district_pillaged {
            let pos = g.cities[&first]
                .districts
                .iter()
                .find_map(|(district, pos)| {
                    (g.district_family(*district) == "theater_square").then_some(*pos)
                })
                .unwrap();
            g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        } else {
            g.cities
                .get_mut(&first)
                .unwrap()
                .pillaged_buildings
                .insert(crate::name!("art_museum"));
        }
        assert_eq!(
            ai.live_great_person_cultural_item(&g, 0, other, "music"),
            Some(building("art_museum"))
        );
    }
}

#[cfg(any())]
fn an_artist_can_still_open_art_slots_when_a_music_path_is_prepared() {
    let (mut g, first, other, ai) = fixture();
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("art_museum"));
    g.players[0].live_great_person_activation_needs[0].kind = "artist".into();
    assert_eq!(
        ai.live_great_person_cultural_item(&g, 0, other, "art"),
        Some(building("art_museum"))
    );
    assert_eq!(
        ai.live_great_person_activation_item(&g, 0, other),
        Some(building("art_museum"))
    );
}

#[cfg(any())]
fn live_gp_resume_preserves_diplomatic_competition_and_space_projects() {
    let (mut g, _, other, ai) = fixture();
    for project in [
        "train_athletes",
        "send_aid",
        "train_astronauts",
        "launch_earth_satellite",
    ] {
        g.cities.get_mut(&other).unwrap().queue = vec![Item::Project {
            project: Name::new(project),
        }];
        assert!(
            ai.live_great_person_activation_resume_item(&g, 0, other)
                .is_none(),
            "live Great Person resume must not displace {project}"
        );
    }
    // Ordinary repeatable district projects still yield to missing GP slots.
    g.cities.get_mut(&other).unwrap().queue = vec![Item::Project {
        project: crate::name!("campus_research_grants"),
    }];
    assert_eq!(
        ai.live_great_person_activation_resume_item(&g, 0, other),
        Some(building("art_museum"))
    );
}

#[cfg(any())]
fn live_gp_admiral_skips_fuel_starved_ironclad_for_fuel_free_hull() {
    let mut g = Game::new_full(2, 24, 16, 471_799, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.resource = None;
    }
    // Carve an open coast adjacent to the port city.
    for x in 9..16 {
        for y in 6..11 {
            if let Some(t) = g.map.tiles.get_mut(&(x, y)) {
                t.terrain = crate::name!("coast");
            }
        }
    }
    let port = g.found_city_for(0, (8, 8), Some("Utrecht".into()));
    g.cities.get_mut(&port).unwrap().pop = 8;
    g.players[0].techs.extend(
        [
            "sailing",
            "shipbuilding",
            "cartography",
            "square_rigging",
            "steam_power",
            "industrialization",
        ]
        .map(Name::new),
    );
    g.players[0].civics.insert(crate::name!("mercantilism"));
    // Zero Coal stockpile and zero Coal income: ironclad is fuel-starved,
    // while frigate/privateer need zero Coal upkeep.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 0.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 40.0);
    let need = LiveGreatPersonActivationNeed {
        kind: "admiral".into(),
        required_district: Some("city_center".into()),
        ..Default::default()
    };
    let ai = BasicAi::new();
    let pick = ai.live_great_person_military_item(&g, 0, port, &need);
    assert!(
        pick.is_some(),
        "must still find a fuel-free naval hull for the Great Admiral"
    );
    assert_ne!(
        pick,
        Some(Item::Unit {
            unit: crate::name!("ironclad")
        }),
        "must not pick a Coal-starved Ironclad when Coal income/stockpile is 0"
    );
}
