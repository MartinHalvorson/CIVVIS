//! `free-technologies-count-as-science`: unit tests.
use super::*;

/// One coastal city with a Harbor, `named` the Admiral on the host's screen (or
/// the roster's own on offer when `None`), and `faith` in the bank.
fn board(named: Option<&str>, faith: f64) -> Game {
    let mut options = crate::game::GameOptions::new(2, 24, 16, 7_114, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(options);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    let port = crate::game::install_test_district(&mut g, city, "harbor");
    let tile = g.map.tiles.get_mut(&port).unwrap();
    tile.terrain = crate::name!("coast");
    (tile.feature, tile.hills, tile.resource) = (None, false, None);
    g.players[0].gold = 0.0;
    g.players[0].faith = faith;
    if let Some(named) = named {
        g.players[0].live_great_person_offers = Some(["admiral".to_string()].into());
        g.players[0]
            .live_great_person_offer_individuals
            .insert("admiral".into(), named.into());
    }
    assert!(
        g.can_activate_current_great_person(0, "admiral"),
        "{:?}",
        g.great_person_blocker(0, "admiral")
    );
    g
}

/// Runs the ordinary buyer once; how many Admirals `target`'s seat then holds.
fn admirals(g: &mut Game, target: VictoryTarget, gene: bool) -> i64 {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_free_technologies_count_as_science();
    }
    ai.advanced_great_people(g, 0, target.strategy());
    g.players[0].gp_claimed.get("admiral").copied().unwrap_or(0)
}

/// Every technology a space race project asks for.
fn learn_the_space_race(g: &mut Game) {
    let techs: Vec<Name> = g
        .rules
        .projects
        .iter()
        .filter(|(project, _)| Game::is_space_race_project(project.as_str()))
        .filter_map(|(_, spec)| spec.tech)
        .collect();
    assert!(techs.contains(&crate::name!("offworld_mission")));
    g.players[0].techs.extend(techs);
}

#[test]
fn it_is_an_opt_in_off_by_default() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).free_technologies_count_as_science);
}

#[test]
fn a_science_seat_buys_the_admiral_who_gives_technologies() {
    let science = VictoryTarget::Science;
    assert_eq!(
        admirals(&mut board(Some("grace_hopper"), 20_000.0), science, false),
        0,
        "off, a Science seat keeps its Faith from every Admiral"
    );
    let mut g = board(Some("grace_hopper"), 20_000.0);
    assert_eq!(admirals(&mut g, science, true), 1);
    assert!(g.players[0].faith < 20_000.0);
}

#[test]
fn her_price_leaves_the_reserve_in_the_bank() {
    let price = board(Some("grace_hopper"), 0.0)
        .great_person_patronage_price(0, "admiral", "faith")
        .unwrap();
    for (faith, bought) in [(price + 99.0, 0), (price + 101.0, 1)] {
        let mut g = board(Some("grace_hopper"), faith);
        assert_eq!(
            admirals(&mut g, VictoryTarget::Science, true),
            bought,
            "{faith} Faith against a price of {price}"
        );
    }
}

#[test]
fn other_admirals_and_other_aims_are_left_as_they_were() {
    let nelson = &mut board(Some("horatio_nelson"), 20_000.0);
    assert_eq!(admirals(nelson, VictoryTarget::Science, true), 0);
    let culture = &mut board(Some("grace_hopper"), 20_000.0);
    assert_eq!(admirals(culture, VictoryTarget::Culture, true), 0);
}

#[test]
fn it_stops_with_the_last_technology_the_space_race_needs() {
    let mut g = board(Some("grace_hopper"), 20_000.0);
    learn_the_space_race(&mut g);
    assert_eq!(admirals(&mut g, VictoryTarget::Science, true), 0);
}

#[test]
fn a_board_without_a_named_offer_reads_its_own_roster() {
    let mut g = board(None, 20_000.0);
    let earlier: Vec<String> = g
        .rules
        .great_people
        .iter()
        .filter(|(id, spec)| spec.kind == "admiral" && id.as_str() != "grace_hopper")
        .map(|(id, _)| id.to_string())
        .collect();
    let mut hopper = g.clone();
    hopper.retired_great_people.extend(earlier);
    assert_eq!(
        hopper.current_great_person("admiral").unwrap().0,
        "grace_hopper"
    );
    assert_eq!(
        admirals(&mut hopper.clone(), VictoryTarget::Science, false),
        0
    );
    assert_eq!(admirals(&mut hopper, VictoryTarget::Science, true), 1);
    assert_eq!(admirals(&mut g, VictoryTarget::Science, true), 0);
}

/// The paired test of the gene is played on large tables without Barbarians. A
/// rule armed there in code would make its two sides the same game (#13549).
#[test]
fn on_a_large_table_without_barbarians_the_gene_alone_decides() {
    let mut options = crate::game::GameOptions::new(6, 74, 46, 7_119, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut g = Game::new_with(options);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    let port = crate::game::install_test_district(&mut g, city, "harbor");
    let tile = g.map.tiles.get_mut(&port).unwrap();
    tile.terrain = crate::name!("coast");
    (tile.feature, tile.hills, tile.resource) = (None, false, None);
    g.players[0].gold = 0.0;
    g.players[0].faith = 20_000.0;
    g.players[0].live_great_person_offers = Some(["admiral".to_string()].into());
    g.players[0]
        .live_great_person_offer_individuals
        .insert("admiral".into(), "grace_hopper".into());
    assert!(AdvancedAi::targeting(VictoryTarget::Science).large_no_barbarians_planning_game(&g));

    assert_eq!(admirals(&mut g.clone(), VictoryTarget::Science, false), 0);
    assert_eq!(admirals(&mut g, VictoryTarget::Science, true), 1);
}
