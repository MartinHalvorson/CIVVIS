//! Tests for `unfriendly-soldiers-make-a-neighbour`; see
//! `advanced/unfriendly_soldiers_make_a_neighbour.rs`.

use super::near_rival_deterrence::DETERRENCE_END_STANDARD;
use super::unfriendly_soldiers_make_a_neighbour::UNFRIENDLY_DOOR_TILES;
use super::*;

/// Two majors who have met: our founded capital (population 4, idle), the
/// rival's city 12 to 14 tiles off (no neighbour by the base gene), every
/// unit removed, everything within nine tiles of the capital in sight, the
/// rival at 4 times our power and unfriendly toward us, with a Warrior
/// `gap` tiles from the capital, inside the base gene's window.
fn door_board(gap: i32) -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital");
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
            (12..=14).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.turn = game.standard_duration(60);
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    game.players[0].techs.insert(crate::name!("bronze_working"));
    power(&mut game, 0, 50.0);
    power(&mut game, 1, 200.0);
    attitude(&mut game, Some("UNFRIENDLY"));
    let at = ground(&game, capital, gap);
    game.spawn_unit("warrior", 1, at);
    (game, capital)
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

/// A land tile exactly `gap` tiles from the capital not yet holding a unit.
fn ground(game: &Game, capital: u32, gap: i32) -> Pos {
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
    tiles[0]
}

fn base() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn armed() -> AdvancedAi {
    let mut ai = base();
    ai.enable_unfriendly_soldiers_make_a_neighbour();
    ai
}

fn details(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

fn land_units_queued(game: &Game) -> usize {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(game, unit)
            )
        })
        .count()
}

fn claimed(ai: &AdvancedAi, game: &Game) -> Game {
    let mut board = game.clone();
    let plan = ai.assess(&board, 0);
    ai.claim_deterrence_unit(&mut board, 0, &plan);
    board
}

#[cfg(any())]
fn unfriendly_soldiers_make_a_neighbour_is_opt_in() {
    let ai = AdvancedAi::new();
    assert!(!ai.unfriendly_soldiers_make_a_neighbour);
    let (game, _) = door_board(UNFRIENDLY_DOOR_TILES);
    assert!(base().deterrence_threat(&game, 0).is_none());
    assert!(base().unfriendly_door_reason(&game, 0, 1).is_none());
}

/// The live case (Norway t70, Japan t103): an unfriendly major with no
/// known city within ten tiles and a soldier five tiles from the capital.
/// The base gene reads no neighbour and trains nothing; with this gene the
/// rival is the neighbour, one land unit is queued and held, and the
/// journal names this gene; at level power nothing is claimed.
#[cfg(any())]
fn an_unfriendly_soldier_at_the_door_makes_a_neighbour() {
    let (game, capital) = door_board(UNFRIENDLY_DOOR_TILES);

    let alone = base();
    assert!(alone.deterrence_threat(&game, 0).is_none(), "no near city");
    assert_eq!(
        land_units_queued(&claimed(&alone, &game)),
        0,
        "off: no claim"
    );

    let ai = armed();
    let (rival, theirs) = ai.deterrence_threat(&game, 0).expect("the door reads");
    assert_eq!(rival, 1);
    assert!((theirs - 200.0).abs() < 1e-9);
    let on = claimed(&ai, &game);
    assert_eq!(land_units_queued(&on), 1, "one land unit at the door");
    let head = on.cities[&capital].queue.first().cloned().unwrap();
    assert!(
        ai.deterrence_unit_holds(&on, 0, &head),
        "held while out-gunned"
    );
    let lines = details(&ai);
    let line = lines
        .iter()
        .find(|line| line.starts_with("unfriendly-soldiers-make-a-neighbour:"))
        .expect("the journal names the gene");
    assert!(
        line.contains("is unfriendly and its warrior stands 5 tile(s)"),
        "{line}"
    );

    let mut level = game.clone();
    power(&mut level, 0, 200.0);
    assert_eq!(land_units_queued(&claimed(&ai, &level)), 0, "level power");
}

/// A denouncing rival counts too; a neutral one, one whose attitude the
/// host does not give, and one at war do not.
#[cfg(any())]
fn only_an_unfriendly_or_denouncing_rival_counts() {
    let (mut game, _) = door_board(3);
    let ai = armed();
    attitude(&mut game, Some("DENOUNCED"));
    assert_eq!(ai.deterrence_threat(&game, 0).map(|(r, _)| r), Some(1));
    let reason = ai.unfriendly_door_reason(&game, 0, 1).unwrap();
    assert!(reason.contains("is denouncing us"), "{reason}");

    for state in [Some("NEUTRAL"), Some("FRIENDLY"), None] {
        let mut calm = game.clone();
        attitude(&mut calm, state);
        assert!(ai.deterrence_threat(&calm, 0).is_none(), "{state:?}");
    }

    let mut war = game.clone();
    war.at_war.insert((0, 1));
    assert!(ai.deterrence_threat(&war, 0).is_none(), "at war: the war's");
}

/// A soldier one tile past the door, one out of sight, and a civilian at the
/// door make no neighbour.
#[cfg(any())]
fn only_a_seen_soldier_at_the_door_counts() {
    let ai = armed();
    let (far, _) = door_board(UNFRIENDLY_DOOR_TILES + 1);
    assert!(ai.deterrence_threat(&far, 0).is_none(), "six tiles off");

    let (mut unseen, capital) = door_board(UNFRIENDLY_DOOR_TILES);
    let home = unseen.cities[&capital].pos;
    unseen.host_observed = Arc::new(unseen.wdisk(home, 2).into_iter().collect());
    assert!(ai.deterrence_threat(&unseen, 0).is_none(), "out of sight");

    let (mut civilian, capital) = door_board(UNFRIENDLY_DOOR_TILES);
    civilian.units.retain(|_, unit| unit.owner != 1);
    let at = ground(&civilian, capital, 2);
    civilian.spawn_unit("builder", 1, at);
    assert!(ai.deterrence_threat(&civilian, 0).is_none(), "a Builder");
}

/// Past the window, `near-rival-deterrence-holds-late-2` answers only a
/// buildup; the soldier at the door needs none.
#[cfg(any())]
fn past_the_window_the_door_needs_no_buildup() {
    let (mut game, _) = door_board(UNFRIENDLY_DOOR_TILES);
    game.turn = game.standard_duration(DETERRENCE_END_STANDARD) + 10;
    let mut late = base();
    late.enable_near_rival_deterrence_holds_late_2();
    assert!(late.late_deterrence_needs_a_buildup());
    assert!(
        late.deterrence_threat(&game, 0).is_none(),
        "off: no buildup"
    );
    late.enable_unfriendly_soldiers_make_a_neighbour();
    assert_eq!(late.deterrence_threat(&game, 0).map(|(r, _)| r), Some(1));
}

/// A rival the base gene already answers (a known city within ten tiles)
/// reads the same with the gene on, and the journal adds no door line.
#[cfg(any())]
fn a_near_city_is_the_base_genes() {
    let (mut game, capital) = door_board(UNFRIENDLY_DOOR_TILES);
    let home = game.cities[&capital].pos;
    let site = ground(&game, capital, 8);
    game.place_city(1, site, None);
    assert!(game.wdist(home, site) <= 10);
    let alone = base();
    let ai = armed();
    assert_eq!(
        alone.deterrence_threat(&game, 0),
        ai.deterrence_threat(&game, 0)
    );
    assert!(ai.unfriendly_door_reason(&game, 0, 1).is_none());
}
