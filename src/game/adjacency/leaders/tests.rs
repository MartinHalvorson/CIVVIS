use super::*;
use crate::game::adjacency::PlanAssumption;
use crate::name::Name;
use crate::Pos;
use std::sync::Arc;

/// A plot of plains with six plains neighbours, owned by seat 0's city.
fn ground(civ: &str) -> (Game, Pos, u32) {
    let mut g = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
    g.players[0].civ = civ.to_owned();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    let home = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.nbrs(*p).len() == 6 && g.wdist(g.cities[&home].pos, *p) > 5)
        .unwrap();
    for p in g.wdisk(site, 2) {
        let t = g.map.tiles.get_mut(&p).unwrap();
        t.terrain = crate::name!("plains");
        t.feature = None;
        t.resource = None;
        t.improvement = None;
        t.wonder = None;
        t.hills = false;
        t.river_edges = [false; 6];
        t.owner_city = None;
    }
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(home);
    (g, site, home)
}

fn paid(g: &Game, district: &str, site: Pos) -> f64 {
    let name = Name::new(district);
    let total = g.district_adjacency(name, site, None).total();
    let mut detail = Vec::new();
    assert_eq!(
        g.district_adjacency(name, site, Some(&mut detail)).total(),
        total,
        "{district}: the ledger and the total are one figure"
    );
    let lines: f64 = detail.iter().map(|line| line.yields.total()).sum();
    assert_eq!(lines, total, "{district}: the ledger's lines add up");
    total
}

/// Neighbours to put on the board, then the district, then what the host paid.
fn neighbours(g: &mut Game, site: Pos, home: u32, districts: usize, jungle: usize, coast: usize) {
    let ring = g.nbrs(site);
    let mut plots = ring.into_iter();
    for _ in 0..districts {
        let t = g.map.tiles.get_mut(&plots.next().unwrap()).unwrap();
        t.district = Some(crate::name!("encampment"));
        t.owner_city = Some(home);
    }
    for _ in 0..jungle {
        let t = g.map.tiles.get_mut(&plots.next().unwrap()).unwrap();
        t.feature = Some(crate::name!("jungle"));
    }
    for _ in 0..coast {
        let t = g.map.tiles.get_mut(&plots.next().unwrap()).unwrap();
        t.terrain = crate::name!("coast");
    }
}

#[cfg(any())]
fn a_district_beside_a_japanese_one_is_worth_a_whole_point_not_a_half() {
    // Tokugawa, civvis-t12-20261222T202908Z t251: Commercial Hubs with no
    // other source beside 2, 3 and 4 districts paid 2, 3 and 4.
    for count in 0..=6 {
        for (civ, district, each) in [
            ("Japan", "campus", 1.0),
            ("Japan", "commercial_hub", 1.0),
            ("Japan", "theater_square", 1.0),
            ("Japan", "industrial_zone", 1.0),
            ("Poland", "holy_site", 1.0),
            ("Poland", "campus", 0.5),
            ("Rome", "campus", 0.5),
        ] {
            let (mut g, site, home) = ground(civ);
            neighbours(&mut g, site, home, count, 0, 0);
            let want = (count as f64 * each).trunc();
            assert_eq!(paid(&g, district, site), want, "{civ} {district} {count}");
        }
    }
}

#[cfg(any())]
fn rainforest_pays_brazil_a_whole_point() {
    for count in 0..=4 {
        for (civ, district, each) in [
            // The Campus had half a point already, and it is replaced.
            ("Brazil", "campus", 1.0),
            ("Brazil", "holy_site", 1.0),
            ("Brazil", "commercial_hub", 1.0),
            ("Brazil", "theater_square", 1.0),
            ("Brazil", "industrial_zone", 0.0),
            ("Rome", "campus", 0.5),
            ("Rome", "holy_site", 0.0),
        ] {
            let (mut g, site, home) = ground(civ);
            neighbours(&mut g, site, home, 0, count, 0);
            let want = (count as f64 * each).trunc();
            assert_eq!(paid(&g, district, site), want, "{civ} {district} {count}");
        }
    }
}

#[cfg(any())]
fn a_river_pays_the_dutch_and_the_khmer_two() {
    // Jayavarman, civvis-t12-20261222T183345Z t134: Chaturmukha's Holy Site,
    // on a river with nothing beside it, paid 2.
    for (civ, district, want) in [
        ("Netherlands", "campus", 2.0),
        ("Netherlands", "theater_square", 2.0),
        ("Netherlands", "industrial_zone", 2.0),
        ("Netherlands", "holy_site", 0.0),
        ("Khmer", "holy_site", 2.0),
        ("Khmer", "campus", 0.0),
        ("Rome", "campus", 0.0),
        // The ordinary Commercial Hub has its own, once.
        ("Netherlands", "commercial_hub", 2.0),
    ] {
        let (mut g, site, _) = ground(civ);
        assert_eq!(paid(&g, district, site), 0.0, "{civ} {district} dry");
        g.map.tiles.get_mut(&site).unwrap().river_edges[0] = true;
        assert_eq!(paid(&g, district, site), want, "{civ} {district}");
    }
}

#[cfg(any())]
fn two_coast_tiles_pay_indonesia_one() {
    // Gitarja, civvis-t12-20261222T200205Z t54: Majapahit's Campus beside
    // three coast tiles paid 1 over the ordinary rules.
    for count in 0..=5 {
        for (civ, district, each) in [
            ("Indonesia", "campus", 0.5),
            ("Indonesia", "holy_site", 0.5),
            ("Indonesia", "theater_square", 0.5),
            ("Indonesia", "industrial_zone", 0.5),
            ("Indonesia", "commercial_hub", 0.0),
            ("Rome", "campus", 0.0),
        ] {
            let (mut g, site, home) = ground(civ);
            neighbours(&mut g, site, home, 0, 0, count);
            let want = (count as f64 * each).trunc();
            assert_eq!(paid(&g, district, site), want, "{civ} {district} {count}");
        }
    }
}

#[cfg(any())]
fn the_rule_reaches_the_city_and_doubles_with_the_card() {
    let (mut g, site, home) = ground("Netherlands");
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.river_edges[0] = true;
    tile.district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&home)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), site);
    let campus = crate::name!("campus");
    let dutch = g.district_yields(campus, site).science;
    g.players[0].civ = "Rome".to_owned();
    assert_eq!(dutch - g.district_yields(campus, site).science, 2.0);
    g.players[0].civ = "Netherlands".to_owned();
    g.players[0]
        .policies
        .insert(crate::name!("natural_philosophy"));
    assert_eq!(g.district_adjacency(campus, site, None).science, 4.0);
}

/// The settling scan, the site calculator and a standing district agree.
#[cfg(any())]
fn a_founder_weighs_the_plot_by_the_same_rule() {
    for (civ, districts, jungle, coast, river) in [
        ("Japan", 3, 0, 0, false),
        ("Poland", 3, 0, 0, false),
        ("Brazil", 0, 3, 0, false),
        ("Netherlands", 0, 0, 0, true),
        ("Khmer", 0, 0, 0, true),
        ("Indonesia", 0, 0, 4, false),
        ("Rome", 3, 1, 1, true),
    ] {
        let (mut g, site, home) = ground(civ);
        neighbours(&mut g, site, home, districts, jungle, coast);
        g.map.tiles.get_mut(&site).unwrap().river_edges[0] = river;
        let names = ["campus", "holy_site", "commercial_hub", "theater_square"];
        let standing = names.map(|district| paid(&g, district, site));
        g.map.tiles.get_mut(&site).unwrap().owner_city = None;
        let plan = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let planned = names.map(|district| {
            g.district_adjacency_for_settler(Name::new(district), site, plan, None, 0)
                .total()
        });
        assert_eq!(standing, planned, "{civ}");
    }
}

#[cfg(any())]
fn the_settling_scan_and_the_site_calculator_agree_for_every_leader() {
    for civ in [
        "Brazil",
        "Indonesia",
        "Japan",
        "Khmer",
        "Netherlands",
        "Poland",
        "Rome",
        "Gaul",
    ] {
        for (districts, pillaged, jungle, coast, river) in [
            (3, 0, 0, 0, false),
            (3, 2, 0, 0, false),
            (1, 0, 2, 2, true),
            (0, 0, 1, 3, true),
        ] {
            let (mut g, site, home) = ground(civ);
            neighbours(&mut g, site, home, districts, jungle, coast);
            pillage(&mut g, site, pillaged);
            let plot = g.map.tiles.get_mut(&site).unwrap();
            plot.river_edges[0] = river;
            plot.owner_city = None;
            let center = g.nbrs(site)[5];
            g.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("plains");
            let calculated = |family: &str| {
                g.settlement_adjacency_potential(0, center, 1)
                    .into_iter()
                    .find(|forecast| forecast.family == family)
                    .unwrap()
                    .sites
                    .iter()
                    .find(|forecast| forecast.pos == site)
                    .unwrap()
                    .yields
            };
            let scanned = g.settlement_adjacency_summary_from_positions(
                0,
                center,
                &[site],
                &mut Default::default(),
            );
            let case = format!("{civ} {districts} {pillaged} {jungle} {coast} {river}");
            assert_eq!(scanned.science, calculated("campus").science, "{case}");
            assert_eq!(scanned.faith, calculated("holy_site").faith, "{case}");
        }
    }
}

/// `improvement` on the first `whole + pillaged` neighbours, the last ones
/// pillaged.
fn improved(g: &mut Game, site: Pos, home: u32, improvement: &str, whole: usize, pillaged: usize) {
    for (at, plot) in g.nbrs(site).into_iter().take(whole + pillaged).enumerate() {
        let t = g.map.tiles.get_mut(&plot).unwrap();
        t.improvement = Some(Name::new(improvement));
        t.pillaged = at >= whole;
        t.owner_city = Some(home);
    }
}

fn pillage(g: &mut Game, site: Pos, count: usize) {
    for plot in g.nbrs(site).into_iter().take(count) {
        g.map.tiles.get_mut(&plot).unwrap().pillaged = true;
    }
}

#[cfg(any())]
fn a_pillaged_improvement_pays_the_district_beside_it_nothing() {
    // 420 logged games: an Industrial Zone beside a pillaged Mine, Quarry or
    // Lumber Mill paid without it in 112 readings and with it in 15.
    for (civ, district, improvement, whole, pillaged, want) in [
        ("Rome", "industrial_zone", "mine", 2, 0, 1.0),
        ("Rome", "industrial_zone", "mine", 1, 1, 0.0),
        ("Rome", "industrial_zone", "mine", 2, 1, 1.0),
        ("Rome", "industrial_zone", "lumber_mill", 1, 1, 0.0),
        ("Rome", "industrial_zone", "quarry", 1, 0, 1.0),
        ("Rome", "industrial_zone", "quarry", 1, 2, 1.0),
        ("Maya", "observatory", "plantation", 1, 1, 2.0),
        ("Maya", "observatory", "farm", 1, 1, 0.0),
        ("Gaul", "oppidum", "quarry", 1, 1, 2.0),
        // An ability's row does not ask: nine Gaulish districts with an even
        // number of Mines kept their figure when one was pillaged.
        ("Gaul", "campus", "mine", 1, 1, 1.0),
        ("Gaul", "campus", "mine", 0, 4, 2.0),
        ("Gaul", "oppidum", "mine", 1, 1, 1.0),
    ] {
        let (mut g, site, home) = ground(civ);
        improved(&mut g, site, home, improvement, whole, pillaged);
        assert_eq!(
            paid(&g, district, site),
            want,
            "{civ} {district}: {whole} {improvement} and {pillaged} pillaged"
        );
    }
}

#[cfg(any())]
fn a_mine_pillaged_and_repaired_reaches_the_city_at_once() {
    let (mut g, site, home) = ground("Rome");
    let zone = crate::name!("industrial_zone");
    improved(&mut g, site, home, "mine", 2, 0);
    g.map.tiles.get_mut(&site).unwrap().district = Some(zone);
    g.cities
        .get_mut(&home)
        .unwrap()
        .districts
        .insert(zone, site);
    let mine = g.nbrs(site)[0];
    let production = |g: &Game| g.city_yields(home).production;
    let whole = production(&g);
    g.map.tiles.get_mut(&mine).unwrap().pillaged = true;
    let less = production(&g);
    assert!(less < whole, "{less} is not under {whole}");
    g.map.tiles.get_mut(&mine).unwrap().pillaged = false;
    assert_eq!(production(&g), whole);
}

#[cfg(any())]
fn a_pillaged_district_still_pays_japan_and_jadwiga() {
    // Jadwiga, civvis-t12-20261222T103440Z t71: Kraków's Holy Site beside the
    // City Center and a pillaged Campus and Commercial Hub paid 3. Its Campus
    // was repaired at t89 and pillaged again at t96, and it still paid 3.
    for pillaged in 0..=3 {
        let left = 3 - pillaged;
        for (civ, district, want) in [
            ("Poland", "holy_site", 3.0),
            ("Japan", "campus", 3.0),
            ("Japan", "industrial_zone", 3.0),
            // The ordinary half point goes with the district.
            ("Poland", "campus", (left as f64 * 0.5).trunc()),
            ("Rome", "holy_site", (left as f64 * 0.5).trunc()),
        ] {
            let (mut g, site, home) = ground(civ);
            neighbours(&mut g, site, home, 3, 0, 0);
            pillage(&mut g, site, pillaged);
            assert_eq!(
                paid(&g, district, site),
                want,
                "{civ} {district} {pillaged}"
            );
        }
    }
    // A pillaged district of somebody else's is still somebody else's.
    let (mut g, site, _) = ground("Japan");
    let settler = g
        .player_unit_ids(1)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    let abroad = g.found_city_for(1, g.units[&settler].pos, None);
    neighbours(&mut g, site, abroad, 2, 0, 0);
    pillage(&mut g, site, 2);
    assert_eq!(paid(&g, "campus", site), 0.0);
}

#[cfg(any())]
fn a_farm_pays_theodoras_holy_site_and_hippodrome_a_faith() {
    // 219 of 231 readings of Hippodromes with a Farm beside them in Theodora's
    // logged games paid 1 a Farm, and all 31 with a pillaged one among them.
    let (mut g, site, home) = ground("Byzantium");
    improved(&mut g, site, home, "farm", 2, 1);
    assert_eq!(paid(&g, "holy_site", site), 0.0, "Basil has no such row");
    Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_THEODORA".to_owned());
    assert_eq!(paid(&g, "holy_site", site), 3.0);
    assert_eq!(paid(&g, "campus", site), 0.0);
    g.players[0].policies.insert(crate::name!("scripture"));
    assert_eq!(paid(&g, "holy_site", site), 6.0, "a card doubles it");

    let hippodrome = crate::name!("hippodrome");
    let faith = |g: &Game| g.hippodrome_farm_faith(&g.cities[&home]);
    assert_eq!(faith(&g), 0.0);
    g.map.tiles.get_mut(&site).unwrap().district = Some(hippodrome);
    g.cities
        .get_mut(&home)
        .unwrap()
        .districts
        .insert(hippodrome, site);
    assert_eq!(faith(&g), 3.0);
    let theodora = g.city_yields(home).faith;
    Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_BASIL".to_owned());
    assert!(g.city_yields(home).faith < theodora);
}

#[cfg(any())]
fn league_steam_adds_dockyard_production_to_the_district_pair() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site, home) = ground("England");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        neighbours(&mut g, site, home, 2, 0, 0);
        let near = g.nbrs(site)[0];
        g.map.tiles.get_mut(&near).unwrap().district = Some(crate::name!("royal_navy_dockyard"));
        let bonus = |g: &Game| paid(g, "industrial_zone", site);
        assert_eq!(bonus(&g), 1.0);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_VICTORIA_ALT".into());
        assert_eq!(bonus(&g), if base.uses_bbg() { 2.0 } else { 1.0 });
        g.map.tiles.get_mut(&near).unwrap().pillaged = true;
        assert_eq!(bonus(&g), 0.0);
        let tile = g.map.tiles.get_mut(&near).unwrap();
        tile.pillaged = false;
        tile.district = Some(crate::name!("harbor"));
        assert_eq!(bonus(&g), 1.0);
    }
}

#[cfg(any())]
fn mbande_alone_earns_league_mbanza_adjacency() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site, home) = ground("Kongo");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        neighbours(&mut g, site, home, 2, 0, 0);
        let near = g.nbrs(site)[0];
        g.map.tiles.get_mut(&near).unwrap().district = Some(crate::name!("mbanza"));
        // One point for the pair of districts and, for either leader,
        // BBG's separate one-point Neighborhood rule.
        let common = if base.uses_bbg() { 2. } else { 1. };
        for district in ["commercial_hub", "theater_square"] {
            Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_MVEMBA".into());
            assert_eq!(paid(&g, district, site), common);
            Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_NZINGA_MBANDE".into());
            assert_eq!(
                paid(&g, district, site),
                if base.uses_bbg() { 4. } else { 1. }
            );
            g.map.tiles.get_mut(&near).unwrap().pillaged = true;
            assert_eq!(paid(&g, district, site), 0.);
            g.map.tiles.get_mut(&near).unwrap().pillaged = false;
        }
        assert_eq!(paid(&g, "campus", site), common);
        g.map.tiles.get_mut(&near).unwrap().district = Some(crate::name!("neighborhood"));
        assert_eq!(paid(&g, "commercial_hub", site), common);
    }
}

#[cfg(any())]
fn league_japan_gets_no_river_gold_and_only_hojo_keeps_full_gold_adjacency() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site, home) = ground("Japan");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        neighbours(&mut g, site, home, 3, 0, 0);
        pillage(&mut g, site, 1);
        g.map.tiles.get_mut(&site).unwrap().river_edges[0] = true;
        let river = if rules.uses_bbg() { 0. } else { 2. };
        assert_eq!(paid(&g, "commercial_hub", site), 3. + river);
        assert_eq!(paid(&g, "harbor", site), 3.);
        for leader in ["LEADER_TOKUGAWA", "LEADER_HOJO"] {
            Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.into());
            let districts = if rules.uses_bbg() && leader == "LEADER_TOKUGAWA" {
                1.
            } else {
                3.
            };
            assert_eq!(paid(&g, "commercial_hub", site), districts + river);
            assert_eq!(paid(&g, "harbor", site), districts);
            assert_eq!(paid(&g, "campus", site), 3.);
            let sources = g.district_adjacency_sources(crate::name!("commercial_hub"), site);
            assert_eq!(
                sources.iter().any(|s| s.source == "river"),
                !rules.uses_bbg()
            );
        }
        g.players[0].civ = "Rome".into();
        assert_eq!(
            paid(&g, "commercial_hub", site),
            if rules.uses_bbg() { 2. } else { 3. }
        );
    }
}

#[cfg(any())]
fn league_settlement_prices_follow_the_japanese_leader_on_a_reused_board() {
    use crate::setup::BaseRuleset;
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, site, home) = ground("Japan");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        neighbours(&mut g, site, home, 2, 0, 0);
        pillage(&mut g, site, 1);
        let plot = g.map.tiles.get_mut(&site).unwrap();
        plot.owner_city = None;
        plot.river_edges[0] = true;
        let center = g.nbrs(site)[5];
        let mut prices = Default::default();
        // The proposed center pays 2 Gold plus its district adjacency. Hojo
        // counts all three districts. Tokugawa counts two unpillaged halves.
        for (leader, gold) in [
            ("LEADER_HOJO", 5.),
            ("LEADER_TOKUGAWA", 3.),
            ("LEADER_HOJO", 5.),
        ] {
            Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.into());
            let quick =
                g.settlement_adjacency_summary_from_positions(0, center, &[site], &mut prices);
            let detail = g
                .settlement_adjacency_potential(0, center, 1)
                .into_iter()
                .find(|row| row.family == "commercial_hub")
                .unwrap()
                .sites
                .into_iter()
                .find(|row| row.pos == site)
                .unwrap();
            assert_eq!((quick.gold, detail.yields.gold), (gold, gold), "{leader}");
        }
    }
}
