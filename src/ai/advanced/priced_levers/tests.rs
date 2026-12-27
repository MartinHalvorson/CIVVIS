use super::*;
use crate::Pos;

const OUR_CITY: Pos = (4, 10);
const NEAR_CITY: Pos = (12, 10);
const FAR_CITY: Pos = (24, 10);

/// Open grassland with no units: our capital at (4, 10), a rival major's at
/// (12, 10) and another's at (24, 10). Seat 0 is the measured one.
fn board() -> Game {
    board_with(0)
}

/// `board()` with `city_states` city-states on it as well.
fn board_with(city_states: usize) -> Game {
    let mut g = Game::new_full(3, 32, 20, 48_551, 250, city_states, true);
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
    g.found_city_for(1, NEAR_CITY, None);
    g.found_city_for(2, FAR_CITY, None);
    g.handicap_exempt.insert(0);
    g
}

fn settlers(g: &Game, owner: usize) -> usize {
    g.units
        .values()
        .filter(|unit| unit.owner == owner && unit.kind == "settler")
        .count()
}

/// With every lever off the board is left alone, whatever the turn.
#[test]
fn off_nothing_is_touched() {
    let mut g = board();
    g.spawn_unit("settler", 1, NEAR_CITY);
    g.turn = FREE_SETTLER_TURN;
    let mut off = AdvancedAi::new();
    off.pull_the_priced_levers(&mut g, 0);
    assert_eq!(settlers(&g, 0), 0);
    assert_eq!(settlers(&g, 1), 1);
    assert_eq!(off.priced_levers, Pulled::default());
}

/// The free Settler comes once, in the capital, on turn 20 and not before.
#[test]
fn the_free_settler_comes_once_on_its_turn() {
    let mut g = board();
    let mut on = AdvancedAi::new();
    on.enable_price_free_settler();
    g.turn = FREE_SETTLER_TURN - 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(settlers(&g, 0), 0, "not before its turn");
    for turn in FREE_SETTLER_TURN..FREE_SETTLER_TURN + 3 {
        g.turn = turn;
        on.pull_the_priced_levers(&mut g, 0);
    }
    assert_eq!(settlers(&g, 0), 1, "one Settler, however many turns pass");
    let settler = g
        .units
        .values()
        .find(|unit| unit.kind == "settler")
        .unwrap();
    assert_eq!(settler.pos, OUR_CITY);
    assert_eq!(settlers(&g, 1) + settlers(&g, 2), 0);
}

/// A seat the screen does not measure pulls nothing: a rival chair that
/// carried a lever would play as before.
#[test]
fn a_seat_that_is_not_measured_pulls_nothing() {
    let mut g = board();
    g.spawn_unit("settler", 0, OUR_CITY);
    g.turn = FREE_SETTLER_TURN;
    let mut chair = AdvancedAi::new();
    chair.enable_price_free_settler();
    chair.enable_price_neighbour_founds_nothing();
    chair.pull_the_priced_levers(&mut g, 1);
    assert_eq!(settlers(&g, 1), 0);
    assert_eq!(settlers(&g, 0), 1);
}

/// One Settler of the nearest rival goes, from turn 15: the next one stays,
/// and so do the far rival's.
#[test]
fn the_neighbour_loses_one_settler_and_no_more() {
    let mut g = board();
    let mut on = AdvancedAi::new();
    on.enable_price_neighbour_loses_a_settler();
    g.spawn_unit("settler", 1, NEAR_CITY);
    g.spawn_unit("settler", 2, FAR_CITY);
    g.turn = BLOCK_FROM_TURN - 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(settlers(&g, 1), 1, "not before turn 15");
    g.turn = BLOCK_FROM_TURN;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(settlers(&g, 1), 0);
    assert_eq!(settlers(&g, 2), 1, "the far rival keeps its own");
    g.spawn_unit("settler", 1, NEAR_CITY);
    g.turn += 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(settlers(&g, 1), 1, "the second one stays");
    assert_eq!(on.priced_levers.settlers_removed, 1);
}

/// Every Settler of the nearest rival goes on turns 15 to 60, and none after.
#[test]
fn the_neighbour_founds_nothing_through_turn_sixty() {
    let mut g = board();
    let mut on = AdvancedAi::new();
    on.enable_price_neighbour_founds_nothing();
    g.spawn_unit("settler", 2, FAR_CITY);
    for turn in [BLOCK_FROM_TURN, 30, BLOCK_THROUGH_TURN] {
        g.spawn_unit("settler", 1, NEAR_CITY);
        g.spawn_unit("settler", 1, NEAR_CITY);
        g.turn = turn;
        on.pull_the_priced_levers(&mut g, 0);
        assert_eq!(settlers(&g, 1), 0, "turn {turn}");
    }
    g.spawn_unit("settler", 1, NEAR_CITY);
    g.turn = BLOCK_THROUGH_TURN + 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(
        settlers(&g, 1),
        1,
        "after turn 60 the neighbour settles again"
    );
    assert_eq!(settlers(&g, 2), 1);
    assert_eq!(on.priced_levers.settlers_removed, 6);
}

/// The free Builder comes once, in the capital, on turn 20.
#[test]
fn the_free_builder_comes_once_on_its_turn() {
    let mut g = board();
    let mut on = AdvancedAi::new();
    on.enable_price_free_builder();
    g.turn = FREE_SETTLER_TURN - 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert!(g.units.values().all(|unit| unit.kind != "builder"));
    for turn in FREE_SETTLER_TURN..FREE_SETTLER_TURN + 3 {
        g.turn = turn;
        on.pull_the_priced_levers(&mut g, 0);
    }
    let builders: Vec<_> = g
        .units
        .values()
        .filter(|unit| unit.kind == "builder")
        .collect();
    assert_eq!(builders.len(), 1);
    assert_eq!((builders[0].owner, builders[0].pos), (0, OUR_CITY));
}

/// On turn 30 our seat and every living major have met, both ways, and the
/// two rivals have not met each other by it.
#[test]
fn every_rival_is_met_on_turn_thirty() {
    let mut g = board();
    let mut on = AdvancedAi::new();
    on.enable_price_meets_every_rival();
    assert!(!g.has_met(0, 1) && !g.has_met(0, 2), "fixture: strangers");
    let strangers = g.has_met(1, 2);
    g.turn = MEET_TURN - 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert!(!g.has_met(0, 1), "not before turn 30");
    g.turn = MEET_TURN;
    on.pull_the_priced_levers(&mut g, 0);
    for rival in [1, 2] {
        assert!(g.has_met(0, rival) && g.has_met(rival, 0), "rival {rival}");
    }
    assert_eq!(g.has_met(1, 2), strangers);
}

/// Before turn 50 an explorer's goal lies within eight tiles of the Palace,
/// and from turn 50 it may lie anywhere. Without the lever the same Scout
/// aims past the leash.
#[test]
fn explorers_keep_near_home_until_turn_fifty() {
    use crate::ai::{KEEP_NEAR_HOME_TILES, KEEP_NEAR_HOME_UNTIL};
    let mut g = board();
    // The Scout stands seven tiles from the Palace, away from both rivals,
    // and has seen everything within nine tiles of it: the only fog left is
    // past the leash.
    let scout = g.spawn_unit("scout", 0, (OUR_CITY.0, OUR_CITY.1 - 7));
    g.players[0].explored.clear();
    let seen = g.wdisk(OUR_CITY, KEEP_NEAR_HOME_TILES + 1);
    g.players[0].explored.extend(seen);
    g.turn = 10;
    let with_the_lever = || {
        let mut ai = AdvancedAi::new();
        ai.enable_price_explorers_keep_near_home();
        ai
    };

    let goal = AdvancedAi::new()
        .base
        .exploration_goal(&g, 0, scout, false)
        .expect("fixture: fog remains past the leash");
    assert!(g.wdist(OUR_CITY, goal) > KEEP_NEAR_HOME_TILES);
    assert_eq!(
        with_the_lever().base.exploration_goal(&g, 0, scout, false),
        None
    );

    // Fog inside the leash is still a goal.
    let inside = g.wdisk((OUR_CITY.0 - 3, OUR_CITY.1), 1);
    for pos in &inside {
        g.players[0].explored.remove(pos);
    }
    let near = with_the_lever()
        .base
        .exploration_goal(&g, 0, scout, false)
        .expect("fog inside the leash");
    assert!(g.wdist(OUR_CITY, near) <= KEEP_NEAR_HOME_TILES);
    g.players[0].explored.extend(inside);

    // From turn 50 the lever changes nothing.
    g.turn = KEEP_NEAR_HOME_UNTIL;
    let late = AdvancedAi::new().base.exploration_goal(&g, 0, scout, false);
    assert!(late.is_some());
    assert_eq!(
        with_the_lever().base.exploration_goal(&g, 0, scout, false),
        late
    );

    // A seat the screen does not measure explores as it did.
    g.turn = 10;
    g.handicap_exempt.remove(&0);
    assert!(with_the_lever()
        .base
        .exploration_goal(&g, 0, scout, false)
        .is_some());
}

/// A measured seat plans on its own view of the board and replays the plan
/// (`observed_player`: every seat `gene_screen` measures). Its Settler has to
/// stand on the played board, not on the view the plan is dropped with: pulled
/// from inside the plan, five of the six levers changed nothing in 100 games.
#[test]
fn a_seat_that_plans_on_its_own_view_gets_its_settler_on_the_board() {
    use crate::ai::Ai;
    let held = |g: &Game| settlers(g, 0) + g.cities.values().filter(|city| city.owner == 0).count();
    let play = |lever: bool| {
        let mut g = board();
        g.turn = FREE_SETTLER_TURN;
        let mut seat = AdvancedAi::new();
        seat.set_fog_honest(true);
        if lever {
            seat.enable_price_free_settler();
        }
        seat.take_turn(&mut g, 0);
        (held(&g), seat.priced_levers.settler_given)
    };
    let (without, _) = play(false);
    let (with, given) = play(true);
    assert!(given, "the lever was pulled");
    assert_eq!(with, without + 1, "the Settler stands on the played board");
}

/// A standing Spaceport on an owned tile of `owner`'s first city.
fn give_pad(g: &mut Game, owner: usize) -> Pos {
    let cid = g.player_city_ids(owner)[0];
    let centre = g.cities[&cid].pos;
    let pad = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city owns a free land tile");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    pad
}

/// The rivals' Spaceports are pillaged on turn 130 and every 20 turns after
/// it, every 10 under the faster lever; ours is left standing.
#[test]
fn the_rival_pads_are_pillaged_on_the_levers_turns() {
    let mut g = board();
    let ours = give_pad(&mut g, 0);
    let theirs = [give_pad(&mut g, 1), give_pad(&mut g, 2)];
    let standing = |g: &Game, pad: Pos| !g.map.get(pad).unwrap().pillaged;
    let mut slow = AdvancedAi::new();
    slow.enable_price_rival_pads_disrupted();
    g.turn = PADS_FROM_TURN - 1;
    slow.pull_the_priced_levers(&mut g, 0);
    assert!(theirs.iter().all(|pad| standing(&g, *pad)));
    g.turn = PADS_FROM_TURN;
    slow.pull_the_priced_levers(&mut g, 0);
    assert!(theirs.iter().all(|pad| !standing(&g, *pad)));
    assert!(standing(&g, ours));
    assert_eq!(slow.priced_levers.pads_disrupted, 2);
    assert_eq!(g.players[0].counters.get("price:pads_disrupted"), Some(&2));
    // Repaired: the slower lever waits twenty turns, the faster one ten.
    for pad in theirs {
        g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    }
    g.turn = PADS_FROM_TURN + PADS_EVERY_OFTEN;
    slow.pull_the_priced_levers(&mut g, 0);
    assert!(theirs.iter().all(|pad| standing(&g, *pad)));
    let mut often = AdvancedAi::new();
    often.enable_price_rival_pads_disrupted_often();
    often.pull_the_priced_levers(&mut g, 0);
    assert!(theirs.iter().all(|pad| !standing(&g, *pad)));
    for pad in theirs {
        g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    }
    g.turn = PADS_FROM_TURN + PADS_EVERY;
    slow.pull_the_priced_levers(&mut g, 0);
    assert!(theirs.iter().all(|pad| !standing(&g, *pad)));
    assert_eq!(slow.priced_levers.pads_disrupted, 4);
}

/// The positions of `owner`'s Warriors, in order.
fn warriors(g: &Game, owner: usize) -> Vec<Pos> {
    let mut at: Vec<Pos> = g
        .units
        .values()
        .filter(|unit| unit.owner == owner && unit.kind == "warrior")
        .map(|unit| unit.pos)
        .collect();
    at.sort_unstable();
    at
}

/// A war a rival opens on us costs it the half of its land soldiers nearest
/// our cities, once; its civilians and the other rival's soldiers stay.
#[test]
fn the_invaders_are_halved_once_a_war() {
    let mut g = board();
    for x in [6, 8, 13, 14] {
        g.spawn_unit("warrior", 1, (x, 10));
    }
    g.spawn_unit("settler", 1, (7, 10));
    g.spawn_unit("warrior", 2, (22, 10));
    let mut seat = AdvancedAi::new();
    seat.enable_price_invaders_halved();
    g.turn = 40;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(warriors(&g, 1).len(), 4, "no war, nothing is removed");
    g.record_contact(0, 1);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.current = 1;
    g.apply(1, &crate::game::Action::DeclareWar { player: 0 })
        .expect("the rival may declare");
    g.current = 0;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(warriors(&g, 1), vec![(13, 10), (14, 10)]);
    assert_eq!(settlers(&g, 1), 1);
    assert_eq!(warriors(&g, 2).len(), 1);
    g.turn += 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(warriors(&g, 1).len(), 2, "once a war");
    assert_eq!(seat.priced_levers.invaders_removed, 2);
    assert_eq!(
        g.players[0].counters.get("price:invaders_removed"),
        Some(&2)
    );
}

/// On turn 50 the city-state city nearest our capital falls to us, once; a
/// board whose city-states stand out of reach is left alone.
#[test]
fn the_near_city_state_joins_on_its_turn() {
    let mut g = board_with(1);
    let minor = (0..g.players.len())
        .find(|&seat| g.players[seat].is_city_state())
        .expect("the board has a city-state");
    g.found_city_for(minor, (8, 14), None);
    let (gap, cid) = g
        .cities
        .values()
        .filter(|city| city.owner == minor)
        .map(|city| (g.wdist(OUR_CITY, city.pos), city.id))
        .min()
        .unwrap();
    assert!(gap <= CITY_STATE_REACH, "{gap}");
    let mut seat = AdvancedAi::new();
    seat.enable_price_city_state_joins();
    g.turn = CITY_STATE_TURN - 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.cities[&cid].owner, minor, "not before its turn");
    g.turn = CITY_STATE_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.cities[&cid].owner, 0);
    assert_eq!(
        g.players[0].counters.get("price:city_states_taken"),
        Some(&1)
    );
    let held = g.player_city_ids(0).len();
    g.turn += 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(0).len(), held, "once a game");

    let mut far = board();
    let mut seat = AdvancedAi::new();
    seat.enable_price_city_state_joins();
    far.turn = CITY_STATE_TURN;
    seat.pull_the_priced_levers(&mut far, 0);
    assert_eq!(far.player_city_ids(0).len(), 1, "no city-state, no city");
    assert_eq!(far.players[0].counters.get("price:city_states_taken"), None);
}

/// On turn 60 every city of the nearest rival falls to us, once, and that
/// rival is out of the game; the far rival keeps its own.
#[test]
fn the_neighbour_is_conquered_on_its_turn() {
    let mut g = board();
    g.found_city_for(1, (12, 15), None);
    let theirs = g.player_city_ids(1).len();
    assert_eq!(theirs, 2);
    let mut seat = AdvancedAi::new();
    seat.enable_price_neighbour_conquered();
    g.turn = CONQUEST_TURN - 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(1).len(), theirs, "not before its turn");
    g.turn = CONQUEST_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(1).len(), 0);
    assert_eq!(g.player_city_ids(0).len(), 1 + theirs);
    assert_eq!(
        g.player_city_ids(2).len(),
        1,
        "the far rival keeps its city"
    );
    assert_eq!(
        g.players[0].counters.get("price:neighbour_cities_taken"),
        Some(&2)
    );
    g.found_city_for(2, (24, 15), None);
    g.turn += 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(2).len(), 2, "once a game");
}

/// The border dose takes the neighbour's three cities nearest our capital on
/// turn 60 and leaves it the rest; the late dose takes them all on turn 100.
#[test]
fn the_border_cities_fall_on_turn_sixty_and_the_late_conquest_on_one_hundred() {
    let grown = || {
        let mut g = board();
        for site in [(12, 15), (12, 5), (17, 10), (17, 15)] {
            g.found_city_for(1, site, None);
        }
        assert_eq!(g.player_city_ids(1).len(), 5);
        g
    };
    let mut g = grown();
    let mut seat = AdvancedAi::new();
    seat.enable_price_neighbour_three_cities();
    g.turn = CONQUEST_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(0).len(), 1 + BORDER_CITIES);
    let left: Vec<Pos> = g
        .player_city_ids(1)
        .iter()
        .map(|cid| g.cities[cid].pos)
        .collect();
    assert_eq!(left.len(), 2, "the neighbour lives on");
    assert!(
        left.iter().all(|pos| pos.0 == 17),
        "its far cities are the ones it keeps: {left:?}"
    );
    assert_eq!(
        g.players[0].counters.get("price:neighbour_cities_taken"),
        Some(&3)
    );

    let mut g = grown();
    let mut seat = AdvancedAi::new();
    seat.enable_price_neighbour_conquered_late();
    g.turn = CONQUEST_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(1).len(), 5, "not on turn 60");
    g.turn = LATE_CONQUEST_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(g.player_city_ids(1).len(), 0);
    assert_eq!(g.player_city_ids(0).len(), 6);
}

/// The free army stands once, on turn 40, each soldier on its own dry tile
/// within reach of our capital.
#[test]
fn the_free_army_stands_once_around_the_capital() {
    let mut g = board();
    let mut seat = AdvancedAi::new();
    seat.enable_price_free_army();
    let ours = |g: &Game| -> Vec<Pos> {
        let mut at: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| unit.owner == 0)
            .map(|unit| unit.pos)
            .collect();
        at.sort_unstable();
        at
    };
    g.turn = ARMY_TURN - 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert!(ours(&g).is_empty(), "not before its turn");
    g.turn = ARMY_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    let at = ours(&g);
    assert_eq!(at.len(), ARMY.len());
    let mut distinct = at.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), ARMY.len(), "one soldier a tile");
    assert!(at
        .iter()
        .all(|pos| *pos != OUR_CITY && g.wdist(OUR_CITY, *pos) <= 3));
    assert_eq!(
        g.players[0].counters.get("price:army_units"),
        Some(&(ARMY.len() as i64))
    );
    g.turn += 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(ours(&g).len(), ARMY.len(), "once a game");
}

/// Each dose of the army fields its own soldiers, the late one on its turn.
#[test]
fn the_doses_of_the_army_field_their_own_soldiers() {
    let kinds = |g: &Game| -> Vec<String> {
        let mut kinds: Vec<String> = g
            .units
            .values()
            .filter(|unit| unit.owner == 0)
            .map(|unit| unit.kind.to_string())
            .collect();
        kinds.sort();
        kinds
    };
    let dose = |enable: fn(&mut AdvancedAi), turn: u32| {
        let mut g = board();
        let mut seat = AdvancedAi::new();
        enable(&mut seat);
        g.turn = turn;
        seat.pull_the_priced_levers(&mut g, 0);
        kinds(&g)
    };
    assert_eq!(
        dose(AdvancedAi::enable_price_free_swordsmen, ARMY_TURN),
        ["swordsman"; 4]
    );
    assert_eq!(
        dose(AdvancedAi::enable_price_free_shooters, ARMY_TURN),
        ["archer", "archer", "archer", "archer", "catapult", "catapult"]
    );
    assert_eq!(
        dose(AdvancedAi::enable_price_free_archers, ARMY_TURN),
        ["archer"; 3]
    );
    assert!(dose(AdvancedAi::enable_price_free_army_late, ARMY_TURN).is_empty());
    assert_eq!(
        dose(AdvancedAi::enable_price_free_army_late, LATE_ARMY_TURN).len(),
        ARMY.len()
    );
}

/// The paid Archers are ordered from turn 30, one a city that can train
/// one, at the head of its queue, and never more than three.
#[test]
fn the_paid_archers_are_ordered_once_from_turn_thirty() {
    let mut g = board();
    g.players[0].techs.insert(crate::name!("archery"));
    g.current = 0;
    let archer = crate::game::Item::Unit {
        unit: crate::name!("archer"),
    };
    let ours = g.player_city_ids(0)[0];
    let mut seat = AdvancedAi::new();
    g.turn = PAID_FROM;
    seat.claim_the_paid_archers(&mut g, 0);
    assert_ne!(
        g.cities[&ours].queue.first(),
        Some(&archer),
        "off: no order"
    );
    seat.enable_three_archers_by_turn_forty();
    g.turn = PAID_FROM - 1;
    seat.claim_the_paid_archers(&mut g, 0);
    assert_ne!(g.cities[&ours].queue.first(), Some(&archer), "not yet");
    g.turn = PAID_FROM;
    seat.claim_the_paid_archers(&mut g, 0);
    assert_eq!(g.cities[&ours].queue.first(), Some(&archer));
    assert_eq!(seat.priced_levers.paid_archers, 1, "one city, one order");
    seat.claim_the_paid_archers(&mut g, 0);
    assert_eq!(
        seat.priced_levers.paid_archers, 1,
        "a city training a soldier is passed over"
    );
    assert_eq!(g.players[0].counters.get("price:paid_archers"), Some(&1));
}

/// The paid floor is lent only inside its window, the larger when both are on.
#[test]
fn the_paid_army_floor_holds_inside_its_window() {
    let mut g = board();
    let mut seat = AdvancedAi::new();
    g.turn = FLOOR_FROM;
    assert_eq!(seat.opening_army_floor(&g), None, "off, nothing is lent");
    seat.enable_army_floor_two_a_city();
    assert_eq!(seat.opening_army_floor(&g), Some(2.0));
    g.turn = FLOOR_FROM - 1;
    assert_eq!(seat.opening_army_floor(&g), None);
    g.turn = FLOOR_UNTIL + 1;
    assert_eq!(seat.opening_army_floor(&g), None);
    g.turn = FLOOR_UNTIL;
    seat.enable_army_floor_three_a_city();
    assert_eq!(seat.opening_army_floor(&g), Some(3.0));
}

/// The at-war dose waits for a war a rival opens on us, whatever the turn.
#[test]
fn the_army_at_war_waits_for_the_rivals_declaration() {
    let mut g = board();
    let mut seat = AdvancedAi::new();
    seat.enable_price_free_army_at_war();
    let ours = |g: &Game| g.units.values().filter(|unit| unit.owner == 0).count();
    g.turn = LATE_ARMY_TURN + 5;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(ours(&g), 0, "at peace nothing stands");
    g.record_contact(0, 1);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.current = 1;
    g.apply(1, &crate::game::Action::DeclareWar { player: 0 })
        .expect("the rival may declare");
    g.current = 0;
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(ours(&g), ARMY.len());
    seat.pull_the_priced_levers(&mut g, 0);
    assert_eq!(ours(&g), ARMY.len(), "once a game");
}

/// The turn after the army's the seat is at war with the nearest rival and
/// with nobody else.
#[test]
fn the_war_on_the_neighbour_is_declared_the_turn_after_the_army() {
    let mut g = board();
    let mut seat = AdvancedAi::new();
    seat.enable_price_war_on_the_neighbour();
    g.current = 0;
    g.turn = ARMY_TURN;
    seat.pull_the_priced_levers(&mut g, 0);
    assert!(!g.is_at_war(0, 1), "not on the army's turn");
    g.turn = ARMY_TURN + 1;
    seat.pull_the_priced_levers(&mut g, 0);
    assert!(g.is_at_war(0, 1));
    assert!(!g.is_at_war(0, 2), "the far rival is left alone");
    assert_eq!(g.players[0].counters.get("price:wars_declared"), Some(&1));
}

/// A met rival that stands a Spaceport has its cities shown to us on every
/// fifth turn. A racer we have not met keeps its fog, and so does a met
/// rival with no pad.
#[test]
fn the_racers_cities_are_charted_on_the_levers_turns() {
    let mut g = board();
    g.record_contact(0, 1);
    let pad = give_pad(&mut g, 2);
    let seen = |g: &Game, at: Pos| g.players[0].explored.contains(&at);
    assert!(!seen(&g, FAR_CITY), "fixture: the far city is in fog");
    let near_before = seen(&g, NEAR_CITY);
    let mut on = AdvancedAi::new();
    on.enable_price_racers_charted();
    g.turn = CHART_EVERY * 20;
    on.pull_the_priced_levers(&mut g, 0);
    assert!(!seen(&g, FAR_CITY), "a racer we have not met");
    g.record_contact(0, 2);
    g.turn += 1;
    on.pull_the_priced_levers(&mut g, 0);
    assert!(!seen(&g, FAR_CITY), "not between the lever's turns");
    g.turn = CHART_EVERY * 21;
    on.pull_the_priced_levers(&mut g, 0);
    assert!(seen(&g, FAR_CITY) && seen(&g, pad));
    assert_eq!(seen(&g, NEAR_CITY), near_before, "a rival with no pad");
    assert_eq!(on.priced_levers.cities_charted, 1);
    assert_eq!(g.players[0].counters.get("price:cities_charted"), Some(&1));
    // Seen once, a city is not counted again.
    g.turn = CHART_EVERY * 22;
    on.pull_the_priced_levers(&mut g, 0);
    assert_eq!(on.priced_levers.cities_charted, 1);
}
