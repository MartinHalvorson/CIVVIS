//! `settler-trains-for-a-site-it-takes`: the early city floor trains no
//! Settler in a city whose best sites the walker would all refuse.

use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn settler() -> Item {
    AdvancedAi::early_settler_item()
}

/// A host quote for `item` in `cid`, so the floor reads a fixed build time.
fn quote(g: &mut Game, cid: u32, item: &Item, cost: f64, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

/// Our capital and a second city four to six tiles away, idle at population
/// four with a six-turn Settler quoted in each; a second major with no units
/// and no city yet; turn 20, inside the floor's window.
fn two_idle_cities() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler_unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    g.apply(0, &Action::FoundCity { unit: settler_unit })
        .unwrap();
    for pid in [0, 1] {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let capital = g.player_city_ids(0)[0];
    let home = g.cities[&capital].pos;
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in plots {
        if g.wdist(site, home) < 4 || g.wdist(site, home) > 6 {
            continue;
        }
        let walker = g.spawn_unit("settler", 0, site);
        if g.apply(0, &Action::FoundCity { unit: walker }).is_ok() {
            second = g
                .player_city_ids(0)
                .into_iter()
                .find(|cid| g.cities[cid].pos == site);
            break;
        }
        g.remove_unit(walker);
    }
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        quote(&mut g, cid, &settler(), 70.0, 6.0);
    }
    g.turn = 20;
    (g, capital, second)
}

/// Found the rival's cities, nearest our capital first, on every plot we
/// could settle that is not yet inside a rival's Loyalty sphere, until every
/// plot we could settle is. Returns how many were founded.
fn close_the_land(g: &mut Game, ai: &AdvancedAi) -> usize {
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let mut founded = 0;
    loop {
        let mut open: Vec<Pos> = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                ai.base.valid_settle_site(g, 0, *pos)
                    && !AdvancedAi::inside_rival_sphere(g, 0, *pos)
            })
            .collect();
        open.sort_by_key(|pos| (g.wdist(*pos, home), *pos));
        let Some(site) = open.first().copied() else {
            break;
        };
        g.found_city_for(1, site, None);
        founded += 1;
        assert!(founded < 200, "the fill ends");
    }
    founded
}

/// The floor on, and a walker that refuses a site inside a rival's sphere:
/// the Loyalty rate alarm sends it to the full forecast, whose sphere check
/// `exhaustion-loyalty-guard` turns on. The fog guard is off, so only the
/// rivals' cities refuse a site.
fn walker_prices_loyalty(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_early_settler_floor();
    ai.enable_exhaustion_loyalty_guard();
    ai.base.loyalty_rate_alarm = true;
    ai.frontier_loyalty = false;
    if gene {
        ai.enable_settler_trains_for_a_site_it_takes();
    }
    ai
}

fn plan_for(ai: &AdvancedAi, g: &Game) -> StrategicPlan {
    let mut plan = ai.assess(g, 0);
    plan.desired_cities = 6;
    plan.threatened_city = None;
    plan
}

fn settlers_queued(g: &Game) -> Vec<u32> {
    g.player_city_ids(0)
        .into_iter()
        .filter(|cid| g.cities[cid].queue.first() == Some(&settler()))
        .collect()
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.settler_trains_for_a_site_it_takes, "ships off");
    let gene = super::super::GENES
        .iter()
        .find(|gene| gene.tag == "settler-trains-for-a-site-it-takes")
        .expect("registered");
    assert!(gene.opt_in());
    let mut on = AdvancedAi::new();
    (gene.enable)(&mut on);
    assert!(on.settler_trains_for_a_site_it_takes);
    (gene.disable)(&mut on);
    assert!(!on.settler_trains_for_a_site_it_takes);
}

/// The pricing rule: one passing site among the first `priced` answers
/// `None`, so does an empty list; when all of them are refused, the count and
/// the best site's reason come back, and sites past the cap are not asked.
#[test]
fn one_passing_site_is_enough_and_only_the_best_are_priced() {
    let sites: Vec<Pos> = (0..10).map(|q| (q, 0)).collect();
    assert_eq!(
        AdvancedAi::every_priced_site_refused(&[], 6, |_| Some("never asked".into())),
        None,
        "no site at all is left to the existing checks"
    );
    let mut asked = Vec::new();
    let refusal = AdvancedAi::every_priced_site_refused(&sites, 6, |site| {
        asked.push(site);
        Some(format!("refused {}", site.0))
    })
    .expect("every priced site refused");
    assert_eq!(refusal.priced, 6);
    assert_eq!(refusal.best, sites[0]);
    assert_eq!(refusal.why, "refused 0");
    assert_eq!(asked, sites[..6].to_vec(), "only the best six are asked");
    assert_eq!(
        AdvancedAi::every_priced_site_refused(&sites, 6, |site| {
            (site.0 != 4).then(|| "refused".to_string())
        }),
        None,
        "the fifth site passes"
    );
    assert_eq!(
        AdvancedAi::every_priced_site_refused(&sites, 6, |site| {
            (site.0 != 7).then(|| "refused".to_string())
        })
        .map(|refusal| refusal.priced),
        Some(6),
        "a passing site past the cap is not read"
    );
}

/// The blocked case: the rival's cities press every plot we could settle.
/// The stock floor still trains a Settler for a walker that will refuse
/// every site; with the gene it trains none, and the journal names the city.
#[test]
fn a_closed_board_trains_no_floor_settler() {
    let (mut g, capital, second) = two_idle_cities();
    let off = walker_prices_loyalty(false);
    let founded = close_the_land(&mut g, &off);
    assert!(founded > 0, "fixture: the rival founded cities");
    assert!(
        off.base.has_practical_settle_site(&g, 0),
        "fixture: a legal plot is left, so the floor's own check passes"
    );
    for cid in [capital, second] {
        let from = g.cities[&cid].pos;
        let sites = off.settle_sites(&g, 0, from, FLOOR_SITE_RADIUS);
        assert!(!sites.is_empty(), "fixture: the city ranks sites");
        assert!(
            sites
                .iter()
                .all(|(site, _)| off.holdable_land_loyalty_refuses(&g, 0, *site)),
            "fixture: the walker refuses every ranked site"
        );
    }

    let mut stock = g.clone();
    let plan = plan_for(&off, &stock);
    off.claim_early_settler_floor(&mut stock, 0, &plan);
    assert_eq!(
        settlers_queued(&stock).len(),
        1,
        "off: the floor trains a Settler for land the walker will refuse"
    );

    let on = walker_prices_loyalty(true);
    let mut gene = g.clone();
    let plan = plan_for(&on, &gene);
    for cid in [capital, second] {
        let refusal = on
            .floor_settler_lacks_a_site(&gene, 0, cid)
            .expect("every priced site is refused");
        assert!((1..=FLOOR_SITES_PRICED).contains(&refusal.priced));
    }
    on.claim_early_settler_floor(&mut gene, 0, &plan);
    assert!(settlers_queued(&gene).is_empty(), "on: no floor Settler");
}

/// The open board: with no rival city anywhere, the same walker passes the
/// city's sites, and the floor trains exactly the Settler it did before.
#[test]
fn an_open_board_trains_the_same_settler() {
    let (g, capital, second) = two_idle_cities();
    let off = walker_prices_loyalty(false);
    let on = walker_prices_loyalty(true);
    for cid in [capital, second] {
        assert_eq!(on.floor_settler_lacks_a_site(&g, 0, cid), None);
    }
    let mut stock = g.clone();
    let plan = plan_for(&off, &stock);
    off.claim_early_settler_floor(&mut stock, 0, &plan);
    let mut gene = g.clone();
    let plan = plan_for(&on, &gene);
    on.claim_early_settler_floor(&mut gene, 0, &plan);
    assert_eq!(
        settlers_queued(&stock).len(),
        1,
        "fixture: the floor claims"
    );
    assert_eq!(settlers_queued(&gene), settlers_queued(&stock));
}

/// A walker that prices no Loyalty (no Science lane, no rate alarm, no
/// frontier guard) refuses nothing, so even a closed board trains the
/// Settler; and off, nothing is read at all.
#[test]
fn a_walker_that_prices_no_loyalty_and_the_gene_off_change_nothing() {
    let (mut g, capital, _second) = two_idle_cities();
    close_the_land(&mut g, &walker_prices_loyalty(false));
    let mut plain = AdvancedAi::new();
    plain.enable_early_settler_floor();
    plain.enable_settler_trains_for_a_site_it_takes();
    plain.frontier_loyalty = false;
    plain.base.loyalty_rate_alarm = false;
    plain.victory_target = None;
    assert_eq!(plain.floor_settler_lacks_a_site(&g, 0, capital), None);
    let off = walker_prices_loyalty(false);
    assert_eq!(
        off.floor_settler_lacks_a_site(&g, 0, capital),
        None,
        "off reads nothing"
    );
}
