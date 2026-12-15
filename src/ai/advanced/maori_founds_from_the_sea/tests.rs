use super::*;

/// A two-major game whose player 0 is the Māori, with its starting Settler
/// and Warrior moved onto a water tile beside dry land, as the live Māori
/// start places them. Returns the game and the Settler's id.
fn maori_at_sea(seed: u64) -> (Game, u32) {
    // `CIVVIS_FIXTURE_SEED_MAORISEA<seed>` re-picks one of the listed worlds.
    let seed = crate::rng::fixture_seed(&format!("MAORISEA{seed}"), seed);
    let mut g = Game::new_full(2, 40, 24, seed, 250, 0, false);
    g.players[0].civ = "Maori".to_string();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .expect("player 0 starts with a Settler");
    let home = g.units[&settler].pos;
    let sea = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            g.rules.is_water(tile)
                && g.wdist(**pos, home) <= 6
                && g.nbrs(**pos).iter().any(|n| {
                    g.map
                        .get(*n)
                        .is_some_and(|t| !g.rules.is_water(t) && g.rules.is_passable(t))
                })
        })
        .map(|(pos, _)| *pos)
        .min_by_key(|pos| (g.wdist(*pos, home), *pos))
        .expect("fixture: a coastal water tile near the start");
    for unit in g.player_unit_ids(0) {
        g.relocate(unit, sea);
        let u = g.units.get_mut(&unit).unwrap();
        u.moves_left = 4.0;
        u.acted = false;
    }
    (g, settler)
}

fn play_until_a_city(mut g: Game, mut ai: AdvancedAi, turns: u32) -> (Game, bool) {
    let mut others = AdvancedAi::fleet(&g);
    let stop = g.turn + turns;
    while g.turn < stop && g.winner.is_none() {
        let pid = g.current;
        if pid == 0 {
            ai.take_turn(&mut g, 0);
        } else {
            others[pid].take_turn(&mut g, pid);
        }
        if g.winner.is_none() && g.current == pid {
            let _ = g.apply(pid, &Action::EndTurn);
        }
        if !g.player_city_ids(0).is_empty() {
            return (g, true);
        }
    }
    (g, false)
}

/// The live failure: a Māori Settler that starts embarked never founds the
/// capital. Whatever the cause, the seat must hold a city within three turns.
#[cfg(any())]
fn an_embarked_maori_settler_founds_the_capital() {
    for seed in [936_731u64, 41_004, 77_219] {
        let (g, settler) = maori_at_sea(seed);
        assert!(
            g.is_embarked(&g.units[&settler]),
            "fixture {seed}: the Settler starts embarked"
        );
        let (_, founded) = play_until_a_city(g, AdvancedAi::new(), 3);
        assert!(founded, "seed {seed}: the stock AI founds within 3 turns");
    }
}

/// The same with the live seat's settler genes on.
#[cfg(any())]
fn an_embarked_maori_settler_founds_under_the_live_settler_genes() {
    for seed in [936_731u64, 41_004, 77_219] {
        let (g, _) = maori_at_sea(seed);
        let mut ai = AdvancedAi::new();
        for tag in [
            "naval-escort-patience",
            "settle-sooner",
            "settler-guard-holds",
            "escort-patience-runs-out",
        ] {
            let gene = super::super::GENES
                .iter()
                .find(|gene| gene.tag == tag)
                .unwrap_or_else(|| panic!("gene {tag} exists"));
            (gene.enable)(&mut ai);
        }
        let (_, founded) = play_until_a_city(g, ai, 3);
        assert!(
            founded,
            "seed {seed}: the live settler genes found within 3 turns"
        );
    }
}

/// The live mirror's turn 1 for the Māori: every plot within 3 of the start is
/// revealed ocean and everything beyond is fog with no land or sea prior (the
/// land prior grows only from revealed land, the sea prior is read by ships
/// alone). Returns the game, the Settler and its start.
fn maori_in_the_fog(seed: u64) -> (Game, u32, Pos) {
    let (mut g, settler) = maori_at_sea(seed);
    std::sync::Arc::make_mut(&mut g.rules).enable_unknown_terrain();
    let start = g.units[&settler].pos;
    let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in positions {
        let near = g.wdist(pos, start) <= 3;
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        if near {
            tile.terrain = crate::name!("ocean");
            tile.feature = None;
            tile.resource = None;
        } else {
            tile.terrain = crate::name!("unknown");
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
    }
    g.players[0].explored = g.wdisk(start, 3).into_iter().collect();
    (g, settler, start)
}

fn live_settler_ai(sails: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    for tag in [
        "naval-escort-patience",
        "settle-sooner",
        "settler-guard-holds",
        "escort-patience-runs-out",
    ] {
        let gene = super::super::GENES
            .iter()
            .find(|gene| gene.tag == tag)
            .unwrap_or_else(|| panic!("gene {tag} exists"));
        (gene.enable)(&mut ai);
    }
    // `enable_live_bridge` seats the deployment genome, which may carry a
    // `founding-voyage*` version once a publication deploys it; clear all
    // three versions so `false` is a clean control and `true` is version one
    // alone.
    ai.disable_founding_voyage_2();
    ai.disable_founding_voyage_3();
    if sails {
        ai.enable_founding_voyage();
    } else {
        ai.disable_founding_voyage();
    }
    ai
}

/// The voyage step on the live mirror's turn-1 view: it sails toward the edge
/// of the known sea nearest the middle of the map. The full live failure (the
/// decider issuing no order at all) reproduces only on the recorded mirror:
/// `civvis-orders --mirror <run> --turn 2` on 20261103T142545Z emits no order
/// without the gene and `MOVE_TO` for the Settler with it.
#[cfg(any())]
fn a_fogged_sea_start_sails_toward_the_middle() {
    for seed in [936_731u64, 41_004] {
        let (mut g, settler, start) = maori_in_the_fog(seed);
        let centre = (g.map.width / 2, g.map.height / 2);
        let stock = live_settler_ai(false);
        assert!(
            !stock.founding_voyage_step(&mut g, 0, settler),
            "off: no voyage"
        );
        let ai = live_settler_ai(true);
        assert!(
            ai.founding_voyage_step(&mut g, 0, settler),
            "seed {seed}: on, it sails"
        );
        let to = g.units[&settler].pos;
        assert_ne!(to, start);
        assert!(
            g.wdist(to, centre) < g.wdist(start, centre),
            "seed {seed}: toward the middle of the map"
        );
    }
}

/// With a city, or standing on land, the voyage never moves the Settler.
#[cfg(any())]
fn the_voyage_is_only_for_a_cityless_seat_at_sea() {
    let (mut g, settler, _) = maori_in_the_fog(936_731);
    let ai = live_settler_ai(true);
    let land = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !g.rules.is_water(tile) && !g.rules.is_unknown(tile) && g.city_at(**pos).is_none()
        })
        .map(|(pos, _)| *pos);
    if let Some(land) = land {
        g.found_city_for(0, land, None);
        assert!(
            !ai.founding_voyage_step(&mut g, 0, settler),
            "a seat with a city does not sail"
        );
    }
    let (mut g, settler) = maori_at_sea(41_004);
    let home = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !g.rules.is_water(tile) && g.rules.is_passable(tile) && g.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .expect("fixture: dry land");
    g.relocate(settler, home);
    assert!(
        !ai.founding_voyage_step(&mut g, 0, settler),
        "a Settler on land does not sail"
    );
}

#[cfg(any())]
fn founding_voyage_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers("founding-voyage", |ai| {
        ai.founding_voyage
    });
}

#[cfg(any())]
fn founding_voyage_2_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers("founding-voyage-2", |ai| {
        ai.founding_voyage_2
    });
}

/// The 37 plots seat p1 of hotseat `live-6p-20261128T0446Zd` (Kupe) had
/// revealed on turn 1, every one `TERRAIN_OCEAN` (its `tiles` record), in host
/// offset coordinates.
const KUPE_REVEALED: [(i32, i32); 37] = [
    (36, 21),
    (36, 22),
    (36, 23),
    (37, 19),
    (37, 20),
    (37, 21),
    (37, 22),
    (37, 23),
    (37, 24),
    (37, 25),
    (38, 19),
    (38, 20),
    (38, 21),
    (38, 22),
    (38, 23),
    (38, 24),
    (38, 25),
    (39, 19),
    (39, 20),
    (39, 21),
    (39, 22),
    (39, 23),
    (39, 24),
    (39, 25),
    (40, 19),
    (40, 20),
    (40, 21),
    (40, 22),
    (40, 23),
    (40, 24),
    (40, 25),
    (41, 20),
    (41, 21),
    (41, 22),
    (41, 23),
    (41, 24),
    (42, 22),
];

/// That seat's turn-1 board: the Small map (74 x 46), the 37 ocean plots and
/// fog everywhere else, the Settler embarked at (39,22) and the Warrior at
/// (38,22) with their 4 moves, no city. Returns the game, Settler and Warrior.
fn kupe_turn_1() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 74, 46, 20_261_128, 250, 0, false);
    g.players[0].civ = "Maori".to_string();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    std::sync::Arc::make_mut(&mut g.rules).enable_unknown_terrain();
    let revealed: Vec<Pos> = KUPE_REVEALED
        .iter()
        .map(|&(x, y)| crate::hex::offset_to_axial(x, y))
        .collect();
    let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in positions {
        let seen = revealed.contains(&pos);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        if seen {
            tile.terrain = crate::name!("ocean");
        } else {
            tile.terrain = crate::name!("unknown");
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
    }
    let settler = g.spawn_test_unit("settler", 0, crate::hex::offset_to_axial(39, 22));
    let warrior = g.spawn_test_unit("warrior", 0, crate::hex::offset_to_axial(38, 22));
    for uid in [settler, warrior] {
        let unit = g.units.get_mut(&uid).unwrap();
        unit.moves_left = 4.0;
        unit.acted = false;
        unit.moved = false;
    }
    g.players[0].explored = revealed.iter().copied().collect();
    (g, settler, warrior)
}

/// Every voyage step the Settler takes this turn, as `advance_unit_serial`
/// asks for them. Returns how many it took.
fn sail_the_turn(ai: &AdvancedAi, g: &mut Game, settler: u32) -> usize {
    let mut steps = 0;
    while steps < 8 && ai.founding_voyage_step(g, 0, settler) {
        steps += 1;
    }
    steps
}

#[cfg(any())]
fn on_kupes_board_version_one_sails_alone_and_version_two_takes_the_warrior() {
    let (g, settler, warrior) = kupe_turn_1();
    let start = g.units[&settler].pos;
    let guard_start = g.units[&warrior].pos;
    assert!(g.is_embarked(&g.units[&settler]) && g.is_embarked(&g.units[&warrior]));

    // Off: the live failure, nothing moves.
    let mut off = g.clone();
    assert_eq!(sail_the_turn(&live_settler_ai(false), &mut off, settler), 0);
    assert_eq!(off.units[&settler].pos, start);

    // Version one: the Settler sails, the Warrior stays where it stood.
    let mut one = g.clone();
    assert!(sail_the_turn(&live_settler_ai(true), &mut one, settler) >= 2);
    let sailed_to = one.units[&settler].pos;
    assert!(
        one.wdist(sailed_to, start) >= 2,
        "{start:?} -> {sailed_to:?}"
    );
    assert_eq!(
        one.units[&warrior].pos, guard_start,
        "version one leaves the guard"
    );

    // Version two: the same voyage, and the Warrior sails with it.
    let mut two = g.clone();
    let mut ai = live_settler_ai(false);
    ai.enable_founding_voyage_2();
    ai.base.journal = crate::reasoning::Journal::recording();
    assert!(sail_the_turn(&ai, &mut two, settler) >= 2);
    let settler_at = two.units[&settler].pos;
    let warrior_at = two.units[&warrior].pos;
    assert_eq!(settler_at, sailed_to, "the voyage itself is version one's");
    assert_ne!(warrior_at, guard_start, "the Warrior moved");
    assert!(
        two.wdist(warrior_at, settler_at) <= 1,
        "the Warrior ends beside the Settler: {warrior_at:?} for {settler_at:?}"
    );
    assert!(ai
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .iter()
        .any(|thought| thought.detail.contains("founding-voyage-2:")));
}

#[cfg(any())]
fn version_two_leaves_a_land_start_and_a_seat_with_a_city_alone() {
    let mut ai = live_settler_ai(false);
    ai.enable_founding_voyage_2();
    // A Settler on dry land: no voyage, and its soldier is not touched.
    let (mut g, settler) = maori_at_sea(41_004);
    let home = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !g.rules.is_water(tile) && g.rules.is_passable(tile) && g.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .expect("fixture: dry land");
    g.relocate(settler, home);
    let before: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert!(!ai.founding_voyage_step(&mut g, 0, settler));
    let after: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert_eq!(before, after, "a land start is unchanged");
    // A seat that holds a city does not sail, at sea or not.
    let (mut g, settler) = maori_at_sea(41_004);
    let land = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && g.unit_ids_at(**pos).is_empty()
                && g.wdist(**pos, g.units[&settler].pos) >= 4
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: dry land away from the Settler");
    g.found_city_for(0, land, None);
    let before: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert!(!ai.founding_voyage_step(&mut g, 0, settler));
    let after: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert_eq!(before, after, "a seat with a city does not sail");
}

#[cfg(any())]
fn version_two_takes_the_soldier_on_the_fogged_sea_start_too() {
    for seed in [936_731u64, 41_004] {
        let (g, settler, _) = maori_in_the_fog(seed);
        let soldiers: Vec<u32> = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
            .collect();
        assert!(
            !soldiers.is_empty(),
            "fixture {seed}: a soldier starts at sea"
        );
        let mut ai = live_settler_ai(false);
        ai.enable_founding_voyage_2();
        let mut two = g.clone();
        assert!(sail_the_turn(&ai, &mut two, settler) >= 2, "seed {seed}");
        let at = two.units[&settler].pos;
        assert!(
            soldiers
                .iter()
                .any(|soldier| two.wdist(two.units[soldier].pos, at) <= 1),
            "seed {seed}: a soldier sails with the Settler"
        );
        // Version one leaves every soldier two or more plots behind.
        let mut one = g.clone();
        sail_the_turn(&live_settler_ai(true), &mut one, settler);
        let at = one.units[&settler].pos;
        assert!(
            soldiers
                .iter()
                .all(|soldier| one.wdist(one.units[soldier].pos, at) >= 2),
            "seed {seed}: version one sails alone"
        );
    }
}

#[cfg(any())]
fn founding_voyage_3_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers("founding-voyage-3", |ai| {
        ai.founding_voyage_3
    });
}

/// Seat p1 of hotseat check game `fast1-A-0802Z` (Kupe, 2026-11-28): the 37
/// plots it had revealed on turn 1, every one `TERRAIN_OCEAN`, as host offset
/// rows (row, first column, last column).
const FAST1_REVEALED: [(i32, i32, i32); 7] = [
    (12, 39, 42),
    (13, 38, 42),
    (14, 38, 43),
    (15, 37, 43),
    (16, 38, 43),
    (17, 38, 42),
    (18, 39, 42),
];

/// The land east of that start, as the table's six seats had seen it by turn
/// 15 (every seat's `tiles` records, columns 50 and on), as offset rows.
const FAST1_LAND: [(i32, i32, i32); 25] = [
    (20, 60, 62),
    (21, 57, 62),
    (22, 57, 63),
    (23, 56, 63),
    (24, 56, 63),
    (25, 56, 62),
    (26, 56, 59),
    (26, 61, 62),
    (27, 56, 59),
    (28, 56, 58),
    (29, 56, 57),
    (29, 63, 64),
    (30, 63, 65),
    (31, 55, 56),
    (31, 63, 64),
    (32, 55, 57),
    (33, 55, 56),
    (33, 58, 60),
    (34, 58, 62),
    (35, 57, 62),
    (36, 58, 64),
    (37, 58, 64),
    (38, 58, 64),
    (39, 59, 63),
    (40, 60, 63),
];

/// The `TERRAIN_COAST` plots among them. Seat p1 saw (54,23) on turn 6 from
/// (52,23), and turned west.
const FAST1_COAST: [(i32, i32, i32); 11] = [
    (15, 52, 52),
    (21, 56, 56),
    (22, 56, 56),
    (23, 54, 55),
    (24, 55, 55),
    (25, 55, 55),
    (26, 54, 55),
    (27, 55, 55),
    (28, 55, 55),
    (29, 52, 52),
    (30, 53, 53),
];

fn offset_rows(rows: &[(i32, i32, i32)]) -> Vec<Pos> {
    rows.iter()
        .flat_map(|&(y, first, last)| {
            (first..=last).map(move |x| crate::hex::offset_to_axial(x, y))
        })
        .collect()
}

/// What lies under the fog of the `fast1-A-0802Z` sea: the recorded land and
/// Coast east of the start, ocean everywhere else.
struct Fast1Sea {
    land: HashSet<Pos>,
    coast: HashSet<Pos>,
}

impl Fast1Sea {
    fn new() -> Self {
        Self {
            land: offset_rows(&FAST1_LAND).into_iter().collect(),
            coast: offset_rows(&FAST1_COAST).into_iter().collect(),
        }
    }

    /// Uncover every plot within two of `around` (the host showed seat p1
    /// (54,23) from (52,23)).
    fn reveal(&self, g: &mut Game, around: &[Pos]) {
        let seen: Vec<Pos> = around.iter().flat_map(|at| g.wdisk(*at, 2)).collect();
        for pos in seen {
            let Some(tile) = g.map.tiles.get_mut(&pos) else {
                continue;
            };
            tile.terrain = if self.land.contains(&pos) {
                crate::name!("grassland")
            } else if self.coast.contains(&pos) {
                crate::name!("coast")
            } else {
                crate::name!("ocean")
            };
            g.players[0].explored.insert(pos);
        }
    }
}

/// That seat's turn-1 board: the Small map (74 x 46), the 37 ocean plots and
/// fog everywhere else, the Settler embarked at (40,15) and the Warrior at
/// (39,15) with their 4 moves, no city.
fn fast1_turn_1() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 74, 46, 20_261_128, 250, 0, false);
    g.players[0].civ = "Maori".to_string();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    std::sync::Arc::make_mut(&mut g.rules).enable_unknown_terrain();
    let revealed = offset_rows(&FAST1_REVEALED);
    assert_eq!(revealed.len(), 37);
    let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in positions {
        let seen = revealed.contains(&pos);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        if seen {
            tile.terrain = crate::name!("ocean");
        } else {
            tile.terrain = crate::name!("unknown");
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
    }
    let settler = g.spawn_test_unit("settler", 0, crate::hex::offset_to_axial(40, 15));
    let warrior = g.spawn_test_unit("warrior", 0, crate::hex::offset_to_axial(39, 15));
    for uid in [settler, warrior] {
        let unit = g.units.get_mut(&uid).unwrap();
        unit.moves_left = 4.0;
        unit.acted = false;
        unit.moved = false;
    }
    g.players[0].explored = revealed.iter().copied().collect();
    (g, settler, warrior)
}

/// Sail `turns` turns of the `fast1-A-0802Z` sea until the Settler stands on
/// land. The decider plans each frame on the board it was given; the fog
/// lifts after each frame around every plot either unit passed, and a turn
/// has at most three frames (the seat's `replan_frame_limit` 2). Returns the
/// Settler's host offset plot at each turn's end and whether it landed.
fn sail_fast1(ai: &AdvancedAi, turns: u32) -> (Vec<(i32, i32)>, bool) {
    sail(ai, &Fast1Sea::new(), turns)
}

/// [`sail_fast1`] on any sea.
fn sail(ai: &AdvancedAi, sea: &Fast1Sea, turns: u32) -> (Vec<(i32, i32)>, bool) {
    let (mut g, settler, warrior) = fast1_turn_1();
    let mut trail = Vec::new();
    for _ in 0..turns {
        for uid in [settler, warrior] {
            let unit = g.units.get_mut(&uid).unwrap();
            unit.moves_left = 4.0;
            unit.acted = false;
            unit.moved = false;
        }
        for _frame in 0..3 {
            let mut passed = vec![g.units[&settler].pos, g.units[&warrior].pos];
            for _ in 0..8 {
                if !ai.founding_voyage_step(&mut g, 0, settler) {
                    break;
                }
                passed.push(g.units[&settler].pos);
                passed.push(g.units[&warrior].pos);
            }
            sea.reveal(&mut g, &passed);
            if passed.len() == 2 || !g.is_embarked(&g.units[&settler]) {
                break;
            }
        }
        let at = g.units[&settler].pos;
        trail.push(crate::hex::axial_to_offset(at.0, at.1));
        if !g.is_embarked(&g.units[&settler]) {
            return (trail, true);
        }
    }
    (trail, false)
}

/// The live failure on that sea: version two never lands in ten turns and
/// turns back west by two columns or more on the way (the live seat: from 52
/// on turn 6 to 44 on turn 9); version three holds its line east, never
/// losing a column, and lands within six turns.
#[cfg(any())]
fn on_the_fast1_sea_version_two_turns_back_and_version_three_lands() {
    let mut two = live_settler_ai(false);
    two.enable_founding_voyage_2();
    let (two_trail, two_landed) = sail_fast1(&two, 10);

    let mut three = live_settler_ai(false);
    three.enable_founding_voyage_2();
    three.enable_founding_voyage_3();
    three.base.journal = crate::reasoning::Journal::recording();
    let (trail, landed) = sail_fast1(&three, 10);

    assert!(!two_landed, "version two (the live seat): {two_trail:?}");
    let mut furthest = i32::MIN;
    let mut turned_back = false;
    for &(x, _) in &two_trail {
        furthest = furthest.max(x);
        turned_back |= furthest - x >= 2;
    }
    assert!(turned_back, "version two doubles back: {two_trail:?}");

    assert!(
        landed && trail.len() <= 6,
        "version three lands by turn 6: {trail:?}"
    );
    for pair in trail.windows(2) {
        assert!(
            pair[1].0 >= pair[0].0,
            "never a column back west: {trail:?}"
        );
    }
    let lines: Vec<String> = three
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .iter()
        .map(|thought| thought.detail.clone())
        .collect();
    assert!(lines
        .iter()
        .any(|line| line.contains("founding-voyage-3: ")));
}

/// On a sea with no land at all the line holds past the point it aimed at
/// (the quarter column on the middle row): every turn ends further east than
/// the last, and the Settler is twenty-five columns on by turn 10. Aiming
/// afresh at that point every step would turn it round there, version one's
/// boxing again.
#[cfg(any())]
fn version_three_sails_on_past_its_aim_on_open_sea() {
    let open = Fast1Sea {
        land: HashSet::new(),
        coast: HashSet::new(),
    };
    let mut three = live_settler_ai(false);
    three.enable_founding_voyage_3();
    let (trail, landed) = sail(&three, &open, 10);
    assert!(!landed);
    let mut east = 0;
    let mut last = 40;
    for &(x, _) in &trail {
        // The short way round the 74-column cylinder.
        let step = (x - last + 37).rem_euclid(74) - 37;
        assert!(step >= 0, "never a column back west: {trail:?}");
        east += step;
        last = x;
    }
    assert!(east >= 25, "{east} columns east in ten turns: {trail:?}");
}

/// The heading each of tonight's five Kupe starts sets out on (civ6 offset,
/// the Small map, 74 x 46): toward the nearer quarter column and the middle
/// row, the side where that seat's land lay.
#[cfg(any())]
fn version_three_sets_out_toward_the_nearer_quarter_column() {
    let g = Game::new_full(2, 74, 46, 20_261_128, 250, 0, false);
    assert!(g.map.wraps_east_west());
    // (start, east, north) where its land was found or seen.
    for ((x, y), east, north) in [
        ((40, 15), true, true),  // fast1-A-0802Z: land east, at (56,23)
        ((39, 22), true, true),  // live-6p-20261128T0446Zd: (55,22)
        ((72, 19), false, true), // crash-h3-explore: landed at (64,21)
        ((43, 8), true, true),   // playcopy-64bf-1218Z: landed at (45,19)
        ((33, 9), false, true),  // crash-p3-ft: landed at (34,17)
    ] {
        let (dx, dy) = AdvancedAi::voyage_first_heading(&g, crate::hex::offset_to_axial(x, y));
        assert_eq!(dx > 0.0, east, "({x},{y}): {dx:.2},{dy:.2}");
        assert_eq!(dy > 0.0, north, "({x},{y}): {dx:.2},{dy:.2}");
        assert!((dx * dx + dy * dy - 1.0).abs() < 1e-9);
    }
    // Within the polar rows a heading that points there turns back.
    let ((_, dy), turned) =
        AdvancedAi::voyage_turned_at_the_pole(&g, crate::hex::offset_to_axial(40, 43), (0.6, 0.8));
    assert!(turned && dy < 0.0);
    let (_, turned) =
        AdvancedAi::voyage_turned_at_the_pole(&g, crate::hex::offset_to_axial(40, 20), (0.6, 0.8));
    assert!(!turned);
}

/// Coast seen behind the heading draws the Settler (Coast lies at most four
/// plots from land); version two sails on toward its middle.
#[cfg(any())]
fn version_three_sails_for_a_coast_it_sees() {
    let (g, settler, _) = fast1_turn_1();
    let start = g.units[&settler].pos;
    // A Coast plot at the fog's edge three plots west of the start.
    let coast = crate::hex::offset_to_axial(37, 15);
    let mut g = g;
    g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    let before = g.wdist(start, coast);

    let mut two_ai = live_settler_ai(false);
    two_ai.enable_founding_voyage_2();
    let mut two = g.clone();
    assert!(two_ai.founding_voyage_step(&mut two, 0, settler));
    assert!(
        two.wdist(two.units[&settler].pos, coast) >= before,
        "version two sails away from the coast"
    );

    let mut three_ai = live_settler_ai(false);
    three_ai.enable_founding_voyage_3();
    three_ai.base.journal = crate::reasoning::Journal::recording();
    let mut three = g.clone();
    assert!(three_ai.founding_voyage_step(&mut three, 0, settler));
    assert!(
        three.wdist(three.units[&settler].pos, coast) < before,
        "version three sails for the coast"
    );
    assert!(three_ai
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .iter()
        .any(|thought| thought.detail.contains("founding-voyage-3: ")
            && thought.detail.contains("Coast")));
}

/// Land once seen is sailed for, however the heading points: a Settler six
/// plots east of a known shore turns back and lands on it within two turns.
#[cfg(any())]
fn version_three_sails_back_for_land_it_has_seen() {
    let (mut g, settler, warrior) = fast1_turn_1();
    // Known land six plots west of the Settler, and the water between known.
    let shore = crate::hex::offset_to_axial(34, 15);
    let between: Vec<Pos> = (35..=37)
        .map(|x| crate::hex::offset_to_axial(x, 15))
        .collect();
    g.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("grassland");
    for pos in &between {
        g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("ocean");
    }
    let mut two_ai = live_settler_ai(false);
    two_ai.enable_founding_voyage_2();
    let mut two = g.clone();
    sail_the_turn(&two_ai, &mut two, settler);
    assert!(
        two.wdist(two.units[&settler].pos, shore) > 6,
        "version two sails on away from the land"
    );

    let mut three_ai = live_settler_ai(false);
    three_ai.enable_founding_voyage_3();
    let mut landed = false;
    for _ in 0..2 {
        for uid in [settler, warrior] {
            let unit = g.units.get_mut(&uid).unwrap();
            unit.moves_left = 4.0;
            unit.acted = false;
            unit.moved = false;
        }
        sail_the_turn(&three_ai, &mut g, settler);
        if g.units[&settler].pos == shore {
            landed = true;
            break;
        }
    }
    assert!(landed, "version three lands on the shore it saw");
}

/// A land start and a seat with a city are untouched, as in version two.
#[cfg(any())]
fn version_three_leaves_a_land_start_and_a_seat_with_a_city_alone() {
    let mut ai = live_settler_ai(false);
    ai.enable_founding_voyage_3();
    let (mut g, settler) = maori_at_sea(41_004);
    let home = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !g.rules.is_water(tile) && g.rules.is_passable(tile) && g.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .expect("fixture: dry land");
    g.relocate(settler, home);
    let before: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert!(!ai.founding_voyage_step(&mut g, 0, settler));
    assert!(ai.founding_voyage_heading.get().is_none());
    let after: Vec<(u32, Pos)> = g
        .player_unit_ids(0)
        .into_iter()
        .map(|uid| (uid, g.units[&uid].pos))
        .collect();
    assert_eq!(before, after, "a land start is unchanged");

    let (mut g, settler, _) = fast1_turn_1();
    assert!(ai.founding_voyage_step(&mut g, 0, settler));
    assert!(
        ai.founding_voyage_heading.get().is_some(),
        "the voyage set a heading"
    );
    let land = crate::hex::offset_to_axial(60, 30);
    g.map.tiles.get_mut(&land).unwrap().terrain = crate::name!("grassland");
    g.found_city_for(0, land, None);
    let at = g.units[&settler].pos;
    assert!(!ai.founding_voyage_step(&mut g, 0, settler));
    assert_eq!(
        g.units[&settler].pos, at,
        "a seat with a city does not sail"
    );
    assert!(
        ai.founding_voyage_heading.get().is_none(),
        "and forgets its heading"
    );
}
