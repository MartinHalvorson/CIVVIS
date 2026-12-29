use super::*;

/// Two civilizations on dry grass, the first with a city of `pop` Citizens.
fn board(pop: i32) -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 24, 86_943, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let city = g.found_city_for(0, (8, 12), None);
    g.found_city_for(1, (22, 12), None);
    g.cities.get_mut(&city).unwrap().pop = pop;
    (g, city)
}

fn led_by(g: &mut Game, leader: &str) {
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(0, leader.to_string());
}

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

/// The city's yields while it works on `name`, `left` Production of the
/// last build still unspent.
fn working_on(g: &Game, city: u32, name: &str, left: f64) -> Yields {
    let mut g = g.clone();
    let here = g.cities.get_mut(&city).unwrap();
    here.queue = vec![project(name)];
    (here.production, here.leftover_production) = (left, left);
    g.city_yields(city)
}

fn offered(g: &Game, city: u32, name: &str) -> bool {
    let g = g.clone();
    let on_menu = g.producible_items(0, city).contains(&project(name));
    assert_eq!(on_menu, g.can_produce(0, city, &project(name)));
    on_menu
}

/// Live, Rome's Commercial Hub Investment on 15.3 Production: 7.5 Gold on the
/// turn 9 or 10 were left over from the last build, 4.5 on the next.
#[cfg(any())]
fn a_project_pays_for_what_the_last_build_left_over() {
    let (mut g, city) = board(6);
    crate::game::install_test_district(&mut g, city, "campus");
    let idle = g.city_yields(city);
    let plain = working_on(&g, city, "campus_research_grants", 0.0);
    let more = working_on(&g, city, "campus_research_grants", 10.0);
    let first = plain.science - idle.science;
    assert!(first > 0.0);
    let expected = first * (idle.production + 10.0) / idle.production;
    assert!((more.science - idle.science - expected).abs() < 1e-9);
    assert_eq!(more.production, idle.production);
}

/// Each view reads the city afresh once its project has less to work with,
/// though the project at the head of the queue is still the same.
#[cfg(any())]
fn a_view_follows_what_a_project_pays_from_turn_to_turn() {
    let (mut g, city) = board(6);
    crate::game::install_test_district(&mut g, city, "campus");
    g.record_contact(0, 1);
    let mut seen = Vec::new();
    for left in [10.0, 0.0] {
        let here = g.cities.get_mut(&city).unwrap();
        here.queue = vec![project("campus_research_grants")];
        (here.production, here.leftover_production) = (left, left);
        let view = g.player_decision_view(1);
        let (science, _) = g.public_science_and_culture(0);
        let (modeled, _) = view.public_science_and_culture(0);
        assert_eq!(
            view.observed_yield_adjustments[&0].science,
            science - modeled
        );
        seen.push(science);
    }
    assert!(seen[0] > seen[1]);
}

/// Live, Porto's Commercial Hub Investment on 94 Production paid 27.906 Gold.
#[cfg(any())]
fn a_projects_share_of_the_work_is_cut_to_256ths() {
    assert_eq!(94.0 * share_of_the_work(30.0), 27.906_25);
    assert_eq!(share_of_the_work(15.0), 38.0 / 256.0);
    assert_eq!(
        (share_of_the_work(50.0), share_of_the_work(100.0)),
        (0.5, 1.0)
    );
}

/// Live, Lisbon's Campus Research Grants at 131 Production of cost, with more
/// than that to put in: 19.4 Science.
#[cfg(any())]
fn a_project_pays_for_no_more_than_it_costs() {
    let (mut g, city) = board(6);
    crate::game::install_test_district(&mut g, city, "campus");
    let cost = g.item_cost_for_city(0, city, &project("campus_research_grants"));
    let idle = g.city_yields(city);
    let gain =
        |left: f64| working_on(&g, city, "campus_research_grants", left).science - idle.science;
    assert!(gain(cost - idle.production - 1.0) < gain(cost - idle.production));
    assert_eq!(gain(cost), gain(cost * 3.0));
    assert!((gain(cost) - gain(cost - idle.production)).abs() < 1e-9);
}

/// Live, Taiyuan on 37.8 Production: 18.8 Food from Lijia (Food), on the menu
/// from the first turn without a district.
#[cfg(any())]
fn yongle_turns_production_into_food_faith_or_gold() {
    // Two Citizens, who are content: an unhappy city would lose Faith and Gold.
    let (mut g, city) = board(2);
    let all = ["lijia_faith", "lijia_food", "lijia_gold"];
    assert!(all.iter().all(|name| !offered(&g, city, name)));
    led_by(&mut g, "LEADER_QIN");
    assert!(all.iter().all(|name| !offered(&g, city, name)));
    led_by(&mut g, "LEADER_YONGLE");
    assert!(all.iter().all(|name| offered(&g, city, name)));

    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        let idle = g.city_yields(city);
        let gain = |name: &str| {
            let ys = working_on(&g, city, name, 4.0);
            (
                ys.food - idle.food,
                ys.faith - idle.faith,
                ys.gold - idle.gold,
            )
        };
        let work = idle.production + 4.0;
        // The host rounds the 70% rate down to 179/256 before applying it.
        let food_or_faith = work * if rules.uses_bbg() { 179.0 / 256.0 } else { 0.5 };
        let gold = work * if rules.uses_bbg() { 1.50 } else { 1.00 };
        let near = |a: (f64, f64, f64), b: (f64, f64, f64)| {
            (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9 && (a.2 - b.2).abs() < 1e-9
        };
        assert!(near(gain("lijia_food"), (food_or_faith, 0.0, 0.0)));
        assert!(near(gain("lijia_faith"), (0.0, food_or_faith, 0.0)));
        assert!(near(gain("lijia_gold"), (0.0, 0.0, gold)));
    }
}

#[cfg(any())]
fn catherine_celebrates_her_spare_luxuries() {
    let (mut g, city) = board(6);
    led_by(&mut g, "LEADER_CATHERINE_DE_MEDICI");
    crate::game::install_test_district(&mut g, city, "theater_square");
    assert!(!offered(&g, city, "court_festival"), "the Black Queen");
    led_by(&mut g, "LEADER_CATHERINE_DE_MEDICI_ALT");
    assert!(offered(&g, city, "court_festival"));
    let ratio = g.item_cost_for_city(0, city, &project("court_festival"))
        / g.item_cost_for_city(0, city, &project("theater_square_festival"));
    assert!((ratio - 2.6).abs() < 0.2, "{ratio}");

    // Three Wines and two Silks, all improved: two spare Wines and a spare Silk.
    let centre = g.cities[&city].pos;
    let mut free = g.nbrs(centre).to_vec();
    free.retain(|&pos| g.map.tiles[&pos].district.is_none());
    for (&pos, luxury) in free.iter().zip(["wine", "wine", "wine", "silk", "silk"]) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.resource = Some(Name::new(luxury));
        tile.improvement = Some(crate::name!("plantation"));
    }
    assert_eq!(g.spare_luxuries(0), 3);
    let mut banned = g.clone();
    banned.active_congress_effects.push(CongressEffect {
        resolution: "luxury_policy".to_string(),
        outcome: "B".to_string(),
        target: "wine".to_string(),
        expires: g.turn + 10,
    });
    assert_eq!(
        banned.spare_luxuries(0),
        1,
        "no Wine, by the World Congress"
    );

    let festival = g.rules.projects[crate::name!("court_festival")].clone();
    let before = g.players[0].clone();
    g.hold_a_court_festival(0, &festival);
    let reward = g.one_time_yield(150.0);
    assert!(reward > 0.0);
    assert_eq!(g.players[0].civic_overflow, before.civic_overflow + reward);
    assert_eq!(g.players[0].targeted_tourism.get(&1), Some(&reward));
}
