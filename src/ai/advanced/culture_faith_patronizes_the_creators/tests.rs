//! `culture-faith-patronizes-the-creators`: unit tests.
use super::*;

const TAG: &str = "culture-faith-patronizes-the-creators:";

/// One founded city with a Theater Square and its Amphitheater (two open
/// Writing slots) and `faith` in the bank.
fn board(faith: f64) -> Game {
    let mut g = Game::new_full(
        1,
        44,
        26,
        crate::rng::fixture_seed("CULTUREPATRONAGE", 1),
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
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    g.players[0].faith = faith;
    g
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_culture_faith_patronizes_the_creators();
    }
    ai
}

/// Run the pass with a recording journal; return its thoughts' details.
fn patronize(ai: &mut AdvancedAi, g: &mut Game) -> Vec<String> {
    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    ai.attach_journal(journal.handle());
    ai.culture_faith_patronizes_the_creators(g, 0);
    journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

/// The Writer's Faith price: the board's open slots are Writing slots.
fn writer_price(g: &Game) -> f64 {
    g.great_person_patronage_price(0, "writer", "faith")
        .expect("a Writer is offered")
}

#[cfg(any())]
fn it_is_an_opt_in_off_by_default() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Culture).culture_faith_patronizes_the_creators);
}

#[cfg(any())]
fn a_culture_seat_buys_creators_with_faith_above_the_reserve() {
    let mut g = board(20_000.0);
    assert!(writer_price(&g) > 0.0);
    assert!(g.can_house_additional_great_work(0, "writing"));
    let mut ai = seat(VictoryTarget::Culture, true);
    let lines = patronize(&mut ai, &mut g);
    assert!(g.players[0].faith < 20_000.0, "{lines:?}");
    assert!(g.players[0].faith >= 100.0);
    assert!(
        !lines.is_empty() && lines.iter().all(|line| line.starts_with(TAG)),
        "{lines:?}"
    );
    assert!(lines.len() <= 3, "one creator per class a turn: {lines:?}");
}

#[cfg(any())]
fn the_reserve_and_the_band_reserve_hold() {
    let g = board(0.0);
    let price = writer_price(&g);
    // Price plus 99: the ordinary reserve of 100 is not met.
    let mut g = board(price + 99.0);
    let mut ai = seat(VictoryTarget::Culture, true);
    assert!(patronize(&mut ai, &mut g).is_empty());
    // Price plus 300 is enough before Cold War, not after.
    let mut g = board(price + 300.0);
    g.players[0].civics.insert(crate::name!("cold_war"));
    let mut ai = seat(VictoryTarget::Culture, true);
    assert!(patronize(&mut ai, &mut g).is_empty());
    let mut g = board(price + 300.0);
    let mut ai = seat(VictoryTarget::Culture, true);
    assert_eq!(patronize(&mut ai, &mut g).len(), 1);
}

#[cfg(any())]
fn a_religion_patronizes_creators_above_defense_reserve_and_legacy_stays_quiet() {
    let g0 = board(0.0);
    let price = writer_price(&g0);

    // Religious Culture seat keeps 700 Faith reserve (plus religious defense
    // reserves) before buying creators.
    let mut g = board(price + 500.0);
    g.players[0].religion = Some("buddhism".to_string());
    let mut ai = seat(VictoryTarget::Culture, false);
    assert!(
        patronize(&mut ai, &mut g).is_empty(),
        "below 700 Faith religious reserve"
    );
    assert_eq!(g.players[0].faith, price + 500.0);

    let mut g = board(price + 800.0);
    g.players[0].religion = Some("buddhism".to_string());
    let mut ai = seat(VictoryTarget::Culture, false);
    assert_eq!(
        patronize(&mut ai, &mut g).len(),
        1,
        "surplus Faith above religious reserve patronizes Great Writer"
    );
    assert!(g.players[0].faith >= 700.0);

    // Adaptive seat (no fixed victory_target) with a Culture plan also buys
    // creators with surplus Faith, while respecting the Rock Band bank.
    let mut g = board(20_000.0);
    let mut adaptive = AdvancedAi::new();
    adaptive.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    });
    assert!(
        !patronize(&mut adaptive, &mut g).is_empty(),
        "adaptive Culture plan patronizes creators"
    );

    // Another lane spends nothing.
    let mut g = board(20_000.0);
    let mut ai = seat(VictoryTarget::Science, true);
    assert!(patronize(&mut ai, &mut g).is_empty());

    // Legacy controller with the opt-in gene off spends nothing.
    let mut g = board(20_000.0);
    let mut legacy = AdvancedAi::legacy();
    legacy.victory_target = Some(VictoryTarget::Culture);
    assert!(patronize(&mut legacy, &mut g).is_empty());
    assert_eq!(g.players[0].faith, 20_000.0);
}
