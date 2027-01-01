//! `trader-braves-the-far-raid`.

use super::trader_braves_the_far_raid::{FAR_RAID_CAMP_TILES, FAR_RAID_UNIT_TILES};
use super::*;

/// One major with two cities 5-10 tiles apart (a domestic route), a
/// barbarian seat with no unit and no camp, Foreign Trade known (one route
/// slot), every unit removed, both queues cleared and the turn past the
/// opening. Returns the game, the capital and the second city.
fn trade_empire_beside_the_barbarians() -> Option<(Game, u32, u32)> {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, true);
    game.barb_pid?;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=10).contains(&game.wdist(**pos, home))
                && tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let second = game.spawn_test_unit("settler", 0, *sites.first()?);
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: second }).ok()?;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.turn = 60;
    for cid in game.player_city_ids(0) {
        game.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let other = *game
        .player_city_ids(0)
        .iter()
        .find(|cid| **cid != capital)?;
    (game.trade_capacity(0) > 0 && game.can_produce(0, capital, &trader()))
        .then_some((game, capital, other))
}

fn trader() -> Item {
    Item::Unit {
        unit: crate::name!("trader"),
    }
}

fn braver() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_trader_braves_the_far_raid();
    ai
}

/// A passable land tile exactly `distance` from `from`, as far as possible
/// from `away` (so a threat placed there for one city stays out of the
/// other's reach), lowest position on a tie.
fn land_at(game: &Game, from: Pos, distance: i32, away: Pos) -> Pos {
    game.map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, from) == distance
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(**pos).is_none()
        })
        .map(|(pos, _)| *pos)
        .max_by_key(|pos| (game.wdist(*pos, away), std::cmp::Reverse(*pos)))
        .unwrap_or_else(|| panic!("fixture: land {distance} tiles from the city"))
}

/// A camp site out of the gene's reach of both cities (four tiles or more)
/// but inside the old alarm's camp radius of both (seven tiles), so the old
/// test refuses every origin. Closest to both, lowest position on a tie.
fn far_camp_for_both(game: &Game, a: Pos, b: Pos) -> Pos {
    game.map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            [a, b].iter().all(|city| {
                (FAR_RAID_CAMP_TILES + 1..=crate::ai::BARBARIAN_TRADE_RISK_RADIUS)
                    .contains(&game.wdist(**pos, *city))
            }) && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .min_by_key(|pos| (game.wdist(*pos, a).max(game.wdist(*pos, b)), *pos))
        .expect("fixture: a camp site four to seven tiles from both cities")
}

fn barbarian(game: &mut Game, kind: &str, at: Pos) -> u32 {
    let barb = game.barb_pid.expect("fixture: a barbarian seat");
    game.spawn_test_unit(kind, barb, at)
}

#[test]
fn the_fixture_is_a_quiet_two_city_trade_empire() {
    let Some((game, capital, other)) = trade_empire_beside_the_barbarians() else {
        panic!("fixture: two cities, a trade slot and a barbarian seat");
    };
    assert!(AdvancedAi::empty_trade_slots(&game, 0, None) > 0);
    let stock = AdvancedAi::new();
    let ai = braver();
    for cid in [capital, other] {
        assert!(
            stock.idle_route_origin_safe(&game, 0, cid),
            "quiet: the old test agrees"
        );
        assert!(
            ai.idle_route_origin_safe(&game, 0, cid),
            "quiet: the gene agrees"
        );
    }
}

/// A camp five tiles out trips the old alarm (seven tiles) and pressure
/// (nine). The gene reads only a camp within three.
#[test]
fn a_camp_past_three_tiles_holds_only_the_old_test() {
    let Some((mut game, capital, other)) = trade_empire_beside_the_barbarians() else {
        panic!("fixture");
    };
    let (home, there) = (game.cities[&capital].pos, game.cities[&other].pos);
    let camp = land_at(&game, home, FAR_RAID_CAMP_TILES + 2, there);
    game.barb_camps.insert(camp, game.turn + 1_000);
    assert!(
        !AdvancedAi::new().idle_route_origin_safe(&game, 0, capital),
        "off: the old test refuses"
    );
    assert!(
        braver().idle_route_origin_safe(&game, 0, capital),
        "on: the camp is out of reach"
    );

    game.barb_camps.clear();
    let near = land_at(&game, home, FAR_RAID_CAMP_TILES, there);
    game.barb_camps.insert(near, game.turn + 1_000);
    assert!(
        !braver().idle_route_origin_safe(&game, 0, capital),
        "on: a camp at three holds"
    );
}

#[test]
fn a_soldier_holds_within_three_tiles_and_a_scout_only_next_door() {
    let Some((mut game, capital, other)) = trade_empire_beside_the_barbarians() else {
        panic!("fixture");
    };
    let (home, there) = (game.cities[&capital].pos, game.cities[&other].pos);
    let ai = braver();
    let stock = AdvancedAi::new();

    let far = land_at(&game, home, FAR_RAID_UNIT_TILES + 1, there);
    let warrior = barbarian(&mut game, "warrior", far);
    assert!(
        !stock.idle_route_origin_safe(&game, 0, capital),
        "off: a raider within six refuses"
    );
    assert!(
        ai.idle_route_origin_safe(&game, 0, capital),
        "on: four tiles is out of reach"
    );
    game.remove_unit(warrior);

    let near = land_at(&game, home, FAR_RAID_UNIT_TILES, there);
    let warrior = barbarian(&mut game, "warrior", near);
    assert!(
        !ai.idle_route_origin_safe(&game, 0, capital),
        "on: a soldier at three holds"
    );
    assert!(
        AdvancedAi::far_raid_holds_the_trader(&game, home)
            .is_some_and(|why| why.contains("warrior")),
        "the journal names the soldier"
    );
    game.remove_unit(warrior);

    let two = land_at(&game, home, 2, there);
    let scout = barbarian(&mut game, "scout", two);
    assert!(
        !stock.idle_route_origin_safe(&game, 0, capital),
        "off: the live Scout counts"
    );
    assert!(
        ai.idle_route_origin_safe(&game, 0, capital),
        "on: a Scout two tiles out reports, not raids"
    );
    game.remove_unit(scout);

    let next = land_at(&game, home, 1, there);
    barbarian(&mut game, "scout", next);
    assert!(
        !ai.idle_route_origin_safe(&game, 0, capital),
        "on: an adjacent Scout holds"
    );
}

/// The claim: with a camp four to seven tiles from both cities, the idle-route claim
/// trains a Trader only under the gene, and journals it.
#[test]
fn the_idle_route_claim_trains_its_trader_past_a_far_camp() {
    let Some((mut game, capital, other)) = trade_empire_beside_the_barbarians() else {
        panic!("fixture");
    };
    let (home, there) = (game.cities[&capital].pos, game.cities[&other].pos);
    let camp = far_camp_for_both(&game, home, there);
    game.barb_camps.insert(camp, game.turn + 1_000);

    let mut stock = AdvancedAi::new();
    stock.enable_trader_fills_the_idle_route();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_trader_for_idle_route(&mut off, 0, &plan);
    let queued = |g: &Game| {
        g.player_city_ids(0)
            .into_iter()
            .filter(|cid| g.cities[cid].queue.first() == Some(&trader()))
            .count()
    };
    assert_eq!(queued(&off), 0, "off: the far camp holds every origin");

    let mut ai = braver();
    ai.enable_trader_fills_the_idle_route();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert_ne!(
        plan.threatened_city,
        Some(capital),
        "fixture: the camp threatens no city"
    );
    ai.claim_trader_for_idle_route(&mut on, 0, &plan);
    assert_eq!(queued(&on), 1, "on: one Trader for the empty slot");
}

/// The purchase: the same far camp, Gold in the bank.
#[test]
fn the_idle_trader_purchase_buys_past_a_far_camp() {
    let Some((mut game, capital, other)) = trade_empire_beside_the_barbarians() else {
        panic!("fixture");
    };
    let (home, there) = (game.cities[&capital].pos, game.cities[&other].pos);
    let camp = far_camp_for_both(&game, home, there);
    game.barb_camps.insert(camp, game.turn + 1_000);
    game.players[0].gold = 400.0;
    let traders = |g: &Game| {
        g.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "trader")
            .count()
    };

    let mut stock = AdvancedAi::new();
    stock.enable_gold_buys_the_idle_trader();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    assert!(
        !stock.idle_trader_purchase(&mut off, 0, &plan),
        "off: nothing bought"
    );
    assert_eq!(traders(&off), 0);

    let mut ai = braver();
    ai.enable_gold_buys_the_idle_trader();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert!(
        ai.idle_trader_purchase(&mut on, 0, &plan),
        "on: the Trader is bought"
    );
    assert_eq!(traders(&on), 1);
}

#[test]
fn the_gene_is_an_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.trader_braves_the_far_raid);
    assert!(!AdvancedAi::legacy().trader_braves_the_far_raid);
    ai.enable_trader_braves_the_far_raid();
    assert!(ai.trader_braves_the_far_raid);
    ai.disable_trader_braves_the_far_raid();
    assert!(!ai.trader_braves_the_far_raid);
}

#[test]
fn visible_war_army_at_frontline_gates_redirects_idle_trader_origin_to_safe_rear_city() {
    let mut g = Game::new_full(2, 32, 20, 936_225, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = true;
    }
    let rear = g.found_city_for(0, (6, 10), None);
    let front = g.found_city_for(0, (14, 10), None);
    for cid in [rear, front] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 1;
        city.queue.clear();
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 20.0,
                ..Default::default()
            },
        );
    }
    g.found_city_for(1, (26, 10), None);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].gold = 600.0;
    g.current = 0;
    g.turn = 60;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    // Place a visible rival Swordsman 2 tiles from `front` (and >8 from `rear`).
    let enemy_pos = (16, 10);
    let enemy = g.spawn_test_unit("swordsman", 1, enemy_pos);
    g.spawn_test_unit("warrior", 0, (15, 10));
    assert!(g.unit_visible_to(enemy, 0));

    let mut ai = braver();
    ai.enable_trader_fills_the_idle_route();
    assert!(
        !ai.idle_route_origin_safe(&g, 0, front),
        "besieged frontline city must not buy/train an idle-slot Trader into an active war army"
    );
    assert!(
        ai.idle_route_origin_safe(&g, 0, rear),
        "unthreatened rear city remains eligible"
    );
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.idle_route_origin_safe(&g, 0, front),
        "frozen rival baseline stays unchanged"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    ai.claim_trader_for_idle_route(&mut g, 0, &plan);
    assert_eq!(g.cities[&rear].queue.first(), Some(&trader()));
    assert_ne!(g.cities[&front].queue.first(), Some(&trader()));
}
