use super::super::early_settler_floor::EARLY_SETTLER_FLOOR_STANDARD_TURN;
use super::super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::reasoning::Journal;

const TAG: &str = "settler-claims-ask-the-site-gate";

/// Every plot of the board refused by the host. `has_practical_settle_site`
/// reads only the founding rules, so a practical site remains; the site
/// gate's list skips refused plots, so it holds with no site.
fn refuse_every_plot(g: &mut Game) {
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    std::sync::Arc::make_mut(&mut g.blocked_city_sites).extend(plots);
}

fn queued_settlers(g: &Game) -> Vec<u32> {
    g.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

fn journal_details(journal: &Journal) -> Vec<String> {
    journal
        .since(0)
        .thoughts
        .iter()
        .map(|thought| thought.detail.clone())
        .collect()
}

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4, every unit removed. (The early floor's own fixture.)
fn two_idle_cities() -> Game {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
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
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = 20;
    game
}

fn floor_agent(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_early_settler_floor();
    if gene {
        ai.enable_settler_claims_ask_the_site_gate();
    }
    ai
}

/// A one-city empire on open grassland, its capital at population 4 with an
/// empty queue and 10 Settler production banked. (The banked claim's own
/// fixture.)
fn idle_capital_with_banked_settler() -> (Game, u32) {
    let mut game = Game::new(2, 24, 16, 52_011, 250, 0);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.improvement = None;
    }
    let capital = crate::hex::offset_to_axial(5, 8);
    game.found_city_for(0, capital, None);
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.current = 0;
    game.turn = 30;
    let cid = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue.clear();
    city.production_progress
        .insert("unit:settler".to_string(), 10.0);
    (game, cid)
}

fn banked_agent(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_banked_settler_resumes();
    if gene {
        ai.enable_settler_claims_ask_the_site_gate();
    }
    ai
}

#[cfg(any())]
fn settler_claims_ask_the_site_gate_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.settler_claims_ask_the_site_gate);
}

/// The floor's claim: with every seat gone it still queues a Settler off;
/// on, the gate holds both cities and says why.
#[cfg(any())]
fn the_floor_trains_no_settler_where_the_gate_finds_no_seat() {
    let base = two_idle_cities();
    assert!(
        base.turn < base.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN),
        "fixture inside the window"
    );
    let off = floor_agent(false);
    let plan = off.assess(&base, 0);
    let mut stranded = base.clone();
    refuse_every_plot(&mut stranded);
    assert!(
        off.base.has_practical_settle_site(&stranded, 0),
        "fixture: a legal plot remains"
    );
    for cid in stranded.player_city_ids(0) {
        let pos = stranded.cities[&cid].pos;
        assert!(
            off.settler_site_gate(&stranded, 0, pos, 0).is_err(),
            "fixture: the gate holds every city"
        );
    }
    let mut g = stranded.clone();
    off.claim_early_settler_floor(&mut g, 0, &plan);
    assert_eq!(queued_settlers(&g).len(), 1, "off: the floor queues anyway");

    let mut on = floor_agent(true);
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let mut g = stranded.clone();
    on.claim_early_settler_floor(&mut g, 0, &plan);
    assert!(queued_settlers(&g).is_empty(), "on: no seat, no Settler");
    let lines = journal_details(&journal);
    assert!(lines.iter().any(|line| line.contains(TAG)), "{lines:?}");
}

/// A city with a free seat in reach still gets the floor's Settler.
#[cfg(any())]
fn the_floor_still_queues_where_a_seat_is_free() {
    let g0 = two_idle_cities();
    let on = floor_agent(true);
    let plan = on.assess(&g0, 0);
    assert!(
        g0.player_city_ids(0)
            .into_iter()
            .any(|cid| on.settler_site_gate(&g0, 0, g0.cities[&cid].pos, 0).is_ok()),
        "fixture: some city has a seat"
    );
    let mut g = g0.clone();
    on.claim_early_settler_floor(&mut g, 0, &plan);
    let queued = queued_settlers(&g);
    assert_eq!(queued.len(), 1, "on: the floor still queues");
    let pos = g.cities[&queued[0]].pos;
    assert!(
        on.settler_site_gate(&g0, 0, pos, 0).is_ok(),
        "the city it queued in has a seat"
    );
}

/// The banked claim: with every seat gone it takes the Settler back off; on,
/// the gate holds the city.
#[cfg(any())]
fn the_banked_settler_waits_where_the_gate_finds_no_seat() {
    let (base, cid) = idle_capital_with_banked_settler();
    let off = banked_agent(false);
    let plan = off.assess(&base, 0);
    let mut stranded = base.clone();
    refuse_every_plot(&mut stranded);
    assert!(
        off.base.has_practical_settle_site(&stranded, 0),
        "fixture: a legal plot remains"
    );
    let mut off = off;
    let mut g = stranded.clone();
    off.claim_banked_settler(&mut g, 0, &plan);
    assert_eq!(
        queued_settlers(&g),
        vec![cid],
        "off: the banked Settler is taken back"
    );

    let mut on = banked_agent(true);
    let journal = Journal::recording();
    on.attach_journal(journal.handle());
    let mut g = stranded.clone();
    on.claim_banked_settler(&mut g, 0, &plan);
    assert!(queued_settlers(&g).is_empty(), "on: no seat, no Settler");
    let lines = journal_details(&journal);
    assert!(lines.iter().any(|line| line.contains(TAG)), "{lines:?}");
}

/// Open land: the banked Settler is still taken back with the gene on.
#[cfg(any())]
fn the_banked_settler_resumes_where_a_seat_is_free() {
    let (g0, cid) = idle_capital_with_banked_settler();
    let mut on = banked_agent(true);
    let plan = on.assess(&g0, 0);
    assert!(
        on.settler_site_gate(&g0, 0, g0.cities[&cid].pos, 0).is_ok(),
        "fixture: open grassland has a seat"
    );
    let mut g = g0.clone();
    on.claim_banked_settler(&mut g, 0, &plan);
    assert_eq!(queued_settlers(&g), vec![cid], "on: a seat, the Settler");
}
