//! `prod-tiles-call-the-builders`: the production ground the quota counts,
//! the quota itself, and the Builder it orders where the stock 60% cover is
//! already met.
use super::*;

/// One founded capital (ten Production a turn) whose six first-ring tiles
/// are bare Grassland, with Mining and Construction researched. A live-style
/// worked assignment is set per test through `observed_city_worked_tiles`.
fn ring_fixture(tag: &str, seed: u64) -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(
        1,
        24,
        16,
        crate::rng::fixture_seed(tag, seed),
        250,
        0,
        false,
    );
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = game.player_city_ids(0)[0];
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    game.players[0].gold = 500.0;
    game.players[0].gold_per_turn = 5.0;
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].techs.insert(crate::name!("construction"));
    let center = game.cities[&cid].pos;
    let ring: Vec<Pos> = game.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center && game.wdist(center, *pos) == 1)
        .collect();
    assert_eq!(ring.len(), 6, "the founded city owns its first ring");
    for pos in &ring {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    (game, cid, ring)
}

fn set_worked(game: &mut Game, cid: u32, worked: &[Pos]) {
    game.cities.get_mut(&cid).unwrap().pop = worked.len() as i32;
    std::sync::Arc::make_mut(&mut game.observed_city_worked_tiles).insert(cid, worked.to_vec());
}

fn hills(game: &mut Game, pos: Pos, terrain: Name) {
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = terrain;
    tile.hills = true;
}

fn forest(game: &mut Game, pos: Pos) {
    game.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("forest"));
}

/// Worked hills and forests count, whatever they pay; an idle tile counts
/// only when it already yields Food. Flat Grassland (a Farm, no Production)
/// never counts, and neither does an improved tile.
#[cfg(any())]
fn the_backlog_counts_worked_production_ground_and_good_idle_ground() {
    let (mut game, cid, ring) = ring_fixture("PRODTILES", 93_101);
    let [worked_hills, worked_desert_hills, worked_forest, idle_hills, idle_desert_hills, worked_flat] =
        [ring[0], ring[1], ring[2], ring[3], ring[4], ring[5]];
    hills(&mut game, worked_hills, crate::name!("grassland"));
    hills(&mut game, worked_desert_hills, crate::name!("desert"));
    forest(&mut game, worked_forest);
    hills(&mut game, idle_hills, crate::name!("grassland"));
    hills(&mut game, idle_desert_hills, crate::name!("desert"));
    set_worked(
        &mut game,
        cid,
        &[
            worked_hills,
            worked_desert_hills,
            worked_forest,
            worked_flat,
        ],
    );
    assert!(
        game.workable_tile_yields(idle_desert_hills).food < 1.0,
        "Desert Hills pay no Food"
    );
    assert!(game.workable_tile_yields(idle_hills).food >= 1.0);
    for pos in [
        worked_hills,
        worked_desert_hills,
        worked_forest,
        idle_hills,
        idle_desert_hills,
    ] {
        assert!(
            BasicAi::production_improvement_fits(&game, 0, pos),
            "a Mine or Lumber Mill fits {pos:?}"
        );
    }
    assert!(
        !BasicAi::production_improvement_fits(&game, 0, worked_flat),
        "only a Farm fits bare flat Grassland"
    );
    assert_eq!(
        BasicAi::production_tile_backlog(&game, 0),
        ProductionTileBacklog { worked: 3, idle: 1 },
        "the worked Desert Hills count; the idle Desert Hills do not"
    );
    // An improved tile is no backlog.
    game.map.tiles.get_mut(&worked_hills).unwrap().improvement = Some(crate::name!("mine"));
    game.map.tiles.get_mut(&idle_hills).unwrap().improvement = Some(crate::name!("mine"));
    assert_eq!(
        BasicAi::production_tile_backlog(&game, 0),
        ProductionTileBacklog { worked: 2, idle: 0 }
    );
    // A pillaged Mine is repaired without a charge, so it asks for none.
    game.map.tiles.get_mut(&worked_hills).unwrap().pillaged = true;
    game.map.tiles.get_mut(&idle_hills).unwrap().pillaged = true;
    assert_eq!(
        BasicAi::production_tile_backlog(&game, 0),
        ProductionTileBacklog { worked: 2, idle: 0 }
    );
    // Without Construction the worked forest takes no Lumber Mill: only the
    // worked Desert Hills remain.
    game.players[0].techs.remove(&crate::name!("construction"));
    assert_eq!(BasicAi::production_tile_backlog(&game, 0).worked, 1);
}

/// A pass over the cities asks the quota once per city, and each ask counts
/// the whole empire. Inside one query scope the count is taken once and
/// shared; outside one each ask takes its own; a shared count is the count
/// taken afresh.
#[cfg(any())]
fn one_query_scope_counts_the_production_ground_once() {
    let (game, _cid, _ring) = ring_fixture("production-census-once", 1);
    let censuses = || PRODUCTION_TILE_CENSUSES.with(std::cell::Cell::get);
    let before = censuses();
    let fresh = BasicAi::production_tile_backlog(&game, 0);
    assert_eq!(BasicAi::production_tile_backlog(&game, 0), fresh);
    assert_eq!(censuses() - before, 2, "unscoped, each ask counts afresh");
    let before = censuses();
    {
        let _memo = game.query_memo();
        for _ in 0..3 {
            assert_eq!(BasicAi::production_tile_backlog(&game, 0), fresh);
        }
    }
    assert_eq!(censuses() - before, 1, "one scope, one count");
}

/// Off, the quota is the stock 60% of the backlog. On, one charge per worked
/// production tile, 60% of the rest, and half a charge per good idle tile,
/// and never below the stock quota.
#[cfg(any())]
fn the_quota_asks_a_charge_per_worked_production_tile() {
    let (mut game, cid, ring) = ring_fixture("PRODQUOTA", 93_102);
    for pos in &ring[..3] {
        hills(&mut game, *pos, crate::name!("grassland"));
    }
    hills(&mut game, ring[5], crate::name!("plains"));
    // Three worked hills, one worked flat (a Farm), one idle plains hills.
    set_worked(&mut game, cid, &[ring[0], ring[1], ring[2], ring[3]]);
    let backlog = BasicAi::unimproved_worked_tiles(&game, 0);
    assert_eq!(backlog, 4, "four worked tiles take an improvement");
    let stock = BasicAi::new();
    let (wanted, production) = stock.worked_backlog_charges_wanted(&game, 0, backlog);
    assert_eq!(production, None);
    assert!((wanted - 4.0 * BasicAi::WORKED_BACKLOG_COVER).abs() < 1e-9);
    let mut gene = BasicAi::new();
    gene.prod_tiles_call_the_builders = true;
    let (wanted, production) = gene.worked_backlog_charges_wanted(&game, 0, backlog);
    assert_eq!(
        production,
        Some(ProductionTileBacklog { worked: 3, idle: 1 })
    );
    let expected = 3.0 + BasicAi::WORKED_BACKLOG_COVER + IDLE_PRODUCTION_TILE_CHARGE;
    assert!(
        (wanted - expected).abs() < 1e-9,
        "{wanted} against {expected}"
    );
    assert!(gene.production_tile_quota_note(&game, 0).is_some());
    assert!(stock.production_tile_quota_note(&game, 0).is_none());
}
