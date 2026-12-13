//! `plaza-waits-for-the-backlog-builder`: the Science Plaza's claims leave a
//! held backlog Builder at its city's head.

use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// `backlog-builder-takes-the-queue`'s backlogged empire: a capital and a
/// second city on bare grassland hills (a Mine apiece with Mining), no
/// Builder, a Settler walking. The capital, at population 7, holds a
/// Government Plaza when `plaza` (else a Campus and no Plaza) and `head` at
/// the head of its queue; the second city trains a Warrior.
fn science_empire(plaza: bool, head: Item) -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 24, 16, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    game.spawn_unit("settler", 0, home);
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    for cid in [capital, second] {
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position == center || game.map.tiles[&position].district.is_some() {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue = vec![unit("warrior")];
    }
    let district = if plaza {
        crate::name!("government_plaza")
    } else {
        crate::name!("campus")
    };
    let site = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != home && game.map.tiles[position].district.is_none())
        .unwrap();
    game.map.tiles.get_mut(&site).unwrap().district = Some(district);
    let city = game.cities.get_mut(&capital).unwrap();
    city.districts.insert(district, site);
    city.pop = 7;
    city.queue = vec![head];
    (game, capital, second)
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

/// The live seat: the backlog's Builder claim and the Plaza's tier and
/// district claims, on a Science aim. `waits` turns this gene on.
fn scientist(waits: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_plaza_serves_the_scientist_2();
    ai.enable_plaza_serves_the_scientist_3();
    ai.plaza_waits_for_the_backlog_builder = waits;
    ai
}

fn head(g: &Game, city: u32) -> Option<String> {
    match g.cities[&city].queue.first() {
        Some(Item::Building { building }) => Some(building.to_string()),
        Some(Item::Unit { unit }) => Some(unit.to_string()),
        Some(Item::District { district, .. }) => Some(g.district_family(*district).to_string()),
        _ => None,
    }
}

fn wait_lines(journal: &crate::reasoning::Journal) -> Vec<String> {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| {
            thought
                .detail
                .starts_with("plaza-waits-for-the-backlog-builder:")
        })
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// Live Buda t90: the backlog's Builder at the head of the Plaza city. Off,
/// the Ancestral Hall goes back over it; on, the Builder keeps the head and
/// the journal says why.
#[test]
fn the_tier_building_waits_for_the_backlog_builder() {
    let (mut off, capital, _) = science_empire(true, unit("builder"));
    let ai = scientist(false);
    assert!(
        ai.backlog_builder_holds(&off, 0, capital, &plan(), &unit("builder")),
        "fixture: the backlog holds the Builder"
    );
    ai.claim_queue_for_the_plaza_tier(&mut off, 0, &plan());
    assert_eq!(head(&off, capital).as_deref(), Some("ancestral_hall"));

    let (mut on, capital, _) = science_empire(true, unit("builder"));
    let mut ai = scientist(true);
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    ai.claim_queue_for_the_plaza_tier(&mut on, 0, &plan());
    assert_eq!(head(&on, capital).as_deref(), Some("builder"));
    assert_eq!(on.players[0].counters.get("plaza_tier_claims"), None);
    let lines = wait_lines(&journal);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("trains its Builder before the ancestral hall"),
        "{lines:?}"
    );
}

#[test]
fn a_nearly_complete_hall_beats_only_an_unstarted_builder() {
    let (mut g, capital, _) = science_empire(true, unit("builder"));
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    let cost = g.item_cost_for_city(0, capital, &hall);
    let city = g.cities.get_mut(&capital).unwrap();
    city.production = 0.0;
    city.production_progress
        .insert(Game::item_progress_key(&hall), cost - 2.0);
    let mut ai = scientist(true);
    ai.disable_near_done_work_finishes();
    let mut off = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut off, 0, &plan());
    assert_eq!(head(&off, capital).as_deref(), Some("builder"));

    ai.enable_near_done_work_finishes();
    let mut paid = g.clone();
    paid.cities.get_mut(&capital).unwrap().production = 1.0;
    ai.claim_queue_for_the_plaza_tier(&mut paid, 0, &plan());
    assert_eq!(head(&paid, capital).as_deref(), Some("builder"));
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, capital).as_deref(), Some("ancestral_hall"));
    assert_eq!(g.item_invested_production(capital, &hall), cost - 2.0);
}

#[test]
fn a_paid_hall_can_supply_the_settlers_builder_but_a_slow_hall_waits() {
    let builder = unit("builder");
    let (mut g, cid, _) = science_empire(true, builder.clone());
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    let mut ai = scientist(true);
    ai.enable_near_done_work_finishes();
    let quote = |g: &mut Game, item: &Item, turns: f64| {
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(item),
                crate::game::HostMenuEntry {
                    cost: Some(75.0),
                    turns: Some(turns),
                },
            );
    };
    let waits = |g: &Game| ai.plaza_waits_for_the_backlog_builder(g, cid, &plan(), &hall);
    quote(&mut g, &builder, 3.0);
    quote(&mut g, &hall, 5.0);
    assert!(waits(&g), "an unstarted Hall still waits");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&hall), 14.0);
    assert!(
        !waits(&g),
        "a Settler already in the field can earn a free Builder"
    );
    quote(&mut g, &hall, 12.0);
    assert!(
        waits(&g),
        "a distant finish cannot keep starving the backlog"
    );
    quote(&mut g, &hall, 5.0);
    for uid in g.player_unit_ids(0) {
        if g.units[&uid].kind == "settler" {
            g.remove_unit(uid);
        }
    }
    assert!(waits(&g), "no Settler is out and the Builder is quicker");
    quote(&mut g, &hall, 3.0);
    assert!(
        waits(&g),
        "a tie cannot supply a Builder without another founding"
    );
    quote(&mut g, &hall, 2.0);
    assert!(!waits(&g), "the ordinary finish window still applies");
    g.cities.get_mut(&cid).unwrap().production = 1.0;
    assert!(waits(&g), "only a fresh Builder gives way");
}

/// The wait lasts only while the backlog wants the Builder: once the charges
/// in hand cover it, the tier building goes ahead as before.
#[test]
fn a_covered_backlog_releases_the_queue() {
    let (mut g, capital, second) = science_empire(true, unit("builder"));
    let backlog = BasicAi::unimproved_worked_tiles(&g, 0);
    let home = g.cities[&second].pos;
    let uid = g.spawn_unit("builder", 0, home);
    g.units.get_mut(&uid).unwrap().charges = backlog as i32;
    let ai = scientist(true);
    assert!(!ai.backlog_builder_holds(&g, 0, capital, &plan(), &unit("builder")));
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, capital).as_deref(), Some("ancestral_hall"));
}

/// Only the backlog's Builder holds the queue: other routine work at the
/// head (a Monument, as live) still goes behind the tier building.
#[test]
fn other_routine_work_still_yields() {
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let (mut g, capital, _) = science_empire(true, monument);
    scientist(true).claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, capital).as_deref(), Some("ancestral_hall"));
}

/// Version 3's district claim waits the same way, and the Plaza does not go
/// to another city meanwhile.
#[test]
fn the_plaza_district_waits_in_the_capital() {
    let (mut off, capital, second) = science_empire(false, unit("builder"));
    scientist(false).claim_queue_for_the_plaza_district(&mut off, 0, &plan());
    assert_eq!(head(&off, capital).as_deref(), Some("government_plaza"));

    let (mut on, capital, second_on) = science_empire(false, unit("builder"));
    assert_eq!(second, second_on);
    let mut ai = scientist(true);
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    ai.claim_queue_for_the_plaza_district(&mut on, 0, &plan());
    assert_eq!(head(&on, capital).as_deref(), Some("builder"));
    assert_eq!(head(&on, second).as_deref(), Some("warrior"));
    assert_eq!(on.players[0].counters.get("plaza_district_claims"), None);
    assert_eq!(wait_lines(&journal).len(), 1);
}

#[test]
fn the_gene_is_an_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.plaza_waits_for_the_backlog_builder);
    assert!(!AdvancedAi::legacy().plaza_waits_for_the_backlog_builder);
    ai.enable_plaza_waits_for_the_backlog_builder();
    assert!(ai.plaza_waits_for_the_backlog_builder);
    ai.disable_plaza_waits_for_the_backlog_builder();
    assert!(!ai.plaza_waits_for_the_backlog_builder);
}
