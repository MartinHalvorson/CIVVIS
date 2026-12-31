//! What each kind of gift pays when its Great Person retires.
use super::*;
use crate::game::great_commanders::field::tests::{commander, retire_wherever_they_can};

/// A city with the districts, and `id` on offer and paid for.
fn offer(id: &str, districts: &[&str]) -> (Game, u32) {
    offer_in(
        Game::new_full(1, 24, 16, 95_018, 250, 0, false),
        id,
        districts,
    )
}

/// The same for seat 0 of `game`, whose first city this founds.
pub(in crate::game) fn offer_in(mut game: Game, id: &str, districts: &[&str]) -> (Game, u32) {
    game.players[0].civ = "Rome".into();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    for district in districts {
        install_test_district(&mut game, city, district);
    }
    let kind = game.rules.great_people[id].kind.clone();
    if kind == "admiral" {
        // They come to a city on the coast.
        let beside = game.nbrs(game.cities[&city].pos);
        let bare = |at: &Pos| game.map.tiles[at].district.is_none();
        let harbor = game.cities[&city]
            .districts
            .get(crate::name!("harbor"))
            .copied();
        let shore = harbor.or_else(|| beside.into_iter().find(bare)).unwrap();
        let tile = game.map.tiles.get_mut(&shore).unwrap();
        tile.terrain = crate::name!("coast");
        (tile.feature, tile.hills, tile.resource) = (None, false, None);
    }
    let earlier: Vec<String> = game
        .rules
        .great_people
        .iter()
        .filter(|(other, spec)| spec.kind == kind && other.as_str() != id)
        .map(|(other, _)| other.to_string())
        .collect();
    game.retired_great_people.extend(earlier);
    assert_eq!(game.current_great_person(&kind).unwrap().0, id);
    let cost = game.gp_cost(0, &kind);
    game.players[0].gpp.insert(kind, cost);
    (game, city)
}

pub(in crate::game::great_people) fn retire(game: &mut Game, id: &str) {
    let kind = game.rules.great_people[id].kind.clone();
    game.claim_great_person(0, &kind, None)
        .unwrap_or_else(|why| panic!("{id}: {why}"));
    retire_wherever_they_can(game, 0, id);
}

fn blocker(id: &str, districts: &[&str]) -> Option<String> {
    let (game, _) = offer(id, districts);
    game.great_person_blocker(0, &game.rules.great_people[id].kind)
}

fn holds(game: &Game, city: u32, family: &str) -> bool {
    game.city_has_building_family(&game.cities[&city], Name::new(family))
}

#[test]
fn one_time_yields_follow_the_speed_of_the_game() {
    for (speed, share) in [(GameSpeed::Standard, 1.0), (GameSpeed::Online, 0.5)] {
        for (id, districts, gold, faith, science, culture) in [
            ("adam_smith", &["commercial_hub"][..], 500.0, 0.0, 0.0, 0.0),
            ("jakob_fugger", &["commercial_hub"], 200.0, 0.0, 0.0, 0.0),
            ("colaeus", &[], 0.0, 100.0, 0.0, 0.0),
            ("hildegard_of_bingen", &["holy_site"], 0.0, 100.0, 0.0, 0.0),
            ("margaret_mead", &["campus"], 0.0, 0.0, 1000.0, 1000.0),
        ] {
            let (mut game, _) = offer(id, districts);
            game.game_speed = speed;
            let cost = game.gp_cost(0, &game.rules.great_people[id].kind);
            let kind = game.rules.great_people[id].kind.clone();
            game.players[0].gpp.insert(kind, cost);
            let had = game.players[0].clone();
            retire(&mut game, id);
            let has = &game.players[0];
            assert_eq!(has.gold - had.gold, gold * share, "{id} Gold");
            assert_eq!(has.faith - had.faith, faith * share, "{id} Faith");
            assert_eq!(has.research_overflow, science * share, "{id} Science");
            assert_eq!(has.civic_overflow, culture * share, "{id} Culture");
        }
    }
}

#[test]
fn a_free_unit_is_the_owners_own_and_has_its_first_promotion() {
    for (id, kind, promoted) in [
        ("gustavus_adolphus", "bombard", true),
        ("rani_lakshmibai", "cavalry", true),
        ("samori_ture", "spec_ops", true),
        ("douglas_macarthur", "tank", true),
        ("ahmad_shah_massoud", "modern_at", true),
    ] {
        let (mut game, _) = offer(id, &[]);
        let before = game.player_unit_ids(0);
        retire(&mut game, id);
        let gained: Vec<u32> = game
            .player_unit_ids(0)
            .into_iter()
            .filter(|unit| !before.contains(unit))
            .collect();
        assert_eq!(gained.len(), 1, "{id}");
        assert_eq!(game.units[&gained[0]].kind, kind, "{id}");
        assert_eq!(game.promotion_pending(gained[0]), promoted, "{id}");
    }
    // Poland's Winged Hussar is not a Cavalry replacement; Russia's Cossack is.
    let (mut game, _) = offer("rani_lakshmibai", &[]);
    game.players[0].civ = "Russia".into();
    retire(&mut game, "rani_lakshmibai");
    assert!(game.units.values().any(|unit| unit.kind == "cossack"));
}

#[test]
fn dandara_brings_a_warrior_monk_for_each_of_two_charges() {
    let (mut game, _) = offer("dandara", &[]);
    retire(&mut game, "dandara");
    let monks = game
        .units
        .values()
        .filter(|unit| unit.kind == "warrior_monk");
    assert_eq!(monks.count(), 2);
}

#[test]
fn an_admirals_ship_appears_beside_a_coastal_city() {
    let (mut inland, city) = offer("yi_sun_sin", &[]);
    for pos in inland.nbrs(inland.cities[&city].pos) {
        let tile = inland.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let why = inland.great_person_blocker(0, "admiral").unwrap();
    assert!(why.contains("coastal"), "{why}");
    for (id, kind) in [
        ("yi_sun_sin", "ironclad"),
        ("franz_von_hipper", "battleship"),
        ("chester_nimitz", "submarine"),
        ("hanno_the_navigator", "galley"),
    ] {
        let (mut game, city) = offer(id, &[]);
        let shore = game.cities[&city].pos;
        for pos in game.nbrs(shore) {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            if tile.district.is_none() {
                tile.terrain = crate::name!("coast");
                tile.feature = None;
                tile.hills = false;
            }
        }
        game.players[0].techs.insert(crate::name!("sailing"));
        retire(&mut game, id);
        let ship = game.units.values().find(|unit| unit.kind == kind);
        let farther = if id == "hanno_the_navigator" {
            2.0
        } else {
            0.0
        };
        assert_eq!(ship.expect(id).bonus_moves, farther, "{id}");
    }
}

#[test]
fn an_admirals_promotion_goes_to_a_ship_and_a_generals_to_the_army() {
    let (mut game, city) = offer("clancy_fernando", &[]);
    let pos = game.cities[&city].pos;
    let warrior = game.spawn_unit("warrior", 0, pos);
    let galley = game.spawn_unit("galley", 0, pos);
    retire(&mut game, "clancy_fernando");
    assert!(game.promotion_pending(galley));
    assert!(!game.promotion_pending(warrior));
    assert_eq!(game.units[&galley].xp_bonus_pct, 200.0);
    assert_eq!(game.units[&warrior].xp_bonus_pct, 0.0);

    let (mut game, city) = offer("john_monash", &[]);
    let pos = game.cities[&city].pos;
    let galley = game.spawn_unit("galley", 0, pos);
    let tank = game.spawn_unit("tank", 0, pos);
    retire(&mut game, "john_monash");
    assert!(game.promotion_pending(tank));
    assert!(!game.promotion_pending(galley));
    assert_eq!(game.units[&tank].xp_bonus_pct, 75.0);
}

/// `GREATPERSON_REVEAL_OIL`: seven Oil plots showed in a game without Refining.
#[test]
fn james_young_shows_oil_before_refining() {
    let (mut game, city) = offer("james_young", &["campus"]);
    game.cities.get_mut(&city).unwrap().pop = 10;
    let at = (game.nbrs(game.cities[&city].pos).into_iter())
        .find(|pos| game.map.tiles[pos].district.is_none())
        .unwrap();
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.terrain = crate::name!("desert");
    (tile.feature, tile.hills) = (None, false);
    tile.resource = Some(crate::name!("oil"));
    let oil = crate::name!("oil");
    let bars_a_site = |game: &Game| {
        !game
            .district_sites(city, crate::name!("holy_site"))
            .contains(&at)
    };
    game.players[0].techs.insert(crate::name!("astrology"));
    assert!(!game.resource_visible_to(0, oil) && !bars_a_site(&game));
    let page = serde_json::to_string(&crate::obs::observation(&game, 0)).unwrap();
    assert!(!page.contains("\"resource\":\"oil\""));
    let mut told = game.clone();
    retire(&mut game, "james_young");
    told.set_used_great_people(0, &["james_young".to_string()].into());
    for game in [&game, &told] {
        assert!(game.resource_visible_to(0, oil) && bars_a_site(game));
        assert!(!game.players[0].techs.contains(&crate::name!("refining")));
        for hidden in ["coal", "aluminum", "uranium"] {
            assert!(!game.resource_visible_to(0, hidden), "{hidden}");
        }
        let page = serde_json::to_string(&crate::obs::observation(game, 0)).unwrap();
        assert!(page.contains("\"resource\":\"oil\""), "the map draws it");
    }
}

#[test]
fn james_watt_builds_a_factory_and_raises_every_one() {
    assert!(blocker("james_watt", &[])
        .unwrap()
        .contains("Industrial Zone"));
    let (mut game, city) = offer("james_watt", &["industrial_zone"]);
    retire(&mut game, "james_watt");
    assert!(holds(&game, city, "workshop") && holds(&game, city, "factory"));
    let paid = game.city_yields(city).production;
    game.players[0]
        .counters
        .remove("great_person:factory_production");
    let plain = game.city_yields(city).production;
    // 2 before the city's percentages, on the one Factory.
    let gained = paid - plain;
    assert!((1.0..=3.0).contains(&gained), "{paid} from {plain}");
}

#[test]
fn walls_from_james_of_st_george_stand_at_once() {
    let (mut game, city) = offer("james_of_st_george", &[]);
    assert_eq!(game.cities[&city].wall_hp, 0);
    retire(&mut game, "james_of_st_george");
    assert!(holds(&game, city, "walls") && holds(&game, city, "medieval_walls"));
    let full = game.city_max_wall_hp(&game.cities[&city]);
    assert!(full > 0);
    assert_eq!(game.cities[&city].wall_hp, full);
}

#[test]
fn the_medici_bank_brings_its_market() {
    let (mut game, city) = offer("giovanni_de_medici", &["commercial_hub"]);
    retire(&mut game, "giovanni_de_medici");
    assert!(holds(&game, city, "market") && holds(&game, city, "bank"));
}

#[test]
fn named_eurekas_and_free_technologies() {
    let (mut game, _) = offer("bi_sheng", &[]);
    retire(&mut game, "bi_sheng");
    assert!(game.players[0]
        .boosted_techs
        .contains(&crate::name!("printing")));

    // Every Information Era Eureka, as nine of nine arrived in a logged game.
    let (mut game, _) = offer("abdus_salam", &["campus"]);
    retire(&mut game, "abdus_salam");
    let era: Vec<Name> = game
        .rules
        .techs
        .iter()
        .filter(|(_, tech)| tech.era == 7)
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(era.len(), 9);
    assert!(era
        .iter()
        .all(|tech| game.players[0].boosted_techs.contains(tech)));

    let (mut game, _) = offer("grace_hopper", &[]);
    let known = game.players[0].techs.len();
    retire(&mut game, "grace_hopper");
    assert_eq!(game.players[0].techs.len(), known + 2);
}

#[test]
fn science_from_the_ground_counts_the_best_tile_seen() {
    for (id, terrain, feature, each) in [
        ("galileo_galilei", Some("mountain"), None, 250.0),
        ("janaki_ammal", None, Some("jungle"), 400.0),
        ("charles_darwin", None, Some("mount_everest"), 500.0),
    ] {
        let (mut game, city) = offer(id, &[]);
        let all: Vec<Pos> = game.map.tiles.values().map(|tile| tile.pos).collect();
        for pos in &all {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.feature = None;
            if tile.terrain == "mountain" {
                tile.terrain = crate::name!("grassland");
            }
        }
        let home = game.cities[&city].pos;
        let ring = game.nbrs(home);
        for pos in ring.iter().take(3) {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.terrain = Name::new(terrain.unwrap_or("grassland"));
            tile.feature = feature.map(Name::new);
        }
        game.players[0].explored.clear();
        let blind = {
            let mut blind = game.clone();
            retire(&mut blind, id);
            blind.players[0].research_overflow
        };
        assert_eq!(blind, 0.0, "{id} saw nothing");
        for pos in ring.iter().chain([&home]) {
            game.players[0].explored.insert(*pos);
        }
        retire(&mut game, id);
        assert_eq!(game.players[0].research_overflow, 3.0 * each, "{id}");
    }
}

#[test]
fn space_race_production_needs_a_project_and_loses_what_it_cannot_use() {
    for (id, amount) in [("sergei_korolev", 1500.0_f64), ("carl_sagan", 3000.0)] {
        assert!(blocker(id, &["spaceport"]).unwrap().contains("project"));
        let (mut game, city) = offer(id, &["spaceport"]);
        let project = Item::Project {
            project: crate::name!("launch_earth_satellite"),
        };
        let cost = game.item_cost_for_city(0, city, &project);
        game.cities.get_mut(&city).unwrap().queue = vec![project];
        game.cities.get_mut(&city).unwrap().production = 0.0;
        retire(&mut game, id);
        let paid = game.cities[&city].production;
        assert_eq!(paid, amount.min(cost), "{id} of {cost}");
    }
}

#[test]
fn what_a_person_leaves_the_whole_empire() {
    let left = |id: &str, districts: &[&str]| {
        let (mut game, city) = offer(id, districts);
        let before = game.clone();
        retire(&mut game, id);
        (before, game, city)
    };
    let (before, after, _) = left("trung_trac", &["encampment"]);
    let eased =
        before.war_weariness_multiplier(0, false) - after.war_weariness_multiplier(0, false);
    assert!((eased - 0.25).abs() < 1e-9);

    let (before, after, _) = left("irene_of_athens", &["commercial_hub"]);
    assert_eq!(after.governor_titles(0), before.governor_titles(0) + 1);

    let (before, after, city) = left("dwight_eisenhower", &[]);
    let rate = |game: &Game, unit: &str| {
        game.item_prod_mult(
            0,
            city,
            Some(&Item::Unit {
                unit: Name::new(unit),
            }),
        )
    };
    assert!((rate(&after, "warrior") - rate(&before, "warrior") - 0.05).abs() < 1e-9);
    assert_eq!(rate(&after, "settler"), rate(&before, "settler"));

    let (_, after, _) = left("joan_of_arc", &[]);
    assert_eq!(after.players[0].counters.get("great_work:relic"), Some(&1));

    for (id, counter, amount) in [
        ("franz_von_hipper", "coal_per_turn", 1),
        ("chester_nimitz", "oil_per_turn", 1),
        ("mary_katherine_goddard", "diplomatic_visibility", 1),
        ("sarah_breedlove", "trade_partner_tourism_pct", 25),
        ("melitta_bentz", "trade_partner_tourism_pct", 25),
    ] {
        let (_, after, _) = left(id, &["harbor", "commercial_hub"]);
        let counter = format!("great_person:{counter}");
        assert_eq!(
            after.players[0].counters.get(&counter),
            Some(&amount),
            "{id}"
        );
    }
}

/// Two more cities, `gaps` tiles from the first: (near, far).
fn more_cities(game: &mut Game, city: u32, gaps: [i32; 2]) -> [u32; 2] {
    let from = game.cities[&city].pos;
    gaps.map(|gap| {
        let at = *game
            .map
            .tiles
            .keys()
            .find(|at| {
                game.wdist(from, **at) == gap
                    && game.city_at(**at).is_none()
                    && game.rules.is_passable(&game.map.tiles[*at])
                    && !game.rules.is_water(&game.map.tiles[*at])
            })
            .expect("land at that distance");
        game.found_city_for(0, at, None)
    })
}

/// civvis-t12-20261222T123730Z-cont1, turns 146 and 147: Tesla retired in
/// Addis Ababa. Factories went from 6 to 8, cities in reach without a Coal
/// Power Plant were paid 2 by his, his own city's plant went from 2 to 4 and
/// Axum's stayed at 3.
#[test]
fn tesla_adds_to_every_regional_building_of_his_district_and_its_reach() {
    let (mut game, city) = offer("nikola_tesla", &["industrial_zone"]);
    for building in ["workshop", "factory", "coal_power_plant"] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
    }
    let origin = game
        .city_district_family_position(&game.cities[&city], crate::name!("industrial_zone"))
        .unwrap();
    let [near, far] = more_cities(&mut game, city, [5, 10]);
    let reach = |game: &Game, id: u32| game.wdist(origin, game.cities[&id].pos);
    assert!(
        reach(&game, near) <= 6 && (7..=9).contains(&reach(&game, far)) || reach(&game, far) > 9
    );
    let regional = |game: &Game, id: u32| {
        game.regional_building_effects_uncached(&game.cities[&id])
            .0
            .production
    };
    let had = [city, near].map(|id| regional(&game, id));
    retire(&mut game, "nikola_tesla");
    let has = [city, near].map(|id| regional(&game, id));
    // 2 from the Factory and 2 from the plant.
    assert_eq!([has[0] - had[0], has[1] - had[1]], [4.0, 4.0]);
    let slots = game.regional_slots(0);
    assert!(slots.iter().all(|slot| slot.range == 9), "{slots:?}");

    // A city with a plant of its own takes the better of the two.
    let plant = crate::name!("coal_power_plant");
    install_test_district(&mut game, near, "industrial_zone");
    game.cities.get_mut(&near).unwrap().buildings.push(plant);
    let own = game.own_power_plant_production(&game.cities[&near]);
    let better = |game: &Game| has[1] - regional(game, near);
    assert_eq!(better(&game), own.min(2.0));
    assert_eq!(regional(&game, city), has[0]);
    // Both, in a city with Vertical Integration: 54 of 54 live readings.
    game.turn = 10;
    game.players[0].governor_roster.insert(
        "magnus".to_string(),
        GovernorState {
            city: Some(near),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["vertical_integration".to_string()].into(),
        },
    );
    game.sync_governor_cities(0);
    assert_eq!(better(&game), 0.0);
}

#[test]
fn paxton_adds_an_amenity_to_the_zoo_and_the_stadium() {
    let (mut game, city) = offer("joseph_paxton", &["entertainment_complex"]);
    for building in ["arena", "zoo", "stadium"] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
    }
    let [near, _] = more_cities(&mut game, city, [5, 10]);
    let had = [city, near].map(|id| game.city_local_amenities(&game.cities[&id]));
    retire(&mut game, "joseph_paxton");
    let has = [city, near].map(|id| game.city_local_amenities(&game.cities[&id]));
    assert_eq!([has[0] - had[0], has[1] - had[1]], [2, 2]);
    // What a new city would be paid reads the same slots.
    assert_eq!(
        game.regional_amenity_for_a_city_at(0, game.cities[&near].pos),
        game.regional_building_effects_uncached(&game.cities[&near])
            .1
    );
}

#[test]
fn housing_amenities_appeal_and_a_district_slot_stay_with_the_city() {
    let (mut game, city) = offer("jane_drew", &[]);
    let read = |game: &Game| {
        let at = &game.cities[&city];
        (game.city_housing(at), game.city_amenities(at))
    };
    let had = read(&game);
    retire(&mut game, "jane_drew");
    assert_eq!(read(&game), (had.0 + 4.0, had.1 + 3));
    assert_eq!(
        game.city_housing_sources(&game.cities[&city]).great_people,
        4.0
    );

    // Two charges, and one city to use both in.
    let (mut game, city) = offer("john_a_roebling", &[]);
    retire(&mut game, "john_a_roebling");
    let keeps = game.cities[&city].keepsakes;
    assert_eq!((keeps.housing, keeps.amenities), (4, 2));

    for (id, appeal) in [("alvar_aalto", 1), ("charles_correa", 2)] {
        let (mut game, city) = offer(id, &[]);
        let tiles = game.cities[&city].owned_tiles.clone();
        let read = |game: &Game| {
            tiles
                .iter()
                .map(|at| game.tile_appeal(*at))
                .collect::<Vec<_>>()
        };
        let had = read(&game);
        retire(&mut game, id);
        let more = read(&game)
            .iter()
            .zip(&had)
            .map(|(has, had)| has - had)
            .collect::<Vec<_>>();
        assert!(
            !more.is_empty() && more.iter().all(|gain| *gain == appeal),
            "{id}: {more:?}"
        );
    }

    for id in ["bi_sheng", "ada_lovelace"] {
        let (mut game, city) = offer(id, &[]);
        assert_eq!(
            game.city_specialty_district_capacity(&game.cities[&city]),
            1
        );
        retire(&mut game, id);
        assert_eq!(
            game.city_specialty_district_capacity(&game.cities[&city]),
            2,
            "{id}"
        );
    }
}

#[test]
fn a_general_who_steadies_a_city_goes_to_the_least_loyal() {
    for (id, districts, amount) in [
        ("aethelflaed", &[][..], 2.0),
        ("simon_bolivar", &[], 4.0),
        ("sudirman", &[], 6.0),
        ("togo_heihachiro", &["harbor"], 6.0),
    ] {
        let (mut game, city) = offer(id, districts);
        let [near, _] = more_cities(&mut game, city, [5, 10]);
        let target = if districts.is_empty() { near } else { city };
        game.cities.get_mut(&near).unwrap().loyalty = 40.0;
        let had = game.city_loyalty_per_turn(&game.cities[&target]);
        retire(&mut game, id);
        let gained = game.city_loyalty_per_turn(&game.cities[&target]) - had;
        assert!((gained - amount).abs() < 1e-9, "{id}: {gained}");
    }
    // Without a Harbor he comes all the same, and has nowhere to do it.
    let (mut game, _) = offer("togo_heihachiro", &[]);
    retire(&mut game, "togo_heihachiro");
    assert!(commander(&game, "togo_heihachiro").is_some());
}

#[test]
fn an_empty_keepsake_is_not_written_and_a_full_one_survives_a_save() {
    let (mut game, city) = offer("jane_drew", &[]);
    let text = |game: &Game| serde_json::to_string(&game.cities[&city]).unwrap();
    assert!(!text(&game).contains("keepsakes"));
    retire(&mut game, "jane_drew");
    let back: City = serde_json::from_str(&text(&game)).unwrap();
    assert_eq!(back.keepsakes, game.cities[&city].keepsakes);
    assert_ne!(back.keepsakes.stamp(), 0);
}

/// The quick look before [`CityKeepsakes::luxuries`] never hides one.
#[test]
fn every_luxury_a_city_keeps_is_looked_for() {
    assert!(!CityKeepsakes::default().may_keep_luxuries());
    for luxury in ["jeans", "perfume", "cosmetics", "toys"] {
        let json = format!(r#"{{"{luxury}": 1}}"#);
        let kept: CityKeepsakes = serde_json::from_str(&json).unwrap();
        assert_eq!(
            kept.luxuries().collect::<Vec<_>>(),
            [(Name::new(luxury), 1)]
        );
        assert!(kept.may_keep_luxuries());
    }
    let mut kept = CityKeepsakes::default();
    kept.send_home(crate::name!("silk"));
    assert_eq!(kept.luxuries().count(), 1);
    assert!(kept.may_keep_luxuries());
}

/// Each of the five tallies is read by its own mark in the counters.
#[test]
fn every_building_bonus_of_great_people_is_read() {
    let mut game = Game::new_full(2, 40, 24, 774_263, 250, 0, false);
    let read = |game: &Game| {
        let given = game.great_person_building_yields(0);
        [
            given.library_science,
            given.university_science,
            given.research_lab_science,
            given.workshop_culture,
            given.factory_production,
        ]
    };
    assert_eq!(read(&game), [0; 5]);
    let mut expected = [0; 5];
    for (at, name) in [
        "library_science",
        "university_science",
        "research_lab_science",
        "workshop_culture",
        "factory_production",
    ]
    .into_iter()
    .enumerate()
    {
        let given = at as i16 + 1;
        (game.players[0].counters).insert(format!("great_person:{name}"), i64::from(given));
        expected[at] = given;
        assert_eq!(read(&game), expected);
    }
}

#[test]
fn a_merchants_luxury_stays_in_the_city_they_retired_in() {
    for (id, luxury, copies, reach) in [
        ("john_spilsbury", "toys", 1, 4),
        ("levi_strauss", "jeans", 2, 4),
        ("helena_rubinstein", "cosmetics", 2, 4),
        ("estee_lauder", "perfume", 2, 6),
    ] {
        assert!(blocker(id, &[]).is_some(), "{id} needs a Commercial Hub");
        let (mut game, city) = offer(id, &["commercial_hub"]);
        let gold = game.players[0].gold;
        let names = game.empire_luxury_names(0);
        assert!(!names.contains(&Name::new(luxury)));
        retire(&mut game, id);
        assert_eq!(game.players[0].gold, gold, "{id} pays no Gold");
        assert_eq!(game.resource_access_count(0, luxury), copies, "{id}");
        assert_eq!(game.empire_luxuries(0), names.len() + 1, "{id}");
        assert_eq!(
            game.cities[&city].keepsakes.luxuries().collect::<Vec<_>>(),
            vec![(Name::new(luxury), copies)]
        );
        // Two copies of one luxury serve no more cities than one does.
        let supplied: i64 = supply_of_seven_cities(&game).into_iter().sum();
        assert_eq!(supplied, reach, "{id}");
    }
}

/// Amenities one player's luxuries bring when they hold seven cities and only
/// what a Merchant left in the first of them.
fn supply_of_seven_cities(game: &Game) -> Vec<i64> {
    let mut game = game.clone();
    let positions: Vec<Pos> = game.map.tiles.values().map(|tile| tile.pos).collect();
    for pos in &positions {
        game.map.tiles.get_mut(pos).unwrap().resource = None;
    }
    for site in positions {
        let tile = &game.map.tiles[&site];
        let open = game.rules.is_passable(tile) && !game.rules.is_water(tile);
        let mut held = game.cities.values();
        if open && held.all(|city| game.wdist(city.pos, site) >= 4) {
            game.found_city_for(0, site, None);
        }
        if game.player_city_ids(0).len() == 7 {
            break;
        }
    }
    let cities = game.player_city_ids(0);
    assert_eq!(cities.len(), 7);
    cities
        .iter()
        .map(|city| game.city_luxury_amenities(&game.cities[city]))
        .collect()
}

/// civvis-20261223T082112Z: on every one of the 78 turns after she retired,
/// the Lavra's line in Science equalled its line in Faith, 4 with Scripture
/// and 2 without it.
#[test]
fn hildegard_pays_her_holy_sites_faith_adjacency_in_science_too() {
    let (mut game, city) = offer("hildegard_of_bingen", &["holy_site"]);
    let site = game
        .city_district_family_position(&game.cities[&city], crate::name!("holy_site"))
        .unwrap();
    let around = game.nbrs(site);
    for at in around {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        if tile.district.is_none() {
            tile.terrain = crate::name!("mountain");
            tile.feature = None;
        }
    }
    let adjacency = |game: &Game| game.holy_site_faith_adjacency(&game.cities[&city]);
    assert!(adjacency(&game) >= 2.0);
    let before = game.city_yields(city).science;
    retire(&mut game, "hildegard_of_bingen");
    assert_eq!(game.cities[&city].keepsakes.holy_site_science, 1);
    let paid = |game: &Game| {
        let mut without = game.clone();
        without.cities.get_mut(&city).unwrap().keepsakes = Default::default();
        game.city_yields(city).science - without.city_yields(city).science
    };
    assert!((paid(&game) - adjacency(&game)).abs() < 1e-9, "{before}");
    let plain = adjacency(&game);
    game.players[0].policies.insert(crate::name!("scripture"));
    assert_eq!(adjacency(&game), 2.0 * plain);
    assert!((paid(&game) - 2.0 * plain).abs() < 1e-9);
}

/// Khmer in civvis-20261223T060358Z, after James Watt: a city whose own
/// Factory had no Power was paid 6, max(3 + 2, 6), beside a powered one and 5
/// away from it, and a powered one was paid 8.
#[test]
fn a_city_takes_the_better_of_its_own_factory_with_watt_and_the_best_in_reach() {
    let (mut game, city) = offer("james_watt", &["industrial_zone"]);
    retire(&mut game, "james_watt");
    let [near, _] = more_cities(&mut game, city, [5, 10]);
    let regional = |game: &Game, id: u32| {
        game.regional_building_effects_uncached(&game.cities[&id])
            .0
            .production
    };
    let base = game.rules.buildings["factory"].yields.production;
    assert_eq!(regional(&game, city), base + 2.0);
    assert_eq!(regional(&game, near), base, "his 2 stay at home");

    install_test_district(&mut game, near, "industrial_zone");
    let near_city = game.cities.get_mut(&near).unwrap();
    near_city.buildings.push(crate::name!("factory"));
    assert_eq!(regional(&game, near), base + 2.0);
    // Tesla's 2 on the first city's Factory: the better one, not both.
    let kept = &mut game.cities.get_mut(&city).unwrap().keepsakes;
    kept.industry_production = 3;
    assert_eq!(regional(&game, near), base + 3.0);
    assert_eq!(regional(&game, city), base + 5.0);
}

#[test]
fn ibn_khaldun_helps_one_city_and_every_happy_one() {
    assert!(blocker("ibn_khaldun", &[]).unwrap().contains("Campus"));
    let (mut game, city) = offer("ibn_khaldun", &["campus"]);
    let (housing, amenities) = (
        game.city_housing(&game.cities[&city]),
        game.city_amenity_surplus(&game.cities[&city]),
    );
    retire(&mut game, "ibn_khaldun");
    assert_eq!(game.city_housing(&game.cities[&city]), housing + 2.0);
    let content = game.city_amenity_surplus(&game.cities[&city]);
    assert_eq!(content, amenities + 1);
    // 2% of five yields where a city is happy, 4% where it is ecstatic.
    for (surplus, percent) in [(0, 0.0), (3, 2.0), (4, 2.0), (5, 4.0), (9, 4.0)] {
        let stored = game.cities.get_mut(&city).unwrap();
        stored.keepsakes.amenities += (surplus - content) as i16;
        let with = game.city_yields(city);
        let mut plain = game.clone();
        plain
            .cities
            .get_mut(&city)
            .unwrap()
            .keepsakes
            .happiness_yield_pct = 0;
        let without = plain.city_yields(city);
        let band = 100.0
            * game
                .rules
                .parameters
                .happiness_at(surplus)
                .yield_multiplier();
        for (paid, base) in [
            (with.production, without.production),
            (with.gold, without.gold),
            (with.science, without.science),
            (with.culture, without.culture),
        ] {
            let expected = base * (band + percent) / band;
            assert!(
                (paid - expected).abs() < 1e-6,
                "{surplus}: {paid} of {expected}"
            );
        }
        assert_eq!(with.food, without.food, "Food is not among them");
        game.cities.get_mut(&city).unwrap().keepsakes.amenities -= (surplus - content) as i16;
    }
}

#[test]
fn shah_jahan_buys_the_wonder_at_two_gold_a_point() {
    assert!(blocker("shah_jahan", &["industrial_zone"])
        .unwrap()
        .contains("onder"));
    // No Industrial Zone: he goes where the Wonder is.
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: (0, 0),
    };
    let bought = |gold: f64, done: f64| {
        let (mut game, city) = offer("shah_jahan", &[]);
        let wonder = match &wonder {
            Item::Wonder { wonder, .. } => Item::Wonder {
                wonder: *wonder,
                pos: game.cities[&city].pos,
            },
            _ => unreachable!(),
        };
        let cost = game.item_cost_for_city(0, city, &wonder);
        let stored = game.cities.get_mut(&city).unwrap();
        stored.queue = vec![wonder];
        stored.production = cost - done;
        game.players[0].gold = gold;
        retire(&mut game, "shah_jahan");
        (
            game.cities[&city].production - (cost - done),
            game.players[0].gold,
        )
    };
    assert_eq!(bought(80.0, 100.0), (40.0, 0.0));
    assert_eq!(bought(1_000.0, 30.0), (30.0, 940.0));
    assert_eq!(bought(0.0, 30.0), (0.0, 0.0));
}

#[test]
fn mimar_sinan_claims_land_with_every_industrial_zone() {
    let claimed = |used: bool, district: &str| {
        let (mut game, city) = offer("mimar_sinan", &[]);
        assert_eq!(game.great_person_blocker(0, "engineer"), None);
        if used {
            retire(&mut game, "mimar_sinan");
        }
        let home = game.cities[&city].pos;
        // At the edge of the city's land, so that a tile beside it is free.
        let site = game
            .wring(home, 1)
            .into_iter()
            .find(|at| {
                game.nbrs(*at).iter().any(|near| {
                    game.map
                        .get(*near)
                        .is_some_and(|tile| tile.owner_city.is_none())
                })
            })
            .unwrap();
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        let before = game.cities[&city].owned_tiles.len();
        game.complete_item(
            0,
            city,
            &Item::District {
                district: Name::new(district),
                pos: site,
            },
        );
        game.cities[&city].owned_tiles.len() - before
    };
    assert_eq!(claimed(false, "industrial_zone"), 0);
    assert_eq!(claimed(true, "campus"), 0);
    assert!(claimed(true, "industrial_zone") > 0);
}

#[test]
fn kenzo_tange_pays_adjacency_in_tourism() {
    let (mut game, city) = offer("kenzo_tange", &["campus", "commercial_hub"]);
    let campus = *game.cities[&city]
        .districts
        .get(crate::name!("campus"))
        .unwrap();
    for at in game.nbrs(campus) {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        if tile.district.is_none() && game.cities[&city].pos != at {
            tile.terrain = crate::name!("mountain");
            tile.feature = None;
        }
    }
    let beside = |game: &Game, district: &str| {
        let district = Name::new(district);
        let at = *game.cities[&city].districts.get(district).unwrap();
        game.district_adjacency(district, at, None)
    };
    // Each yield pays in whole numbers.
    let expected = beside(&game, "campus").science.trunc()
        + (beside(&game, "commercial_hub").gold / 2.0).trunc();
    assert!(expected >= 2.0, "{expected}");
    let before = game.tourism_per_turn(0);
    retire(&mut game, "kenzo_tange");
    let gained = game.tourism_per_turn(0) - before;
    assert!((gained - expected).abs() < 1e-6, "{gained} of {expected}");

    // His second charge in the same city: Aduatuca drew 14 more, and 14 again.
    let gifts = game.rules.great_people["kenzo_tange"].gifts.clone();
    game.leave_keepsakes(city, gifts.as_deref().unwrap());
    game.board_written();
    let twice = 2.0 * beside(&game, "campus").science.trunc()
        + beside(&game, "commercial_hub").gold.trunc();
    let gained = |game: &Game| game.tourism_per_turn(0) - before;
    assert!((gained(&game) - twice).abs() < 1e-6, "{twice}");

    // `RunOnce`: the Holy Site Ancyra finished a turn after him paid 5 Faith and
    // no Tourism. Here the Campus is the one that came later.
    let known = game.cities[&city].tourist_districts.clone();
    let late = |game: &mut Game, known: Vec<(Pos, i16)>| {
        game.cities.get_mut(&city).unwrap().tourist_districts = known;
        game.board_written();
        gained(game)
    };
    let without = known.iter().copied().filter(|(at, _)| *at != campus);
    let hub = beside(&game, "commercial_hub").gold.trunc();
    assert_eq!(late(&mut game, without.collect()), hub);
    // A save that does not say which has every district pay.
    assert_eq!(late(&mut game, Vec::new()), twice);
}

#[test]
fn what_generals_and_admirals_teach_a_whole_army() {
    // Georgy Zhukov: half again the flanking bonus, for land units.
    let flanking = |used: bool| {
        let (mut game, city) = offer("georgy_zhukov", &[]);
        if used {
            retire(&mut game, "georgy_zhukov");
        }
        game.players[0]
            .civics
            .insert(crate::name!("military_tradition"));
        let target = game.nbrs(game.cities[&city].pos)[0];
        let around = game.nbrs(target);
        let attacker = game.spawn_unit("warrior", 0, around[0]);
        game.spawn_unit("warrior", 0, around[1]);
        game.spawn_unit("warrior", 0, around[2]);
        game.flanking_bonus(attacker, target)
    };
    let plain = flanking(false);
    assert!(plain > 0.0);
    assert_eq!(flanking(true), plain * 1.5);

    // Rajendra Chola: 3 Combat Strength for ships, near and far.
    let (mut game, city) = offer("rajendra_chola", &[]);
    let pos = game.cities[&city].pos;
    let units: Vec<u32> = ["quadrireme", "galley", "warrior", "archer"]
        .map(|kind| game.spawn_unit(kind, 0, pos))
        .to_vec();
    let strengths = |game: &Game| -> Vec<(f64, f64)> {
        units
            .iter()
            .map(|unit| {
                let unit = &game.units[unit];
                (
                    game.unit_strength(unit, true),
                    game.unit_ranged_strength(unit),
                )
            })
            .collect()
    };
    let before = strengths(&game);
    retire(&mut game, "rajendra_chola");
    let gained: Vec<(f64, f64)> = strengths(&game)
        .iter()
        .zip(&before)
        .map(|(after, before)| (after.0 - before.0, after.1 - before.1))
        .collect();
    assert_eq!(gained, [(3.0, 3.0), (3.0, 0.0), (0.0, 0.0), (0.0, 0.0)]);

    // Leif Erikson: Ocean and one more tile of sight for ships alone.
    let (mut game, city) = offer("leif_erikson", &[]);
    let pos = game.cities[&city].pos;
    let galley = game.spawn_unit("galley", 0, pos);
    let warrior = game.spawn_unit("warrior", 0, pos);
    let state = |game: &Game| {
        (
            game.traversal_class_for(&game.units[&galley], true).ocean,
            game.traversal_class_for(&game.units[&warrior], false).ocean,
            game.unit_sight(galley),
            game.unit_sight(warrior),
        )
    };
    let before = state(&game);
    assert!(!before.0 && !before.1);
    retire(&mut game, "leif_erikson");
    assert_eq!(state(&game), (true, false, before.2 + 1, before.3));
}

/// `RunOnce`: Phanom Rung, founded five turns after Khmer used Ibn Khaldun, had
/// 10% while it was happy and 20% in ecstasy, where Indrapura had 12%.
#[test]
fn a_city_founded_later_has_no_part_in_what_every_city_got() {
    for (id, district) in [
        ("ibn_khaldun", "campus"),
        ("dwight_eisenhower", "encampment"),
    ] {
        let (mut game, first) = offer(id, &[district]);
        let found = |game: &mut Game, steps: i32| {
            let at = game
                .map
                .tiles
                .values()
                .filter(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                .map(|tile| tile.pos)
                .find(|&at| {
                    game.cities
                        .values()
                        .all(|city| game.wdist(at, city.pos) >= steps)
                })
                .expect("room for another city");
            game.found_city_for(0, at, None)
        };
        let second = found(&mut game, 4);
        retire(&mut game, id);
        let third = found(&mut game, 4);
        let kept = |city: u32| {
            let kept = &game.cities[&city].keepsakes;
            kept.happiness_yield_pct + kept.military_unit_production_pct
        };
        let gift = if id == "ibn_khaldun" { 2 } else { 5 };
        assert_eq!([first, second, third].map(kept), [gift, gift, 0], "{id}");
    }
}

#[test]
fn a_live_board_is_told_what_the_new_people_left() {
    let (mut game, city) = offer("homer", &[]);
    let at = game.cities[&city].pos;
    let used = [
        "ibn_khaldun",
        "leif_erikson",
        "rajendra_chola",
        "mimar_sinan",
    ]
    .map(String::from)
    .into();
    // Told twice, as a board is on every turn.
    for _ in 0..2 {
        game.set_used_great_people(0, &used);
        game.set_city_keepsakes(
            0,
            &[
                ("ibn_khaldun".into(), at),
                ("marina_raskova".into(), at),
                ("stamford_raffles".into(), at),
                ("dwight_eisenhower".into(), at),
                ("zhang_qian".into(), at),
            ],
        );
    }
    assert_eq!(game.cities[&city].great_person_foreign_route_gold, 2.0);
    let counters = &game.players[0].counters;
    for (key, amount) in [
        ("naval_sight", 1),
        ("naval_ocean_access", 1),
        ("naval_combat_strength", 3),
        ("industrial_zone_culture_bomb", 1),
    ] {
        assert_eq!(counters.get(&format!("great_person:{key}")), Some(&amount));
    }
    let kept = game.cities[&city].keepsakes;
    assert_eq!(
        (kept.housing, kept.amenities, kept.air_slots, kept.loyalty),
        (2, 1, 1, 10)
    );
    assert_eq!(
        (kept.happiness_yield_pct, kept.military_unit_production_pct),
        (2, 5)
    );
}

/// Units of ours that stood still healed 20, 15 or 10 before al-Zahrawi retired
/// and 25, 20 or 15 after, in 18 logged games.
#[test]
fn al_zahrawi_heals_every_land_unit_five_more() {
    let (mut game, city) = offer("abu_al_qasim_al_zahrawi", &[]);
    let pos = game.cities[&city].pos;
    let units = ["warrior", "builder", "galley"].map(|kind| game.spawn_unit(kind, 0, pos));
    let rates = |game: &Game| units.map(|unit| game.unit_heal_rate_at(unit, pos));
    let before = rates(&game);
    retire(&mut game, "abu_al_qasim_al_zahrawi");
    let after = rates(&game);
    assert_eq!([0, 1, 2].map(|i| after[i] - before[i]), [5, 5, 0]);
}

/// `ActionRequiresCompletedDistrictType`.
#[test]
fn each_person_retires_where_their_row_says() {
    for (id, district) in [
        ("piero_de_bardi", "commercial_hub"),
        ("ibn_fadlan", "commercial_hub"),
        ("raja_todar_mal", "commercial_hub"),
        ("jakob_fugger", "commercial_hub"),
        ("adam_smith", "commercial_hub"),
        ("john_jacob_astor", "commercial_hub"),
        ("john_rockefeller", "commercial_hub"),
        ("melitta_bentz", "commercial_hub"),
    ] {
        let why = blocker(id, &["campus"]).expect(id).to_lowercase();
        assert!(why.contains(&district.replace('_', " ")), "{id}: {why}");
        assert_eq!(blocker(id, &[district]), None, "{id}");
    }
}

/// The count of the luxury rose by one the turn after in 16 logged games of 18.
#[test]
fn colaeus_and_magellan_send_home_the_luxury_they_retire_on() {
    let (mut game, city) = offer("colaeus", &[]);
    let home = game.cities[&city].pos;
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    let mut land: Vec<Pos> = (game.players[0].explored.iter().copied())
        .filter(|pos| game.wdist(home, *pos) > 1)
        .collect();
    land.sort_by_key(|pos| (game.wdist(home, *pos), *pos));
    let (near, far) = (land[0], land[land.len() - 1]);
    game.map.tiles.get_mut(&near).unwrap().resource = Some(crate::name!("silk"));
    game.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("wine"));
    let held = |game: &Game| ["silk", "wine"].map(|name| game.resource_access_count(0, name));
    assert_eq!(held(&game), [0, 0]);
    retire(&mut game, "colaeus");
    assert_eq!(held(&game), [1, 0], "the nearest they lack");
    assert!(game.amenity_kinds(0).contains(&crate::name!("silk")));
    let luxury = game.luxury_to_send_home(0).unwrap();
    assert_eq!(luxury.as_str(), "wine", "and then the other");
    game.keep_luxury_at_the_capital(0, luxury);
    assert_eq!(held(&game), [1, 1]);

    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(held(&saved), [1, 1]);
    for _ in 0..2 {
        game.set_city_keepsakes(0, &[("ferdinand_magellan".into(), far)]);
    }
    assert_eq!(held(&game), [0, 1], "a live board is told where");
}

/// 66 of 70 domestic routes in 28 logged games gained half a Gold for every
/// district finished at the destination; no route abroad gained any.
#[test]
fn raja_todar_mal_pays_half_a_gold_a_specialty_district() {
    let (mut game, city) = offer("raja_todar_mal", &["commercial_hub", "campus", "aqueduct"]);
    let gold = |game: &Game| {
        let to = &game.cities[&city];
        [true, false].map(|home| game.trade_route_yields_for_city(0, to, home).gold)
    };
    let before = gold(&game);
    retire(&mut game, "raja_todar_mal");
    let after = gold(&game);
    assert_eq!([after[0] - before[0], after[1] - before[1]], [1.0, 0.0]);
}

/// Eight Artifacts paid 60 more Tourism the turn after Leakey retired, with
/// Heritage Tourism in a slot and 25% on everything: 6 each, so the two add.
#[test]
fn mary_leakey_trebles_artifacts_beside_heritage_tourism() {
    let (mut game, _) = offer("mary_leakey", &["theater_square"]);
    let each = |game: &Game| game.great_work_tourism(0, "artifact");
    assert_eq!(each(&game), 3.0);
    let lasting = std::collections::BTreeSet::from(["mary_leakey".to_string()]);
    game.set_used_great_people(0, &lasting);
    assert_eq!(each(&game), 9.0);
    game.players[0]
        .policies
        .insert(crate::name!("heritage_tourism"));
    assert_eq!(each(&game), 12.0);
}

/// `GREATPERSON_BANK_GREAT_WORK_SLOTS`: two that take a work of any kind.
#[test]
fn medicis_bank_holds_two_great_works() {
    let (mut game, city) = offer("giovanni_de_medici", &["commercial_hub"]);
    let any = |game: &Game| {
        (game.great_work_slots(0).iter())
            .filter(|(at, kind)| *at == city && kind == "any")
            .count()
    };
    let before = any(&game);
    retire(&mut game, "giovanni_de_medici");
    assert_eq!(any(&game), before + 2);
    let bank = crate::name!("bank");
    let there = game.cities.get_mut(&city).unwrap();
    there.pillaged_buildings.insert(bank);
    assert_eq!(any(&game), before + 2, "and keeps them through pillage");
}
