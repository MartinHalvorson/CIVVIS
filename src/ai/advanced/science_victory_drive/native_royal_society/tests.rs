use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn quote(g: &mut Game, id: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(id)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(450.0),
                turns: Some(turns),
            },
        );
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 145,
        rush: false,
    }
}

fn fixture() -> (Game, AdvancedAi, u32, u32, [u32; 2]) {
    let mut g = Game::new_full(6, 56, 36, 41_145, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.turn = 145;
    g.current = 0;
    g.difficulty = "deity".into();
    g.victory_conditions.science = true;
    g.players[0].gold_per_turn = 43.0;
    g.players[0].government = Some("communism".into());
    g.players[0].techs.insert(crate::name!("rocketry"));
    let plaza = g.found_city_for(0, (14, 10), None);
    let pad = g.found_city_for(0, (20, 10), None);
    let plaza_tile = (15, 10);
    let pad_tile = (21, 10);
    g.map.tiles.get_mut(&plaza_tile).unwrap().owner_city = Some(plaza);
    g.map.tiles.get_mut(&pad_tile).unwrap().owner_city = Some(pad);
    let city = g.cities.get_mut(&plaza).unwrap();
    city.districts
        .insert(crate::name!("government_plaza"), plaza_tile);
    city.buildings.extend([
        crate::name!("ancestral_hall"),
        crate::name!("intelligence_agency"),
    ]);
    let launch_item = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_tile,
    };
    let city = g.cities.get_mut(&pad).unwrap();
    city.districts.insert(crate::name!("spaceport"), pad_tile);
    city.queue.push(launch_item.clone());
    g.host_observed = Arc::new(g.wdisk((20, 10), 8).into_iter().collect());
    quote(&mut g, pad, &launch_item, 7.0);
    quote(&mut g, plaza, &AdvancedAi::native_royal_society_item(), 8.0);
    let crew = [(20, 10), (22, 10)].map(|at| {
        let uid = g.spawn_test_unit("builder", 0, at);
        g.units.get_mut(&uid).unwrap().charges = 3;
        uid
    });
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Science),
        plaza,
        pad,
        crew,
    )
}

#[test]
fn royal_society_uses_the_idle_plaza_without_displacing_the_launch() {
    let (mut g, ai, plaza, pad, _) = fixture();
    let item = AdvancedAi::native_royal_society_item();
    assert!(g.can_produce(0, plaza, &item));
    assert_eq!(
        ai.native_royal_society_claim(&g, 0, &plan()),
        Some((plaza, pad, 8.0, 6))
    );
    let old_pad = g.cities[&pad].queue.clone();
    ai.claim_native_royal_society(&mut g, 0, &plan());
    assert_eq!(g.cities[&plaza].queue.first(), Some(&item));
    assert_eq!(g.cities[&pad].queue, old_pad);
    assert!(ai.keep_native_royal_society(&g, 0, plaza, &item));
    assert!(ai.native_royal_society_claim(&g, 0, &plan()).is_none());
}

#[test]
fn a_completed_pad_can_prepare_for_mars_while_nanotechnology_is_locked() {
    let (mut g, ai, plaza, pad, _) = fixture();
    // A finished Spaceport has no launch on its menu in this interval.
    Arc::make_mut(&mut g.host_buildable).remove(&pad);
    g.cities.get_mut(&pad).unwrap().queue.clear();
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(ai.native_royal_society_claim(&g, 0, &plan()).is_none());
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());

    let mut started = g.clone();
    ai.claim_native_royal_society(&mut started, 0, &plan());
    assert_eq!(
        started.cities[&plaza].queue.first(),
        Some(&AdvancedAi::native_royal_society_item())
    );
    assert!(started.cities[&pad].queue.is_empty());

    // The completed Moon Landing does not substitute for a functioning
    // pad, a buildable Society or a real crew in range.
    let pos = *g.cities[&pad]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert!(ai.native_royal_society_claim(&g, 0, &plan()).is_none());
    g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    let mut unfinished = g.clone();
    unfinished.cities.get_mut(&pad).unwrap().districts.clear();
    assert!(ai
        .native_royal_society_claim(&unfinished, 0, &plan())
        .is_none());

    // After the unlock the native menu is authoritative again.
    g.players[0].techs.insert(crate::name!("nanotechnology"));
    assert!(ai.native_royal_society_claim(&g, 0, &plan()).is_none());
    quote(
        &mut g,
        pad,
        &Item::Project {
            project: crate::name!("launch_mars_colony"),
        },
        5.0,
    );
    assert_eq!(
        ai.native_royal_society_claim(&g, 0, &plan()),
        Some((plaza, pad, 8.0, 6))
    );
}

#[test]
fn royal_society_needs_the_native_quote_safe_idle_plaza_and_enough_crew() {
    let (g, ai, plaza, pad, crew) = fixture();
    for case in 0..7 {
        let mut test = g.clone();
        let mut plan = plan();
        match case {
            0 => {
                Arc::make_mut(&mut test.host_buildable).remove(&plaza);
            }
            1 => test.units.get_mut(&crew[0]).unwrap().charges = 2,
            2 => test.cities.get_mut(&plaza).unwrap().queue.push(Item::Unit {
                unit: crate::name!("spy"),
            }),
            3 => plan.threatened_city = Some(pad),
            4 => test.max_turns = 151,
            5 => {
                let item = test.cities[&pad].queue[0].clone();
                quote(&mut test, pad, &item, 20.0);
            }
            6 => test.difficulty = "emperor".into(),
            _ => unreachable!(),
        }
        assert!(
            ai.native_royal_society_claim(&test, 0, &plan).is_none(),
            "case {case}"
        );
    }
}

#[test]
fn royal_society_native_space_work_excludes_festivals_and_campus_grants() {
    let (g, ai, _, _, _) = fixture();
    assert!(ai.native_science_reserves_project_builders(&g, 0));
    for (name, expected) in [
        ("launch_moon_landing", true),
        ("lagrange_laser_station", true),
        ("campus_research_grants", false),
        ("theater_square_festival", false),
    ] {
        let item = Item::Project {
            project: Name::new(name),
        };
        assert_eq!(AdvancedAi::royal_society_space_head(Some(&item)), expected);
    }
}
