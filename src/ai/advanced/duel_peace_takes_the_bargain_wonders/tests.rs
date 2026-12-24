use super::super::tests::{strategic_wonder_fixture, wonder_plan};
use super::*;

/// The duel bargain wonder tests' board: a two-player conquest-or-score game
/// at peace in its victory-specialization half, three cities, the capital with
/// three buildings and 50 Production, and a Great Bath whose banked overflow
/// leaves three turns of work (a bargain).
fn bargain_board() -> (Game, u32, Item) {
    let (mut g, cid) = strategic_wonder_fixture(936032, "great_bath");
    conquest_or_score_lobby(&mut g);
    g.turn = g.max_turns.min(g.game_speed.turn_limit()) / 2;
    g.players[0].civ = "Rome".to_string();
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 25;
    city.buildings.push(crate::name!("walls"));
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 50.0,
            ..Default::default()
        },
    );
    let item = Item::Wonder {
        wonder: crate::name!("great_bath"),
        pos: g.wonder_sites(cid, "great_bath")[0],
    };
    let cost = g.item_remaining_cost_for_city(0, cid, &item);
    let production = g.city_yields(cid).production.max(1.0);
    g.cities.get_mut(&cid).unwrap().production = (cost - 3.0 * production).max(0.0);
    (g, cid, item)
}

fn score_duel(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai.enable_live_wonder_race();
    if gene {
        ai.enable_duel_peace_takes_the_bargain_wonders();
    }
    ai
}

fn value(ai: &AdvancedAi, g: &Game, cid: u32, item: &Item) -> f64 {
    ai.production_value(
        g,
        0,
        cid,
        item,
        &wonder_plan(GrandStrategy::Expansion, g.turn),
        &ai.counts(g, 0),
    )
}

#[cfg(any())]
fn the_fixture_is_a_peaceful_duel_with_a_bargain_wonder() {
    let (g, cid, item) = bargain_board();
    let majors = g
        .players
        .iter()
        .filter(|player| player.alive && !player.is_minor && !player.is_barbarian)
        .count();
    assert_eq!(majors, 2, "a two-player game");
    assert!(!g.is_at_war(0, 1), "at peace");
    let turns = g.item_remaining_cost_for_city(0, cid, &item) / g.city_yields(cid).production;
    assert!(
        turns <= CHEAPEST_WONDER_TURNS,
        "a bargain: {turns:.1} turns"
    );
    let mut ordinary = AdvancedAi::new();
    ordinary.enable_live_wonder_race();
    assert!(
        value(&ordinary, &g, cid, &item) > 0.0,
        "an untargeted seat races it"
    );
}

#[cfg(any())]
fn a_domination_target_or_conquest_plan_stays_out_of_the_bargain_race() {
    let (g, cid, item) = bargain_board();
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_live_wonder_race();
    dom.enable_duel_peace_takes_the_bargain_wonders();
    assert!(
        !dom.duel_peace_bargain_wonders(&g, 0),
        "active Domination target stays out of the score wonder race"
    );
    assert_eq!(dom.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
    assert!(
        value(&dom, &g, cid, &item) <= -10_000.0,
        "the scorer also keeps Domination out of the score race"
    );

    let on = score_duel(true);
    assert!(on.duel_peace_bargain_wonders(&g, 0));
    assert_eq!(
        on.duel_bargain_wonder_item(&g, 0, cid, &wonder_plan(GrandStrategy::Conquest, g.turn)),
        None,
        "GrandStrategy::Conquest stays out even on a Score seat"
    );
    let mut threatened = plan();
    threatened.threatened_city = Some(999);
    assert_eq!(
        on.duel_bargain_wonder_item(&g, 0, cid, &threatened),
        None,
        "any threatened city pauses the bargain wonder claim"
    );
}

#[cfg(any())]
fn the_development_half_stays_out_of_the_bargain_race() {
    let (mut g, cid, _) = bargain_board();
    g.turn = g.max_turns.min(g.game_speed.turn_limit()) / 2 - 1;
    let on = score_duel(true);
    assert!(
        !on.phase_specialization_active(&g),
        "fixture: still in development half"
    );
    assert!(!on.duel_peace_bargain_wonders(&g, 0));
    assert_eq!(on.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
}

#[cfg(any())]
fn war_closes_the_bargain() {
    let (mut g, cid, item) = bargain_board();
    g.at_war.insert((0, 1));
    let on = score_duel(true);
    assert!(!on.duel_peace_bargain_wonders(&g, 0));
    assert!(value(&on, &g, cid, &item) <= -10_000.0);
}

#[cfg(any())]
fn a_third_major_closes_the_bargain() {
    let (mut g, cid, _) = bargain_board();
    let mut third = g.players[1].clone();
    third.id = g.players.len();
    g.players.push(third);
    let on = score_duel(true);
    assert!(!on.duel_peace_bargain_wonders(&g, 0));
    assert_eq!(on.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
}

#[cfg(any())]
fn a_dear_wonder_stays_closed() {
    let (mut g, cid, item) = bargain_board();
    // Nothing banked: the Great Bath now takes its full cost at 1 a turn,
    // well past DUEL_WONDER_TURNS.
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 1.0,
            ..Default::default()
        },
    );
    let turns = g.item_remaining_cost_for_city(0, cid, &item) / g.city_yields(cid).production;
    assert!(turns > DUEL_WONDER_TURNS, "fixture: {turns:.1} turns");
    let on = score_duel(true);
    assert!(on.duel_peace_bargain_wonders(&g, 0));
    assert_eq!(on.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
}

#[cfg(any())]
fn other_lobbies_and_live_wonder_race_are_gated() {
    let (mut g, cid, _) = bargain_board();
    g.victory_conditions.science = true;
    let on = score_duel(true);
    assert!(
        !on.duel_peace_bargain_wonders(&g, 0),
        "another victory is open: not a conquest-or-score duel"
    );
    let (g, cid2, _) = bargain_board();
    let mut bare = AdvancedAi::targeting(VictoryTarget::Score);
    bare.enable_duel_peace_takes_the_bargain_wonders();
    assert!(bare.duel_peace_bargain_wonders(&g, 0));
    assert_eq!(bare.duel_bargain_wonder_item(&g, 0, cid2, &plan()), None);
    let _ = cid;
}

#[cfg(any())]
fn the_gene_is_a_native_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.duel_peace_takes_the_bargain_wonders);
    assert!(!AdvancedAi::legacy().duel_peace_takes_the_bargain_wonders);
    ai.enable_duel_peace_takes_the_bargain_wonders();
    assert!(ai.duel_peace_takes_the_bargain_wonders);
    ai.disable_duel_peace_takes_the_bargain_wonders();
    assert!(!ai.duel_peace_takes_the_bargain_wonders);
}

fn plan() -> StrategicPlan {
    wonder_plan(GrandStrategy::Expansion, 1)
}

#[cfg(any())]
fn the_claim_starts_the_bargain_wonder_in_an_idle_queue() {
    let (mut g, cid, item) = bargain_board();
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let off = score_duel(false);
    assert_eq!(off.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
    let mut before = g.clone();
    off.claim_duel_bargain_wonder(&mut before, 0, &plan());
    assert!(
        before.cities[&cid].queue.is_empty(),
        "off, the claim is a no-op"
    );
    let on = score_duel(true);
    let (offered, turns) = on
        .duel_bargain_wonder_item(&g, 0, cid, &plan())
        .expect("on, the Great Bath is a bargain");
    assert!(
        matches!(&offered, Item::Wonder { .. }),
        "a wonder: {offered:?}"
    );
    assert!(turns <= CHEAPEST_WONDER_TURNS);
    on.claim_duel_bargain_wonder(&mut g, 0, &plan());
    let head = g.cities[&cid].queue.first().cloned();
    assert_eq!(head, Some(item), "the claim starts the Great Bath");
}

#[cfg(any())]
fn the_claim_displaces_a_routine_building_but_not_a_soldier() {
    let (mut g, cid, _) = bargain_board();
    let on = score_duel(true);
    let bank = Item::Building {
        building: crate::name!("bank"),
    };
    assert!(
        g.item_cost_for_city(0, cid, &bank) > g.city_yields(cid).production,
        "fixture: the Bank is not done this turn"
    );
    assert!(AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &bank));
    let mut displaced = g.clone();
    displaced.cities.get_mut(&cid).unwrap().queue = vec![bank];
    on.claim_duel_bargain_wonder(&mut displaced, 0, &plan());
    assert!(
        matches!(
            displaced.cities[&cid].queue.first(),
            Some(Item::Wonder { .. })
        ),
        "a routine building waits for the bargain"
    );
    let soldier = Item::Unit {
        unit: crate::name!("warrior"),
    };
    assert!(!AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &soldier));
    g.cities.get_mut(&cid).unwrap().queue = vec![soldier.clone()];
    on.claim_duel_bargain_wonder(&mut g, 0, &plan());
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&soldier),
        "a soldier keeps its queue"
    );
}

#[cfg(any())]
fn bargain_wonders_never_displace_campus_iz_or_space_race_builds() {
    let (g, cid, _) = bargain_board();
    let on = score_duel(true);
    let protected_buildings = [
        "library",
        "university",
        "madrasa",
        "research_lab",
        "workshop",
        "factory",
        "electronics_factory",
        "coal_power_plant",
        "oil_power_plant",
        "nuclear_power_plant",
    ];
    for name in protected_buildings {
        let head = Item::Building {
            building: crate::name::Name::new(name),
        };
        assert!(
            !AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &head),
            "bargain wonder must never displace {name}"
        );
        let mut board = g.clone();
        board.cities.get_mut(&cid).unwrap().queue = vec![head.clone()];
        on.claim_duel_bargain_wonder(&mut board, 0, &plan());
        assert_eq!(
            board.cities[&cid].queue.first(),
            Some(&head),
            "{name} must keep its queue head"
        );
    }

    let pos = g.cities[&cid].pos;
    let spaceport = Item::District {
        district: crate::name!("spaceport"),
        pos,
    };
    assert!(
        !AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &spaceport),
        "bargain wonder must never displace a Spaceport"
    );
    let mut board = g.clone();
    board.cities.get_mut(&cid).unwrap().queue = vec![spaceport.clone()];
    on.claim_duel_bargain_wonder(&mut board, 0, &plan());
    assert_eq!(board.cities[&cid].queue.first(), Some(&spaceport));

    for proj in ["launch_earth_satellite", "exoplanet_expedition"] {
        let project = Item::Project {
            project: crate::name::Name::new(proj),
        };
        assert!(
            !AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &project),
            "bargain wonder must never displace {proj}"
        );
    }

    // An ordinary non-Spaceport district at 0% invested remains displaceable.
    let theater = Item::District {
        district: crate::name!("theater_square"),
        pos,
    };
    assert!(AdvancedAi::duel_bargain_may_displace(&g, 0, cid, &theater));
}

#[cfg(any())]
fn war_and_a_third_major_close_the_claim() {
    let (mut g, cid, _) = bargain_board();
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let on = score_duel(true);
    let mut at_war = g.clone();
    at_war.at_war.insert((0, 1));
    assert_eq!(on.duel_bargain_wonder_item(&at_war, 0, cid, &plan()), None);
    on.claim_duel_bargain_wonder(&mut at_war, 0, &plan());
    assert!(at_war.cities[&cid].queue.is_empty());
    let mut crowded = g.clone();
    let mut third = crowded.players[1].clone();
    third.id = crowded.players.len();
    crowded.players.push(third);
    assert_eq!(on.duel_bargain_wonder_item(&crowded, 0, cid, &plan()), None);
}

#[cfg(any())]
fn a_recovery_plan_or_a_dear_wonder_gets_no_claim() {
    let (mut g, cid, item) = bargain_board();
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let on = score_duel(true);
    assert_eq!(
        on.duel_bargain_wonder_item(&g, 0, cid, &wonder_plan(GrandStrategy::Recovery, 1)),
        None
    );
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 1.0,
            ..Default::default()
        },
    );
    let turns = g.item_remaining_cost_for_city(0, cid, &item) / g.city_yields(cid).production;
    assert!(turns > DUEL_WONDER_TURNS, "fixture: {turns:.1} turns");
    assert_eq!(on.duel_bargain_wonder_item(&g, 0, cid, &plan()), None);
}

/// A Deity rival drags the world era ahead of ours. An ancient wonder two
/// eras behind stays refused on the mirror's word alone, and opens when the
/// host's own build menu offers it in this city (`civvis-t11-20261205T134848Z`
/// t77: the Great Bath in 7 turns in Buda at world era 3).
#[cfg(any())]
fn an_older_wonder_opens_when_the_host_offers_it() {
    let (mut g, cid, item) = bargain_board();
    g.world_era = 3;
    let mut lone = AdvancedAi::targeting(VictoryTarget::Score);
    lone.enable_live_wonder_race();
    lone.enable_duel_peace_takes_the_bargain_wonders();
    assert_eq!(
        lone.duel_bargain_wonder_item(&g, 0, cid, &plan()),
        None,
        "two eras behind and not offered by the host"
    );
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: Some(90.0),
                turns: Some(3.0),
            },
        );
    assert_eq!(
        lone.duel_bargain_wonder_item(&g, 0, cid, &plan()),
        Some((item.clone(), 3.0)),
        "the host offers it: the host's turns price it"
    );
}

/// The live duel lobby: only Conquest or the tally ends the game.
fn conquest_or_score_lobby(g: &mut Game) {
    g.victory_conditions.domination = true;
    g.victory_conditions.score = true;
    g.victory_conditions.science = false;
    g.victory_conditions.culture = false;
    g.victory_conditions.religious = false;
    g.victory_conditions.diplomatic = false;
}

fn with_rule(mut ai: AdvancedAi) -> AdvancedAi {
    ai.enable_live_wonder_race();
    ai.enable_duel_peace_takes_the_bargain_wonders();
    ai
}

/// `stalled-conquest-takes-science` turns a quiet Domination duel to Score at
/// turn 62, and a lane the lobby switched off leaves no target at all. Once
/// the empire enters its victory-specialization half, both claim bargain
/// wonders when only Conquest and Score can end the game.
#[cfg(any())]
fn a_score_or_untargeted_seat_claims_the_wonder_when_only_the_tally_is_left() {
    let (mut g, cid, item) = bargain_board();
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let mut open_lobby = g.clone();
    open_lobby.victory_conditions.science = true;
    for ai in [
        with_rule(AdvancedAi::targeting(VictoryTarget::Score)),
        with_rule(AdvancedAi::new()),
    ] {
        assert!(
            !ai.duel_peace_bargain_wonders(&open_lobby, 0),
            "another victory is open: bargain duel race stays closed"
        );
        let mut duel = g.clone();
        assert!(ai.duel_peace_bargain_wonders(&duel, 0));
        ai.claim_duel_bargain_wonder(&mut duel, 0, &plan());
        assert_eq!(duel.cities[&cid].queue.first(), Some(&item));
    }
}

#[cfg(any())]
fn war_closes_the_claim_for_a_score_seat_too() {
    let (mut g, cid, _) = bargain_board();
    g.cities.get_mut(&cid).unwrap().queue.clear();
    g.at_war.insert((0, 1));
    let ai = with_rule(AdvancedAi::targeting(VictoryTarget::Score));
    assert!(!ai.duel_peace_bargain_wonders(&g, 0));
    ai.claim_duel_bargain_wonder(&mut g, 0, &plan());
    assert!(g.cities[&cid].queue.is_empty());
}

/// Every working city may race one: a wonder in another queue does not close
/// the claim, and a city under a third of the best one stays out.
#[cfg(any())]
fn a_second_city_may_race_beside_the_first() {
    let (mut g, cid, item) = bargain_board();
    let on = score_duel(true);
    let other = g
        .player_city_ids(0)
        .into_iter()
        .find(|other| *other != cid)
        .expect("the board holds three cities");
    g.cities.get_mut(&other).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("stonehenge"),
        pos: g.cities[&other].pos,
    }];
    assert_eq!(
        on.duel_bargain_wonder_item(&g, 0, cid, &plan())
            .map(|(offered, _)| offered),
        Some(item)
    );
    assert!(AdvancedAi::duel_wonder_city(&g, 0, cid));
    assert!(
        !AdvancedAi::duel_wonder_city(&g, 0, other),
        "the small city makes under a third of the capital's Production"
    );
}
