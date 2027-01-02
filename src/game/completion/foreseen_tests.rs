//! The board a seat plans its next turn on, with what its cities finish until then.
use super::*;

fn city_with(district: &str, queue: Vec<Item>) -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 95_018, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let id = game.found_city_for(0, game.units[&settler].pos, None);
    install_test_district(&mut game, id, district);
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    let city = game.cities.get_mut(&id).unwrap();
    city.queue = queue;
    city.production = 40.0;
    (game, id)
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// A menu as the host reads it with the build still under way.
fn offer(game: &mut Game, city: u32, items: &[Item]) {
    let menu = (items.iter())
        .map(|item| (Game::production_block_key(item), HostMenuEntry::default()))
        .collect();
    let menus = BTreeMap::from([(city, menu)]);
    game.replace_host_menus(menus, BTreeMap::new(), BTreeMap::new());
}

#[test]
fn a_library_that_is_done_offers_the_university() {
    let (mut game, id) = city_with("campus", vec![building("library")]);
    offer(&mut game, id, &[building("library"), unit("builder")]);
    assert!(!game.can_produce(0, id, &building("university")));
    assert!(game.foresee_finished_build(0, id));
    let city = &game.cities[&id];
    assert!(city.buildings.contains(&Name::new("library")));
    assert!(city.queue.is_empty(), "the city chooses again");
    assert_eq!(city.production, 0.0);
    assert!(game.can_produce(0, id, &building("university")));
    assert!(game.can_produce(0, id, &unit("builder")), "as before");
    assert!(!game.can_produce(0, id, &building("library")));
    assert!(
        !game.can_produce(0, id, &building("monument")),
        "what the host does not offer for another reason stays out"
    );
}

#[test]
fn a_unit_that_is_done_stands_there_and_is_paid_for() {
    let (mut game, id) = city_with("campus", vec![unit("swordsman"), building("monument")]);
    game.players[0]
        .strategic_resources
        .insert(Name::new("iron"), 3.0);
    let city = game.cities.get_mut(&id).unwrap();
    let key = Game::item_progress_key(&building("monument"));
    city.production_progress.insert(key, 7.0);
    let before = game.player_unit_ids(0).len();
    assert!(game.foresee_finished_build(0, id));
    assert_eq!(game.player_unit_ids(0).len(), before + 1);
    assert_eq!(
        game.players[0].strategic_resources[&Name::new("iron")],
        3.0,
        "the host took the Iron when the build began"
    );
    let city = &game.cities[&id];
    assert_eq!(city.queue, [building("monument")]);
    assert_eq!(city.production, 7.0, "the Monument keeps its own work");
}

#[test]
fn a_project_leaves_the_city_idle_and_the_world_alone() {
    let project = Item::Project {
        project: Name::new("campus_research_grants"),
    };
    let (mut game, id) = city_with("campus", vec![project]);
    let points = game.players[0].gpp.clone();
    assert!(game.foresee_finished_build(0, id));
    assert!(game.cities[&id].queue.is_empty());
    assert_eq!(game.players[0].gpp, points);
}

#[test]
fn a_stage_of_the_space_race_is_flown_once_and_opens_the_next() {
    let project = |name: &str| Item::Project {
        project: Name::new(name),
    };
    let [moon, mars] = ["launch_moon_landing", "launch_mars_colony"].map(project);
    let exoplanet = project("exoplanet_expedition");
    let (mut game, id) = city_with("spaceport", vec![mars.clone(), unit("builder")]);
    for done in ["launch_earth_satellite", "launch_moon_landing"] {
        game.players[0].science_projects.insert(done.to_string());
    }
    offer(&mut game, id, &[mars.clone(), unit("builder")]);
    assert!(!game.can_produce(0, id, &exoplanet), "Mars first");
    let points = game.players[0].gpp.clone();
    assert!(game.foresee_finished_build(0, id));
    assert_eq!(game.cities[&id].queue, [unit("builder")]);
    assert!(!game.can_produce(0, id, &mars), "flown");
    assert!(!game.can_produce(0, id, &moon));
    assert!(game.can_produce(0, id, &exoplanet), "the next stage");
    assert!(game.can_produce(0, id, &unit("builder")), "as before");
    assert_eq!(game.players[0].gpp, points, "the world is left alone");
}

#[test]
fn the_next_stage_waits_for_its_technology_and_a_spaceport() {
    let satellite = Item::Project {
        project: Name::new("launch_earth_satellite"),
    };
    let moon = Item::Project {
        project: Name::new("launch_moon_landing"),
    };
    let (mut game, id) = city_with("spaceport", vec![satellite.clone()]);
    offer(&mut game, id, std::slice::from_ref(&satellite));
    game.players[0].techs.remove(&Name::new("satellites"));
    assert!(game.foresee_finished_build(0, id));
    assert!(!game.can_produce(0, id, &satellite));
    assert!(!game.can_produce(0, id, &moon), "no technology for it yet");

    let (mut game, id) = city_with("campus", vec![satellite.clone()]);
    offer(&mut game, id, &[satellite]);
    assert!(game.foresee_finished_build(0, id));
    assert!(!game.can_produce(0, id, &moon), "nowhere to fly it from");
}

#[test]
fn a_mended_wall_is_whole_and_not_mended_again() {
    let mend = Item::Project {
        project: Name::new("repair_outer_defenses"),
    };
    let (mut game, id) = city_with("encampment", vec![mend.clone()]);
    game.turn = 20;
    let city = game.cities.get_mut(&id).unwrap();
    city.buildings.push(Name::new("walls"));
    (city.wall_hp, city.encampment_wall_hp) = (60, 40);
    offer(&mut game, id, &[mend.clone(), unit("builder")]);
    game.cities.get_mut(&id).unwrap().queue.clear();
    assert!(game.can_produce(0, id, &mend), "it is broken");
    game.cities.get_mut(&id).unwrap().queue = vec![mend.clone()];
    assert!(game.foresee_finished_build(0, id));
    assert!(game.cities[&id].queue.is_empty());
    let city = &game.cities[&id];
    let whole = game.city_max_wall_hp(city);
    assert!(whole > 60);
    assert_eq!((city.wall_hp, city.encampment_wall_hp), (whole, whole));
    assert!(!game.can_produce(0, id, &mend), "nothing left to mend");
    assert!(game.can_produce(0, id, &unit("builder")), "as before");
}

#[test]
fn nothing_under_way_is_nothing_to_foresee() {
    let (mut game, id) = city_with("campus", Vec::new());
    assert!(!game.foresee_finished_build(0, id));
    game.cities.get_mut(&id).unwrap().queue = vec![building("library")];
    assert!(!game.foresee_finished_build(1, id), "not its city");
    assert_eq!(game.cities[&id].queue, [building("library")]);
}

#[test]
fn what_the_learned_technology_kept_closed_is_open() {
    let mut game = Game::new_full(2, 24, 16, 95_019, 250, 0, false);
    let [currency, mathematics] = ["currency", "mathematics"].map(Name::new);
    let [apprenticeship, wheel] = ["apprenticeship", "wheel"].map(Name::new);
    assert_eq!(game.rules.techs[&mathematics].requires, vec![currency]);
    let both = &game.rules.techs[&apprenticeship].requires;
    assert!(both.contains(&currency) && both.len() == 2);
    game.players[0].techs.clear();
    game.players[0].research = Some("currency".to_owned());
    game.players[0].research_progress = 20.0;
    let shown = [
        (currency, true),
        (mathematics, false),
        (apprenticeship, false),
    ];
    game.host_research_eligibility = Arc::new(BTreeMap::from([(0, shown.into())]));

    assert!(!game.foresee_finished_research(0, wheel), "not under study");
    assert!(game.foresee_finished_research(0, currency));
    let seat = &game.players[0];
    assert!(seat.techs.contains(&currency));
    assert_eq!(seat.research, None, "the seat chooses again");
    assert_eq!(seat.research_progress, 0.0);
    assert_eq!(game.host_can_research(0, currency), Some(false));
    assert_eq!(game.host_can_research(0, mathematics), Some(true));
    assert_eq!(
        game.host_can_research(0, apprenticeship),
        Some(false),
        "still waits"
    );
    assert_eq!(
        game.host_can_research(0, wheel),
        None,
        "what the host did not list stays unknown"
    );
}

#[test]
fn a_finished_civic_opens_its_cards_and_the_deck() {
    let mut game = Game::new_full(2, 24, 16, 95_019, 250, 0, false);
    let [labor, laws, craft] = ["state_workforce", "code_of_laws", "craftsmanship"].map(Name::new);
    let cards = |game: &Game, civic: &Name| -> Vec<Name> {
        (game.rules.civics[civic].unlocks.iter())
            .filter(|unlock| unlock.kind == "policy")
            .map(|unlock| Name::new(&unlock.id))
            .collect()
    };
    let new = cards(&game, &craft);
    assert!(!new.is_empty(), "Craftsmanship brings a card");
    assert!(game.rules.civics[&labor].requires.contains(&craft));
    let turn = game.turn;
    game.players[0].civics = [laws].into();
    game.players[0].civic = Some("craftsmanship".to_owned());
    game.players[0].civic_progress = 20.0;
    game.host_civic_eligibility = Arc::new(BTreeMap::from([(
        0,
        [(craft, true), (labor, false)].into(),
    )]));
    let known: BTreeSet<Name> = cards(&game, &laws).into_iter().collect();
    game.host_policy_choices.insert(0, known.clone());
    let shut = HostPolicyWindow { turn, open: false };
    game.host_policy_windows.insert(0, shut);

    assert!(!game.foresee_finished_civic(0, labor), "not under way");
    assert!(game.host_policy_change_blocked(0));
    assert!(game.foresee_finished_civic(0, craft));
    let seat = &game.players[0];
    assert!(seat.civics.contains(&craft));
    assert_eq!((seat.civic.as_ref(), seat.civic_progress), (None, 0.0));
    assert_eq!(game.host_can_progress_civic(0, craft), Some(false));
    assert_eq!(game.host_can_progress_civic(0, labor), Some(true));
    assert_eq!(game.host_policy_change_window(0), Some(true));
    let menu = &game.host_policy_choices[&0];
    assert!(new.iter().all(|card| menu.contains(card)));
    assert!(known.iter().all(|card| menu.contains(card)));
}
