use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::AdvancedAi;
use super::*;
use crate::game::{Action, Game};
use crate::name;

#[test]
fn pass_picket_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("pass-picket-2", |ai| ai.pass_picket_2);
}

/// A flat two-major board at peace with every starting unit cleared, the
/// map explored by both, no terrain anywhere. Returns the game and a
/// patch of open neutral ground far from both capitals.
pub(super) fn peace_field(seed: u64) -> (Game, Pos) {
    let mut game = Game::new_full(2, 28, 18, seed, 1_000, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each fixture major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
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
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    for pid in 0..2 {
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.turn = 60;
    game.current = 0;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let rival = game.cities[&game.player_city_ids(1)[0]].pos;
    let field = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            game.wdist(*position, home) >= 8
                && game.wdist(*position, home) <= 10
                && game.wdist(*position, rival) >= 8
                && game.map.tiles[position].owner_city.is_none()
                && game.wdisk(*position, 5).len() == game.wdisk(home, 5).len()
        })
        .min()
        .expect("the fixture board has open neutral ground near our capital");
    assert!(!game.is_at_war(0, 1));
    (game, field)
}

/// Start of turn for one unit: full movement, nothing spent.
pub(super) fn fresh(game: &mut Game, uid: u32) {
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
}

pub(super) fn mountain(game: &mut Game, pos: Pos) {
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = name!("mountain");
    tile.hills = false;
}

#[test]
fn the_picket_is_off_by_default_and_draws_no_orders_when_off() {
    let (mut game, field) = peace_field(33);
    let settler = game.spawn_test_unit("settler", 1, field);
    let scout = game.spawn_test_unit("scout", 0, game.nbrs(field).into_iter().min().unwrap());
    fresh(&mut game, scout);
    fresh(&mut game, settler);
    let mut ai = AdvancedAi::new();
    ai.recon_disruption_plan(&game, 0);
    assert_eq!(ai.recon_disruption.turn, None);
    assert_eq!(ai.recon_disruption_step(&mut game, 0, scout), None);
    assert_eq!(
        game.units[&scout].pos,
        game.nbrs(field).into_iter().min().unwrap()
    );
}

/// Two capitals joined by a one-tile corridor through mountains, every
/// other tile of the board a mountain: every corridor tile is a pass.
fn corridor_board() -> (Game, Vec<Pos>, Pos, Pos) {
    let (mut game, _) = peace_field(35);
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let away = game.cities[&game.player_city_ids(1)[0]].pos;
    let flat = |pos: Pos| game.map.get(pos).is_some();
    let walk = AdvancedAi::land_walk(&game, away, home, &flat, None).expect("a flat walk");
    let keep: BTreeSet<Pos> = game
        .wdisk(home, 3)
        .into_iter()
        .chain(game.wdisk(away, 3))
        .chain(walk.iter().copied())
        .collect();
    for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        if !keep.contains(&pos) {
            mountain(&mut game, pos);
        }
    }
    (game, walk, home, away)
}

#[test]
fn an_idle_scout_holds_the_pass_toward_the_neighbour() {
    let (mut game, walk, home, away) = corridor_board();
    let scout = game.spawn_test_unit("scout", 0, home);
    fresh(&mut game, scout);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&game, 0);
    let post = *ai
        .recon_disruption
        .post(1)
        .expect("the neighbour has a post");
    assert!(post.pass, "every corridor tile cuts the walk");
    assert!(walk.contains(&post.at));
    assert!(game.wdist(post.at, away) >= PICKET_MIN_FROM_CITY);
    assert!(
        game.map.tiles[&post.at]
            .owner_city
            .and_then(|city| game.cities.get(&city))
            .is_none_or(|city| city.owner == 0),
        "the post is never inside the rival's borders"
    );
    // The forward-most pass: the post cuts the walk and no standable
    // tile nearer the rival city does (the open ground round the city).
    let passable = |pos: Pos| {
        game.map
            .get(pos)
            .is_some_and(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
    };
    assert!(AdvancedAi::land_walk(&game, away, home, &passable, Some(post.at)).is_none());
    for pos in walk.iter().copied().filter(|pos| {
        game.wdist(*pos, away) < game.wdist(post.at, away)
            && game.wdist(*pos, away) >= PICKET_MIN_FROM_CITY
            && AdvancedAi::post_stands(&game, 0, *pos)
    }) {
        assert!(
            AdvancedAi::land_walk(&game, away, home, &passable, Some(pos)).is_some(),
            "{pos:?} nearer the rival city does not cut the walk"
        );
    }
    assert_eq!(ai.recon_disruption.picket(scout), Some(post.at));
    // Nothing to explore: the Scout walks to the post over the turns and
    // then holds it.
    let mut turns = 0;
    loop {
        fresh(&mut game, scout);
        game.turn += 1;
        ai.recon_disruption_plan(&game, 0);
        let step = ai.recon_disruption_step(&mut game, 0, scout);
        if game.units[&scout].pos == post.at {
            assert_eq!(ai.recon_disruption_step(&mut game, 0, scout), Some(false));
            break;
        }
        assert_eq!(step, Some(true), "the Scout walks toward its post");
        turns += 1;
        assert!(turns < 30, "the post is reached within thirty turns");
    }
    assert_eq!(
        ai.recon_disruption.post(1).map(|post| post.at),
        Some(post.at)
    );
}

#[test]
fn the_border_watch_is_the_first_tile_outside_the_border_when_nothing_cuts_the_walk() {
    let (mut game, _) = peace_field(36);
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let away = game.cities[&game.player_city_ids(1)[0]].pos;
    let scout = game.spawn_test_unit("scout", 0, home);
    fresh(&mut game, scout);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&game, 0);
    let post = *ai
        .recon_disruption
        .post(1)
        .expect("the neighbour has a post");
    assert!(
        !post.pass,
        "an open field has no single tile that cuts the walk"
    );
    assert!(
        game.wdist(post.at, away) < game.wdist(post.at, home),
        "the watch stands on their side"
    );
    assert!(game.map.tiles[&post.at]
        .owner_city
        .and_then(|city| game.cities.get(&city))
        .is_none_or(|city| city.owner == 0));
    assert!(game.wdist(post.at, away) >= PICKET_MIN_FROM_CITY);
}

/// Every tile of the walk used to be tried in turn, with a search each. A walk around one
/// now clears the others it passes by, and the post is the one that trying them all names.
#[test]
fn the_post_is_the_first_tile_that_cuts_the_walk() {
    let mut rng = crate::rng::Rng::new(77_013);
    let (mut passes, mut watches, mut later) = (0, 0, 0);
    for seed in 0..60 {
        let (mut game, _) = peace_field(36 + seed % 5);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        let away = game.cities[&game.player_city_ids(1)[0]].pos;
        for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
            if rng.below(100) < 38 && game.city_at(pos).is_none() {
                mountain(&mut game, pos);
            }
        }
        let span = game.wdist(home, away);
        let walkable = |pos: Pos| {
            game.wdist(pos, home) + game.wdist(pos, away) <= span + PICKET_WINDOW_SLACK
                && game
                    .map
                    .get(pos)
                    .is_some_and(|tile| game.rules.is_passable(tile))
        };
        let post = AdvancedAi::read_picket_post(&game, 0, 1, home, away);
        let Some(walk) = AdvancedAi::land_walk(&game, away, home, &walkable, None) else {
            assert!(post.is_none());
            continue;
        };
        let mut stands = walk;
        stands.retain(|pos| {
            let city = game.map.tiles[pos].owner_city;
            game.wdist(*pos, away) >= PICKET_MIN_FROM_CITY
                && AdvancedAi::post_stands(&game, 0, *pos)
                && city.is_none_or(|city| game.cities[&city].owner != 1)
        });
        let cuts =
            |pos: &Pos| AdvancedAi::land_walk(&game, away, home, &walkable, Some(*pos)).is_none();
        let pass = stands.iter().position(cuts);
        let named = post.map(|post| (post.at, post.pass));
        let first = pass.or((!stands.is_empty()).then_some(0));
        assert_eq!(
            named,
            first.map(|at| (stands[at], pass.is_some())),
            "{seed}"
        );
        passes += usize::from(pass.is_some());
        later += usize::from(pass.is_some_and(|at| at > 0));
        watches += usize::from(pass.is_none() && named.is_some());
    }
    assert!(
        later > 3 && watches > 3,
        "{passes} passes, {later} of them past the first tile, and {watches} watches"
    );
}

/// The claim is checked in a real game: on a small four-major board with
/// both genes on for every seat, the plan draws screen stands and picket
/// posts — including a pass — before the turn limit.
#[test]
fn the_picket_draws_orders_in_a_real_game() {
    use crate::ai::Ai;
    let mut game = Game::new_full(4, 44, 28, 26_082_414, 140, 2, true);
    // This pins the recon gene on the board it was written against; the
    // barbarian seat's rung moved to Emperor by default on 2026-09-11
    // and is not what is under test here.
    game.set_barbarian_difficulty("prince").unwrap();
    game.set_fog_memory(false);
    game.set_war_ledger(false);
    let mut ais: Vec<AdvancedAi> = (0..game.players.len())
        .map(|_| {
            let mut ai = AdvancedAi::new();
            ai.enable_pass_picket_2();
            ai
        })
        .collect();
    let (mut pickets, mut passes) = (0usize, 0usize);
    while game.winner.is_none() && game.turn <= game.max_turns {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        let plan = &ais[pid].recon_disruption;
        if plan.turn == Some(game.turn) {
            pickets += plan.pickets.len();
            passes += plan.posts.values().filter(|post| post.pass).count();
        }
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    assert!(pickets > 0, "a recon unit was sent to a post");
    assert!(
        passes > 0,
        "a pass was found on some walk ({pickets} picket-turns)"
    );
}

#[test]
fn a_scout_can_cross_its_own_column_to_block_the_pass_this_turn() {
    let (mut game, walk, home, _) = corridor_board();
    game.map.clear_rivers();
    let scout = game.spawn_test_unit("scout", 0, home);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&game, 0);
    let post = ai.recon_disruption.post(1).unwrap().at;
    let our_side = |distance| {
        walk.iter()
            .copied()
            .find(|pos| {
                game.wdist(*pos, post) == distance
                    && game.wdist(*pos, home) < game.wdist(post, home)
            })
            .expect("the near-side corridor")
    };
    let start = our_side(2);
    let middle = our_side(1);
    let far_side = walk
        .iter()
        .copied()
        .find(|pos| game.wdist(*pos, post) == 1 && game.wdist(*pos, home) > game.wdist(post, home))
        .unwrap();
    game.relocate(scout, start);
    fresh(&mut game, scout);
    game.spawn_test_unit("warrior", 0, middle);
    game.spawn_test_unit("builder", 0, post);
    game.spawn_test_unit("settler", 1, far_side);
    assert!(ai.settler_at_picket(&game, 0, post));
    assert!(
        !game.can_move(scout, post),
        "a single Move cannot cover two edges"
    );
    assert!(
        game.path_to(scout, post).is_some(),
        "the whole walk crosses the friendly warrior"
    );
    assert_eq!(ai.recon_disruption_step(&mut game, 0, scout), Some(true));
    assert_eq!(game.units[&scout].pos, post);
}

#[test]
fn surplus_idle_warrior_pickets_uncovered_pass_under_version_two() {
    let (mut game, walk, home, _) = corridor_board();
    let garrison = game.spawn_test_unit("warrior", 0, home);
    let field_pos = walk
        .iter()
        .copied()
        .find(|pos| game.wdist(*pos, home) == 2 && game.city_at(*pos).is_none())
        .expect("open field tile near home");
    let field_warrior = game.spawn_test_unit("warrior", 0, field_pos);
    fresh(&mut game, garrison);
    fresh(&mut game, field_warrior);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&game, 0);
    let post = *ai.recon_disruption.post(1).expect("pass post");
    assert!(post.pass);
    assert_eq!(
        ai.recon_disruption.picket(garrison),
        None,
        "home city garrison must stay in the city"
    );
    assert_eq!(
        ai.recon_disruption.picket(field_warrior),
        Some(post.at),
        "surplus field warrior seals the uncovered mountain pass"
    );
}

#[test]
fn idle_unit_body_blocks_planned_settle_site_from_approaching_rival_settler() {
    let (mut game, field) = peace_field(40);
    let site = field;
    let settler_pos = game
        .wring(site, 2)
        .into_iter()
        .find(|pos| AdvancedAi::post_stands(&game, 0, *pos))
        .expect("settler approach tile");
    let blocker_start = game
        .nbrs(site)
        .into_iter()
        .find(|pos| *pos != settler_pos && AdvancedAi::post_stands(&game, 0, *pos))
        .expect("blocker start tile");
    let rival_settler = game.spawn_test_unit("settler", 1, settler_pos);
    let blocker = game.spawn_test_unit("warrior", 0, blocker_start);
    fresh(&mut game, rival_settler);
    fresh(&mut game, blocker);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.settler_targets.insert(999, site);
    ai.recon_disruption_plan(&game, 0);
    assert_eq!(
        ai.recon_disruption.block(blocker),
        Some(site),
        "blocker should target our contested planned settle site"
    );
    assert_eq!(ai.recon_disruption_step(&mut game, 0, blocker), Some(true));
    assert_eq!(game.units[&blocker].pos, site);
    assert!(
        !game.can_move(rival_settler, site),
        "rival Settler is physically blocked from our planned site at peace"
    );
    assert!(!game.is_at_war(0, 1));
}

#[test]
fn idle_unit_interposes_in_front_of_frontier_rival_settler() {
    let (mut game, _) = peace_field(41);
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let settler_pos = game
        .wring(home, 5)
        .into_iter()
        .find(|pos| AdvancedAi::post_stands(&game, 0, *pos))
        .expect("frontier settler tile");
    let blocker_start = game
        .nbrs(settler_pos)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) < 5 && AdvancedAi::post_stands(&game, 0, *pos))
        .expect("tile between settler and capital");
    let one_back = game
        .nbrs(blocker_start)
        .into_iter()
        .find(|pos| {
            *pos != settler_pos
                && game.wdist(*pos, home) < game.wdist(blocker_start, home)
                && AdvancedAi::post_stands(&game, 0, *pos)
        })
        .expect("start tile 1 step behind block");
    let rival_settler = game.spawn_test_unit("settler", 1, settler_pos);
    let scout = game.spawn_test_unit("scout", 0, one_back);
    fresh(&mut game, rival_settler);
    fresh(&mut game, scout);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&game, 0);
    let block = ai
        .recon_disruption
        .block(scout)
        .expect("scout should intercept approaching frontier settler");
    assert_eq!(game.wdist(block, settler_pos), 1);
    assert!(
        game.wdist(block, home) < game.wdist(settler_pos, home),
        "block tile lies strictly between rival settler and our city"
    );
    assert_eq!(ai.recon_disruption_step(&mut game, 0, scout), Some(true));
    assert_eq!(game.units[&scout].pos, block);
}

/// A straight, flat neck. The Settler sees our first two landing tiles
/// as forward progress. The rest of its movement fan is mountain.
fn flat_pass() -> (Game, u32, [Pos; 4]) {
    let (mut g, _) = peace_field(41);
    g.map.clear_rivers();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let rival = g.cities[&g.player_city_ids(1)[0]].pos;
    let from = g
        .wring(home, 6)
        .into_iter()
        .find(|&at| {
            g.wdist(rival, at) >= 8
                && g.wdisk(at, 2).len() == 19
                && AdvancedAi::post_stands(&g, 0, at)
        })
        .unwrap();
    let walk = AdvancedAi::land_walk(&g, from, home, &|_| true, None).unwrap();
    let [first, second, back, spare] = [walk[0], walk[1], walk[2], walk[3]];
    for at in g.wdisk(from, 2) {
        if ![from, first, second].contains(&at) {
            mountain(&mut g, at);
        }
    }
    let settler = g.spawn_test_unit("settler", 1, from);
    fresh(&mut g, settler);
    assert!(g.path_to(settler, second).is_some());
    (g, settler, [first, second, back, spare])
}

#[test]
fn a_flat_pass_needs_both_landings_held_even_on_the_next_turn() {
    use super::super::{GrandStrategy, StrategicPlan};
    let (mut g, settler, [first, second, back, spare]) = flat_pass();
    let scout = g.spawn_test_unit("scout", 0, first);
    let warrior = g.spawn_test_unit("warrior", 0, back);
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let guard = g.spawn_test_unit("warrior", 0, home);
    fresh(&mut g, scout);
    fresh(&mut g, warrior);
    // Prove both sides of the crossing rule with a real movement flood.
    assert!(!g.reachable(settler).contains(&first));
    assert_eq!(g.path_to(settler, second), Some(vec![first, second]));
    g.units.get_mut(&settler).unwrap().moves_left = 0.0;
    g.players[0].explored.remove(&spare);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(scout), Some(first));
    assert_eq!(ai.recon_disruption.block(warrior), Some(second));
    assert_eq!(ai.recon_disruption.block(guard), None);
    assert!(ai.scout_intercepts(&g, scout));
    for uid in [scout, warrior] {
        ai.advance_unit_serial(&mut g, 0, uid, &plan, false, false);
    }
    assert_eq!(g.units[&scout].pos, first);
    assert_eq!(g.units[&warrior].pos, second);
    fresh(&mut g, settler);
    assert!(!g
        .reachable(settler)
        .iter()
        .any(|at| [first, second].contains(at)));
    assert!(!g.is_at_war(0, 1));
    g.turn += 1;
    assert!(!ai.scout_intercepts(&g, scout), "orders expire every turn");
    fresh(&mut g, scout);
    fresh(&mut g, warrior);
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(scout), Some(first));
    assert_eq!(ai.recon_disruption.block(warrior), Some(second));
    g.remove_unit(settler);
    g.turn += 1;
    ai.recon_disruption_plan(&g, 0);
    assert!(ai.recon_disruption.blocks.is_empty());
    assert!(!ai.scout_intercepts(&g, scout));
}

#[test]
fn a_hill_pass_costs_the_settler_its_whole_move() {
    let (mut g, settler, [first, second, ..]) = flat_pass();
    g.map.tiles.get_mut(&first).unwrap().hills = true;
    // The hill hides the rival from the far side. A lookout behind it
    // can see the approach without occupying either landing.
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let lookout = g
        .nbrs(g.units[&settler].pos)
        .into_iter()
        .find(|&at| g.wdist(home, at) == 7)
        .unwrap();
    g.map.tiles.get_mut(&lookout).unwrap().terrain = name!("grassland");
    g.spawn_test_unit("builder", 0, lookout);
    let scout = g.spawn_test_unit("scout", 0, second);
    fresh(&mut g, scout);
    assert!(g.reachable(settler).contains(&first));
    assert!(!g.reachable(settler).contains(&second));
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(scout), Some(first));
    assert!(ai.scout_intercepts(&g, scout));
    assert_eq!(ai.recon_disruption_step(&mut g, 0, scout), Some(true));
    assert!(!g.reachable(settler).contains(&first));
    assert!(!g.reachable(settler).contains(&second));
}

#[test]
fn pickets_spare_guards_wounded_units_and_unreachable_orders() {
    let (mut g, settler, [first, second, _, spare]) = flat_pass();
    let scout = g.spawn_test_unit("scout", 0, first);
    let warrior = g.spawn_test_unit("warrior", 0, spare);
    fresh(&mut g, scout);
    fresh(&mut g, warrior);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.settler_guards.insert(999, scout);
    g.units.get_mut(&warrior).unwrap().hp = 30;
    ai.recon_disruption_plan(&g, 0);
    assert!(ai.recon_disruption.blocks.is_empty());
    ai.settler_guards.clear();
    g.units.get_mut(&warrior).unwrap().hp = 100;
    g.units.get_mut(&warrior).unwrap().moves_left = 1.0;
    assert!(g.path_to(settler, second).is_some());
    assert!(g.path_to(warrior, second).is_none());
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(warrior), None);
    assert!(
        !ai.scout_intercepts(&g, scout),
        "a partial screen cannot commandeer exploration"
    );
    g.at_war.insert((0, 1));
    fresh(&mut g, warrior);
    ai.recon_disruption_plan(&g, 0);
    assert!(ai.recon_disruption.blocks.is_empty());
    assert_eq!(g.units[&settler].owner, 1);
}

#[test]
fn an_exploring_scout_surveys_a_reachable_pass_then_resumes_the_sweep() {
    let (mut g, walk, home, away) = corridor_board();
    g.map.clear_rivers();
    let post = AdvancedAi::read_picket_post(&g, 0, 1, home, away).unwrap();
    assert!(post.pass);
    let i = walk.iter().position(|&p| p == post.at).unwrap();
    let scout = g.spawn_test_unit("scout", 0, walk[i + 2]);
    fresh(&mut g, scout);
    let new = g
        .wdisk(post.at, 2)
        .into_iter()
        .find(|&tile| {
            !walk.contains(&tile)
                && tile != away
                && !g.unit_would_see_from(scout, g.units[&scout].pos, tile)
                && g.unit_would_see_from(scout, post.at, tile)
        })
        .unwrap();
    g.players[0].explored.remove(&new);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.picket(scout), Some(post.at));
    assert_eq!(ai.scout_pass_step(&mut g, 0, scout), Some(true));
    assert_eq!(g.units[&scout].pos, post.at);
    assert!(g.unit_visible_tiles(scout).contains(&new));
    g.players[0].explored.insert(new);
    g.turn += 1;
    fresh(&mut g, scout);
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.scout_pass_step(&mut g, 0, scout), None);
}

#[test]
fn a_pass_out_of_sight_never_reveals_a_rivals_settler() {
    let (mut g, settler, [first, _, _, spare]) = flat_pass();
    let only = g.spawn_test_unit("horseman", 0, spare);
    fresh(&mut g, only);
    assert!(g.path_to(only, first).is_some());
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(!g.sees(&visible, g.units[&settler].pos));
    ai.recon_disruption_plan(&g, 0);
    assert!(ai.recon_disruption.blocks.is_empty());
}

#[test]
fn three_free_units_can_cover_a_fork_beyond_a_pass() {
    let (mut g, settler, [first, second, ..]) = flat_pass();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let from = g.units[&settler].pos;
    let fork = g
        .nbrs(first)
        .into_iter()
        .find(|&at| {
            at != second && g.wdist(at, from) == 2 && g.wdist(at, home) < g.wdist(from, home)
        })
        .unwrap();
    g.map.tiles.get_mut(&fork).unwrap().terrain = name!("grassland");
    assert!(g.threat_reach(settler).contains(&fork));
    let scout = g.spawn_test_unit("scout", 0, first);
    let soldier = g.spawn_test_unit("warrior", 0, second);
    let archer = g.spawn_test_unit("archer", 0, fork);
    for uid in [scout, soldier, archer] {
        fresh(&mut g, uid);
    }
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&g, 0);
    for (uid, at) in [(scout, first), (soldier, second), (archer, fork)] {
        assert_eq!(ai.recon_disruption.block(uid), Some(at));
        assert_eq!(ai.recon_disruption_step(&mut g, 0, uid), Some(false));
        assert!(!g.reachable(settler).contains(&at));
    }
    // The Settler can use the fork again as soon as the Archer leaves.
    g.remove_unit(archer);
    g.turn += 1;
    assert!(g.path_to(settler, fork).is_some());
    ai.recon_disruption_plan(&g, 0);
    assert!(ai.recon_disruption.urgent.is_empty());
}

#[test]
fn a_flexible_scout_does_not_displace_the_only_possible_partner() {
    assert_eq!(
        super::intercept::cover_landings(&[vec![(1, 10), (2, 20)], vec![(2, 10)]]),
        Some(vec![20, 10])
    );
    assert!(super::intercept::cover_landings(&[vec![(1, 10)], vec![(2, 10)]]).is_none());
}

#[test]
fn two_soldiers_deny_the_only_foundable_landings_on_a_wide_frontier() {
    let (mut g, _) = peace_field(41);
    g.map.clear_rivers();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let rival = g.cities[&g.player_city_ids(1)[0]].pos;
    // Both adjacent forward tiles are four from our city. Other
    // approaches lead into the three-tile city exclusion zone.
    let from = g
        .wring(home, 5)
        .into_iter()
        .find(|&at| {
            g.wdist(at, rival) >= 8
                && g.wdisk(at, 2).len() == 19
                && g.nbrs(at)
                    .into_iter()
                    .filter(|&p| g.wdist(home, p) == 4)
                    .count()
                    == 2
        })
        .unwrap();
    let settler = g.spawn_test_unit("settler", 1, from);
    fresh(&mut g, settler);
    let sites: Vec<_> = g
        .nbrs(from)
        .into_iter()
        .filter(|&at| g.wdist(home, at) == 4)
        .collect();
    for at in g.wring(from, 2) {
        if g.wdist(home, at) == 4 {
            mountain(&mut g, at);
        }
    }
    let advance = |g: &Game| {
        g.reachable(settler)
            .into_iter()
            .filter(|&at| g.wdist(at, home) < 5)
            .collect::<Vec<_>>()
    };
    assert!(advance(&g).len() > 3);
    assert_eq!(
        advance(&g)
            .iter()
            .filter(|&&at| !g.within_city_range(at))
            .count(),
        2
    );
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    for &at in &sites {
        let uid = g.spawn_test_unit("warrior", 0, at);
        fresh(&mut g, uid);
    }
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.urgent.len(), 2);
    for (&unit, &at) in &ai.recon_disruption.blocks {
        assert!(sites.contains(&at));
        assert_eq!(g.units[&unit].pos, at);
    }
    assert!(!advance(&g).is_empty());
    assert!(advance(&g).iter().all(|&at| g.within_city_range(at)));
}

#[test]
fn a_soldier_does_not_step_off_a_founding_tile_to_cover_another() {
    let (mut g, _) = peace_field(41);
    g.map.clear_rivers();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let away = g.cities[&g.player_city_ids(1)[0]].pos;
    let from = g
        .wring(home, 6)
        .into_iter()
        .find(|&at| g.wdist(away, at) > 8 && g.wdisk(at, 2).len() == 19)
        .unwrap();
    let path = AdvancedAi::land_walk(&g, from, home, &|_| true, None).unwrap();
    let site = path[0];
    let settler = g.spawn_test_unit("settler", 1, from);
    let guard = g.spawn_test_unit("warrior", 0, site);
    fresh(&mut g, settler);
    fresh(&mut g, guard);
    assert!(!g.within_city_range(site));
    assert!(g.path_to(settler, path[1]).is_some());
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(guard), Some(site));
    assert_eq!(ai.recon_disruption_step(&mut g, 0, guard), Some(false));
    assert!(g.path_to(settler, site).is_none());
    // A new target can appear while this block is already working.
    // If the guard steps off to cover it, the rival can found at once
    // and the target also falls within the new city's exclusion radius.
    ai.settler_targets.insert(999, path[1]);
    g.turn += 1;
    fresh(&mut g, guard);
    ai.recon_disruption_plan(&g, 0);
    assert!(g.founding_conflict(site, path[1]));
    assert_eq!(ai.recon_disruption.block(guard), Some(site));
    let second = g.spawn_test_unit("warrior", 0, path[2]);
    fresh(&mut g, second);
    g.turn += 1;
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(guard), Some(site));
    assert_eq!(ai.recon_disruption.block(second), Some(path[1]));
    assert_eq!(ai.recon_disruption_step(&mut g, 0, second), Some(true));
    assert!(g.path_to(settler, path[1]).is_none());
    g.remove_unit(guard);
    g.current = 1;
    g.apply(
        1,
        &Action::MoveTo {
            unit: settler,
            to: site,
        },
    )
    .unwrap();
    assert!(g.can_found_city(settler));
}

#[test]
fn a_nearby_soldier_can_watch_a_pass_while_the_scout_explores() {
    let (mut g, walk, home, away) = corridor_board();
    // Extend the narrow corridor to the edge of the rival capital.
    for exit in g.wdisk(away, 3) {
        if g.wdist(exit, away) >= 2 && !walk.contains(&exit) {
            mountain(&mut g, exit);
        }
    }
    let post = AdvancedAi::read_picket_post(&g, 0, 1, home, away)
        .unwrap()
        .at;
    assert!(AdvancedAi::pass_width(&g, 0, post) <= 3);
    let scout = g.spawn_test_unit("scout", 0, home);
    let index = walk.iter().position(|&p| p == post).unwrap();
    let soldier = g.spawn_test_unit("warrior", 0, walk[index + 1]);
    fresh(&mut g, soldier);
    fresh(&mut g, scout);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    assert!(g.wdist(home, post) > SETTLER_BLOCK_REACH);
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.picket(soldier), Some(post));
    assert_eq!(ai.recon_disruption.picket(scout), None);
    assert_eq!(ai.recon_disruption_step(&mut g, 0, soldier), Some(true));
    assert_eq!(g.units[&soldier].pos, post);
    ai.settler_guards.insert(1000, soldier);
    g.turn += 1;
    fresh(&mut g, soldier);
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.picket(soldier), None);
}

#[test]
fn a_new_city_changes_the_approach_but_the_adjacent_founding_site_stays_guarded() {
    let (mut g, _) = peace_field(41);
    g.map.clear_rivers();
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let rival = g.cities[&g.player_city_ids(1)[0]].pos;
    // The old city is closer to the occupied site than to the Settler.
    // A new city four tiles from both puts just the farther exit inside
    // its exclusion radius.
    let (from, site, post, town) = g
        .wring(home, 7)
        .into_iter()
        .filter(|&from| g.wdist(from, rival) >= 8)
        .find_map(|from| {
            let site = g.nbrs(from).into_iter().find(|&p| g.wdist(p, home) == 6)?;
            g.wring(from, 4)
                .into_iter()
                .filter(|&p| g.wdist(p, site) == 4 && !g.within_city_range(p))
                .find_map(|town| {
                    g.nbrs(site)
                        .into_iter()
                        .find(|&p| g.wdist(p, town) == 3 && g.wdist(p, from) == 2)
                        .map(|post| (from, site, post, town))
                })
        })
        .expect("the frontier contains a bend beside a legal settlement");
    for at in g.wdisk(from, 2) {
        if ![from, site, post].contains(&at) {
            mountain(&mut g, at);
        }
    }
    let settler = g.spawn_test_unit("settler", 1, from);
    let guard = g.spawn_test_unit("warrior", 0, site);
    fresh(&mut g, settler);
    fresh(&mut g, guard);
    let mut ai = AdvancedAi::new();
    ai.enable_pass_picket_2();
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(guard), Some(site));
    g.found_city_for(0, town, None);
    g.turn += 1;
    fresh(&mut g, guard);
    assert_eq!(g.wdist(from, town), g.wdist(site, town));
    assert!(!g.within_city_range(site));
    assert!(g.within_city_range(post));
    assert!(g.path_to(settler, post).is_some());
    ai.recon_disruption_plan(&g, 0);
    assert_eq!(ai.recon_disruption.block(guard), Some(site));
    assert_eq!(ai.recon_disruption_step(&mut g, 0, guard), Some(false));
    assert!(g.path_to(settler, site).is_none());
}
