use super::*;
use std::sync::Arc;

/// A rival outpost of population `pop`, captured by seat 0 at 50 Loyalty,
/// with the host reading `rate` Loyalty a turn on it.
fn captured_outpost(pop: i32, rate: f64) -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 107_002, 120, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let rival_capital = game.player_city_ids(1)[0];
    let rival_pos = game.cities[&rival_capital].pos;
    let outpost_pos = game
        .wdisk(rival_pos, 4)
        .into_iter()
        .find(|position| {
            game.wdist(*position, rival_pos) == 4
                && game.city_at(*position).is_none()
                && game.map.tiles[position].owner_city.is_none()
                && game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
        })
        .expect("test map has a rival outpost site");
    let outpost = game.found_city_for(1, outpost_pos, Some("Sidon".to_string()));
    {
        let captured = game.cities.get_mut(&outpost).unwrap();
        captured.owner = 0;
        captured.pop = pop;
        captured.loyalty = 50.0;
        captured.captured_from = Some(1);
        captured.occupied_from = Some(1);
    }
    Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(outpost, rate);
    game.current = 0;
    (game, outpost)
}

/// Whether seat 0 keeps the outpost after its keep-or-raze choice.
fn kept(gene: bool, pop: i32, rate: f64, strategy: GrandStrategy) -> bool {
    let (mut game, outpost) = captured_outpost(pop, rate);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_doomed_capture_reads_the_host();
    }
    ai.resolve_city_dispositions(&mut game, 0, strategy);
    game.cities
        .get(&outpost)
        .is_some_and(|city| city.owner == 0)
}

#[cfg(any())]
fn the_gene_ships_off() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).doomed_capture_reads_the_host);
    assert!(!AdvancedAi::targeting(VictoryTarget::Domination).doomed_capture_reads_the_host);
}

#[cfg(any())]
fn a_capture_the_host_reads_doomed_is_razed_under_a_science_plan() {
    // Live Sidon t205 read -27.9 a turn on the host and was kept under a
    // Diplomacy plan; Cincinnati t181 read -20.4 under Science.
    assert!(
        kept(false, 6, -27.9, GrandStrategy::Science),
        "the shipped rules keep a capture outside a Conquest plan"
    );
    assert!(
        !kept(true, 6, -27.9, GrandStrategy::Science),
        "razed under the gene"
    );
    assert!(
        !kept(true, 6, -27.9, GrandStrategy::Diplomacy),
        "razed under any plan"
    );
}

#[cfg(any())]
fn a_developed_capture_is_razed_as_well() {
    // Live Kingston (population 12) read -23.5 a turn and fell three turns on.
    assert!(kept(false, 12, -23.5, GrandStrategy::Conquest));
    assert!(!kept(true, 12, -23.5, GrandStrategy::Conquest));
}

#[cfg(any())]
fn a_capture_that_can_hold_is_kept() {
    // Sarpsborg, Perth and Brisbane read -10.6 to -14.9 and held 19-30 turns.
    assert!(kept(true, 6, -14.9, GrandStrategy::Science));
    assert!(kept(true, 6, -5.0, GrandStrategy::Conquest));
}

#[cfg(any())]
fn only_a_city_we_may_dispose_of_is_doomed() {
    let (mut game, outpost) = captured_outpost(6, -25.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.doomed_capture_rate(&game, 0, outpost), None, "gene off");
    ai.enable_doomed_capture_reads_the_host();
    assert_eq!(ai.doomed_capture_rate(&game, 0, outpost), Some(-25.0));
    assert_eq!(
        ai.doomed_capture_raze_value(&game, 0, outpost),
        DOOMED_RAZE_VALUE
    );
    // The disposal is ours alone: not the rival's own choice.
    assert_eq!(ai.doomed_capture_rate(&game, 1, outpost), None);
    // A city kept long ago is not waiting on its keep-or-raze choice.
    game.cities.get_mut(&outpost).unwrap().captured_from = None;
    assert_eq!(ai.doomed_capture_rate(&game, 0, outpost), None);
    game.cities.get_mut(&outpost).unwrap().captured_from = Some(1);
    // A city-state's former city is never razed in Civ VI.
    game.players[1].is_minor = true;
    assert_eq!(ai.doomed_capture_rate(&game, 0, outpost), None);
    game.players[1].is_minor = false;
    // Our own city taken back.
    game.cities.get_mut(&outpost).unwrap().original_owner = 0;
    assert_eq!(ai.doomed_capture_rate(&game, 0, outpost), None);
}
