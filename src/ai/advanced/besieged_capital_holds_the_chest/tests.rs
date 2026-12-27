use super::*;

/// Two majors who have met: our founded capital, the rival's city 9-12
/// tiles off, every unit removed, everything within nine tiles in sight.
/// Returns the game and our capital.
fn board() -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (9..=12).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 60;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    (game, capital)
}

/// A land tile exactly `gap` tiles from the capital not yet holding a unit;
/// `skip` passes over that many earlier candidates.
fn ground(game: &Game, capital: u32, gap: i32, skip: usize) -> Pos {
    let home = game.cities[&capital].pos;
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == gap
                && !game.rules.is_water(tile)
                && !game.units.values().any(|unit| unit.pos == **pos)
        })
        .map(|(pos, _)| *pos)
        .collect();
    tiles.sort();
    tiles[skip]
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_besieged_capital_holds_the_chest();
    ai
}

#[test]
fn besieged_capital_holds_the_chest_is_opt_in() {
    assert!(!AdvancedAi::new().besieged_capital_holds_the_chest);
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    for skip in 0..2 {
        let at = ground(&game, capital, 2, skip);
        game.spawn_unit("warrior", 1, at);
    }
    assert!(!AdvancedAi::new().besieged_capital_holds_the_chest(&game, 0));
    assert!(armed().besieged_capital_holds_the_chest(&game, 0));
}

#[test]
fn two_enemy_soldiers_at_the_door_hold_the_chest_but_one_does_not() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 3, 0);
    game.spawn_unit("warrior", 1, at);
    let ai = armed();
    assert!(!ai.besieged_capital_holds_the_chest(&game, 0));

    let at = ground(&game, capital, 1, 0);
    game.spawn_unit("archer", 1, at);
    assert!(ai.besieged_capital_holds_the_chest(&game, 0));
}

#[test]
fn a_struck_capital_holds_the_chest_with_its_attackers_out_of_sight() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let ai = armed();
    game.cities.get_mut(&capital).unwrap().hp = SIEGE_HEALTH + 1;
    assert!(!ai.besieged_capital_holds_the_chest(&game, 0));
    game.cities.get_mut(&capital).unwrap().hp = SIEGE_HEALTH;
    assert!(ai.besieged_capital_holds_the_chest(&game, 0));

    // The same lost health at peace is weather or an old war: no hold.
    game.at_war.clear();
    assert!(!ai.besieged_capital_holds_the_chest(&game, 0));
}

#[test]
fn soldiers_at_peace_or_barbarians_do_not_hold_the_chest() {
    let (mut game, capital) = board();
    for skip in 0..2 {
        let at = ground(&game, capital, 2, skip);
        game.spawn_unit("warrior", 1, at);
    }
    let ai = armed();
    assert!(!ai.besieged_capital_holds_the_chest(&game, 0));

    let (mut game, capital) = board();
    let barbarian = game
        .players
        .iter()
        .find(|player| player.is_barbarian)
        .map(|player| player.id);
    if let Some(barbarian) = barbarian {
        for skip in 0..2 {
            let at = ground(&game, capital, 1, skip);
            game.spawn_unit("warrior", barbarian, at);
        }
        assert!(!ai.besieged_capital_holds_the_chest(&game, 0));
    }
}

/// One founded city with explicit Builder work and the Gold for one
/// Builder above the baseline reserve (`gold_spending_fills_worker_gap_but_keeps_reserve`).
fn builder_purchase_board() -> (Game, u32) {
    let mut g = Game::new_full(1, 20, 14, 32, 30, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let work = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != g.cities[&cid].pos)
        .unwrap();
    {
        let tile = g.map.tiles.get_mut(&work).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    g.players[0].gold = 325.0;
    (g, cid)
}

fn builders(g: &Game) -> usize {
    g.units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "builder")
        .count()
}

#[test]
fn a_held_baseline_buyer_buys_no_builder_and_keeps_the_gold() {
    let (mut g, cid) = builder_purchase_board();
    let mut ai = crate::ai::BasicAi::new();
    ai.civil_purchases_held = true;
    assert!(!ai.spend_gold(&mut g, 0, &[cid], 0, 0, 0, 1, 1, 0));
    assert_eq!(g.players[0].gold, 325.0);
    assert_eq!(builders(&g), 0);

    // Released, the same buyer spends on the missing Builder as before.
    ai.civil_purchases_held = false;
    assert!(ai.spend_gold(&mut g, 0, &[cid], 0, 0, 0, 1, 1, 0));
    assert_eq!(g.players[0].gold, 125.0);
    assert_eq!(builders(&g), 1);
}

/// A nuclear strike takes all of a capital's health at once, and it stays gone
/// until the center is repaired. That is no army at the door.
#[test]
fn a_ruined_capital_holds_the_chest_only_with_an_army_at_its_door() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let city = game.cities.get_mut(&capital).unwrap();
    city.hp = 1;
    assert!(armed().besieged_capital_holds_the_chest(&game, 0));
    game.cities.get_mut(&capital).unwrap().center_pillaged = true;
    assert!(!armed().besieged_capital_holds_the_chest(&game, 0));
    for skip in 0..2 {
        let at = ground(&game, capital, 2, skip);
        game.spawn_unit("warrior", 1, at);
    }
    assert!(armed().besieged_capital_holds_the_chest(&game, 0));
}

#[test]
fn wartime_chest_saves_for_defenders_is_opt_in_off_by_default() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "wartime-chest-saves-for-defenders",
        |ai| ai.wartime_chest_saves_for_defenders,
    );
}

#[test]
fn wartime_chest_holds_civil_buys_for_non_capital_siege_or_outgunned_war() {
    let (mut game, capital) = board();
    let home = game.cities[&capital].pos;
    let outer_site = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=8).contains(&game.wdist(**pos, home))
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: second city site");
    let outer = game.found_city_for(0, outer_site, None);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));

    let mut war_chest = AdvancedAi::new();
    war_chest.enable_wartime_chest_saves_for_defenders();
    let capital_only = armed();

    // Non-capital city struck during a major war: capital-only stays silent,
    // wartime-chest-saves-for-defenders holds civil buys.
    game.cities.get_mut(&outer).unwrap().hp = 100;
    assert!(!capital_only.besieged_capital_holds_the_chest(&game, 0));
    assert!(war_chest.besieged_capital_holds_the_chest(&game, 0));

    // Healthy cities but outgunned by an at-war major while saving for a
    // defender: holds below defender target, releases once treasury exceeds it.
    game.cities.get_mut(&outer).unwrap().hp = 200;
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 200.0);
    game.players[0].gold = 150.0;
    assert!(war_chest.besieged_capital_holds_the_chest(&game, 0));

    game.players[0].gold = 5000.0;
    assert!(
        !war_chest.besieged_capital_holds_the_chest(&game, 0),
        "deep war chest above defender buffer releases civil purchases"
    );

    // At peace, never holds.
    game.players[0].gold = 150.0;
    game.at_war.clear();
    assert!(!war_chest.besieged_capital_holds_the_chest(&game, 0));
}
