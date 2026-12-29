//! Tests for `faith-bank-raises-the-chapel`; see
//! `advanced/faith_bank_raises_the_chapel.rs`.

use super::faith_bank_raises_the_chapel::CHAPEL_FAITH_BANK;
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::name;

/// A founded capital on a Conquest plan, 800 Faith banked, a Warrior part
/// built at the head of its queue, a Government Plaza standing, and the host
/// quoting both Plaza tiers.
fn board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("CHAPELCLAIM", 91_771),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.insert(name!("state_workforce"));
    // Its buildings wait for a government of their tier.
    g.players[0].government = Some("democracy".to_string());
    g.players[0].faith = 800.0;
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = 10.0;
    let center = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != center
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap();
    let plaza = name!("government_plaza");
    g.map.tiles.get_mut(&site).unwrap().district = Some(plaza);
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 7;
    city.districts.insert(plaza, site);
    city.queue = vec![Item::Unit {
        unit: name!("warrior"),
    }];
    city.production = 5.0;
    // The host quotes both Plaza tiers at six turns, so the claim's turn cap
    // reads the menu, as it does live.
    for building in ["warlords_throne", "grand_masters_chapel"] {
        let item = Item::Building {
            building: building.into(),
        };
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(75.0),
                    turns: Some(6.0),
                },
            );
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

fn armed(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_faith_bank_raises_the_chapel();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn head(g: &Game, cid: u32) -> Option<&str> {
    match g.cities[&cid].queue.first() {
        Some(Item::Building { building }) => Some(building.as_str()),
        Some(Item::Unit { unit }) => Some(unit.as_str()),
        _ => None,
    }
}

#[test]
fn faith_bank_raises_the_chapel_is_opt_in() {
    opt_in_off_in_both_controllers("faith-bank-raises-the-chapel", |ai| {
        ai.faith_bank_raises_the_chapel
    });
}

/// The stranded bank's Plaza city builds the Warlord's Throne ahead of its
/// Warrior, which keeps its progress; once the Throne stands, the Chapel.
#[test]
fn a_stranded_bank_raises_the_throne_then_the_chapel() {
    let (g, cid, plan) = board();

    let mut off = g.clone();
    armed(false).claim_queue_for_the_chapel(&mut off, 0, &plan);
    assert_eq!(head(&off, cid), Some("warrior"), "off, nothing changes");

    let ai = armed(true);
    let mut on = g.clone();
    ai.claim_queue_for_the_chapel(&mut on, 0, &plan);
    assert_eq!(head(&on, cid), Some("warlords_throne"));
    let banked = on.cities[&cid]
        .production_progress
        .values()
        .copied()
        .fold(0.0, f64::max);
    assert!(banked >= 5.0, "the Warrior keeps its progress: {banked}");
    let lines = ai
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("faith-bank-raises-the-chapel:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("800 Faith banked"), "{lines:?}");

    let mut throne = g.clone();
    throne
        .cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("warlords_throne"));
    armed(true).claim_queue_for_the_chapel(&mut throne, 0, &plan);
    assert_eq!(head(&throne, cid), Some("grand_masters_chapel"));
}

/// A small bank, another plan, a Chapel already standing, a queue already on
/// a Plaza building, a wonder at the head, no Plaza, or a Faith menu that
/// already sells soldiers (the engine's Theocracy) leave the queue alone.
#[test]
fn no_claim_without_a_stranded_bank_a_plaza_or_a_free_head() {
    let (g, cid, plan) = board();
    let unchanged = |mut board: Game, plan: &StrategicPlan, why: &str| {
        let before = board.cities[&cid].queue.clone();
        armed(true).claim_queue_for_the_chapel(&mut board, 0, plan);
        assert_eq!(board.cities[&cid].queue, before, "{why}");
    };

    let mut small = g.clone();
    small.players[0].faith = CHAPEL_FAITH_BANK - 1.0;
    unchanged(small, &plan, "under the bank floor");

    let mut science = plan.clone();
    science.strategy = GrandStrategy::Science;
    unchanged(
        g.clone(),
        &science,
        "a Science plan does not spend Faith on soldiers",
    );

    let mut chapel = g.clone();
    {
        let city = chapel.cities.get_mut(&cid).unwrap();
        city.buildings.push(name!("warlords_throne"));
        city.buildings.push(name!("grand_masters_chapel"));
    }
    unchanged(chapel, &plan, "the Chapel already stands");

    let mut queued = g.clone();
    queued.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
        building: name!("warlords_throne"),
    }];
    unchanged(queued, &plan, "a Plaza building is already at the head");

    // Theocracy sells no soldiers for Faith, so it is no reason to wait.
    let mut theocracy = g.clone();
    theocracy.players[0].government = Some("theocracy".to_string());
    assert!(!armed(true).faith_buys_a_soldier(&theocracy, 0));

    let mut bare = g.clone();
    let plaza = bare.cities[&cid]
        .districts
        .get(name!("government_plaza"))
        .copied();
    if let Some(site) = plaza {
        bare.map.tiles.get_mut(&site).unwrap().district = None;
    }
    bare.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .remove(name!("government_plaza"));
    unchanged(bare, &plan, "no Plaza stands");
}

/// A head that finishes this turn keeps the queue.
#[test]
fn a_head_finishing_this_turn_keeps_its_queue() {
    let (mut g, cid, plan) = board();
    let warrior = Item::Unit {
        unit: name!("warrior"),
    };
    let cost = g.item_cost_for_city(0, cid, &warrior);
    g.cities.get_mut(&cid).unwrap().production = cost;
    armed(true).claim_queue_for_the_chapel(&mut g, 0, &plan);
    assert_eq!(head(&g, cid), Some("warrior"));
}

/// The claimed Plaza building holds the head against routine rescoring while
/// the bank still waits on the Chapel, and lets go when it no longer does.
#[test]
fn the_claimed_building_holds_while_the_bank_waits() {
    let (g, cid, plan) = board();
    let throne = Item::Building {
        building: name!("warlords_throne"),
    };
    assert!(!armed(false).chapel_claim_holds(&g, 0, cid, &plan, &throne));
    let ai = armed(true);
    assert!(ai.chapel_claim_holds(&g, 0, cid, &plan, &throne));
    let warrior = Item::Unit {
        unit: name!("warrior"),
    };
    assert!(!ai.chapel_claim_holds(&g, 0, cid, &plan, &warrior));

    let mut science = plan.clone();
    science.strategy = GrandStrategy::Science;
    assert!(!ai.chapel_claim_holds(&g, 0, cid, &science, &throne));

    let mut spent = g.clone();
    spent.players[0].faith = CHAPEL_FAITH_BANK / 2.0 - 1.0;
    assert!(!ai.chapel_claim_holds(&spent, 0, cid, &plan, &throne));

    let mut built = g.clone();
    built
        .cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("warlords_throne"));
    assert!(
        !ai.chapel_claim_holds(&built, 0, cid, &plan, &throne),
        "the Throne stands; the next tier is the Chapel"
    );
    let chapel = Item::Building {
        building: name!("grand_masters_chapel"),
    };
    assert!(ai.chapel_claim_holds(&built, 0, cid, &plan, &chapel));
}

/// Live, only the host's menus say whether Faith buys a soldier: a Theocracy
/// city exported without a menu does not answer through the model.
#[test]
fn live_faith_soldiers_come_from_the_host_menu_only() {
    let (mut g, cid, plan) = board();
    g.players[0].government = Some("theocracy".to_string());
    let ai = armed(true);
    let modelled = ai.faith_buys_a_soldier(&g, 0);

    // The capital's exported menu quotes only a Missionary for Faith.
    let menu_city = cid;
    let entry = |faith: Option<f64>| crate::game::HostPurchaseEntry {
        gold: Some(100.0),
        faith,
    };
    let missionary = Game::production_block_key(&Item::Unit {
        unit: name!("missionary"),
    });
    std::sync::Arc::make_mut(&mut g.host_purchasable)
        .entry(menu_city)
        .or_default()
        .insert(missionary, entry(Some(150.0)));
    assert!(
        !ai.faith_buys_a_soldier(&g, 0),
        "the host quotes no soldier for Faith (the model said {modelled})"
    );
    let mut on = g.clone();
    ai.claim_queue_for_the_chapel(&mut on, 0, &plan);
    assert_eq!(head(&on, cid), Some("warlords_throne"));

    let warrior = Game::production_block_key(&Item::Unit {
        unit: name!("warrior"),
    });
    std::sync::Arc::make_mut(&mut g.host_purchasable)
        .entry(menu_city)
        .or_default()
        .insert(warrior, entry(Some(80.0)));
    assert!(
        ai.faith_buys_a_soldier(&g, 0),
        "the host quotes a Warrior for Faith"
    );
    let before = g.cities[&cid].queue.clone();
    ai.claim_queue_for_the_chapel(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue, before);
}

/// A wonder under way keeps its city's queue: captured board
/// `civvis-t11-20261207T102309Z` t138, where the first build displaced Sparta's
/// Chichen Itza.
#[test]
fn a_wonder_under_way_keeps_its_queue() {
    let (mut g, cid, plan) = board();
    let center = g.cities[&cid].pos;
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Wonder {
        wonder: name!("pyramids"),
        pos: center,
    }];
    let before = g.cities[&cid].queue.clone();
    armed(true).claim_queue_for_the_chapel(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue, before);
}

/// The claimed Plaza building is exempt from `upkeep-waits-for-the-income`:
/// its Gold of upkeep is what turns the stranded Faith into soldiers.
#[test]
fn the_claimed_building_skips_the_upkeep_wait() {
    let (mut g, cid, plan) = board();
    g.turn =
        g.standard_duration(super::upkeep_waits_for_the_income::UPKEEP_FROM_STANDARD_TURN) + 10;
    g.players[0].gold = 10.0;
    g.players[0].gold_per_turn = -5.0;
    let throne = Item::Building {
        building: name!("warlords_throne"),
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_upkeep_waits_for_the_income();
    assert!(
        ai.upkeep_waits_for(&g, 0, cid, &throne, false, &plan),
        "without the gene the Throne waits for the income"
    );
    ai.enable_faith_bank_raises_the_chapel();
    assert!(!ai.upkeep_waits_for(&g, 0, cid, &throne, false, &plan));
    let mut science = plan.clone();
    science.strategy = GrandStrategy::Science;
    assert!(
        ai.upkeep_waits_for(&g, 0, cid, &throne, false, &science),
        "with no claim to hold, the wait stands"
    );
}

#[test]
fn large_no_barbarians_board_arms_chapel_claim_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 610_433, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cid = g.found_city_for(0, (10, 10), None);
    g.current = 0;
    g.players[0].civics.insert(name!("state_workforce"));
    g.players[0].government = Some("democracy".to_string());
    let plaza_pos = g.nbrs((10, 10))[0];
    g.map.tiles.get_mut(&plaza_pos).unwrap().district = Some(name!("government_plaza"));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 7;
    city.districts.insert(name!("government_plaza"), plaza_pos);
    city.queue = vec![Item::Unit {
        unit: name!("warrior"),
    }];
    city.production = 5.0;
    for building in ["warlords_throne", "grand_masters_chapel"] {
        let item = Item::Building {
            building: building.into(),
        };
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(75.0),
                    turns: Some(6.0),
                },
            );
    }
    g.players[0].faith = CHAPEL_FAITH_BANK + 50.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!planning.faith_bank_raises_the_chapel);
    assert!(
        planning.chapel_claim(&g, 0, &plan).is_some(),
        "large No-Barbarians planning seat auto-arms faith-bank-raises-the-chapel"
    );

    let mut frozen = planning.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        frozen.chapel_claim(&g, 0, &plan).is_none(),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        planning.chapel_claim(&with_barbs, 0, &plan).is_none(),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}
