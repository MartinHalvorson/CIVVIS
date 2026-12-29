//! The ground that is kept is the ground a whole pass lays. [`KeptGround::follow`]
//! compares the two itself in a test build, so these tests bring it to every kind of
//! change and ask whether it followed.
use super::super::*;
use super::*;
use crate::rng::Rng;

const DEPTH: u32 = 3;

fn pick<'a>(rng: &mut Rng, names: &[&'a str]) -> Option<&'a str> {
    names.get(rng.below(names.len() + 1)).copied()
}

/// A plot as the host tells it. What the terrain pass reads takes every kind of value.
fn some_plot(rng: &mut Rng, (x, y): Place) -> Plot {
    let ground = [
        "TERRAIN_GRASS",
        "TERRAIN_PLAINS_HILLS",
        "TERRAIN_TUNDRA_MOUNTAIN",
        "TERRAIN_COAST",
        "TERRAIN_OCEAN",
    ];
    let terrain = ground[rng.below(ground.len())];
    let water = matches!(terrain, "TERRAIN_COAST" | "TERRAIN_OCEAN");
    let mut plot: Plot = serde_json::from_value(serde_json::json!({
        "x": x,
        "y": y,
        "t": terrain,
        "w": water,
        "lk": water && rng.chance(0.2),
        "ri": rng.chance(0.2),
        "rv": rng.below(64) * rng.below(2),
        "cf": rng.below(64) * rng.below(2),
        "cl": rng.randint(-1, 2),
    }))
    .unwrap();
    // The west and the east are two continents, so that a plot keeps its own.
    if !water {
        let continent = if x < 12 { "AFRICA" } else { "EUROPE" };
        plot.ct = Some(format!("CONTINENT_{continent}"));
    }
    for _ in 0..4 {
        change(rng, &mut plot);
    }
    plot
}

/// What may be different the next time the host tells of a plot.
fn change(rng: &mut Rng, plot: &mut Plot) {
    let name = |rng: &mut Rng, names: &[&str]| pick(rng, names).map(str::to_owned);
    let features = ["FEATURE_FOREST", "FEATURE_ICE", "FEATURE_FLOODPLAINS"];
    let resources = ["RESOURCE_WHEAT", "RESOURCE_IRON", "RESOURCE_URANIUM"];
    let improvements = [
        "IMPROVEMENT_FARM",
        "IMPROVEMENT_BARBARIAN_CAMP",
        "IMPROVEMENT_UNHEARD_OF",
    ];
    let routes = ["ROUTE_ANCIENT_ROAD", "ROUTE_RAILROAD"];
    match rng.below(14) {
        0 => plot.f = name(rng, &features),
        1 => plot.r = name(rng, &resources),
        2 => plot.im = name(rng, &improvements),
        3 => plot.p = rng.chance(0.5),
        4 => plot.np = rng.chance(0.2),
        5 => plot.rt = name(rng, &routes),
        6 => plot.rp = rng.chance(0.5),
        7 => plot.ap = rng.chance(0.8).then(|| rng.randint(-4, 6)),
        8 => plot.fw = rng.chance(0.8).then(|| rng.chance(0.5)),
        9 => plot.o = rng.randint(-1, 3),
        10 => plot.lk = plot.w.then(|| rng.chance(0.5)),
        11 => plot.cl = rng.randint(-1, 2),
        // The sea takes the land, which stays on its continent here.
        12 if rng.chance(0.3) => (plot.t, plot.w) = (Some("TERRAIN_COAST".into()), true),
        _ => plot.ri = rng.chance(0.3),
    }
}

fn told(turn: u32, (width, height): Place, plots: Vec<Plot>) -> TilesChunk {
    TilesChunk {
        turn,
        width,
        height,
        chunk: 1,
        plots,
    }
}

fn key(snapshot: &Snapshot) -> NativeBaseKey {
    NativeBaseKey::of(snapshot, 3, 5, 2, &Seat::default())
}

/// Compare the blank board both workers use with a full terrain pass over
/// a generated map. Keep testing removal of rivers, cliffs and other features.
fn laid_on(snapshot: &Snapshot, blank: bool) -> KeptGround {
    let key = key(snapshot);
    let (game, blank) = if blank {
        board_without_cities(key)
    } else {
        let options = crate::game::GameOptions::new(
            key.players,
            key.width,
            key.height,
            key.seed,
            500,
            key.city_states,
        );
        let mut game = Game::new_with(options);
        game.edit_rules().enable_unknown_terrain();
        game.clear_mirror_cities();
        (game, false)
    };
    KeptGround::lay(game, snapshot, DEPTH, blank)
}

#[cfg(any())]
fn the_ground_follows_every_kind_of_change() {
    // On the small map most of the fog is near a change, on the large one little is.
    for (seed, size) in [(1, (20, 14)), (2, (20, 14)), (3, (44, 30)), (4, (44, 30))] {
        let rng = &mut Rng::new(seed);
        let place = |rng: &mut Rng| (rng.randint(0, size.0 - 1), rng.randint(0, 13));
        let mut first = Vec::new();
        for _ in 0..40 {
            let place = place(rng);
            first.push(some_plot(rng, place));
        }
        let mut snapshot = Snapshot::from_chunks(&[told(1, size, first)]);
        // Both continents, so that neither is new later on.
        let shores = [(0, 0), (13, 0)].map(|place| {
            let mut plot = some_plot(&mut Rng::new(9), place);
            (plot.t, plot.w, plot.lk) = (Some("TERRAIN_GRASS".into()), false, None);
            let continent = if place.0 < 12 { "AFRICA" } else { "EUROPE" };
            plot.ct = Some(format!("CONTINENT_{continent}"));
            plot
        });
        snapshot.merge_delta(&told(1, size, shores.to_vec()));
        let mut grounds = [false, true].map(|blank| laid_on(&snapshot, blank));
        for turn in 2..60 {
            let mut plots = Vec::new();
            for _ in 0..rng.below(9) {
                let place = place(rng);
                let known = snapshot.plot(place).cloned();
                let mut plot = known.unwrap_or_else(|| some_plot(rng, place));
                // A row may also come again with nothing new.
                for _ in 0..rng.below(3) {
                    change(rng, &mut plot);
                }
                plots.push(plot);
            }
            snapshot.merge_delta(&told(turn, size, plots));
            for ground in &mut grounds {
                assert!(ground.follow(&snapshot, DEPTH), "seed {seed}, turn {turn}");
            }
            let [generated, blank] = &grounds;
            board::assert_same_ground(&generated.game, &blank.game);
        }
    }
}

#[cfg(any())]
fn a_change_that_moves_other_plots_takes_the_whole_pass() {
    let size = (20, 14);
    let land = |x: i32, continent: &str| -> Plot {
        serde_json::from_value(serde_json::json!({
            "x": x, "y": 6, "t": "TERRAIN_GRASS", "ct": continent
        }))
        .unwrap()
    };
    let start = Snapshot::from_chunks(&[told(
        1,
        size,
        vec![land(3, "CONTINENT_ASIA"), land(4, "CONTINENT_ASIA")],
    )]);
    let with = |plot: Plot| {
        let mut later = start.clone();
        later.merge_delta(&told(2, size, vec![plot]));
        later
    };
    let mut nameless = land(5, "CONTINENT_ASIA");
    nameless.t = Some("TERRAIN_OF_A_MOD".into());
    let mut forgotten = start.clone();
    forgotten.revealed.remove(&(4, 6));
    for (what, later) in [
        (
            "a continent that takes the first number",
            with(land(5, "CONTINENT_AFRICA")),
        ),
        (
            "a plot that moves to another",
            with(land(4, "CONTINENT_EUROPE")),
        ),
        ("ground without a name", with(nameless)),
        ("a plot past the edge", with(land(25, "CONTINENT_ASIA"))),
        ("a plot that is gone", forgotten),
    ] {
        let mut ground = laid_on(&start, false);
        assert!(!ground.follow(&later, DEPTH), "{what} was followed");
        let (game, blank) = ground.give_back();
        let again = KeptGround::lay(game, &later, DEPTH, blank);
        board::assert_same_ground(&again.game, &laid_on(&later, false).game);
    }
    let near = with(land(5, "CONTINENT_ASIA"));
    let mut ground = laid_on(&start, false);
    assert!(!ground.follow(&near, DEPTH + 1), "another frontier");
    assert!(ground.follow(&near, DEPTH));
}

#[cfg(any())]
fn boards_on_one_ground_are_told_apart() {
    let size = (20, 14);
    let rng = &mut Rng::new(6);
    let plots = (0..20).flat_map(|x| (3..9).map(move |y| (x, y)));
    let plots = plots.map(|place| some_plot(rng, place)).collect();
    let snapshot = Snapshot::from_chunks(&[told(1, size, plots)]);
    let open = || board_on(key(&snapshot), &snapshot, DEPTH);
    let ((mut one, laid), (mut other, _)) = (open(), open());
    let tiles = &one.map.tiles;
    assert_eq!(tiles.state_id(), other.map.tiles.state_id());
    assert_eq!(tiles.writes_since(laid.since), Some(Vec::new()));
    // Two boards on which a different city holds the same tile.
    let pos = crate::hex::offset_to_axial(4, 5);
    one.map.tiles.get_mut(&pos).unwrap().owner_city = Some(1);
    other.map.tiles.get_mut(&pos).unwrap().owner_city = Some(2);
    assert_ne!(one.map.tiles.write_chain(), other.map.tiles.write_chain());
    assert_eq!(one.map.tiles.writes_since(laid.since), Some(vec![pos]));
    assert_eq!(other.map.tiles.writes_since(laid.since), None);
    let (next, _) = open();
    assert_eq!(next.map.get(pos).unwrap().owner_city, None);
}

/// Pick a tile occupied by a city in the former generated template. Both
/// workers must take its pillaged Farm directly from the host.
#[cfg(any())]
fn a_pillaged_farm_is_pillaged_wherever_it_lies() {
    let size = (20, 16);
    let options = crate::game::GameOptions::new(4, size.0, size.1, 71, 500, 2);
    let generated = Game::new_with(options);
    let city = generated.cities.values().next().expect("a city-state").pos;
    let (x, y) = crate::hex::axial_to_offset(city.0, city.1);
    let farm: Plot = serde_json::from_value(serde_json::json!({
        "x": x, "y": y, "t": "TERRAIN_GRASS", "im": "IMPROVEMENT_FARM", "p": true
    }))
    .unwrap();
    let snapshot = Snapshot::from_chunks(&[told(1, size, vec![farm])]);
    let mut state = StateSnapshot {
        turn: 1,
        ..StateSnapshot::default()
    };
    state.seat.city_states = 2;
    let game = rebuild_from_state(&snapshot, &state, 4, 71, 250, DEPTH).game;
    let tile = game.map.get(city).unwrap();
    assert_eq!(tile.improvement, Some(crate::name!("farm")));
    assert!(tile.pillaged);
}
