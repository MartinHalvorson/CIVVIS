use super::*;
use crate::ai::advanced::objective_board::TaskForce;
use crate::ai::Ai;
use crate::game::Game;
use crate::name;

/// A flat grassland board of `capitals.len()` empires, every starting unit
/// cleared, the map explored and everyone met, nobody at war, turn 60. (The
/// objective board's test board.)
fn flat_board(seed: u64, capitals: &[Pos]) -> Game {
    flat_board_with(seed, capitals, false)
}

/// [`flat_board`], with a barbarian seat when `barbarians` (its camps
/// cleared).
fn flat_board_with(seed: u64, capitals: &[Pos], barbarians: bool) -> Game {
    let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, barbarians);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    for pid in 0..capitals.len() {
        for other in 0..capitals.len() {
            if pid != other {
                game.players[pid].met.insert(other);
            }
        }
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.at_war.clear();
    game.turn = 60;
    game.current = 0;
    game
}

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a.min(b), a.max(b)));
}

fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    uid
}

fn gene_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_defend_force_holds_the_city_2();
    ai
}

/// Our city at (8,8), theirs at (28,8), at war.
fn front() -> (Game, Pos) {
    let city = at(8, 8);
    let mut g = flat_board(11, &[city, at(28, 8)]);
    war(&mut g, 0, 1);
    (g, city)
}

/// A free ring tile of `city` on the side of `toward`.
fn ring_tile_toward(g: &Game, city: Pos, toward: Pos) -> Pos {
    g.nbrs(city)
        .into_iter()
        .min_by_key(|tile| (g.wdist(*tile, toward), *tile))
        .unwrap()
}

#[test]
fn a_shooter_swaps_into_the_centre() {
    let (mut g, city) = front();
    let warrior = spawn(&mut g, "warrior", 0, city);
    let beside = ring_tile_toward(&g, city, at(12, 8));
    let archer = spawn(&mut g, "archer", 0, beside);
    spawn(&mut g, "swordsman", 1, at(11, 8));
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(g.units[&archer].pos, city, "the archer took the centre");
    assert_eq!(g.units[&warrior].pos, beside, "the warrior took its tile");
    let posts = &ai.defend_hold_plan.posts;
    assert_eq!(posts[&archer].role, HoldRole::Centre);
    assert_eq!(posts[&warrior].role, HoldRole::Ring);
    assert!(ai.defend_hold_holds(g.city_at(city).unwrap()));
}

#[test]
fn the_ring_tiles_the_enemy_melee_reaches_are_blocked() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let west: Vec<u32> = [at(7, 7), at(7, 9), at(6, 8)]
        .into_iter()
        .map(|pos| spawn(&mut g, "spearman", 0, pos))
        .collect();
    let enemies: Vec<u32> = [at(10, 7), at(11, 8), at(10, 9)]
        .into_iter()
        .map(|pos| spawn(&mut g, "swordsman", 1, pos))
        .collect();
    // The ring tiles an enemy swordsman can stand on next turn, read before
    // anyone moves.
    let reach: BTreeSet<Pos> = enemies
        .iter()
        .flat_map(|uid| g.threat_reach(*uid))
        .collect();
    let threatened: Vec<Pos> = g
        .nbrs(city)
        .into_iter()
        .filter(|tile| reach.contains(tile))
        .collect();
    assert!(threatened.len() >= 2, "the board threatens the east ring");
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let ring_posts: Vec<Pos> = west
        .iter()
        .filter_map(|uid| ai.defend_hold_plan.posts.get(uid))
        .filter(|post| post.role == HoldRole::Ring)
        .map(|post| post.at)
        .collect();
    // The two spearmen on the west ring can each reach an east tile this
    // turn; the third, two tiles west, cannot.
    assert!(
        ring_posts.len() >= 2,
        "the spearmen in reach block the threatened ring: {ring_posts:?} of {threatened:?}"
    );
    for tile in &ring_posts {
        assert!(
            threatened.contains(tile),
            "a block stands where the enemy can reach"
        );
        assert!(g.unit_ids_at(*tile).iter().any(|id| west.contains(id)));
    }
}

#[test]
fn a_post_its_expected_cost_would_kill_is_left_open() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let wounded = spawn(&mut g, "warrior", 0, at(6, 8));
    g.units.get_mut(&wounded).unwrap().hp = 5;
    for pos in [at(10, 7), at(10, 8), at(10, 9), at(11, 8)] {
        spawn(&mut g, "swordsman", 1, pos);
    }
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_ne!(
        ai.defend_hold_plan
            .posts
            .get(&wounded)
            .map(|post| post.role),
        Some(HoldRole::Ring),
        "a 5-hp warrior is not posted on the ring"
    );
}

#[test]
fn the_centre_melee_strikes_only_without_leaving() {
    // A full-health swordsman beside the walls: no blow of the warrior can
    // kill it, so the warrior strikes and stays.
    let (mut g, city) = front();
    let warrior = spawn(&mut g, "warrior", 0, city);
    let tile = ring_tile_toward(&g, city, at(12, 8));
    let enemy = spawn(&mut g, "warrior", 1, tile);
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_plan.posts[&warrior].role, HoldRole::Centre);
    assert_eq!(ai.defend_hold_step(&mut g, 0, warrior), Some(true));
    assert_eq!(g.units[&warrior].pos, city, "the blow did not carry it out");
    assert!(g.units[&enemy].hp < 100);
    // A wounded one would die and draw the warrior out: with nobody to
    // refill the centre, no blow.
    let (mut g, city) = front();
    let warrior = spawn(&mut g, "warrior", 0, city);
    let tile = ring_tile_toward(&g, city, at(12, 8));
    let enemy = spawn(&mut g, "warrior", 1, tile);
    g.units.get_mut(&enemy).unwrap().hp = 5;
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let _ = ai.defend_hold_step(&mut g, 0, warrior);
    assert_eq!(g.units[&warrior].pos, city, "no refill, so no killing blow");
    assert_eq!(g.units[&enemy].hp, 5);
}

#[test]
fn every_unit_holds_one_post_and_no_tile_two() {
    let (mut g, city) = front();
    let second = at(8, 14);
    g.found_city_for(0, second, None);
    for pos in [
        city,
        at(7, 9),
        at(9, 9),
        at(6, 8),
        second,
        at(7, 13),
        at(9, 13),
    ] {
        spawn(&mut g, "spearman", 0, pos);
    }
    spawn(&mut g, "archer", 0, at(8, 11));
    for pos in [at(11, 8), at(11, 9), at(11, 14), at(11, 13)] {
        spawn(&mut g, "swordsman", 1, pos);
    }
    let mut ai = gene_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_plan.cities.len(), 2, "both cities are held");
    let mut tiles = BTreeSet::new();
    for (uid, post) in &ai.defend_hold_plan.posts {
        if post.role != HoldRole::March {
            assert!(tiles.insert(post.at), "no two posts share {:?}", post.at);
        }
        assert_eq!(g.units[uid].pos, post.at, "each unit stands on its post");
    }
}

// ----------------------------------------------------------------------
// Version two.
// ----------------------------------------------------------------------

fn v2_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_defend_force_holds_the_city_2();
    ai
}

#[test]
fn a_city_founded_after_posts_were_drawn_keeps_its_escort_under_naval_fire() {
    let mut g = flat_board_with(11, &[at(3, 8), at(28, 8)], true);
    let barbarians = g.barb_pid.unwrap();
    let centre = at(8, 8);
    let ship = at(9, 8);
    g.map.tiles.get_mut(&ship).unwrap().terrain = name!("coast");
    let escort = spawn(&mut g, "heavy_chariot", 0, centre);
    let settler = spawn(&mut g, "settler", 0, centre);
    g.units.get_mut(&escort).unwrap().hp = 72;
    let raider = spawn(&mut g, "quadrireme", barbarians, ship);
    g.units.get_mut(&raider).unwrap().moves_left = 0.0;
    let mut ai = v2_on();
    ai.settler_guards.insert(settler, escort);
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_step(&mut g, 0, escort), None);
    g.found_city_for(0, centre, None);
    assert_eq!(ai.defend_hold_step(&mut g, 0, escort), None);
    g.remove_unit(settler);
    assert_eq!(ai.defend_hold_step(&mut g, 0, escort), Some(false));
    assert_eq!(g.units[&escort].pos, centre);
    assert!(ai.defend_hold_plan.posts.is_empty());
    assert!(ai.defend_hold_plan.cities.is_empty());
}

/// The nearest unit that can take the city is found in one pass over its
/// surroundings: a ship counts while it can close with the city, however near
/// it lies.
#[test]
fn a_ship_that_cannot_close_with_the_city_does_not_hide_the_soldier_behind_it() {
    let (mut g, centre) = front();
    let beside = at(9, 8);
    let ship = at(10, 8);
    for pos in [beside, ship] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
    }
    spawn(&mut g, "warrior", 0, centre);
    spawn(&mut g, "galley", 1, ship);
    let ai = v2_on();
    let within = |g: &Game| -> Vec<i32> {
        (1..=HOLD_ENEMY_RADIUS)
            .filter(|radius| ai.capturer_within(g, 0, centre, *radius))
            .collect()
    };
    let nearest = |g: &Game| ai.nearest_capturer(g, 0, centre, HOLD_ENEMY_RADIUS);
    assert_eq!(nearest(&g), Some(2));
    assert_eq!(within(&g), vec![2, 3, 4, 5, 6]);
    g.map.tiles.get_mut(&beside).unwrap().terrain = name!("grassland");
    assert_eq!(nearest(&g), None);
    assert!(ai.held_cities_v2(&g, 0).is_empty());
    spawn(&mut g, "swordsman", 1, at(11, 8));
    assert_eq!(nearest(&g), Some(3));
    assert_eq!(within(&g), vec![3, 4, 5, 6]);
    let cid = g.city_at(centre).unwrap();
    assert_eq!(ai.held_cities_v2(&g, 0), vec![(cid, centre)]);
}

#[test]
fn an_exposed_coastal_shooter_can_still_fire_from_the_centre() {
    let (mut g, centre) = front();
    let ship = at(9, 8);
    g.map.tiles.get_mut(&ship).unwrap().terrain = name!("coast");
    let archer = spawn(&mut g, "archer", 0, centre);
    let galley = spawn(&mut g, "galley", 1, ship);
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_step(&mut g, 0, archer), Some(true));
    assert_eq!(g.units[&archer].pos, centre);
    assert!(g.units.get(&galley).is_none_or(|unit| unit.hp < 100));
}

#[test]
fn an_approaching_galley_only_binds_an_exposed_damaged_centre_in_reach() {
    let (mut g, centre) = front();
    let beside = at(9, 8);
    let ship = at(10, 8);
    for pos in [beside, ship] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
    }
    let cid = g.city_at(centre).unwrap();
    let warrior = spawn(&mut g, "warrior", 0, centre);
    let spare = spawn(&mut g, "spearman", 0, at(7, 8));
    spawn(&mut g, "galley", 1, ship);
    let ai = v2_on();
    assert_eq!(ai.coastal_garrison_post(&g, 0, warrior), None);
    g.cities.get_mut(&cid).unwrap().hp = 41;
    let post = ai.coastal_garrison_post(&g, 0, warrior).unwrap();
    assert_eq!(
        (post.city, post.at, post.role),
        (cid, centre, HoldRole::Centre)
    );
    assert_eq!(ai.coastal_garrison_post(&g, 0, spare), None);
    g.cities.get_mut(&cid).unwrap().wall_hp = 50;
    assert_eq!(ai.coastal_garrison_post(&g, 0, warrior), None);
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    g.map.tiles.get_mut(&beside).unwrap().terrain = name!("grassland");
    assert_eq!(ai.coastal_garrison_post(&g, 0, warrior), None);
}

#[test]
fn barbarians_form_no_hold_under_version_two() {
    let city = at(8, 8);
    let build = || {
        let mut g = flat_board_with(11, &[city, at(28, 8)], true);
        let barbarian = g.barb_pid.expect("a barbarian seat");
        spawn(&mut g, "warrior", 0, city);
        spawn(&mut g, "spearman", 0, at(7, 9));
        {
            let beside = ring_tile_toward(&g, city, at(12, 8));
            spawn(&mut g, "horseman", barbarian, beside)
        };
        g
    };
    let mut g = build();
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert!(
        ai.defend_hold_plan.cities.is_empty(),
        "a raider is no capturer"
    );
    assert!(ai.defend_hold_plan.posts.is_empty());
}

#[test]
fn no_ring_until_the_city_can_fall() {
    // One swordsman three tiles out against a full-health city: no fall
    // within two enemy turns, so the spearmen stand ready off the ring.
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let west: Vec<u32> = [at(7, 7), at(7, 9)]
        .into_iter()
        .map(|pos| spawn(&mut g, "spearman", 0, pos))
        .collect();
    spawn(&mut g, "swordsman", 1, at(11, 8));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    for uid in &west {
        let post = &ai.defend_hold_plan.posts[uid];
        assert_ne!(post.role, HoldRole::Ring, "no ring post before it matters");
        assert!(g.wdist(post.at, city) <= 2, "it stands ready within two");
    }
}

#[test]
fn the_ring_forms_once_a_capturer_stands_beside_the_city() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let spearmen: Vec<u32> = [at(7, 7), at(7, 9)]
        .into_iter()
        .map(|pos| spawn(&mut g, "spearman", 0, pos))
        .collect();
    let beside = ring_tile_toward(&g, city, at(12, 8));
    spawn(&mut g, "warrior", 1, beside);
    spawn(&mut g, "warrior", 1, at(11, 7));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let ring = spearmen
        .iter()
        .filter(|uid| ai.defend_hold_plan.posts[*uid].role == HoldRole::Ring)
        .count();
    assert!(
        ring >= 1,
        "a capturer beside the centre: the ring is posted"
    );
}

#[test]
fn an_outclassed_ring_takes_no_soldier_one_blow_removes() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let warriors: Vec<u32> = [at(7, 7), at(7, 9)]
        .into_iter()
        .map(|pos| spawn(&mut g, "warrior", 0, pos))
        .collect();
    let beside = ring_tile_toward(&g, city, at(12, 8));
    spawn(&mut g, "tank", 1, beside);
    spawn(&mut g, "tank", 1, at(11, 7));
    spawn(&mut g, "tank", 1, at(11, 9));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    for uid in &warriors {
        assert_ne!(
            ai.defend_hold_plan.posts.get(uid).map(|post| post.role),
            Some(HoldRole::Ring),
            "a warrior is not posted beside tanks"
        );
    }
}

#[test]
fn a_full_ring_is_posted_whatever_the_odds() {
    // Six warriors on the six ring tiles, two tanks three tiles out: each
    // warrior dies to one blow, but a full ring stops the capture this turn.
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let ring: Vec<Pos> = g.nbrs(city).into_iter().collect();
    let warriors: Vec<u32> = ring
        .iter()
        .map(|tile| spawn(&mut g, "warrior", 0, *tile))
        .collect();
    spawn(&mut g, "tank", 1, at(11, 8));
    spawn(&mut g, "tank", 1, at(11, 9));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let posted = warriors
        .iter()
        .filter(|uid| {
            ai.defend_hold_plan.posts.get(*uid).map(|post| post.role) == Some(HoldRole::Ring)
        })
        .count();
    // Without the full-ring rule no warrior beside a tank would be posted
    // (see `an_outclassed_ring_takes_no_soldier_one_blow_removes`); every
    // threatened tile is a warrior's, so all of them are.
    assert!(posted >= 2, "the threatened ring is held in full: {posted}");
}

#[test]
fn a_civilians_guard_keeps_guarding() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let guard = spawn(&mut g, "spearman", 0, at(7, 9));
    spawn(&mut g, "builder", 0, at(7, 9));
    {
        let beside = ring_tile_toward(&g, city, at(12, 8));
        spawn(&mut g, "swordsman", 1, beside)
    };
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert!(!ai.defend_hold_plan.posts.contains_key(&guard));
    assert_eq!(g.units[&guard].pos, at(7, 9));
}

#[test]
fn the_positions_plan_leaves_this_turns_posts_alone() {
    let (mut g, city) = front();
    let warrior = spawn(&mut g, "warrior", 0, city);
    {
        let beside = ring_tile_toward(&g, city, at(12, 8));
        spawn(&mut g, "swordsman", 1, beside)
    };
    let mut ai = v2_on();
    ai.preview_hold_members(&g, 0);
    assert!(ai.defend_hold_member_v2(warrior));
    // Version one leaves the planner as it was.
    let mut ai = gene_on();
    ai.disable_defend_force_holds_the_city_2();
    ai.preview_hold_members(&g, 0);
    assert!(!ai.defend_hold_member_v2(warrior));
    assert!(ai.defend_hold_members.is_empty());
}

/// A Defend task force for our city, holding `units`.
fn defended_by(ai: &mut AdvancedAi, g: &Game, city: Pos, units: Vec<u32>) {
    let cid = g.city_at(city).expect("our city");
    ai.objective_board_state.forces.push(TaskForce {
        id: 1,
        objective_key: ObjectiveKey::Defend(cid),
        domain: ForceDomain::Land,
        units,
        rally: city,
        doctrine_state: ForcePosture::Engage,
        aimed_at: city,
        formed: g.turn,
    });
}

#[test]
fn a_soldier_turns_away_marches_to_the_threatened_city() {
    // civvis-t12-20261221T055338Z, turns 74-79: a force of eleven was drawn to
    // Mbanza Mbata, none within a turn's walk, and stood five to nine tiles
    // off until the city fell.
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let far = at(15, 8);
    let spear = spawn(&mut g, "spearman", 0, far);
    let bow = spawn(&mut g, "archer", 0, at(15, 10));
    let bow_far = g.units[&bow].pos;
    let beside = ring_tile_toward(&g, city, at(4, 8));
    spawn(&mut g, "swordsman", 1, beside);
    let mut ai = v2_on();
    defended_by(&mut ai, &g, city, vec![spear, bow]);
    let mut before = [g.wdist(far, city), g.wdist(bow_far, city)];
    assert!(
        before.iter().all(|tiles| *tiles > 4),
        "neither can arrive now"
    );
    for _ in 0..2 {
        ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
        let after = [spear, bow].map(|uid| g.wdist(g.units[&uid].pos, city));
        for (was, now) in before.iter().zip(after) {
            assert!(now < *was, "it walks towards the city: {was} then {now}");
        }
        assert_eq!(ai.defend_hold_plan.posts[&spear].at, g.units[&spear].pos);
        before = after;
        g.turn += 1;
        for uid in [spear, bow] {
            let moves = g.unit_max_moves(uid);
            let unit = g.units.get_mut(&uid).unwrap();
            unit.moves_left = moves;
            unit.acted = false;
        }
    }
}

// ----------------------------------------------------------------------
// Paired posed defences: off, version one and version two, on the same boards.
// ----------------------------------------------------------------------

/// The defence genes the live Gran Colombia seat armed on 2026-11-12
/// (`~/.civvis-live-force-on`), on top of the deployment genome. A tag this
/// build does not carry is skipped.
const LIVE_DEFENCE: &[&str] = &[
    "anvil",
    "anvil-follows-the-defense",
    "anvil-garrisons-its-melee",
    "anvil-spares-the-one-blow",
    "battle-planner-2",
    "capital-defense-holds",
    "capture-holds-the-ring",
    "city-strike-takes-the-gun",
    "city-under-fire-ranks-first",
    "counter-out-of-reach-takes-the-weak",
    "defence-holds-under-fire",
    "defenders-hold-the-walls",
    "every-shooter-at-the-walls",
    "garrison-before-the-surprise",
    "garrison-under-fire",
    "guns-stay-out-of-reach",
    "retainers-garrison-the-short-cities",
    "ring-fires-on-the-city",
    "shared-danger",
    "siege-at-the-walls-dies-first",
    "siege-holds-a-breach",
    "threatened-city-buys-its-defender-2",
    "war-defense-spends-the-runway",
    "war-reinforcement",
    "wall-sortie-skips-the-encampment",
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Arm {
    v1: bool,
    v2: bool,
}

const ARMS: [(&str, Arm); 3] = [
    (
        "off",
        Arm {
            v1: false,
            v2: false,
        },
    ),
    (
        "v1",
        Arm {
            v1: true,
            v2: false,
        },
    ),
    (
        "v2",
        Arm {
            v1: false,
            v2: true,
        },
    ),
];

fn our_seat(arm: Arm) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_engine_repairs();
    for tag in LIVE_DEFENCE {
        if let Some(gene) = crate::ai::gene(tag) {
            (gene.enable)(&mut ai);
        }
    }
    ai.disable_defend_force_holds_the_city_2();
    if arm.v2 {
        ai.enable_defend_force_holds_the_city_2();
    }
    ai
}

fn attacker_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.apply_gene_ledger();
    ai.retarget_against(VictoryTarget::Domination, 0);
    ai
}

/// Whether `pos` lies east of `of` (a larger offset column).
fn east_of(pos: Pos, of: Pos) -> bool {
    crate::hex::axial_to_offset(pos.0, pos.1).0 > crate::hex::axial_to_offset(of.0, of.1).0
}

/// The board sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Set {
    /// #5198's 96 boards: ancient garrisons, 1-3 soldiers beside the front
    /// city, 3-6 ancient attackers.
    Light,
    /// A real force: medieval garrisons, 4-8 mixed soldiers about the front
    /// city, 5-8 medieval and Renaissance attackers.
    Force,
    /// Peace with the rival; 3-5 barbarian raiders about the front city,
    /// two Builders working beside it.
    Raiders,
    /// Medieval defenders against 5-8 industrial and modern attackers.
    Outclassed,
}

/// What a board set fields: our garrisons, our soldiers about the front
/// city and how many, the attackers, how many, and how far out.
struct Mix {
    garrison: &'static [&'static str],
    own: &'static [&'static str],
    theirs: &'static [&'static str],
    extra: (i32, i32),
    attackers: (i32, i32),
    near: i32,
    far: i32,
}

fn mix(set: Set) -> Mix {
    match set {
        Set::Light => Mix {
            garrison: &["warrior", "slinger", "archer", "spearman", "warrior"],
            own: &["warrior", "archer", "spearman", "horseman", "slinger"],
            theirs: &[
                "swordsman",
                "horseman",
                "archer",
                "spearman",
                "catapult",
                "warrior",
                "swordsman",
            ],
            extra: (1, 3),
            attackers: (3, 6),
            near: 2,
            far: 3,
        },
        Set::Force => Mix {
            garrison: &[
                "crossbowman",
                "pikeman",
                "man_at_arms",
                "archer",
                "spearman",
            ],
            own: &[
                "crossbowman",
                "pikeman",
                "man_at_arms",
                "knight",
                "swordsman",
                "archer",
                "spearman",
                "horseman",
            ],
            theirs: &[
                "knight",
                "crossbowman",
                "pikeman",
                "man_at_arms",
                "trebuchet",
                "musketman",
                "bombard",
                "cuirassier",
            ],
            extra: (4, 8),
            attackers: (5, 8),
            near: 2,
            far: 4,
        },
        Set::Raiders => Mix {
            garrison: &["warrior", "archer", "spearman", "slinger"],
            own: &["warrior", "archer", "spearman", "horseman"],
            theirs: &["warrior", "spearman", "horseman", "archer", "warrior"],
            extra: (1, 3),
            attackers: (3, 5),
            near: 2,
            far: 4,
        },
        Set::Outclassed => Mix {
            garrison: &["crossbowman", "pikeman", "musketman", "man_at_arms"],
            own: &[
                "crossbowman",
                "pikeman",
                "musketman",
                "man_at_arms",
                "knight",
                "archer",
            ],
            theirs: &[
                "line_infantry",
                "cavalry",
                "infantry",
                "artillery",
                "machine_gun",
                "field_cannon",
                "tank",
            ],
            extra: (3, 6),
            attackers: (5, 8),
            near: 2,
            far: 4,
        },
    }
}

/// One posed defence: two cities of ours, a garrison in each, soldiers
/// around the front city, and an attacking force east of it (the rival at
/// war, or barbarians at peace with the rival).
fn posed(seed: u64, set: Set) -> Game {
    let mut rng = crate::rng::Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5eed);
    let capital = at(8, 6);
    let raiders = set == Set::Raiders;
    let mut g = flat_board_with(seed, &[capital, at(29, 8)], raiders);
    let second = at(8 + rng.randint(-1, 1), 13 + rng.randint(0, 2));
    g.found_city_for(0, second, None);
    let attacker = if raiders {
        g.barb_pid.expect("a barbarian seat")
    } else {
        war(&mut g, 0, 1);
        1
    };
    let ours = [capital, second];
    let front = rng.below(2);
    let Mix {
        garrison,
        own,
        theirs,
        extra,
        attackers,
        near,
        far,
    } = mix(set);
    for city in ours {
        spawn(&mut g, garrison[rng.below(garrison.len())], 0, city);
    }
    let free = |g: &Game, pos: Pos| {
        g.map.get(pos).is_some() && g.city_at(pos).is_none() && g.unit_ids_at(pos).is_empty()
    };
    let ring = |g: &Game, centre: Pos, lo: i32, hi: i32| -> Vec<Pos> {
        g.wdisk(centre, hi)
            .into_iter()
            .filter(|pos| g.wdist(*pos, centre) >= lo && free(g, *pos))
            .collect()
    };
    for _ in 0..rng.randint(extra.0, extra.1) {
        let tiles = ring(&g, ours[front], 1, 3);
        if tiles.is_empty() {
            break;
        }
        let pos = tiles[rng.below(tiles.len())];
        spawn(&mut g, own[rng.below(own.len())], 0, pos);
    }
    if raiders {
        for _ in 0..2 {
            let tiles = ring(&g, ours[front], 1, 2);
            if let Some(pos) = tiles.get(rng.below(tiles.len().max(1))) {
                spawn(&mut g, "builder", 0, *pos);
            }
        }
    }
    for _ in 0..rng.randint(attackers.0, attackers.1) {
        let tiles: Vec<Pos> = ring(&g, ours[front], near, far)
            .into_iter()
            .filter(|pos| east_of(*pos, ours[front]))
            .collect();
        if tiles.is_empty() {
            break;
        }
        let pos = tiles[rng.below(tiles.len())];
        spawn(&mut g, theirs[rng.below(theirs.len())], attacker, pos);
    }
    if !raiders && rng.chance(0.4) {
        for _ in 0..rng.randint(2, 3) {
            let tiles: Vec<Pos> = ring(&g, ours[1 - front], near, far)
                .into_iter()
                .filter(|pos| east_of(*pos, ours[1 - front]))
                .collect();
            if tiles.is_empty() {
                break;
            }
            let pos = tiles[rng.below(tiles.len())];
            spawn(&mut g, theirs[rng.below(theirs.len())], attacker, pos);
        }
    }
    g
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    cities_lost: usize,
    ours_lost: usize,
    civilians_lost: usize,
    theirs_lost: usize,
    /// Our turns that ended with a threatened City Center of ours empty.
    empty_centre_turns: usize,
    /// Turns each starting city of ours stayed ours, summed.
    turns_held: usize,
    /// Posts drawn, and the mechanism checks: posts a unit ended our turn
    /// off (other than by its own blow, a refill or death), and tiles posted
    /// twice.
    posts: usize,
    ring_posts: usize,
    posts_broken: usize,
    shared_tiles: usize,
}

/// `drop_unheld_posts`: a post whose soldier the replay left elsewhere goes,
/// a post whose soldier stands where the proposal put it stays.
#[test]
fn a_post_the_replay_did_not_take_is_dropped() {
    let real = posed(203, Set::Light);
    let ours: Vec<u32> = real
        .units
        .values()
        .filter(|unit| unit.owner == 0 && real.rules.units[unit.kind].class == "military")
        .map(|unit| unit.id)
        .take(2)
        .collect();
    assert_eq!(ours.len(), 2, "the posed board has two soldiers to post");
    let (held_back, taken) = (ours[0], ours[1]);
    let mut proposed = real.clone();
    let from = real.units[&held_back].pos;
    proposed.units.get_mut(&held_back).unwrap().pos = (from.0 + 1, from.1);
    let mut ai = AdvancedAi::new();
    for uid in [held_back, taken] {
        let at = proposed.units[&uid].pos;
        ai.defend_hold_plan.posts.insert(
            uid,
            HoldPost {
                city: 0,
                at,
                role: HoldRole::Ring,
            },
        );
    }
    ai.drop_unheld_posts(&proposed, &real);
    assert!(
        !ai.defend_hold_plan.posts.contains_key(&held_back),
        "held back: not on its post"
    );
    assert!(
        ai.defend_hold_plan.posts.contains_key(&taken),
        "replayed: still posted"
    );
}

const POSED_TURNS: u32 = 10;

fn play(seed: u64, set: Set, arm: Arm) -> Held {
    let mut g = posed(seed, set);
    let start = g.turn;
    let cities: Vec<Pos> = g
        .cities
        .values()
        .filter(|city| city.owner == 0)
        .map(|city| city.pos)
        .collect();
    let ours_of = |g: &Game, class: &str| -> BTreeSet<u32> {
        g.units
            .values()
            .filter(|unit| unit.owner == 0 && g.rules.units[unit.kind].class == class)
            .map(|unit| unit.id)
            .collect()
    };
    let enemy_start: BTreeSet<u32> = g
        .units
        .values()
        .filter(|unit| unit.owner != 0 && g.rules.units[unit.kind].class == "military")
        .map(|unit| unit.id)
        .collect();
    let ours_start = ours_of(&g, "military");
    let civilians_start = ours_of(&g, "civilian");
    let probe = gene_on();
    let mut us = our_seat(arm);
    let mut them = attacker_seat();
    let mut others: BTreeMap<usize, AdvancedAi> = BTreeMap::new();
    let mut held = Held::default();
    let mut lost_at: BTreeMap<Pos, u32> = BTreeMap::new();
    let mut guard = 0;
    while g.winner.is_none() && g.turn < start + POSED_TURNS && g.players[0].alive {
        guard += 1;
        assert!(guard < 400, "the posed game advances");
        let pid = g.current;
        if pid == 0 {
            us.take_turn(&mut g, pid);
            let plan = us.defend_hold_plan.clone();
            if !(arm.v1 || arm.v2) {
                assert!(plan.posts.is_empty(), "the gene off draws no posts");
                assert!(us.defend_hold_members.is_empty());
            }
            let mut tiles = BTreeSet::new();
            for (uid, post) in &plan.posts {
                held.posts += 1;
                if post.role == HoldRole::Ring {
                    held.ring_posts += 1;
                }
                if post.role != HoldRole::March && !tiles.insert(post.at) {
                    held.shared_tiles += 1;
                }
                let Some(unit) = g.units.get(uid) else {
                    continue;
                };
                let centre = g.cities.get(&post.city).map(|city| city.pos);
                let struck = unit.attacks_left == 0;
                let on_post = unit.pos == post.at
                    || Some(unit.pos) == centre
                    || (struck && (arm.v2 || g.wdist(unit.pos, post.at) == 1));
                if !on_post {
                    held.posts_broken += 1;
                    eprintln!(
                        "post broken: {set:?} board {seed}, {arm:?}, turn {}: the {} at {:?} is \
                         off its {:?} post {:?}",
                        g.turn, unit.kind, unit.pos, post.role, post.at
                    );
                }
            }
            held.empty_centre_turns += g
                .cities
                .values()
                .filter(|city| city.owner == 0)
                .filter(|city| probe.centre_threatened(&g, 0, city.pos))
                .filter(|city| {
                    !g.unit_ids_at(city.pos).iter().any(|id| {
                        let unit = &g.units[id];
                        unit.owner == 0 && g.rules.units[unit.kind].class == "military"
                    })
                })
                .count();
        } else if pid == 1 && set != Set::Raiders {
            them.take_turn(&mut g, pid);
        } else {
            // `AdvancedAi::default()` is the blank agent; a seat plays `new()`.
            #[allow(clippy::unwrap_or_default)]
            let seat = others.entry(pid).or_insert_with(AdvancedAi::new);
            seat.take_turn(&mut g, pid);
        }
        if g.winner.is_none() && g.current == pid {
            let _ = g.apply(pid, &Action::EndTurn);
        }
        if set != Set::Raiders {
            war(&mut g, 0, 1);
            g.peace_treaties.remove(&(0, 1));
        }
        for pos in &cities {
            let ours = g.city_at(*pos).is_some_and(|cid| g.cities[&cid].owner == 0);
            if !ours {
                lost_at.entry(*pos).or_insert(g.turn - start);
            }
        }
    }
    held.cities_lost = cities
        .iter()
        .filter(|pos| g.city_at(**pos).is_none_or(|cid| g.cities[&cid].owner != 0))
        .count();
    held.turns_held = cities
        .iter()
        .map(|pos| lost_at.get(pos).copied().unwrap_or(POSED_TURNS) as usize)
        .sum();
    held.ours_lost = ours_start.difference(&ours_of(&g, "military")).count();
    held.civilians_lost = civilians_start.difference(&ours_of(&g, "civilian")).count();
    held.theirs_lost = enemy_start
        .iter()
        .filter(|uid| !g.units.contains_key(uid))
        .count();
    held
}

fn add(total: &mut Held, one: &Held) {
    total.cities_lost += one.cities_lost;
    total.ours_lost += one.ours_lost;
    total.civilians_lost += one.civilians_lost;
    total.theirs_lost += one.theirs_lost;
    total.empty_centre_turns += one.empty_centre_turns;
    total.turns_held += one.turns_held;
    total.posts += one.posts;
    total.ring_posts += one.ring_posts;
    total.posts_broken += one.posts_broken;
    total.shared_tiles += one.shared_tiles;
}

/// Off, version one and version two over the same posed boards, ten turns each:
/// #5198's 96 light boards, 64 boards where the defender has a real force,
/// 32 boards of barbarian raiders about a city at peace, and 32 boards of
/// medieval defenders against industrial and modern attackers. Prints the
/// arms side by side (run with `--nocapture` to read it on a pass); asserts
/// only the mechanism: posts are held, no tile is posted twice, the genes
/// off draw nothing, and version two forms no hold against raiders.
#[test]
fn paired_posed_defences_three_arms() {
    // `CIVVIS_FIXTURE_SEED_POSEDDEFENCES` moves every board on by that many.
    let shift = crate::rng::fixture_seed("POSEDDEFENCES", 200);
    let boards: Vec<(Set, u64)> = (1..=96)
        .map(|seed| (Set::Light, seed))
        .chain((1001..=1064).map(|seed| (Set::Force, seed)))
        .chain((2001..=2032).map(|seed| (Set::Raiders, seed)))
        .chain((3001..=3032).map(|seed| (Set::Outclassed, seed)))
        .map(|(set, seed)| (set, seed + shift))
        .collect();
    let workers = 4;
    let rows: Vec<(Set, u64, [Held; 3])> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let chunk: Vec<(Set, u64)> =
                    boards.iter().copied().skip(w).step_by(workers).collect();
                scope.spawn(move || {
                    chunk
                        .into_iter()
                        .map(|(set, seed)| {
                            let arms = ARMS.map(|(_, arm)| play(seed, set, arm));
                            (set, seed, arms)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut rows: Vec<_> = handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("a posed defence panicked"))
            .collect();
        rows.sort_by_key(|row| (row.0, row.1));
        rows
    });
    let mut report = String::from(
        "defend-force-holds-the-city-2 paired posed defences (10 turns; arms off | v1 | v2)\n",
    );
    let mut broken = 0;
    let mut shared = 0;
    let mut posts = 0;
    let mut raider_posts_v2 = 0;
    for set in [Set::Light, Set::Force, Set::Raiders, Set::Outclassed] {
        let mut totals = [Held::default(); 3];
        let mut better = [0usize; 3];
        let mut worse = [0usize; 3];
        let mut n = 0;
        for (_, _, arms) in rows.iter().filter(|row| row.0 == set) {
            n += 1;
            for (index, held) in arms.iter().enumerate() {
                add(&mut totals[index], held);
                match held.cities_lost.cmp(&arms[0].cities_lost) {
                    std::cmp::Ordering::Less => better[index] += 1,
                    std::cmp::Ordering::Greater => worse[index] += 1,
                    std::cmp::Ordering::Equal => {}
                }
            }
        }
        let line = |name: &str, read: &dyn Fn(&Held) -> usize| -> String {
            format!(
                "  {name:<28} {:>5} | {:>5} | {:>5}\n",
                read(&totals[0]),
                read(&totals[1]),
                read(&totals[2])
            )
        };
        report.push_str(&format!("{set:?} boards: {n}, {} cities\n", 2 * n));
        report.push_str(&line("cities lost", &|h| h.cities_lost));
        report.push_str(&line("turns cities held", &|h| h.turns_held));
        report.push_str(&line("our starting units lost", &|h| h.ours_lost));
        report.push_str(&line("our civilians lost", &|h| h.civilians_lost));
        report.push_str(&line("enemy starting units killed", &|h| h.theirs_lost));
        report.push_str(&line("empty-centre turn ends", &|h| h.empty_centre_turns));
        report.push_str(&line("posts drawn", &|h| h.posts));
        report.push_str(&line("ring posts drawn", &|h| h.ring_posts));
        report.push_str(&format!(
            "  {:<28} {:>5} | {:>5} | {:>5}\n",
            "boards better/worse vs off",
            "-",
            format!("{}/{}", better[1], worse[1]),
            format!("{}/{}", better[2], worse[2])
        ));
        for held in &totals {
            broken += held.posts_broken;
            shared += held.shared_tiles;
            posts += held.posts;
        }
        if set == Set::Raiders {
            raider_posts_v2 = totals[2].posts;
        }
    }
    eprintln!("{report}");
    assert!(posts > 0, "the hold drew posts\n{report}");
    assert_eq!(broken, 0, "a posted unit left its post\n{report}");
    assert_eq!(shared, 0, "a tile was posted twice\n{report}");
    assert_eq!(
        raider_posts_v2, 0,
        "version two formed a hold against raiders\n{report}"
    );
}

#[test]
fn terrain_and_river_defence_lower_post_death_chance() {
    let (mut g, city) = front();
    let flat_tile = at(9, 8);
    let hill_tile = at(9, 7);
    let unit = spawn(&mut g, "warrior", 0, flat_tile);
    g.units.get_mut(&unit).unwrap().hp = 55;
    // Two swordsmen that can hit both tiles.
    spawn(&mut g, "swordsman", 1, at(10, 8));
    spawn(&mut g, "swordsman", 1, at(10, 7));

    let ai = v2_on();
    let threats = ai.hold_threats(&g, 0, city, true);
    let p_flat = post_death_chance(&g, unit, flat_tile, &threats);

    // Give hill_tile hills + forest (+6 CS) and river edges against both threats (+5 CS).
    let t = g.map.tiles.get_mut(&hill_tile).unwrap();
    t.hills = true;
    t.feature = Some(name!("forest"));
    let _ = g.map.set_river_edge(at(10, 7), hill_tile, true);
    let _ = g.map.set_river_edge(at(10, 8), hill_tile, true);
    let threats_after = ai.hold_threats(&g, 0, city, true);
    let p_hill_river = post_death_chance(&g, unit, hill_tile, &threats_after);
    assert!(
        p_hill_river < p_flat,
        "hills/forest + river should cut death chance: {p_hill_river:.4} vs {p_flat:.4}"
    );

    // Fortified on flat_tile: staying keeps fortify_turns (+6 CS), while moving
    // onto an otherwise identical flat tile drops fortify_turns.
    let other_flat = at(9, 9);
    g.units.get_mut(&unit).unwrap().fortify_turns = 2;
    let d_stay = defence_at_tile(&g, &g.units[&unit], flat_tile, false);
    let d_move = defence_at_tile(&g, &g.units[&unit], other_flat, false);
    assert!(
        (d_stay - d_move - 6.0).abs() < 1e-6,
        "moving off a fortified tile should drop +6 fortify: stay={d_stay}, move={d_move}"
    );
}

#[test]
fn standby_defender_prefers_forested_hill_over_flat_ground() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    // Threat three tiles east: city won't fall in 2 turns, so Step 3 places the
    // spare spearman on the safest tile within 2 tiles of the city.
    let threat = at(11, 8);
    spawn(&mut g, "warrior", 1, threat);
    let standby = spawn(&mut g, "spearman", 0, at(7, 8));
    // Pick a ring tile adjacent to both the spearman and the city (outside
    // enemy reach so death chance is 0.0 on every candidate).
    let cover = g
        .nbrs(g.units[&standby].pos)
        .into_iter()
        .filter(|tile| *tile != city && g.wdist(*tile, city) == 1 && g.wdist(*tile, threat) >= 4)
        .max()
        .expect("a safe ring tile adjacent to the standby spearman");
    let tile = g.map.tiles.get_mut(&cover).unwrap();
    tile.hills = true;
    tile.feature = Some(name!("forest"));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(
        g.units[&standby].pos, cover,
        "safe standby defender should step onto the forested hill"
    );
}

#[test]
fn ranged_hold_blow_prioritizes_siege_engine_threatening_walls() {
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let archer = spawn(&mut g, "archer", 0, city);
    let beside = ring_tile_toward(&g, city, at(12, 8));
    let warrior = spawn(&mut g, "warrior", 1, beside);
    let catapult = spawn(&mut g, "catapult", 1, at(10, 8));

    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_step(&mut g, 0, archer), Some(true));
    assert!(
        g.units[&catapult].hp < 100,
        "walled city shooter should prioritize the siege engine shelling the walls"
    );
    assert_eq!(
        g.units[&warrior].hp, 100,
        "full-HP warrior beside the city waits behind the siege engine"
    );

    // If the warrior beside the city is killable, finishing the immediate
    // capturer still outranks damaging the catapult.
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let archer = spawn(&mut g, "archer", 0, city);
    let beside = ring_tile_toward(&g, city, at(12, 8));
    let warrior = spawn(&mut g, "warrior", 1, beside);
    g.units.get_mut(&warrior).unwrap().hp = 10;
    let catapult = spawn(&mut g, "catapult", 1, at(10, 8));

    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(ai.defend_hold_step(&mut g, 0, archer), Some(true));
    assert!(
        !g.units.contains_key(&warrior),
        "killable enemy beside the city should be finished first"
    );
    assert_eq!(g.units[&catapult].hp, 100);
}

#[test]
fn ring_melee_skips_off_ring_kill_into_lethal_crossfire() {
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    spawn(&mut g, "archer", 0, city);
    let ring_tile = ring_tile_toward(&g, city, at(12, 8));
    let blocker = spawn(&mut g, "spearman", 0, ring_tile);
    g.units.get_mut(&blocker).unwrap().hp = 50;
    // Wounded scout 2 tiles from the city (off-ring advance if killed),
    // backed by three tanks that would obliterate the spearman on that tile.
    let bait = spawn(&mut g, "scout", 1, at(10, 8));
    g.units.get_mut(&bait).unwrap().hp = 5;
    spawn(&mut g, "tank", 1, at(11, 8));
    spawn(&mut g, "tank", 1, at(10, 7));
    spawn(&mut g, "tank", 1, at(10, 9));

    let mut ai = v2_on();
    ai.defend_hold_plan.turn = g.turn;
    ai.defend_hold_plan.cities.push(cid);
    ai.defend_hold_plan.posts.insert(
        blocker,
        HoldPost {
            city: cid,
            at: ring_tile,
            role: HoldRole::Ring,
        },
    );
    let _ = ai.defend_hold_step(&mut g, 0, blocker);
    assert_eq!(
        g.units[&blocker].pos, ring_tile,
        "ring defender must not step off the ring into lethal tank crossfire"
    );
    assert!(g.units.contains_key(&bait));
}

#[test]
fn safe_defending_shooter_keeps_its_shot_over_two_move_cover() {
    let (mut g, city) = front();
    // Garrison the centre so the second Archer is placed by Step 3.
    spawn(&mut g, "archer", 0, city);
    // City is at (8, 8). Place the field Archer at (9, 8) (distance 1) and an
    // enemy Warrior at (11, 8) (distance 3 from the city, inside
    // CENTRE_THREAT_REACH, and distance 2 from the Archer with clear LOS across
    // flat (10, 8)). A full-HP Archer has 0% death chance against a single
    // Warrior on (9, 8).
    let shooter_pos = at(9, 8);
    let mid_pos = at(10, 8);
    let enemy_pos = at(11, 8);
    let archer = spawn(&mut g, "archer", 0, shooter_pos);
    let warrior = spawn(&mut g, "warrior", 1, enemy_pos);
    // Turn adjacent tiles that do not sit on the line of sight into forested
    // hills (costing 2 moves -> 0 moves left after stepping, which would
    // sacrifice this turn's shot if Step 3 chased +6 terrain defence first).
    for tile in g.nbrs(shooter_pos) {
        if tile != city && tile != mid_pos && tile != enemy_pos && g.wdist(tile, city) <= 2 {
            let t = g.map.tiles.get_mut(&tile).unwrap();
            t.hills = true;
            t.feature = Some(name!("forest"));
        }
    }
    assert_eq!(g.wdist(city, enemy_pos), 3);
    assert_eq!(g.wdist(shooter_pos, enemy_pos), 2);
    assert!(g.unit_has_line_of_sight_from(archer, shooter_pos, enemy_pos));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(
        g.units[&archer].pos, shooter_pos,
        "safe shooter with a live shot must not spend all moves climbing onto cover"
    );
    assert!(
        g.units[&archer].moves_left > 0.0,
        "shooter keeps movement to fire this turn"
    );
    assert_eq!(ai.defend_hold_step(&mut g, 0, archer), Some(true));
    assert!(
        g.units[&warrior].hp < 100,
        "shooter fires at the enemy in range on the same turn"
    );
}

#[test]
fn breach_imminent_walled_hold_posts_one_healthy_ring_blocker_without_premature_sally() {
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("walls"));
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    g.cities.get_mut(&cid).unwrap().hp = 200;

    // Make the eastern ring-1 approach tile a forested hill so the ring
    // blocker prefers it cleanly and has low death chance.
    let approach_tile = ring_tile_toward(&g, city, at(12, 8));
    {
        let tile = g.map.tiles.get_mut(&approach_tile).unwrap();
        tile.hills = true;
        tile.feature = Some(name!("forest"));
    }

    // Garrison archer in the centre, a second field archer safely behind the
    // city in range of the enemy wave, and two healthy swordsmen beside the
    // city (one within a single turn's step of the forested-hill approach tile).
    spawn(&mut g, "archer", 0, city);
    let field_archer = spawn(&mut g, "archer", 0, at(7, 8));
    let blocker_a = spawn(&mut g, "swordsman", 0, at(8, 7));
    let blocker_b = spawn(&mut g, "swordsman", 0, at(7, 9));

    // Enemy wave: two catapults at actual hex distance 2 (in firing range,
    // able to collapse ~50 wall HP in one enemy turn) plus an approaching
    // melee swordsman at distance 2 directly behind `approach_tile`.
    let enemy_melee = spawn(&mut g, "swordsman", 1, at(10, 8));
    let cat_n = at(9, 6);
    let cat_s = at(9, 10);
    spawn(&mut g, "catapult", 1, cat_n);
    spawn(&mut g, "catapult", 1, cat_s);
    assert_eq!(g.wdist(at(10, 8), city), 2);
    assert_eq!(g.wdist(cat_n, city), 2);
    assert_eq!(g.wdist(cat_s, city), 2);
    assert_eq!(g.wdist(approach_tile, at(10, 8)), 1);
    assert!(can_reach(&g, blocker_a, approach_tile));

    // Part 1: healthy full walls (100/100) must NOT sally prematurely.
    {
        let mut board = g.clone();
        let mut ai = v2_on();
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        let ring_posts = [blocker_a, blocker_b]
            .iter()
            .filter(|uid| {
                ai.defend_hold_plan
                    .posts
                    .get(uid)
                    .is_some_and(|p| p.role == HoldRole::Ring)
            })
            .count();
        assert_eq!(
            ring_posts, 0,
            "healthy full walls (100/100) must not sally a melee unit onto the ring"
        );
    }

    // Part 2: damaged walls (50/100, city hp 190) — capture_soon is still false,
    // yet two catapults drop wall_hp 50 -> 0 in a single enemy turn while a
    // melee swordsman stands at dist 2 ready to walk in.
    g.cities.get_mut(&cid).unwrap().wall_hp = 50;
    g.cities.get_mut(&cid).unwrap().hp = 190;
    {
        let mut board = g.clone();
        let mut ai = v2_on();
        assert!(
            !ai.city_capture_soon(&board, 0, cid),
            "fixture isolates the breach-imminent trigger ahead of capture_soon"
        );
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        let ring_blockers: Vec<(u32, Pos)> = [blocker_a, blocker_b]
            .into_iter()
            .filter_map(|uid| {
                ai.defend_hold_plan
                    .posts
                    .get(&uid)
                    .filter(|p| p.role == HoldRole::Ring)
                    .map(|p| (uid, p.at))
            })
            .collect();
        assert_eq!(
            ring_blockers.len(),
            1,
            "breach-imminent walls should post exactly one healthy melee ring blocker: {:?}",
            ai.defend_hold_plan.posts
        );
        assert_eq!(
            ring_blockers[0].1, approach_tile,
            "ring blocker must step onto the forested-hill capture approach tile"
        );
        assert_eq!(
            ai.defend_hold_plan.posts[&field_archer].role,
            HoldRole::Shooter,
            "field shooter must remain a Shooter and never be pulled into ring blocking"
        );
        assert!(
            board.units[&field_archer].moves_left > 0.0,
            "field shooter keeps movement to fire on the same turn"
        );
    }

    // Part 3: without a melee capturer able to reach ring 1, catapults alone
    // must not pull a melee blocker out onto the ring.
    {
        let mut board = g.clone();
        board.remove_unit(enemy_melee);
        let mut ai = v2_on();
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        let ring_posts = [blocker_a, blocker_b]
            .iter()
            .filter(|uid| {
                ai.defend_hold_plan
                    .posts
                    .get(uid)
                    .is_some_and(|p| p.role == HoldRole::Ring)
            })
            .count();
        assert_eq!(
            ring_posts, 0,
            "catapults alone with no melee capturer must not trigger breach ring blocking"
        );
    }

    // Part 4: battered melee below BREACH_BLOCKER_MIN_HP must not be thrown
    // onto the breach ring.
    {
        let mut board = g.clone();
        board.units.get_mut(&blocker_a).unwrap().hp = BREACH_BLOCKER_MIN_HP - 10;
        board.units.get_mut(&blocker_b).unwrap().hp = BREACH_BLOCKER_MIN_HP - 10;
        let mut ai = v2_on();
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        let ring_posts = [blocker_a, blocker_b]
            .iter()
            .filter(|uid| {
                ai.defend_hold_plan
                    .posts
                    .get(uid)
                    .is_some_and(|p| p.role == HoldRole::Ring)
            })
            .count();
        assert_eq!(
            ring_posts, 0,
            "unhealthy melee defenders must not step onto the breach ring"
        );
    }
}

#[test]
fn a_defender_can_fire_after_two_road_steps() {
    let (mut g, city) = front();
    let start = at(7, 8);
    let firing_tile = at(9, 8);
    for pos in [start, city, firing_tile] {
        g.map.tiles.get_mut(&pos).unwrap().road = 4;
    }
    // Cover out of range is tempting if counting hexes instead of movement.
    g.map.tiles.get_mut(&start).unwrap().hills = true;
    spawn(&mut g, "archer", 0, city);
    let shooter = spawn(&mut g, "archer", 0, start);
    let target = spawn(&mut g, "warrior", 1, at(11, 8));
    assert!(g
        .approach_arrivals(shooter)
        .iter()
        .any(|&(tile, left)| tile == firing_tile && left > 0.0));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(g.units[&shooter].pos, firing_tile);
    assert_eq!(ai.defend_hold_step(&mut g, 0, shooter), Some(true));
    assert!(g.units[&target].hp < 100);
}

#[test]
fn a_defender_steps_out_of_melee_reach_without_giving_up_the_shot() {
    let (mut g, city) = front();
    spawn(&mut g, "archer", 0, city);
    let start = at(10, 8);
    let shooter = spawn(&mut g, "archer", 0, start);
    // The Warrior can swing across the river, but crossing it to chase
    // the Archer costs the whole turn. One step back still leaves a shot.
    let enemy = at(11, 8);
    for tile in g.nbrs(enemy) {
        let _ = g.map.set_river_edge(enemy, tile, true);
    }
    let target = spawn(&mut g, "warrior", 1, enemy);
    let mut ai = v2_on();
    let mut danger = ai.danger_field(&g, 0, true);
    let exposed = danger.danger(start, shooter);
    assert!(exposed > 0.0);
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let post = g.units[&shooter].pos;
    assert!(danger.danger(post, shooter) < exposed, "post {post:?}");
    assert_eq!(ai.defend_hold_step(&mut g, 0, shooter), Some(true));
    assert!(g.units[&target].hp < 100);
}

#[test]
fn two_defenders_for_one_approach_do_not_cover_the_other() {
    let (mut g, city) = front();
    g.map.clear_rivers();
    let east = at(9, 8);
    let west = at(7, 8);
    assert!(g.nbrs(city).contains(&east) && g.nbrs(city).contains(&west));
    let a = spawn(&mut g, "spearman", 0, at(10, 8));
    let b = spawn(&mut g, "warrior", 0, at(10, 7));
    for id in [a, b] {
        assert!(can_reach(&g, id, east));
        assert!(!can_reach(&g, id, west));
    }
    assert!(full_ring_posts(&g, 0, &[east, west], &[a, b], &BTreeSet::new()).is_empty());
}

#[test]
fn the_only_western_defender_is_not_spent_on_the_eastern_approach() {
    let (mut g, _) = front();
    g.map.clear_rivers();
    let east = at(9, 8);
    let west = at(7, 8);
    let mobile = spawn(&mut g, "swordsman", 0, at(8, 7));
    let east_only = spawn(&mut g, "warrior", 0, at(10, 8));
    assert!(can_reach(&g, mobile, east) && can_reach(&g, mobile, west));
    assert!(ring_preference(&g, mobile, east) < ring_preference(&g, east_only, east));
    for tiles in [[east, west], [west, east]] {
        let posts = full_ring_posts(&g, 0, &tiles, &[mobile, east_only], &BTreeSet::new());
        assert_eq!(posts.get(&east), Some(&east_only));
        assert_eq!(posts.get(&west), Some(&mobile));
        assert!(full_ring_posts(
            &g,
            0,
            &tiles,
            &[mobile, east_only],
            &BTreeSet::from([mobile])
        )
        .is_empty());
    }
}

#[test]
fn relief_skips_bait_beyond_the_ring_but_finishes_an_isolated_target() {
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    let here = at(9, 8);
    let near = at(10, 8);
    assert_eq!(g.wdist(city, here), 1);
    let soldier = spawn(&mut g, "spearman", 0, here);
    let bait = spawn(&mut g, "scout", 1, near);
    g.units.get_mut(&bait).unwrap().hp = 5;
    g.units.get_mut(&soldier).unwrap().hp = 50;
    let mut ai = v2_on();
    let post = HoldPost {
        city: cid,
        at: here,
        role: HoldRole::March,
    };
    let relief = [at(11, 8), at(10, 7), at(10, 9)].map(|tile| spawn(&mut g, "tank", 1, tile));
    assert_eq!(
        ai.hold_blow(&mut g, 0, soldier, HoldRole::March, &post, city),
        None
    );
    assert_eq!(g.units[&soldier].pos, here);
    for id in relief {
        g.remove_unit(id);
    }
    assert_eq!(
        ai.hold_blow(&mut g, 0, soldier, HoldRole::March, &post, city),
        Some(true)
    );
    assert_eq!(g.units[&soldier].pos, near);
    assert!(!g.units.contains_key(&bait));
}

#[test]
fn breach_relief_focus_fire() {
    // Part 1: Low-wall city (wall_hp = 20 <= 25) with 1 adjacent enemy
    // Swordsman (55 HP) and a full-HP Catapult at distance 2.
    // Both city strike and defending shooter must focus-fire the sole
    // immediate melee capturer instead of chipping the Catapult on doomed walls.
    let (mut g, city) = front();
    let cid = g.city_at(city).unwrap();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("walls"));
    g.cities.get_mut(&cid).unwrap().wall_hp = 20;
    g.cities.get_mut(&cid).unwrap().hp = 160;
    let archer_a = spawn(&mut g, "archer", 0, city);
    let archer_b = spawn(&mut g, "archer", 0, at(7, 8));
    let beside = ring_tile_toward(&g, city, at(12, 8));
    let taker = spawn(&mut g, "swordsman", 1, beside);
    g.units.get_mut(&taker).unwrap().hp = 55;
    let catapult = spawn(&mut g, "catapult", 1, at(10, 8));

    // Legacy controller must stay strictly untouched (0.0 breach bonus).
    let legacy = AdvancedAi::legacy();
    assert_eq!(
        legacy.breach_relief_strike_bonus(&g, 0, cid, taker, 55, Some(25)),
        0.0,
        "AdvancedAi::legacy() must not receive breach-relief strike bonus"
    );

    // City strike prefers the sole adjacent melee capturer over chipping the
    // full-HP Catapult when walls are <= 25.
    {
        let mut board = g.clone();
        let mut ai = v2_on();
        ai.enable_siege_at_the_walls_dies_first();
        ai.enable_city_strike_takes_the_gun();
        let strike_taker = Action::CityStrike {
            city: cid,
            target: beside,
        };
        let strike_cat = Action::CityStrike {
            city: cid,
            target: at(10, 8),
        };
        let v_taker = ai.defensive_strike_value(&board, 0, &strike_taker);
        let v_cat = ai.defensive_strike_value(&board, 0, &strike_cat);
        assert!(
            v_taker > v_cat,
            "low-wall city strike must outscore Catapult chip on sole adjacent melee capturer: taker={v_taker:.1} vs cat={v_cat:.1}"
        );
        ai.advanced_city_strikes(&mut board, 0);
        assert!(
            board.units.get(&taker).is_none_or(|u| u.hp < 55),
            "city strike hits or eliminates the immediate melee capturer"
        );
        assert_eq!(
            board.units[&catapult].hp, 100,
            "city strike leaves the full-HP Catapult alone once walls are doomed"
        );
    }

    // Defending ranged shooters also focus-fire the sole adjacent melee
    // capturer instead of chipping the Catapult.
    {
        let mut board = g.clone();
        let mut ai = v2_on();
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        assert_eq!(ai.defend_hold_step(&mut board, 0, archer_a), Some(true));
        let hp_after_first = board.units.get(&taker).map_or(0, |u| u.hp);
        assert!(
            hp_after_first < 55,
            "first shooter must focus-fire the immediate melee capturer on wall_hp=20"
        );
        assert_eq!(board.units[&catapult].hp, 100);
        // Second shooter finishes or keeps piling onto the same capturer.
        let _ = ai.defend_hold_step(&mut board, 0, archer_b);
        let hp_after_second = board.units.get(&taker).map_or(0, |u| u.hp);
        assert!(
            hp_after_second < hp_after_first,
            "second shooter converges on the same melee capturer: {hp_after_first} -> {hp_after_second}"
        );
    }

    // Part 2: Breached walls (wall_hp = 0) with 2 adjacent melee capturers
    // (one wounded at 55 HP, one healthy at 95 HP) plus a softer adjacent
    // Archer (90 HP). Both defending shooters must converge on the lower-HP
    // melee capturer instead of shooting the softer Archer or splitting fire.
    let (mut g2, city2) = front();
    let cid2 = g2.city_at(city2).unwrap();
    g2.cities
        .get_mut(&cid2)
        .unwrap()
        .buildings
        .push(name!("walls"));
    g2.cities.get_mut(&cid2).unwrap().wall_hp = 0;
    g2.cities.get_mut(&cid2).unwrap().hp = 140;
    // Shield s2's safe firing tile at (7, 8) with flanking mountains so
    // Step 3 keeps s2 at (7, 8) in range 2 of all three ring-1 enemies.
    for shield in [at(7, 7), at(7, 9)] {
        g2.map.tiles.get_mut(&shield).unwrap().terrain = name!("mountain");
    }
    let s1 = spawn(&mut g2, "archer", 0, city2);
    let s2 = spawn(&mut g2, "archer", 0, at(7, 8));
    let east = ring_tile_toward(&g2, city2, at(12, 8));
    let ne = at(8, 7);
    let se = at(8, 9);
    assert_eq!(g2.wdist(city2, east), 1);
    assert_eq!(g2.wdist(city2, ne), 1);
    assert_eq!(g2.wdist(city2, se), 1);
    assert_eq!(g2.wdist(at(7, 8), east), 2);
    assert_eq!(g2.wdist(at(7, 8), ne), 2);
    assert_eq!(g2.wdist(at(7, 8), se), 2);
    let taker_low = spawn(&mut g2, "swordsman", 1, east);
    g2.units.get_mut(&taker_low).unwrap().hp = 55;
    let taker_high = spawn(&mut g2, "swordsman", 1, ne);
    g2.units.get_mut(&taker_high).unwrap().hp = 95;
    let soft_archer = spawn(&mut g2, "archer", 1, se);
    g2.units.get_mut(&soft_archer).unwrap().hp = 90;

    let mut ai2 = v2_on();
    ai2.hold_the_cities(&mut g2, 0, &BTreeSet::new());
    assert_eq!(ai2.defend_hold_step(&mut g2, 0, s1), Some(true));
    let hp_after_s1 = g2.units.get(&taker_low).map_or(0, |u| u.hp);
    assert!(
        hp_after_s1 < 55,
        "first shooter targets the wounded melee capturer over the softer adjacent Archer"
    );
    assert_eq!(g2.units[&soft_archer].hp, 90);
    assert_eq!(g2.units[&taker_high].hp, 95);
    assert_eq!(ai2.defend_hold_step(&mut g2, 0, s2), Some(true));
    let hp_after_s2 = g2.units.get(&taker_low).map_or(0, |u| u.hp);
    assert!(
        hp_after_s2 < hp_after_s1,
        "second shooter converges on the same wounded melee capturer: {hp_after_s1} -> {hp_after_s2}"
    );
    assert_eq!(
        g2.units[&taker_high].hp, 95,
        "shooters must not split fire onto the second full-HP melee capturer"
    );

    // Part 3: Healthy walls (100/100), moderate walls (33/100 without Siege Tower),
    // or 3+ adjacent melee capturers keep normal siege-first priority (zero
    // breach-relief trigger).
    let (mut g3, city3) = front();
    let cid3 = g3.city_at(city3).unwrap();
    g3.cities
        .get_mut(&cid3)
        .unwrap()
        .buildings
        .push(name!("walls"));
    g3.cities.get_mut(&cid3).unwrap().wall_hp = 100;
    let healthy_pos = ring_tile_toward(&g3, city3, at(12, 8));
    let healthy_taker = spawn(&mut g3, "swordsman", 1, healthy_pos);
    let ai3 = v2_on();
    assert!(
        ai3.breach_relief_capturers_at(&g3, 0, cid3).1.is_empty(),
        "healthy 100/100 walls must not trigger breach-relief focus-fire"
    );
    assert_eq!(
        ai3.breach_relief_strike_bonus(&g3, 0, cid3, healthy_taker, 100, Some(70)),
        0.0
    );
    g3.cities.get_mut(&cid3).unwrap().wall_hp = BREACH_RELIEF_WALL_HP + 8;
    assert!(
        ai3.breach_relief_capturers_at(&g3, 0, cid3).1.is_empty(),
        "walls above BREACH_RELIEF_WALL_HP (33 > 25) without Siege Tower must keep siege-first targeting"
    );
    g3.cities.get_mut(&cid3).unwrap().wall_hp = 0;
    let extra_ring: Vec<Pos> = g3
        .nbrs(city3)
        .into_iter()
        .filter(|&p| p != g3.units[&healthy_taker].pos)
        .take(2)
        .collect();
    spawn(&mut g3, "swordsman", 1, extra_ring[0]);
    spawn(&mut g3, "swordsman", 1, extra_ring[1]);
    assert!(
        ai3.breach_relief_capturers_at(&g3, 0, cid3).1.is_empty(),
        "3+ adjacent melee capturers must not trigger the 1-2 sole-taker focus-fire window"
    );
}

#[test]
fn siege_and_recon_do_not_displace_garrison_or_beat_true_shooters_for_centre() {
    // 1. A strong melee garrison is never swapped out for an adjacent Siege engine.
    let (mut g, city) = front();
    let musket = spawn(&mut g, "musketman", 0, city);
    let beside = ring_tile_toward(&g, city, at(12, 8));
    let trebuchet = spawn(&mut g, "trebuchet", 0, beside);
    spawn(&mut g, "knight", 1, at(11, 8));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(
        g.units[&musket].pos, city,
        "melee garrison stays in the centre instead of swapping with a Trebuchet"
    );
    assert_ne!(g.units[&trebuchet].pos, city);

    // Frozen rivals keep the legacy swap behavior.
    let (mut fg, fcity) = front();
    let fmusket = spawn(&mut fg, "musketman", 0, fcity);
    let fbeside = ring_tile_toward(&fg, fcity, at(12, 8));
    let ftreb = spawn(&mut fg, "trebuchet", 0, fbeside);
    spawn(&mut fg, "knight", 1, at(11, 8));
    let mut frozen = v2_on();
    frozen.rival_rules_frozen = true;
    frozen.hold_the_cities(&mut fg, 0, &BTreeSet::new());
    assert_eq!(fg.units[&ftreb].pos, fcity);
    assert_eq!(fg.units[&fmusket].pos, fbeside);

    // 2. On an empty centre, a true ranged defender at distance 2 beats a
    //    closer Trebuchet at distance 1.
    let (mut g2, city2) = front();
    let beside2 = ring_tile_toward(&g2, city2, at(12, 8));
    let treb2 = spawn(&mut g2, "trebuchet", 0, beside2);
    let xbow2 = spawn(&mut g2, "crossbowman", 0, at(6, 8));
    spawn(&mut g2, "knight", 1, at(11, 8));
    let mut ai2 = v2_on();
    ai2.hold_the_cities(&mut g2, 0, &BTreeSet::new());
    assert_eq!(
        g2.units[&xbow2].pos, city2,
        "true ranged Crossbowman takes empty centre ahead of adjacent Trebuchet"
    );
    assert_ne!(g2.units[&treb2].pos, city2);

    // 3. A Trebuchet sitting in the centre swaps out for an adjacent Crossbowman.
    let (mut g3, city3) = front();
    let treb3 = spawn(&mut g3, "trebuchet", 0, city3);
    let beside3 = ring_tile_toward(&g3, city3, at(6, 8));
    let xbow3 = spawn(&mut g3, "crossbowman", 0, beside3);
    spawn(&mut g3, "knight", 1, at(11, 8));
    let mut ai3 = v2_on();
    ai3.hold_the_cities(&mut g3, 0, &BTreeSet::new());
    assert_eq!(g3.units[&xbow3].pos, city3);
    assert_eq!(g3.units[&treb3].pos, beside3);
    assert_eq!(ai3.defend_hold_plan.posts[&xbow3].role, HoldRole::Centre);

    // 4. A Trebuchet sitting in the centre swaps out for a stronger adjacent
    //    melee garrison when no true ranged defender is adjacent.
    let (mut g4, city4) = front();
    let treb4 = spawn(&mut g4, "trebuchet", 0, city4);
    let beside4 = ring_tile_toward(&g4, city4, at(6, 8));
    let musket4 = spawn(&mut g4, "musketman", 0, beside4);
    spawn(&mut g4, "knight", 1, at(11, 8));
    let mut ai4 = v2_on();
    ai4.hold_the_cities(&mut g4, 0, &BTreeSet::new());
    assert_eq!(g4.units[&musket4].pos, city4);
    assert_eq!(g4.units[&treb4].pos, beside4);
}

#[test]
fn siege_threat_uses_minus_17_unit_attack_against_defenders_and_full_bombard_against_city() {
    let (mut g, city) = front();
    let ring_pos = ring_tile_toward(&g, city, at(12, 8));
    let swordsman = spawn(&mut g, "swordsman", 0, ring_pos);
    g.units.get_mut(&swordsman).unwrap().hp = 45;
    let bombard_pos = at(10, 8);
    spawn(&mut g, "bombard", 1, bombard_pos);
    spawn(&mut g, "bombard", 1, at(10, 7));

    let live = v2_on();
    let mut frozen = v2_on();
    frozen.rival_rules_frozen = true;

    let live_threats = live.hold_threats(&g, 0, city, true);
    let frozen_threats = frozen.hold_threats(&g, 0, city, true);
    assert_eq!(live_threats.len(), 2);
    for t in &live_threats {
        assert!(
            (t.attack - 55.0).abs() < 1e-6,
            "city attack keeps full bombard: {}",
            t.attack
        );
        assert!(
            (t.unit_attack - 38.0).abs() < 1e-6,
            "unit attack applies -17 siege penalty: {}",
            t.unit_attack
        );
    }
    for t in &frozen_threats {
        assert!((t.unit_attack - 55.0).abs() < 1e-6);
    }

    let tile = g.units[&swordsman].pos;
    let live_death = post_death_chance(&g, swordsman, tile, &live_threats);
    let frozen_death = post_death_chance(&g, swordsman, tile, &frozen_threats);
    assert!(
        live_death + 0.05 < frozen_death,
        "applying -17 siege penalty lowers predicted unit death chance: live={live_death}, frozen={frozen_death}"
    );
}

/// The Musketman beside the city blocks the way in. Changing places with the
/// Trebuchet inside would leave 35 Strength to do it.
#[test]
fn a_siege_engine_is_not_swapped_out_onto_the_way_in() {
    let (mut g, city) = front();
    let trebuchet = spawn(&mut g, "trebuchet", 0, city);
    let approach = ring_tile_toward(&g, city, at(12, 8));
    let musketman = spawn(&mut g, "musketman", 0, approach);
    spawn(&mut g, "cuirassier", 1, at(11, 8));
    let mut ai = v2_on();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(g.units[&trebuchet].pos, city, "it stays inside and fires");
    assert_ne!(g.units[&musketman].pos, city);
}

#[test]
fn a_blocked_coastal_city_gets_help_from_the_second_ring() {
    // Playtest 14, Nijmegen. Water and the attacking Warrior cut the two
    // Warriors off from the city. A Slinger is behind them on the hill.
    let capital = at(9, 11);
    let city = at(12, 7);
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        barbarians: false,
        ..crate::game::GameOptions::new(6, 74, 46, 14, 250, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = name!("grassland");
    }
    g.found_city_for(0, capital, None);
    g.found_city_for(1, at(24, 8), None);
    g.record_contact(0, 1);
    g.current = 0;
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.turn = 32;
    g.map.clear_rivers();
    for tile in [at(10, 7), at(11, 7), at(12, 6), at(11, 6)] {
        g.map.tiles.get_mut(&tile).unwrap().terrain = name!("coast");
    }
    for tile in [
        at(10, 8),
        at(11, 8),
        at(12, 8),
        at(13, 8),
        at(13, 7),
        city,
        at(10, 9),
    ] {
        g.map.tiles.get_mut(&tile).unwrap().hills = true;
    }
    g.map.tiles.get_mut(&at(11, 8)).unwrap().feature = Some(name!("forest"));
    let cid = g.found_city_for(0, city, None);
    war(&mut g, 0, 1);
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    let left = spawn(&mut g, "warrior", 0, at(11, 8));
    let slinger = spawn(&mut g, "slinger", 0, at(10, 9));
    let right = spawn(&mut g, "warrior", 0, at(11, 9));
    let guard = spawn(&mut g, "warrior", 0, capital);
    let blocker = spawn(&mut g, "warrior", 1, at(12, 8));
    spawn(&mut g, "scout", 1, at(14, 8));
    spawn(&mut g, "war_cart", 1, at(13, 9));
    spawn(&mut g, "war_cart", 1, at(10, 13));
    g.units.get_mut(&blocker).unwrap().fortify_turns = 1;
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge_universe();
    let tags: Vec<_> = include_str!("../../../../deploy/live-force-on.txt")
        .trim()
        .split(',')
        .collect();
    ai.apply_gene_ledger_with_forced_live(&tags);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: Some(cid),
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    assert!([left, right, slinger]
        .iter()
        .all(|&uid| !can_reach(&g, uid, city)));
    ai.advanced_units(&mut g, 0, &plan);
    assert!(g.wdist(g.units[&guard].pos, capital) <= 1);
    for id in [left, right] {
        assert!(
            g.units[&id].hp < 100,
            "defender {id} should hit the blocker, posts {:?}",
            ai.defend_hold_plan
        );
    }
    assert!(g.units[&blocker].hp < 70);
    assert_eq!(
        g.units[&slinger].pos,
        at(11, 10),
        "the Slinger starts around the occupied hills"
    );

    // Keep the front fixed for a turn. The detour must lead to a shot.
    g.turn += 1;
    let moves = g.unit_max_moves(slinger);
    let unit = g.units.get_mut(&slinger).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    let stand = g.units[&slinger].pos;
    assert_eq!(g.wdist(stand, city), 2, "Slinger at {stand:?}");
    assert_eq!(g.wdist(stand, g.units[&blocker].pos), 1);
}

#[test]
fn a_second_rank_counterattack_requires_a_survivable_blocker_at_the_city() {
    let (mut g, city) = front();
    g.map.clear_rivers();
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    let here = at(10, 8);
    let blocker = at(9, 8);
    let warrior = spawn(&mut g, "warrior", 0, here);
    let enemy = spawn(&mut g, "warrior", 1, blocker);
    let post = HoldPost {
        city: g.city_at(city).unwrap(),
        at: here,
        role: HoldRole::March,
    };
    for case in [
        "isolated",
        "wounded",
        "crossfire",
        "walls",
        "unseen",
        "frozen",
        "bait",
    ] {
        let mut copy = g.clone();
        let mut ai = v2_on();
        match case {
            "wounded" => copy.units.get_mut(&warrior).unwrap().hp = 60,
            "crossfire" => {
                spawn(&mut copy, "tank", 1, at(11, 8));
                spawn(&mut copy, "tank", 1, at(10, 9));
            }
            "walls" => copy.cities.get_mut(&post.city).unwrap().wall_hp = 100,
            "unseen" => {
                std::sync::Arc::make_mut(&mut copy.host_observed).remove(&blocker);
            }
            "frozen" => ai.set_rival_rules_frozen(),
            "bait" => copy.relocate(enemy, at(11, 8)),
            _ => {}
        }
        assert_eq!(
            ai.hold_blow(&mut copy, 0, warrior, HoldRole::March, &post, city),
            (case == "isolated").then_some(true),
            "{case}"
        );
        assert_eq!(copy.units[&warrior].pos, here);
    }
}
