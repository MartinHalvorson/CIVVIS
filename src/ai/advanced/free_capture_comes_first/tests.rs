use super::*;

const OUR_CITY: Pos = (4, 10);
const RIVAL_CITY: Pos = (19, 10);
/// Where the soldier stands in the field, and the tile east of it.
const POST: Pos = (10, 10);
const EAST: Pos = (11, 10);

/// Open grassland with no units: our city at (4, 10), a rival major's at
/// (19, 10), the two at war.
fn board() -> Game {
    let mut g = at_peace();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    assert!(g.is_at_war(0, 1));
    g
}

fn at_peace() -> Game {
    let mut g = Game::new_full(2, 32, 20, 48_551, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, OUR_CITY, None);
    g.found_city_for(1, RIVAL_CITY, None);
    g.record_contact(0, 1);
    g
}

fn with_the_gene() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_free_capture_comes_first();
    ai
}

/// Off, the step says nothing and the board is as it was.
#[test]
fn off_the_step_is_none() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    let mut off = AdvancedAi::new();
    assert_eq!(off.free_capture_first_step(&mut g, 0, warrior, false), None);
    assert_eq!(g.units[&builder].owner, 1);
    assert_eq!(g.units[&warrior].pos, POST);
}

/// On, a Builder alone on the next tile is ours after the step.
#[test]
fn a_builder_alone_beside_the_soldier_is_taken() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    let mut on = with_the_gene();
    assert_eq!(
        on.free_capture_first_step(&mut g, 0, warrior, false),
        Some(true)
    );
    assert_eq!(g.units[&builder].owner, 0);
    assert_eq!(g.units[&warrior].pos, EAST);
    assert_eq!(g.players[0].counters.get("captured:builder"), Some(&1));
}

/// A Settler outranks a Builder when both stand beside the soldier.
#[test]
fn a_settler_is_taken_before_a_builder() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    let settler = g.spawn_unit("settler", 1, (9, 10));
    let mut on = with_the_gene();
    assert_eq!(
        on.free_capture_first_step(&mut g, 0, warrior, false),
        Some(true)
    );
    assert_eq!(g.units[&settler].owner, 0);
    assert_eq!(g.units[&builder].owner, 1);
}

/// At peace a neighbour's Builder is not a prize.
#[test]
fn at_peace_nothing_is_taken() {
    let mut g = at_peace();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    let mut on = with_the_gene();
    assert_eq!(on.free_capture_first_step(&mut g, 0, warrior, false), None);
    assert_eq!(g.units[&builder].owner, 1);
}

/// An enemy soldier we can see within two tiles of the Builder makes the
/// step a fight: the unit's turn goes on as before.
#[test]
fn an_enemy_soldier_in_sight_near_the_prize_holds_the_step() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    let guard = g.spawn_unit("warrior", 1, (12, 10));
    assert_eq!(g.wdist(g.units[&guard].pos, EAST), 1);
    let sight = g.player_vision_frame(0);
    assert!(g.sees(&sight, (12, 10)), "fixture: the guard is in sight");
    let mut on = with_the_gene();
    assert_eq!(on.free_capture_first_step(&mut g, 0, warrior, false), None);
    assert_eq!(g.units[&builder].owner, 1);
    assert_eq!(g.units[&warrior].pos, POST);
}

/// A soldier on the Builder's own tile: the tile is not a pickup at all.
#[test]
fn a_guarded_builder_is_left() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    g.spawn_unit("warrior", 1, EAST);
    let mut on = with_the_gene();
    assert_eq!(on.free_capture_first_step(&mut g, 0, warrior, false), None);
    assert_eq!(g.units[&builder].owner, 1);
}

/// Under half health the unit keeps its turn for healing.
#[test]
fn a_badly_wounded_unit_does_not_step() {
    let mut g = board();
    let warrior = g.spawn_unit("warrior", 0, POST);
    let builder = g.spawn_unit("builder", 1, EAST);
    g.units.get_mut(&warrior).unwrap().hp = FREE_CAPTURE_MIN_HP - 1;
    let mut on = with_the_gene();
    assert_eq!(on.free_capture_first_step(&mut g, 0, warrior, false), None);
    assert_eq!(g.units[&builder].owner, 1);
    g.units.get_mut(&warrior).unwrap().hp = FREE_CAPTURE_MIN_HP;
    assert_eq!(
        on.free_capture_first_step(&mut g, 0, warrior, false),
        Some(true)
    );
}

/// The only soldier of a city stays in it while an enemy soldier in sight is
/// three tiles from the city, and steps out once a second soldier holds it.
#[test]
fn the_only_soldier_of_a_city_stays_while_an_enemy_is_near_it() {
    let mut g = board();
    let keeper = g.spawn_unit("warrior", 0, OUR_CITY);
    let builder = g.spawn_unit("builder", 1, (3, 10));
    // A Scout of ours two tiles east keeps the enemy in sight.
    g.spawn_unit("scout", 0, (6, 10));
    let raider = g.spawn_unit("warrior", 1, (7, 10));
    assert_eq!(
        g.wdist(g.units[&raider].pos, OUR_CITY),
        GARRISON_CLEAR_TILES
    );
    assert!(g.wdist(g.units[&raider].pos, (3, 10)) > FREE_CAPTURE_CLEAR_TILES);
    let sight = g.player_vision_frame(0);
    assert!(g.sees(&sight, (7, 10)), "fixture: the raider is in sight");
    let mut on = with_the_gene();
    assert_eq!(on.free_capture_first_step(&mut g, 0, keeper, false), None);
    assert_eq!(g.units[&builder].owner, 1);
    g.spawn_unit("archer", 0, OUR_CITY);
    assert_eq!(
        on.free_capture_first_step(&mut g, 0, keeper, false),
        Some(true)
    );
    assert_eq!(g.units[&builder].owner, 0);
}

/// The step comes before the rest of the unit's turn: a unit the battle
/// planner has already placed this turn holds its tile without the gene, and
/// with it takes the Builder first.
#[test]
fn the_step_comes_before_the_battle_planners_claim() {
    for gene in [false, true] {
        let mut g = board();
        let warrior = g.spawn_unit("warrior", 0, POST);
        let builder = g.spawn_unit("builder", 1, EAST);
        let mut ai = if gene {
            with_the_gene()
        } else {
            AdvancedAi::new()
        };
        ai.battle_planner_ordered.insert(warrior);
        let plan = super::super::StrategicPlan {
            strategy: super::super::GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        let _ = ai.advanced_military_step(&mut g, 0, warrior, &plan);
        assert_eq!(
            g.units[&builder].owner == 0,
            gene,
            "gene {gene}: the Builder is ours only with it"
        );
    }
}
