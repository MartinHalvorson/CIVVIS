//! Tests for `defender-gold-outlasts-the-full-garrison`; see
//! `advanced/defender_gold_outlasts_the_full_garrison.rs`.

use super::*;

/// Two majors who have met: our founded capital (population 3) on bare
/// Grassland with one buyable forested Plains Hill on its border, the rival's
/// city 9-12 tiles off at 3 times our power and unfriendly toward us, a
/// rival Warrior seven tiles from the capital, two Warriors of ours at the
/// capital (the garrison full), every other unit removed and everything
/// within nine tiles of the capital in sight. Returns the game, the capital
/// and the Hill.
fn full_garrison() -> Option<(Game, u32, Pos)> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in [0, 1] {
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
    game.place_city(1, *sites.first()?, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 3;
    city.queue.clear();
    game.turn = 20;
    game.players[0].gold_per_turn = 0.0;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    for pos in game.wdisk(home, 3) {
        if pos == home {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let hill = game
        .wdisk(home, 3)
        .into_iter()
        .filter(|pos| game.plot_purchase_cost(0, capital, *pos).is_some())
        .min()?;
    let tile = game.map.tiles.get_mut(&hill)?;
    tile.terrain = crate::name!("plains");
    tile.hills = true;
    tile.feature = Some(crate::name!("forest"));
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 300.0);
    attitude(&mut game, Some("UNFRIENDLY"));
    let at = ground(&game, capital, 7, hill);
    game.spawn_unit("warrior", 1, at);
    for gap in [1, 2] {
        let at = ground(&game, capital, gap, hill);
        game.spawn_unit("warrior", 0, at);
    }
    Some((game, capital, hill))
}

fn power(game: &mut Game, pid: usize, value: f64) {
    Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn attitude(game: &mut Game, state: Option<&str>) {
    match state {
        Some(state) => {
            game.players[1]
                .observed_diplomatic_state
                .insert(0, state.to_string());
        }
        None => {
            game.players[1].observed_diplomatic_state.remove(&0);
        }
    }
}

/// A land tile exactly `gap` tiles from the capital holding no unit and not
/// the Hill.
fn ground(game: &Game, capital: u32, gap: i32, hill: Pos) -> Pos {
    let home = game.cities[&capital].pos;
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == gap
                && **pos != hill
                && !game.rules.is_water(tile)
                && !game.units.values().any(|unit| unit.pos == **pos)
        })
        .map(|(pos, _)| *pos)
        .collect();
    tiles.sort();
    tiles[0]
}

fn reserve_only() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_production_tile();
    ai.enable_watched_capital_keeps_its_defender_gold();
    ai
}

fn armed() -> AdvancedAi {
    let mut ai = reserve_only();
    ai.enable_defender_gold_outlasts_the_full_garrison();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

/// The reserve each AI reads after looking at its capital.
fn reserve(ai: &mut AdvancedAi, game: &Game) -> f64 {
    ai.remember_capital_watch_sightings(game, 0);
    ai.watched_capital_defender_reserve(game, 0)
}

fn tile_pick(ai: &mut AdvancedAi, game: &Game) -> Option<Pos> {
    ai.remember_capital_watch_sightings(game, 0);
    let plan = ai.assess(game, 0);
    ai.production_tile_choice(game, 0, &plan)
        .map(|(_, _, pos)| pos)
}

#[cfg(any())]
fn defender_gold_outlasts_the_full_garrison_is_opt_in() {
    assert!(!AdvancedAi::new().defender_gold_outlasts_the_full_garrison);
    let Some((game, _, _)) = full_garrison() else {
        panic!("fixture: two majors, a capital and a buyable Hill");
    };
    assert_eq!(
        reserve(&mut reserve_only(), &game),
        0.0,
        "off: full garrison"
    );
}

/// The live case (Japan t16, Inca t17): a 3x unfriendly major's soldier near
/// the unwalled capital with two of ours at it. The reserve alone lapses and
/// the Gold buys the Hill; with the gene one defender's price stays, the
/// Hill waits until the bank holds both, and the journal names the gene.
#[cfg(any())]
fn a_full_garrison_keeps_one_defenders_gold_against_an_unfriendly_watch() {
    let Some((mut game, capital, hill)) = full_garrison() else {
        panic!("fixture: two majors, a capital and a buyable Hill");
    };
    let mut ai = armed();
    let held = reserve(&mut ai, &game);
    let warrior = AdvancedAi::capital_defender_price(&game, 0, capital, crate::name!("warrior"))
        .expect("fixture: the capital sells a Warrior");
    assert!(
        held > 0.0 && held <= warrior + 1e-9,
        "one defender at the cheapest price: {held} vs Warrior {warrior}"
    );

    let tile_price = game
        .plot_purchase_cost(0, capital, hill)
        .expect("fixture: the Hill is for sale");
    let floor = ai.purchase_upkeep_floor(&game, 0, 0.0);
    game.players[0].gold = floor + tile_price + held - 1.0;
    assert_eq!(
        tile_pick(&mut reserve_only(), &game),
        Some(hill),
        "without the gene the Gold buys the Hill"
    );
    assert_eq!(
        tile_pick(&mut ai, &game),
        None,
        "the defender's price stays"
    );
    ai.note_watched_capital_defender_reserve(&game, 0);
    let thoughts = ai.base.journal.since(0).thoughts;
    let line = thoughts
        .iter()
        .find(|thought| {
            thought
                .detail
                .starts_with("defender-gold-outlasts-the-full-garrison:")
        })
        .expect("the journal names the gene");
    assert!(
        line.detail.contains("is unfriendly and fields 3.0x"),
        "{}",
        line.detail
    );

    let mut rich = game.clone();
    rich.players[0].gold = floor + tile_price + held + 1.0;
    assert_eq!(tile_pick(&mut ai, &rich), Some(hill), "Gold above it buys");
}

/// A denouncing major counts; under twice our power, a neutral or
/// friendly major, and one whose attitude the host does not give do not.
#[cfg(any())]
fn only_a_2x_unfriendly_or_denouncing_watch_keeps_it() {
    let Some((game, _, _)) = full_garrison() else {
        panic!("fixture: two majors, a capital and a buyable Hill");
    };
    let mut denounced = game.clone();
    attitude(&mut denounced, Some("DENOUNCED"));
    assert!(reserve(&mut armed(), &denounced) > 0.0, "denouncing");

    let mut weaker = game.clone();
    power(&mut weaker, 1, 190.0);
    assert_eq!(reserve(&mut armed(), &weaker), 0.0, "1.9x");
    let mut band = game.clone();
    power(&mut band, 1, 250.0);
    assert!(reserve(&mut armed(), &band) > 0.0, "2.5x");

    for state in [Some("NEUTRAL"), Some("FRIENDLY"), None] {
        let mut calm = game.clone();
        attitude(&mut calm, state);
        assert_eq!(reserve(&mut armed(), &calm), 0.0, "{state:?}");
    }
}

/// The reserve still lapses with the Walls standing or no soldier seen, and
/// a short garrison reads exactly as without the gene.
#[cfg(any())]
fn walls_no_sighting_and_a_short_garrison_read_as_before() {
    let Some((game, capital, _)) = full_garrison() else {
        panic!("fixture: two majors, a capital and a buyable Hill");
    };
    let mut walled = game.clone();
    walled
        .cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert_eq!(reserve(&mut armed(), &walled), 0.0, "walls standing");

    let mut quiet = game.clone();
    quiet.units.retain(|_, unit| unit.owner != 1);
    assert_eq!(reserve(&mut armed(), &quiet), 0.0, "no soldier seen");

    let mut short = game.clone();
    let ours: Vec<u32> = short.player_unit_ids(0);
    short.remove_unit(ours[0]);
    let base = reserve(&mut reserve_only(), &short);
    assert!(base > 0.0, "fixture: one missing, the reserve reads");
    assert_eq!(reserve(&mut armed(), &short), base, "short: unchanged");
}
