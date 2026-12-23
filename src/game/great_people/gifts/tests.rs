//! What each kind of gift pays when its Great Person retires.
use super::*;

/// A city with the districts, and `id` on offer and paid for.
fn offer(id: &str, districts: &[&str]) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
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

fn retire(game: &mut Game, id: &str) {
    let kind = game.rules.great_people[id].kind.clone();
    game.claim_great_person(0, &kind, None)
        .unwrap_or_else(|why| panic!("{id}: {why}"));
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
fn an_admirals_ship_appears_at_a_harbor() {
    assert!(blocker("yi_sun_sin", &[]).unwrap().contains("Harbor"));
    for (id, kind) in [
        ("yi_sun_sin", "ironclad"),
        ("franz_von_hipper", "battleship"),
        ("chester_nimitz", "submarine"),
        ("hanno_the_navigator", "galley"),
    ] {
        let (mut game, city) = offer(id, &["harbor"]);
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
        assert!(game.units.values().any(|unit| unit.kind == kind), "{id}");
    }
}

#[test]
fn an_admirals_promotion_goes_to_a_ship_and_a_generals_to_the_army() {
    let (mut game, city) = offer("clancy_fernando", &[]);
    let pos = game.cities[&city].pos;
    let warrior = game.spawn_unit("warrior", 0, pos);
    assert!(game
        .great_person_blocker(0, "admiral")
        .unwrap()
        .contains("sea unit"));
    let galley = game.spawn_unit("galley", 0, pos);
    retire(&mut game, "clancy_fernando");
    assert!(game.promotion_pending(galley));
    assert!(!game.promotion_pending(warrior));

    let (mut game, city) = offer("john_monash", &[]);
    let pos = game.cities[&city].pos;
    let galley = game.spawn_unit("galley", 0, pos);
    let tank = game.spawn_unit("tank", 0, pos);
    retire(&mut game, "john_monash");
    assert!(game.promotion_pending(tank));
    assert!(!game.promotion_pending(galley));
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
