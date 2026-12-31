use super::*;

mod portugal;

/// `civ`'s city, a second one of its own, and one of Rome's, on one continent
/// of dry grass.
fn three_cities(civ: &str) -> (Game, u32, u32, u32) {
    three_cities_with(civ, BaseRuleset::Civ6)
}

fn three_cities_with(civ: &str, base_ruleset: BaseRuleset) -> (Game, u32, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 86_941, 200, 0)
    });
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = g.place_city(0, (8, 12), None);
    let second = g.place_city(0, (14, 12), None);
    let abroad = g.place_city(1, (20, 12), None);
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Rome".to_string();
    g.record_contact(0, 1);
    (g, home, second, abroad)
}

fn led_by(g: &mut Game, pid: usize, leader: &str) {
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(pid, leader.to_string());
}

/// What the traits add to a route that pays `plain` without them.
fn added(g: &Game, origin: u32, dest: u32, plain: Yields) -> Yields {
    let paid = g.with_leader_route_yields(&g.cities[&origin], &g.cities[&dest], plain);
    Yields {
        food: paid.food - plain.food,
        production: paid.production - plain.production,
        gold: paid.gold - plain.gold,
        science: paid.science - plain.science,
        culture: paid.culture - plain.culture,
        faith: paid.faith - plain.faith,
    }
}

fn extra(g: &Game, origin: u32, dest: u32) -> Yields {
    added(g, origin, dest, Yields::default())
}

fn pays(food: f64, production: f64, gold: f64, science: f64, culture: f64, faith: f64) -> Yields {
    Yields {
        food,
        production,
        gold,
        science,
        culture,
        faith,
    }
}

/// `count` tiles of the city, its center left out, each changed by `change`.
fn change_land(g: &mut Game, cid: u32, count: usize, change: impl Fn(&mut Tile)) {
    let center = g.cities[&cid].pos;
    let land: Vec<Pos> = g.nbrs(center).into_iter().take(count).collect();
    assert_eq!(land.len(), count);
    for pos in land {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(cid);
        change(tile);
        let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
        if !owned.contains(&pos) {
            owned.push(pos);
        }
    }
}

fn build(g: &mut Game, cid: u32, districts: &[&str]) {
    let around = g.nbrs(g.cities[&cid].pos);
    for (&district, &pos) in districts.iter().zip(&around) {
        let name = Name::new(district);
        g.cities.get_mut(&cid).unwrap().districts.insert(name, pos);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.district = Some(name);
        tile.owner_city = Some(cid);
    }
}

/// Madrid, t78 of civvis-t12's Philip II: 6 Gold, 3 Faith and 1 Production
/// where the plain route pays 3 Gold and 1 Faith. Valencia, t91, overseas: 12
/// Gold, 7 Faith and 3 Production.
#[test]
fn a_spanish_route_pays_three_times_as_much_between_continents() {
    let (mut g, home, second, abroad) = three_cities("Spain");
    let one = pays(0.0, 1.0, 3.0, 0.0, 0.0, 2.0);
    assert_eq!(extra(&g, home, second), one);
    assert_eq!(extra(&g, home, abroad), one);
    let there = g.cities[&abroad].pos;
    g.map.tiles.get_mut(&there).unwrap().continent = Some(2);
    assert_eq!(extra(&g, home, abroad), pays(0.0, 3.0, 9.0, 0.0, 0.0, 6.0));
    // In fog the board does not know the continent.
    g.map.tiles.get_mut(&there).unwrap().continent = None;
    assert_eq!(extra(&g, home, abroad), one);
    assert_eq!(extra(&g, abroad, home), Yields::default());
}

#[test]
fn league_spain_doubles_only_foreign_routes_to_a_known_other_continent() {
    use crate::setup::BaseRuleset;
    for ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, second, abroad) = three_cities("Spain");
        g.base_ruleset = ruleset;
        g.rules = crate::rules::Rules::base(ruleset);
        let one = pays(0.0, 1.0, 3.0, 0.0, 0.0, 2.0);
        let two = pays(0.0, 2.0, 6.0, 0.0, 0.0, 4.0);
        let plain = pays(0.0, 3.0, 8.0, 1.0, 0.0, 0.0);
        for known in [Some(1), Some(2), None] {
            for city in [second, abroad] {
                let pos = g.cities[&city].pos;
                g.map.tiles.get_mut(&pos).unwrap().continent = known;
            }
            assert_eq!(added(&g, home, second, plain), one);
            assert_eq!(
                added(&g, home, abroad, plain),
                if known == Some(2) { two } else { one }
            );
            assert_eq!(added(&g, abroad, home, plain), Yields::default());
        }
    }
}

/// Pasargadae to Mashhad, t29 of Nader Shah's: 2 Gold and 1 Culture.
#[test]
fn a_persian_route_at_home_pays_gold_and_culture() {
    let (mut g, home, second, abroad) = three_cities("Persia");
    let satrapies = pays(0.0, 0.0, 2.0, 0.0, 1.0, 0.0);
    assert_eq!(extra(&g, home, second), satrapies);
    assert_eq!(extra(&g, home, abroad), Yields::default());
    g.cities.get_mut(&home).unwrap().original_owner = 1;
    assert_eq!(extra(&g, home, second), satrapies, "Cyrus takes no more");
    led_by(&mut g, 0, "LEADER_NADER_SHAH");
    assert_eq!(extra(&g, home, second), pays(0.0, 0.0, 5.0, 0.0, 1.0, 2.0));
    assert_eq!(extra(&g, second, home), satrapies);
}

/// Harar, t189 to t204 of Menelik's: 4 Faith from 8 resources, and Addis
/// Ababa 2.5 from 5.
#[test]
fn an_ethiopian_route_abroad_pays_half_a_faith_a_resource() {
    let (mut g, home, second, abroad) = three_cities("Ethiopia");
    change_land(&mut g, home, 5, |tile| {
        tile.resource = Some(crate::name!("stone"))
    });
    assert_eq!(extra(&g, home, abroad), pays(0.0, 0.0, 0.0, 0.0, 0.0, 2.5));
    assert_eq!(extra(&g, home, second), Yields::default());
    // An Antiquity Site is no resource here, and Niter is one once it is seen.
    change_land(&mut g, home, 1, |tile| {
        tile.resource = Some(crate::name!("antiquity_site"))
    });
    g.players[0].civics.insert(crate::name!("natural_history"));
    assert_eq!(extra(&g, home, abroad).faith, 2.0);
    change_land(&mut g, home, 1, |tile| {
        tile.resource = Some(crate::name!("niter"))
    });
    assert_eq!(extra(&g, home, abroad).faith, 2.0);
    let military_engineering = crate::name!("military_engineering");
    g.players[0].techs.insert(military_engineering);
    assert_eq!(extra(&g, home, abroad).faith, 2.5);
}

/// Qusqu, t67 and t88 of Pachacuti's: 2 Food, then 3 with its third Mountain.
#[test]
fn an_incan_route_at_home_pays_a_food_a_mountain() {
    let (mut g, home, second, abroad) = three_cities("Inca");
    change_land(&mut g, home, 3, |tile| {
        tile.terrain = crate::name!("mountain")
    });
    assert_eq!(extra(&g, home, second).food, 3.0);
    assert_eq!(extra(&g, second, home).food, 0.0);
    assert_eq!(extra(&g, home, abroad), Yields::default());
}

/// Yokohama to Tokyo, t140 of Tokugawa's: 3 Culture, 3 Science and 6 Gold from
/// 3 specialty districts.
#[test]
fn tokugawa_is_paid_for_districts_at_home_and_loses_a_quarter_abroad() {
    let (mut g, home, second, abroad) = three_cities("Japan");
    build(
        &mut g,
        second,
        &["campus", "holy_site", "harbor", "aqueduct"],
    );
    assert_eq!(
        extra(&g, home, second),
        Yields::default(),
        "Hojo by default"
    );
    led_by(&mut g, 0, "LEADER_TOKUGAWA");
    assert_eq!(extra(&g, home, second), pays(0.0, 0.0, 6.0, 3.0, 3.0, 0.0));
    let plain = pays(0.0, 0.0, 8.0, 4.0, 0.0, 0.0);
    assert_eq!(
        added(&g, home, abroad, plain),
        pays(0.0, 0.0, -2.0, -1.0, 0.0, 0.0)
    );
}

#[test]
fn league_tokugawa_earns_science_and_culture_in_two_stages_without_gold() {
    use crate::setup::BaseRuleset;
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, second, abroad) = three_cities("Japan");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        build(
            &mut g,
            second,
            &["campus", "harbor", "holy_site", "aqueduct"],
        );
        assert_eq!(extra(&g, home, second), Yields::default());
        led_by(&mut g, 0, "LEADER_TOKUGAWA");
        assert_eq!(extra(&g, second, home), Yields::default());
        let verify = |g: &Game, science, culture| {
            assert_eq!(
                extra(g, home, second),
                pays(0., 0., 0., science, culture, 0.)
            );
        };
        verify(&g, 1.5, 1.5);
        g.players[0].techs.insert(crate::name!("education"));
        verify(&g, 3., 1.5);
        g.players[0].civics.insert(crate::name!("humanism"));
        verify(&g, 3., 3.);
        g.players[0].techs.insert(crate::name!("chemistry"));
        g.players[0].techs.insert(crate::name!("radio"));
        verify(&g, 3., 3.);
        let plain = pays(0., 0., 8., 4., 0., 0.);
        assert_eq!(
            added(&g, home, abroad, plain),
            pays(0., 0., -2., -1., 0., 0.)
        );
        led_by(&mut g, 0, "LEADER_HOJO");
        assert_eq!(extra(&g, home, second), Yields::default());
    }
}

#[test]
fn a_portuguese_route_abroad_pays_half_as_much_again() {
    let (g, home, second, abroad) = three_cities("Portugal");
    let plain = pays(1.0, 0.0, 6.0, 2.0, 0.0, 0.0);
    assert_eq!(
        added(&g, home, abroad, plain),
        pays(0.5, 0.0, 3.0, 1.0, 0.0, 0.0)
    );
    assert_eq!(added(&g, home, second, plain), Yields::default());
}

#[test]
fn elizabeth_is_paid_by_city_states_for_the_origins_districts() {
    let (mut g, home, second, abroad) = three_cities("England");
    build(&mut g, home, &["campus", "harbor"]);
    g.players[1].is_minor = true;
    assert_eq!(extra(&g, home, abroad), Yields::default(), "Victoria");
    led_by(&mut g, 0, "LEADER_ELIZABETH");
    assert_eq!(extra(&g, home, abroad).gold, 6.0);
    assert_eq!(extra(&g, home, second), Yields::default());
}

/// Send `origin`'s route to `dest` and say what each city's yields gained.
fn sent(g: &mut Game, pid: usize, origin: u32, dest: u32) -> (Yields, Yields) {
    let read = |g: &Game, cid: u32| g.city_yields(cid);
    let (from, to) = (read(g, origin), read(g, dest));
    Arc::make_mut(&mut g.observed_route_options).insert((origin, dest), Yields::default());
    g.players[pid].civics.insert(crate::name!("foreign_trade"));
    let trader = g.spawn_unit("trader", pid, g.cities[&origin].pos);
    g.do_trade_route(pid, trader, dest).unwrap();
    let less = |after: Yields, before: Yields| Yields {
        food: after.food - before.food,
        production: after.production - before.production,
        gold: after.gold - before.gold,
        science: after.science - before.science,
        culture: after.culture - before.culture,
        faith: after.faith - before.faith,
    };
    (less(read(g, origin), from), less(read(g, dest), to))
}

/// Amsterdam, t16 of Wilhelmina's: 3 Gold and 2 Culture. Utrecht, t40: "+2
/// from Incoming Trade Routes" of Culture.
#[test]
fn wilhelmina_is_paid_culture_by_routes_both_ways() {
    let (mut g, home, _, abroad) = three_cities("Netherlands");
    let (origin, dest) = sent(&mut g, 0, home, abroad);
    assert_eq!((origin.gold, origin.culture), (3.0, 2.0));
    assert_eq!(dest, Yields::default());
    let (mut g, home, _, abroad) = three_cities("Netherlands");
    let (origin, dest) = sent(&mut g, 1, abroad, home);
    assert_eq!((origin.gold, origin.culture), (3.0, 0.0));
    assert_eq!(dest, pays(0.0, 0.0, 0.0, 0.0, 2.0, 0.0));
}

#[test]
fn cleopatra_gains_gold_both_ways_and_feeds_who_trades_with_her() {
    let (mut g, home, _, abroad) = three_cities("Egypt");
    let (origin, dest) = sent(&mut g, 0, home, abroad);
    assert_eq!(origin.gold, 7.0);
    assert_eq!(dest, Yields::default());
    let (mut g, home, _, abroad) = three_cities("Egypt");
    let (origin, dest) = sent(&mut g, 1, abroad, home);
    assert_eq!((origin.gold, origin.food), (3.0, 2.0));
    assert_eq!(dest.gold, 2.0);
    let (mut g, home, _, abroad) = three_cities("Egypt");
    led_by(&mut g, 0, "LEADER_RAMSES");
    assert_eq!(sent(&mut g, 0, home, abroad).0.gold, 3.0);
}

/// Mistawasis had one Camp and a route from each of four Cree cities at t112:
/// "+4 from Incoming Trade Routes" of Gold, and a Food for each sender. In 26
/// other Cree games the Gold came with foreign routes to them as well, for
/// pillaged Camps too, and for none more than 3 tiles from the city.
#[test]
fn poundmakers_cities_are_paid_for_camps_and_pastures_by_every_route() {
    let camps = |g: &mut Game, city: u32| {
        change_land(g, city, 3, |tile| {
            tile.improvement = Some(crate::name!("camp"))
        });
        let broken = g.nbrs(g.cities[&city].pos)[0];
        g.map.tiles.get_mut(&broken).unwrap().pillaged = true;
    };
    let (mut g, home, second, abroad) = three_cities("Cree");
    camps(&mut g, home);
    // The second city's own yields are cut a tenth: too few Amenities.
    assert_eq!(extra(&g, second, home).food, 3.0);
    let (_, dest) = sent(&mut g, 0, second, home);
    assert_eq!(dest, pays(0.0, 0.0, 3.0, 0.0, 0.0, 0.0));
    let (_, dest) = sent(&mut g, 1, abroad, home);
    assert_eq!(dest, pays(0.0, 0.0, 3.0, 0.0, 0.0, 0.0), "a Roman route");

    let (mut g, home, _, abroad) = three_cities("Cree");
    camps(&mut g, abroad);
    let (_, dest) = sent(&mut g, 0, home, abroad);
    assert_eq!(dest, Yields::default(), "Rome is not Poundmaker");
}

/// A tile the citizens cannot reach adds nothing to a route: Poundmaker's
/// Camps, the Incan Mountains and Mansa Musa's Desert.
#[test]
fn a_route_counts_no_tile_more_than_three_away() {
    let (mut g, home, _, _) = three_cities("Cree");
    let at = g.cities[&home].pos;
    let camp = Some(crate::name!("camp"));
    let ring = |g: &Game, away: i32| {
        let mut ring: Vec<Pos> = (g.map.tiles.keys())
            .filter(|&&tile| g.wdist(at, tile) == away)
            .copied()
            .collect();
        ring.sort_unstable();
        ring[0]
    };
    for (away, food) in [(4, 0.0), (3, 1.0)] {
        let tile = ring(&g, away);
        g.map.tiles.get_mut(&tile).unwrap().improvement = camp;
        g.cities.get_mut(&home).unwrap().owned_tiles.push(tile);
        let city = &g.cities[&home];
        let camps = |tile: &Tile| tile.improvement == camp;
        assert_eq!(g.count_tiles_in_reach(city, camps), food, "{away} away");
    }
}

/// `civvis-t12-20261215T153034Z`, Nagano: one route from a Gold paid 2 less a
/// quarter. Portugal's cities had 3 from Zhang Qian's 2, and 6 from an
/// Economic ally's 4.
#[test]
fn a_city_is_paid_by_its_own_owners_percent_for_the_routes_that_reach_it() {
    for (civ, leader, gold) in [
        ("Portugal", None, 3.0),
        ("Japan", Some("LEADER_TOKUGAWA"), 1.5),
        ("Rome", None, 2.0),
    ] {
        let (mut g, home, _, abroad) = three_cities(civ);
        if let Some(leader) = leader {
            led_by(&mut g, 0, leader);
        }
        let city = g.cities.get_mut(&home).unwrap();
        city.great_person_foreign_route_gold = 2.0;
        assert_eq!(sent(&mut g, 1, abroad, home).1.gold, gold, "{civ}");
        let (mut g, home, _, abroad) = three_cities(civ);
        if let Some(leader) = leader {
            led_by(&mut g, 0, leader);
        }
        let city = g.cities.get_mut(&abroad).unwrap();
        city.great_person_foreign_route_gold = 2.0;
        assert_eq!(sent(&mut g, 0, home, abroad).1.gold, 2.0, "Rome, by {civ}");
    }
    let (mut g, home, _, abroad) = three_cities("Rome");
    g.cities
        .get_mut(&home)
        .unwrap()
        .great_person_foreign_route_gold = 2.0;
    (g.players[0].policies).insert(crate::name!("letters_of_marque"));
    assert_eq!(sent(&mut g, 1, abroad, home).1.gold, 1.0);
}

/// `SANKORE_TRADE_DOMESTIC_SCIENCE` is the sender's and
/// `SANKORE_TRADE_GAIN_SCIENCE` asks for a foreign route. Đồng Hới, t206 to
/// t238 of civvis-t12-20261215T144144Z: 2 Science for a foreign route and 0
/// for two of its own cities', which had 2 Science and 1 Faith each.
#[test]
fn sankore_pays_its_city_for_foreign_routes_and_the_sender_at_home() {
    let (mut g, home, second, abroad) = three_cities("Vietnam");
    let at = g.cities[&home].owned_tiles[0];
    let sankore = crate::name!("university_of_sankore");
    g.map.tiles.get_mut(&at).unwrap().wonder = Some(sankore);
    g.cities.get_mut(&home).unwrap().wonders.insert(sankore, at);
    let (_, dest) = sent(&mut g, 0, second, home);
    assert_eq!(dest, Yields::default());
    let whole = g.whole_route_yields(&g.routes[0]);
    assert_eq!((whole.science, whole.faith), (2.0, 1.0));
    let (_, dest) = sent(&mut g, 1, abroad, home);
    assert_eq!(dest, pays(0.0, 0.0, 0.0, 2.0, 0.0, 0.0));
}

/// What the AI compares and what the city is paid are one figure.
#[test]
fn the_route_a_planner_sees_is_the_route_the_city_is_paid() {
    for civ in [
        "Spain",
        "Persia",
        "Egypt",
        "Portugal",
        "Netherlands",
        "Rome",
    ] {
        let (mut g, home, second, abroad) = three_cities(civ);
        g.players[0].civ = if civ == "Rome" { "Greece" } else { civ }.to_string();
        for dest in [second, abroad] {
            let mut g = g.clone();
            let seen = g.trade_route_yields_from(0, home, dest);
            assert_eq!(sent(&mut g, 0, home, dest).0, seen, "{civ}");
        }
        g.players[0].civ = civ.to_string();
    }
}

/// Peter's routes pay for the destination's lead, a part of three counting as
/// three: live 2026-12-23, a lead of 1 to 3 paid one more than none, 4 to 6
/// two more. Nothing at home, or where Russia is ahead.
#[test]
fn peters_routes_pay_for_the_lead_of_the_civilization_they_reach() {
    let (mut g, home, second, abroad) = three_cities("Russia");
    let learn = |g: &mut Game, pid: usize, techs: usize, civics: usize| {
        g.players[pid].techs = g.rules.techs.keys().take(techs).copied().collect();
        g.players[pid].civics = g.rules.civics.keys().take(civics).copied().collect();
    };
    learn(&mut g, 0, 10, 10);
    for (techs, civics, science, culture) in [
        (10, 10, 0.0, 0.0),
        (11, 13, 1.0, 1.0),
        (14, 8, 2.0, 0.0),
        (9, 17, 0.0, 3.0),
    ] {
        learn(&mut g, 1, techs, civics);
        assert_eq!(
            extra(&g, home, abroad),
            pays(0.0, 0.0, 0.0, science, culture, 0.0),
            "{techs} technologies and {civics} civics against 10 and 10"
        );
    }
    assert_eq!(extra(&g, home, second), Yields::default());
    led_by(&mut g, 0, "LEADER_SOMEONE_ELSE");
    assert_eq!(extra(&g, home, abroad), Yields::default());
}

#[test]
fn persia_has_a_route_more_with_political_philosophy_and_better_roads() {
    let gained = |civ: &str| {
        let (mut g, ..) = three_cities(civ);
        let before = g.trade_capacity(0);
        g.players[0]
            .civics
            .insert(crate::name!("political_philosophy"));
        // What each of the two lays on the first one's land, on the second's and on nobody's.
        let lands = [(8, 12), (20, 12), (30, 12)];
        let laid = |pid: usize| lands.map(|pos| g.road_level_at(pid, pos));
        (g.trade_capacity(0) - before, laid(0), laid(1))
    };
    let (persia, rome) = (gained("Persia"), gained("Rome"));
    assert_eq!((persia.0, rome.0), (1, 0));
    // The civic brings the first of the two into the Classical era, whose roads are a level
    // better. Whoever lays one on Persia's land lays it better still, and Persia none elsewhere.
    assert_eq!((persia.1, persia.2), ([3, 2, 2], [2, 1, 1]));
    assert_eq!((rome.1, rome.2), ([2; 3], [1; 3]));
}

#[test]
fn elizabeth_has_two_routes_more_after_her_first_great_admiral() {
    let gained = |leader: &str, kind: &str| {
        let (mut g, ..) = three_cities("England");
        led_by(&mut g, 0, leader);
        let before = g.trade_capacity(0);
        g.players[0].gp_claimed.insert(kind.to_string(), 1);
        g.trade_capacity(0) - before
    };
    assert_eq!(gained("LEADER_ELIZABETH", "admiral"), 2);
    assert_eq!(gained("LEADER_ELIZABETH", "general"), 0);
    assert_eq!(gained("LEADER_VICTORIA", "admiral"), 0);
}

#[test]
fn cleopatras_trade_with_an_ally_counts_twice() {
    let gained = |civ: &str, leader: Option<&str>, trades: bool| {
        let (mut g, home, _, abroad) = three_cities(civ);
        if let Some(leader) = leader {
            led_by(&mut g, 0, leader);
        }
        if trades {
            sent(&mut g, 0, home, abroad);
        }
        for (one, other) in [(0, 1), (1, 0)] {
            let alliance = AllianceState {
                kind: "economic".to_string(),
                points: 0.0,
                level: 1,
                ends: g.turn + 30,
            };
            g.players[one].alliances.insert(other, alliance);
        }
        g.process_diplomacy(0);
        assert_eq!(
            g.players[0].alliances[&1].points,
            g.players[1].alliances[&0].points
        );
        g.players[0].alliances[&1].points
    };
    assert_eq!(gained("Egypt", None, true), 1.5);
    assert_eq!(gained("Egypt", None, false), 1.0);
    assert_eq!(gained("Egypt", Some("LEADER_RAMSES"), true), 1.25);
    assert_eq!(gained("Greece", None, true), 1.25);
}

/// `LETTEROFMARQUE_TRADE_ROUTE_YIELD_DROP_*`: half of all six yields, at home
/// and abroad. A leader's own percent is of what is left: `adf1cc` multiplies
/// by the one and then by the other.
#[test]
fn letters_of_marque_halves_what_our_routes_pay() {
    let plain = pays(4.0, 2.0, 6.0, 2.0, 2.0, 2.0);
    let paid = |civ: &str, home_route: bool| {
        let (mut g, home, second, abroad) = three_cities(civ);
        g.players[0]
            .policies
            .insert(crate::name!("letters_of_marque"));
        let dest = if home_route { second } else { abroad };
        added(&g, home, dest, plain)
    };
    let half = pays(-2.0, -1.0, -3.0, -1.0, -1.0, -1.0);
    assert_eq!(paid("Greece", true), half);
    assert_eq!(paid("Greece", false), half);
    // João III: half as much again of the half, so a quarter is lost.
    let quarter = pays(-1.0, -0.5, -1.5, -0.5, -0.5, -0.5);
    assert_eq!(paid("Portugal", false), quarter);
}

#[test]
fn league_persia_scales_gold_for_both_rulers_and_gives_each_a_different_yield() {
    use crate::setup::BaseRuleset;
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, home, second, abroad) = three_cities("Persia");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        assert_eq!(extra(&g, home, second), pays(0.0, 0.0, 2.0, 0.0, 1.0, 0.0));
        // Capturing the origin no longer adds Gold or Faith for Nader Shah.
        g.cities.get_mut(&home).unwrap().original_owner = 1;
        let check = |g: &mut Game, gold, culture, science| {
            led_by(g, 0, "LEADER_CYRUS");
            assert_eq!(
                extra(g, home, second),
                pays(0.0, 0.0, gold, 0.0, culture, 0.0)
            );
            assert_eq!(extra(g, home, abroad), Yields::default());
            led_by(g, 0, "LEADER_NADER_SHAH");
            let nader = pays(0.0, 0.0, gold, science, 0.0, 0.0);
            assert_eq!(extra(g, home, second), nader);
            assert_eq!(extra(g, second, home), nader);
            assert_eq!(extra(g, home, abroad), Yields::default());
        };
        check(&mut g, 2.0, 1.0, 1.0);
        g.players[0].techs.insert(crate::name!("education"));
        check(&mut g, 2.0, 1.0, 3.0);
        g.players[0].civics.insert(crate::name!("medieval_faires"));
        g.players[0].techs.insert(crate::name!("banking"));
        check(&mut g, 4.0, 3.0, 3.0);
        g.players[0].techs.insert(crate::name!("scientific_theory"));
        g.players[0].civics.insert(crate::name!("urbanization"));
        check(&mut g, 4.0, 5.0, 5.0);
        g.players[0].techs.insert(crate::name!("economics"));
        check(&mut g, 6.0, 5.0, 5.0);

        g.base_ruleset = BaseRuleset::Civ6;
        g.rules = crate::rules::Rules::shared();
        assert_eq!(extra(&g, home, second), pays(0.0, 0.0, 5.0, 0.0, 1.0, 2.0));
    }
}

#[test]
fn the_land_of_a_city_is_counted_as_each_route_counts_it() {
    let (mut g, home, second, abroad) = three_cities("Portugal");
    let kinds = [
        (Some("silk"), None),
        (Some("oil"), Some("feitoria")),
        (Some("wheat"), Some("camp")),
        (Some("iron"), Some("pasture")),
        (None, Some("farm")),
        (Some("silk"), Some("camp")),
    ];
    for cid in [home, second, abroad] {
        let land = g.cities[&cid].owned_tiles.clone();
        for (plot, (resource, improvement)) in land.into_iter().zip(kinds.into_iter().cycle()) {
            let tile = g.map.tiles.get_mut(&plot).unwrap();
            tile.resource = resource.map(Name::new);
            tile.improvement = improvement.map(Name::new);
        }
    }
    let mut strategic = Vec::new();
    for tech in ["bronze_working", "refining", "mining"] {
        for cid in [home, second, abroad] {
            let city = &g.cities[&cid];
            let feitoria = crate::name!("feitoria");
            let each = [
                g.route_resources(city, "luxury"),
                g.route_resources(city, "strategic"),
                g.camps_and_pastures(city),
                g.count_tiles_in_reach(city, |tile| tile.improvement == Some(feitoria)),
            ];
            assert_eq!(
                g.land_that_routes_count(city).map(|count| count as f64),
                each
            );
            strategic.push(each[1]);
        }
        for pid in 0..2 {
            g.players[pid].techs.insert(Name::new(tech));
        }
    }
    let home = [strategic[0], strategic[3], strategic[6]];
    assert!(home[0] < home[1] && home[1] < home[2], "fixture: {home:?}");
}
