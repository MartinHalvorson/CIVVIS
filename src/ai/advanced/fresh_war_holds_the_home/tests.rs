//! `fresh-war-holds-the-home`: a war declared on us opens a window that, at
//! parity, keeps Settlers off the declarer's ground and buys one shooter;
//! a war we declared, a stronger seat and an expired window do neither.
//!
//! The boards copy the live one of `hotseat-20261128T031456Z` p1 turns
//! 12-16: one Warrior home, the declarer's soldiers stronger, Gold for a
//! Slinger in the treasury.

use super::*;
use crate::game::Game;
use crate::Pos;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A flat grassland world of two met empires at peace, turn 60, our turn:
/// our capital at (6, 8) and our one Warrior at (11, 8); their capital far
/// away at (30, 16) and two of their Warriors at (12, 8) and (13, 8), in
/// sight of ours.
fn world() -> Game {
    world_with_majors(2)
}

fn world_with_majors(majors: usize) -> Game {
    let mut g = Game::new_full(majors, 36, 22, 7_511, 1_000, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, at(6, 8), None);
    g.found_city_for(1, at(30, 16), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0]
        .explored
        .extend(g.map.tiles.keys().copied().collect::<Vec<_>>());
    g.at_war.clear();
    g.turn = 60;
    g.current = 0;
    g.spawn_test_unit("warrior", 0, at(11, 8));
    g.spawn_test_unit("warrior", 1, at(12, 8));
    g.spawn_test_unit("warrior", 1, at(13, 8));
    g
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_fresh_war_holds_the_home();
    }
    ai
}

/// Our turn ends at peace; on their turn they declare; our next turn
/// starts at war.
fn declared_on(ai: &mut AdvancedAi, g: &mut Game) {
    ai.note_fresh_war_peace(g, 0);
    g.at_war.insert((0, 1));
    g.turn += 1;
    ai.observe_fresh_wars(g, 0);
}

fn shooters(g: &Game) -> usize {
    g.player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.rules.units[g.units[uid].kind].has_ranged_attack())
        .count()
}

#[cfg(any())]
fn fresh_war_holds_the_home_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.fresh_war_holds_the_home, "an opt-in ships off");
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "fresh_war_holds_the_home"));
    super::super::test_support::opt_in_off_in_both_controllers("fresh-war-holds-the-home", |ai| {
        ai.fresh_war_holds_the_home
    });
}

/// A declaration between our turns opens the window; a war already on at
/// the end of our turn (ours) opens none; with the gene off nothing opens.
#[cfg(any())]
fn a_war_declared_on_us_opens_the_window_and_ours_does_not() {
    let mut g = world();
    assert!(g.military_power(1) >= g.military_power(0));
    let mut ai = seat(true);
    declared_on(&mut ai, &mut g);
    assert_eq!(ai.fresh_war_window(&g, 0), Some((1, 61)));

    // Our own declaration: at war when our turn ends.
    let mut g = world();
    let mut ours = seat(true);
    g.at_war.insert((0, 1));
    ours.note_fresh_war_peace(&g, 0);
    g.turn += 1;
    ours.observe_fresh_wars(&g, 0);
    assert_eq!(ours.fresh_war_window(&g, 0), None, "a war we chose");

    // A war already on when the seat first looked: no peace was seen.
    let mut g = world();
    g.at_war.insert((0, 1));
    let mut late = seat(true);
    late.observe_fresh_wars(&g, 0);
    assert_eq!(late.fresh_war_window(&g, 0), None);

    let mut g = world();
    let mut off = seat(false);
    declared_on(&mut off, &mut g);
    assert_eq!(off.fresh_war_window(&g, 0), None);
    assert!(off.fresh_war_onsets.is_empty() && off.fresh_war_peace_seen.is_empty());
}

/// The window holds only while the declarer's military is at least ours,
/// and closes after `FRESH_WAR_TURNS` standard turns or at peace.
#[cfg(any())]
fn the_window_needs_parity_and_closes_with_time_and_peace() {
    let mut g = world();
    let mut ai = seat(true);
    declared_on(&mut ai, &mut g);
    assert!(ai.fresh_war_window(&g, 0).is_some());
    // Stronger than the declarer: the home is not held, the window waits.
    let extra: Vec<u32> = (0..3)
        .map(|i| g.spawn_test_unit("warrior", 0, at(5, 6 + i)))
        .collect();
    assert!(g.military_power(0) > g.military_power(1));
    assert_eq!(ai.fresh_war_window(&g, 0), None);
    for uid in extra {
        g.remove_unit(uid);
    }
    assert!(ai.fresh_war_window(&g, 0).is_some());
    // The last turn of the window, then past it.
    let duration = g.standard_duration(FRESH_WAR_TURNS);
    g.turn = 61 + duration - 1;
    ai.observe_fresh_wars(&g, 0);
    assert!(ai.fresh_war_window(&g, 0).is_some(), "still inside");
    g.turn += 1;
    ai.observe_fresh_wars(&g, 0);
    assert_eq!(ai.fresh_war_window(&g, 0), None, "past its time");
    assert!(ai.fresh_war_held_ground.is_empty());

    let mut g = world();
    let mut ai = seat(true);
    declared_on(&mut ai, &mut g);
    g.at_war.clear();
    g.turn += 1;
    ai.observe_fresh_wars(&g, 0);
    assert_eq!(ai.fresh_war_window(&g, 0), None, "peace closes it");
}

/// Ground within `FRESH_WAR_GROUND_RADIUS` of where the declarer's soldiers
/// were seen is no Settler site while the window holds, and only then.
#[cfg(any())]
fn the_declarers_ground_is_no_settler_site() {
    let site = at(15, 8);
    let far = at(20, 8);
    let mut g = world();
    assert!(g.wdist(at(13, 8), site) <= FRESH_WAR_GROUND_RADIUS);
    assert!(g.wdist(at(13, 8), far) > FRESH_WAR_GROUND_RADIUS);
    let mut ai = seat(true);
    assert!(
        !ai.settler_site_is_dead(0, site),
        "at peace the site is open"
    );
    declared_on(&mut ai, &mut g);
    assert!(ai.fresh_war_holds_the_ground(site));
    assert!(ai.settler_site_is_dead(0, site));
    assert!(!ai.settler_site_is_dead(0, far));
    // The soldiers walk away: the ground they were seen on stays held.
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    g.spawn_test_unit("warrior", 1, at(28, 16));
    g.spawn_test_unit("warrior", 1, at(29, 16));
    g.turn += 1;
    ai.observe_fresh_wars(&g, 0);
    assert!(ai.settler_site_is_dead(0, site), "last seen there");

    let mut g = world();
    let mut off = seat(false);
    declared_on(&mut off, &mut g);
    assert!(!off.settler_site_is_dead(0, site));
}

/// One shooter, once per window, with the Gold the seat holds; none when we
/// are the stronger, none with the gene off.
#[cfg(any())]
fn one_shooter_is_bought_once_per_window() {
    let mut g = world();
    g.players[0].gold = 500.0;
    g.players[1].gold = 500.0;
    // The declarer holds the Gold we do: a treasury counts toward military
    // power (`MILITARY_TREASURY_SHARE`), so the armies decide who is stronger.
    g.players[1].gold = 500.0;
    let mut ai = seat(true);
    declared_on(&mut ai, &mut g);
    assert_eq!(shooters(&g), 0);
    assert!(ai.fresh_war_defender_purchase(&mut g, 0));
    assert_eq!(shooters(&g), 1, "a ranged unit joined the capital");
    let city = g.city_at(at(6, 8)).expect("our capital");
    assert!(g
        .unit_ids_at(g.cities[&city].pos)
        .iter()
        .any(|uid| g.rules.units[g.units[uid].kind].has_ranged_attack()));
    assert!(
        !ai.fresh_war_defender_purchase(&mut g, 0),
        "once per window"
    );
    assert_eq!(shooters(&g), 1);

    let mut g = world();
    g.players[0].gold = 500.0;
    g.players[1].gold = 500.0;
    let mut off = seat(false);
    declared_on(&mut off, &mut g);
    assert!(!off.fresh_war_defender_purchase(&mut g, 0));
    assert_eq!(shooters(&g), 0);

    let mut g = world();
    g.players[0].gold = 500.0;
    g.players[1].gold = 500.0;
    for row in 6..9 {
        g.spawn_test_unit("warrior", 0, at(5, row));
    }
    let mut strong = seat(true);
    declared_on(&mut strong, &mut g);
    assert!(
        !strong.fresh_war_defender_purchase(&mut g, 0),
        "we are stronger"
    );
    assert_eq!(shooters(&g), 0);

    let mut g = world();
    g.players[0].gold = 0.0;
    let mut poor = seat(true);
    declared_on(&mut poor, &mut g);
    assert!(!poor.fresh_war_defender_purchase(&mut g, 0), "no Gold");
}

/// Both lines of ranged units are on sale. Military power still favours
/// the declarer and neither cost is out of reach.
fn defenders(medieval: bool) -> (Game, AdvancedAi, u32) {
    let mut g = world_with_majors(3);
    g.found_city_for(2, at(25, 4), None);
    g.players[0].met.insert(2);
    g.players[2].met.insert(0);
    let city = g.city_at(at(6, 8)).unwrap();
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.players[0].gold = 1200.0;
    g.players[1].gold = 1200.0;
    for tech in ["archery", "engineering"] {
        g.players[0].techs.insert(Name::from(tech));
    }
    if medieval {
        for tech in ["machinery", "military_engineering"] {
            g.players[0].techs.insert(Name::from(tech));
        }
    }
    for unit in if medieval {
        ["crossbowman", "trebuchet"]
    } else {
        ["archer", "catapult"]
    } {
        let unit = Name::from(unit);
        assert!(g.can_produce(0, city, &Item::Unit { unit }), "{unit}");
        assert!(g.unit_purchase_cost(0, city, &unit, "gold").unwrap() <= g.players[0].gold);
    }
    (g, seat(true), city)
}

fn buy(g: &mut Game, ai: &mut AdvancedAi, city: u32, expected: &str) {
    let before = g.players[0].gold;
    let price = g.unit_purchase_cost(0, city, expected, "gold").unwrap();
    assert!(ai.fresh_war_defender_purchase(g, 0));
    assert!(
        g.unit_ids_at(g.cities[&city].pos)
            .iter()
            .any(|uid| g.units[uid].owner == 0 && g.units[uid].kind.as_str() == expected),
        "expected {expected}"
    );
    assert!((before - g.players[0].gold - price).abs() < 1e-9);
    assert!(!ai.fresh_war_defender_purchase(g, 0));
}

#[cfg(any())]
fn the_stronger_field_shot_costs_less_than_the_siege_unit() {
    for (medieval, expected) in [(false, "archer"), (true, "crossbowman")] {
        let (mut g, mut ai, city) = defenders(medieval);
        declared_on(&mut ai, &mut g);
        buy(&mut g, &mut ai, city, expected);
    }
}

#[cfg(any())]
fn a_nearer_ship_or_a_tie_keeps_the_trebuchet() {
    for (distance, expected) in [(5, "trebuchet"), (6, "trebuchet"), (7, "crossbowman")] {
        let (mut g, mut ai, city) = defenders(true);
        let pos = at(6 + distance - 1, 9);
        assert_eq!(g.wdist(g.cities[&city].pos, pos), distance);
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        g.spawn_test_unit("galley", 1, pos);
        declared_on(&mut ai, &mut g);
        assert!(ai.fresh_war_seen.contains_key(&(1, pos)));
        buy(&mut g, &mut ai, city, expected);
    }
}

#[cfg(any())]
fn a_past_sighting_cannot_identify_a_current_target() {
    let (mut g, mut ai, city) = defenders(false);
    declared_on(&mut ai, &mut g);
    assert!(!ai.fresh_war_seen.is_empty());
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    g.spawn_test_unit("warrior", 1, at(29, 16));
    g.spawn_test_unit("warrior", 1, at(29, 15));
    g.host_observed = std::sync::Arc::new([at(6, 8)].into_iter().collect());
    assert!(!ai.fresh_war_faces_land(&g, 0, g.cities[&city].pos));
    buy(&mut g, &mut ai, city, "catapult");
}

#[cfg(any())]
fn the_unobserved_board_still_compares_the_base_shot() {
    let (mut g, mut ai, city) = defenders(false);
    g.host_observed = Default::default();
    declared_on(&mut ai, &mut g);
    buy(&mut g, &mut ai, city, "catapult");
}

#[cfg(any())]
fn a_ship_from_an_earlier_war_matters_but_a_neutral_ship_does_not() {
    for (war, expected) in [(true, "trebuchet"), (false, "crossbowman")] {
        let (mut g, mut ai, city) = defenders(true);
        let pos = at(10, 8);
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        g.spawn_test_unit("galley", 2, pos);
        if war {
            g.at_war.insert((0, 2));
        }
        declared_on(&mut ai, &mut g);
        assert_eq!(ai.fresh_war_window(&g, 0), Some((1, g.turn)));
        buy(&mut g, &mut ai, city, expected);
    }
}

#[cfg(any())]
fn a_shorter_skirmisher_cannot_replace_the_only_two_tile_shot() {
    let (mut g, mut ai, city) = defenders(true);
    declared_on(&mut ai, &mut g);
    let crossbow = Item::Unit {
        unit: crate::name!("crossbowman"),
    };
    g.replace_blocked_purchases(
        [(
            city,
            [Game::production_block_key(&crossbow)]
                .into_iter()
                .collect(),
        )]
        .into_iter()
        .collect(),
    );
    assert!(g.purchase_is_blocked(city, &crossbow));
    let recon = crate::name!("skirmisher");
    assert!(g.can_produce(0, city, &Item::Unit { unit: recon }));
    assert!(g.unit_purchase_cost(0, city, "skirmisher", "gold").unwrap() <= g.players[0].gold);
    buy(&mut g, &mut ai, city, "trebuchet");
}

#[cfg(any())]
fn saves_for_a_real_shooter_instead_of_buying_a_stopgap_catapult_against_land() {
    let (mut g, mut ai, city) = defenders(true);
    // Keep only Engineering + Machinery (obsoleting Archers, leaving Catapult
    // as the cheaper siege unit and Crossbowman as the real ranged shooter).
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    let cat_price = g.unit_purchase_cost(0, city, "catapult", "gold").unwrap();
    let xbow_price = g
        .unit_purchase_cost(0, city, "crossbowman", "gold")
        .unwrap();
    assert!(xbow_price > cat_price);

    // Treasury covers Catapult + reserve today, and 2 turns of income reach
    // Crossbowman well inside the fresh-war window.
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = ((xbow_price - cat_price) / 2.0).ceil() + 5.0;
    g.players[1].gold = g.players[0].gold;
    declared_on(&mut ai, &mut g);

    assert!(
        !ai.fresh_war_defender_purchase(&mut g, 0),
        "planning seat facing land invaders should save for Crossbowman instead of buying a stopgap Catapult"
    );
    assert_eq!(shooters(&g), 0);

    // Once income brings the Crossbowman in budget, buy the Crossbowman.
    g.turn += 2;
    g.players[0].gold += g.players[0].gold_per_turn * 2.0;
    g.players[1].gold = g.players[0].gold;
    ai.observe_fresh_wars(&g, 0);
    buy(&mut g, &mut ai, city, "crossbowman");
}

#[cfg(any())]
fn saves_for_a_real_shooter_before_enemy_land_units_enter_vision() {
    let (mut g, mut ai, city) = defenders(true);
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    let cat_price = g.unit_purchase_cost(0, city, "catapult", "gold").unwrap();
    let xbow_price = g
        .unit_purchase_cost(0, city, "crossbowman", "gold")
        .unwrap();
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = ((xbow_price - cat_price) / 2.0).ceil() + 5.0;
    g.players[1].gold = g.players[0].gold;
    // Enemy units stay out of sight on the turn war is declared (like Live Game 8 t151).
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    g.spawn_test_unit("warrior", 1, at(29, 16));
    g.spawn_test_unit("warrior", 1, at(29, 15));
    g.host_observed = std::sync::Arc::new([at(6, 8)].into_iter().collect());
    declared_on(&mut ai, &mut g);
    assert!(!ai.fresh_war_faces_land(&g, 0, g.cities[&city].pos));
    assert!(!ai.fresh_war_faces_sea(&g, 0, g.cities[&city].pos));

    assert!(
        !ai.fresh_war_defender_purchase(&mut g, 0),
        "planning seat should not panic-buy a Catapult on turn 1 before enemies enter vision when a Crossbowman is 2 turns away"
    );
    assert_eq!(shooters(&g), 0);

    // Frozen rival preserves pre-fix purchase behavior.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    buy(&mut frozen_g, &mut frozen, city, "catapult");

    // Once funded, buy the Crossbowman.
    g.turn += 2;
    g.players[0].gold += g.players[0].gold_per_turn * 2.0;
    g.players[1].gold = g.players[0].gold;
    ai.observe_fresh_wars(&g, 0);
    buy(&mut g, &mut ai, city, "crossbowman");
}

#[cfg(any())]
fn stopgap_siege_hold_releases_with_no_income_window_end_or_legacy() {
    // Zero income: cannot save for Crossbowman, so falls back to Catapult.
    let (mut g, mut ai, city) = defenders(true);
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    let cat_price = g.unit_purchase_cost(0, city, "catapult", "gold").unwrap();
    let xbow_price = g
        .unit_purchase_cost(0, city, "crossbowman", "gold")
        .unwrap();
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = 0.0;
    g.players[1].gold = g.players[0].gold;
    declared_on(&mut ai, &mut g);
    buy(&mut g, &mut ai, city, "catapult");

    // Final turn of window: no turns left to save, so falls back to Catapult.
    let (mut g, mut ai, city) = defenders(true);
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = (xbow_price - cat_price).ceil() + 10.0;
    g.players[1].gold = g.players[0].gold;
    declared_on(&mut ai, &mut g);
    let duration = g.standard_duration(FRESH_WAR_TURNS);
    g.turn += duration - 1;
    ai.observe_fresh_wars(&g, 0);
    buy(&mut g, &mut ai, city, "catapult");

    // Frozen rival chair preserves pre-fix purchase behavior.
    let (mut g, mut frozen, city) = defenders(true);
    frozen.set_rival_rules_frozen();
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = (xbow_price - cat_price).ceil() + 10.0;
    g.players[1].gold = g.players[0].gold;
    declared_on(&mut frozen, &mut g);
    buy(&mut g, &mut frozen, city, "catapult");
}

#[cfg(any())]
fn unpaid_fresh_war_window_holds_civil_gold_until_shooter_is_bought() {
    let (mut g, mut ai, city) = defenders(true);
    g.players[0]
        .techs
        .remove(&Name::from("military_engineering"));
    let cat_price = g.unit_purchase_cost(0, city, "catapult", "gold").unwrap();
    let xbow_price = g
        .unit_purchase_cost(0, city, "crossbowman", "gold")
        .unwrap();
    g.players[0].gold = cat_price + FRESH_WAR_PURCHASE_RESERVE + 10.0;
    g.players[0].gold_per_turn = ((xbow_price - cat_price) / 2.0).ceil() + 5.0;
    g.players[1].gold = g.players[0].gold;
    declared_on(&mut ai, &mut g);

    // While saving for the Crossbowman, the chest hold stays active so civil
    // buys (Monuments, Builders, Traders, Tiles) cannot drain the treasury.
    assert!(!ai.fresh_war_defender_purchase(&mut g, 0));
    assert!(ai.fresh_war_holds_the_chest(&g, 0));

    // Zero income releases the hold so civil buys are not stalled indefinitely.
    g.players[0].gold_per_turn = 0.0;
    assert!(!ai.fresh_war_holds_the_chest(&g, 0));
    g.players[0].gold_per_turn = ((xbow_price - cat_price) / 2.0).ceil() + 5.0;

    // Frozen rival chair stays bit-identical.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.fresh_war_holds_the_chest(&g, 0));

    // Buying the Crossbowman immediately releases the hold.
    g.turn += 2;
    g.players[0].gold += g.players[0].gold_per_turn * 2.0;
    g.players[1].gold = g.players[0].gold;
    ai.observe_fresh_wars(&g, 0);
    buy(&mut g, &mut ai, city, "crossbowman");
    assert!(!ai.fresh_war_holds_the_chest(&g, 0));
}
