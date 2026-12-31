//! What a view reads of a city from before must follow everything the yields depend on.

use super::*;

/// Two majors with a city each, in contact, and a city-state with one.
fn board() -> (Game, u32, u32, usize) {
    board_under(BaseRuleset::Civ6)
}

fn board_under(base_ruleset: BaseRuleset) -> (Game, u32, u32, usize) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 40, 26, 379_302, 500, 1)
    });
    let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let found = |g: &mut Game, pid: usize| {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .expect("fixture: a settler");
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None)
    };
    let (home, away) = (found(&mut g, 0), found(&mut g, 1));
    if g.player_city_ids(minor).is_empty() {
        found(&mut g, minor);
    }
    g.record_contact(0, 1);
    g.record_contact(0, minor);
    (g, home, away, minor)
}

/// The Science and Culture of `pid`, by what the board keeps from one view to the next. A
/// view asks this of every civilization, and its tests ask it of a city-state too.
fn kept_rates(g: &Game, pid: usize) -> (f64, f64) {
    assert!(g.can_use_public_city_rates_cache());
    g.public_science_and_culture_cached(pid, &LentRates::of(g))
}

/// What `cid` makes, derived with nothing kept.
fn fresh(g: &Game, cid: u32) -> Yields {
    let mut clean = g.clone();
    clean.board_written();
    clean.city_yields(cid)
}

#[test]
fn a_view_pays_the_routes_of_an_empire_that_has_become_culturally_dominant() {
    let (mut g, home, away, _) = board();
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    g.players[1].culture_lifetime = 10_000.0;
    assert!(!g.culturally_dominates(0, 1));
    let before = g.player_decision_view(0).city_yields(home);
    assert_eq!(before, fresh(&g, home));

    g.players[0].targeted_tourism.insert(1, 1_000_000.0);
    assert!(g.culturally_dominates(0, 1), "fixture: dominant");
    let now = fresh(&g, home);
    assert!(now.gold > before.gold, "{} {}", now.gold, before.gold);
    assert_eq!(g.player_decision_view(0).city_yields(home), now);
}

#[test]
fn kept_rates_pay_a_city_state_for_what_its_suzerain_learns_to_see() {
    let (mut g, _, _, minor) = board();
    let city = g.player_city_ids(minor)[0];
    let center = g.cities[&city].pos;
    let plots = g.cities[&city].owned_tiles.clone();
    for plot in plots.into_iter().filter(|&plot| plot != center) {
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = Some(crate::name!("aluminum"));
        tile.improvement = Some(crate::name!("mine"));
    }
    g.players[0].envoys = vec![(minor, 6)];
    assert_eq!(g.suzerain_of(minor), Some(0));
    let told = |g: &Game| kept_rates(g, minor).0;
    let before = g.public_science_and_culture(minor).0;
    assert!((told(&g) - before).abs() < 1e-9);

    g.players[0].techs.insert(crate::name!("radio"));
    let now = g.public_science_and_culture(minor).0;
    assert!(now > before, "Aluminum pays Science: {before} {now}");
    assert!((told(&g) - now).abs() < 1e-9, "{} {now}", told(&g));
}

/// Three league leaders are paid in one city by the districts of another: Stanislaw by an
/// Encampment's buildings, Trisong Detsen near his mountains, Maria Theresa by her Capital's.
#[test]
fn a_view_follows_the_districts_that_pay_a_league_leader_in_another_city() {
    for (civ, leader, kind, building) in [
        (
            "Poland",
            "LEADER_JFD_STANISLAW",
            "encampment",
            Some("barracks"),
        ),
        ("Tibet", "LEADER_SUK_TRISONG_DETSEN", "campus", None),
        ("Austria", "LEADER_MER_MARIA_THERESA", "campus", None),
    ] {
        let (mut g, home, _, _) = board();
        g.base_ruleset = BaseRuleset::CplPractice;
        g.players[0].civ = civ.to_string();
        Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_string());
        let key = |g: &Game| {
            g.player_decision_view(0);
            let rates = g.query_memo.public_city_rates.borrow();
            rates.entries[0]
                .as_ref()
                .unwrap()
                .stamps
                .shared_cities_stamp
        };
        let center = g.cities[&home].pos;
        let mut plots = g.cities[&home].owned_tiles.clone().into_iter();
        let plot = plots.find(|&plot| plot != center).unwrap();
        g.map.tiles.get_mut(&plot).unwrap().district = Some(Name::new(kind));
        let mut before = key(&g);
        let city = g.cities.get_mut(&home).unwrap();
        city.districts.insert(Name::new(kind), plot);
        if let Some(building) = building {
            let raised = key(&g);
            assert_ne!(raised, before, "{leader}: a district");
            before = raised;
            let city = g.cities.get_mut(&home).unwrap();
            city.buildings.push(Name::new(building));
        }
        let now = key(&g);
        assert_ne!(now, before, "{leader}");
        g.map.tiles.get_mut(&plot).unwrap().pillaged = true;
        assert_ne!(key(&g), now, "{leader}: a pillaged district pays nothing");
    }
}

#[test]
fn a_view_notices_a_soldier_leave_the_encampment() {
    let (mut g, home, _, _) = board();
    let center = g.cities[&home].pos;
    let mut plots = g.cities[&home].owned_tiles.clone().into_iter();
    let fort = plots.find(|&plot| plot != center).unwrap();
    g.map.tiles.get_mut(&fort).unwrap().district = Some(crate::name!("encampment"));
    let city = g.cities.get_mut(&home).unwrap();
    city.districts.insert(crate::name!("encampment"), fort);
    city.encampment_hp = 100;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    let soldier = g.spawn_unit("warrior", 0, fort);
    g.players[0].policies.insert(crate::name!("retainers"));
    let paid = |g: &Game| g.city_local_amenities(&g.cities[&home]);
    let key = |g: &Game| {
        g.player_decision_view(0);
        let rates = g.query_memo.public_city_rates.borrow();
        rates.entries[0].as_ref().unwrap().stamps.stamp
    };

    let (guarded, before) = (paid(&g), key(&g));
    assert_eq!(key(&g), before, "nothing changed");
    g.remove_unit(soldier);
    assert_eq!(paid(&g), guarded - 1, "Retainers pays for the Encampment");
    assert_ne!(key(&g), before, "what was kept would answer for it");
}

#[test]
fn a_view_pays_peters_routes_for_a_technology_that_pays_nothing_itself() {
    let (mut g, home, away, _) = board();
    g.players[0].civ = "Russia".into();
    g.players[1].civ = "Rome".into();
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    let before = g.player_decision_view(0).city_yields(home);
    assert_eq!(before, fresh(&g, home));

    let sailing = crate::name!("celestial_navigation");
    g.players[1].techs.insert(sailing);
    let ahead = fresh(&g, home);
    assert_eq!(ahead.science, before.science + 1.0);
    assert_eq!(g.player_decision_view(0).city_yields(home), ahead);

    g.players[0].techs.insert(sailing);
    assert_eq!(fresh(&g, home).science, before.science);
    let level = g.player_decision_view(0).city_yields(home);
    assert_eq!(level.science, before.science);
}

#[test]
fn a_city_whose_luxuries_were_not_known_is_not_one_without_any() {
    let (g, home, _, _) = board();
    g.player_decision_view(0);
    let kept = |g: &Game| {
        let rates = g.query_memo.public_city_rates.borrow();
        let entry = rates.entries[0].as_ref().unwrap();
        (entry.stamps, entry.per_city[0])
    };
    let (stamps, (city, signature, known, yields)) = kept(&g);
    assert_eq!((city, known), (home, Some(0)));

    g.store_own_city_cache(0, stamps, &[(home, signature)], None, &[home], &[yields]);
    assert_eq!(kept(&g).1 .2, None);
}

/// A plot of `city`'s that is not its center, bare, and a plot beside it for `builder`'s
/// district, which stands there with `buildings`.
fn next_door(g: &mut Game, city: u32, builder: u32, kind: &str, buildings: &[&str]) -> (Pos, Pos) {
    let center = g.cities[&city].pos;
    let plots = g.cities[&city].owned_tiles.clone();
    let plot = plots.into_iter().find(|&plot| plot != center).unwrap();
    let site = (g.nbrs(plot).into_iter())
        .find(|at| *at != center && g.wdist(*at, center) == 2)
        .unwrap();
    for at in [plot, site] {
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("tundra");
        (tile.hills, tile.feature, tile.resource) = (false, None, None);
        tile.improvement = None;
    }
    let tile = g.map.tiles.get_mut(&site).unwrap();
    (tile.owner_city, tile.district) = (Some(builder), Some(Name::new(kind)));
    let holder = g.cities.get_mut(&builder).unwrap();
    holder.owned_tiles.push(site);
    holder.districts.insert(Name::new(kind), site);
    holder
        .buildings
        .extend(buildings.iter().copied().map(Name::new));
    // Every plot is worked.
    g.cities.get_mut(&city).unwrap().pop = 12;
    (plot, site)
}

/// The census of 2026-12-30: a city-state held an Ice Hockey Rink that Canada had built, and
/// went on with the Culture it had before the Stadium beside it.
#[test]
fn kept_rates_pay_a_rink_for_the_stadium_a_neighbour_builds_beside_it() {
    let (mut g, home, _, minor) = board();
    let city = g.player_city_ids(minor)[0];
    let (plot, _) = next_door(
        &mut g,
        city,
        home,
        "entertainment_complex",
        &["arena", "zoo"],
    );
    g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("ice_hockey_rink"));
    let culture = |g: &Game| {
        let told = kept_rates(g, minor).1;
        let now = fresh(g, city).culture;
        assert!((told - now).abs() < 1e-9, "told {told}, pays {now}");
        now
    };
    let stadium = crate::name!("stadium");
    let before = culture(&g);
    assert!(g.complete_item(0, home, &Item::Building { building: stadium }));
    let paid = culture(&g);
    assert!(paid > before, "built: {before} {paid}");
    g.pillage_buildings(home, [stadium]);
    assert_eq!(culture(&g), before, "pillaged");
    let pos = g.cities[&home].pos;
    assert!(g.complete_item(
        0,
        home,
        &Item::Repair {
            repair: stadium,
            pos
        }
    ));
    assert_eq!(culture(&g), paid, "repaired");
}

/// A Grove pays the land beside its Preserve in every city of its empire.
#[test]
fn a_view_pays_a_city_for_the_grove_its_sister_builds_beside_its_land() {
    let (mut g, _, away, _) = board();
    let center = g.cities[&away].pos;
    let far = (g.wring(center, 6).into_iter())
        .find(|at| g.city_at(*at).is_none())
        .unwrap();
    let sister = g.place_city(1, far, None);
    let (plot, site) = next_door(&mut g, away, sister, "preserve", &[]);
    for at in g.nbrs(plot) {
        if at != site && at != center {
            let tile = g.map.tiles.get_mut(&at).unwrap();
            tile.terrain = crate::name!("mountain");
            (tile.hills, tile.feature, tile.resource) = (false, None, None);
            (tile.improvement, tile.district) = (None, None);
        }
    }
    let culture = |g: &Game| {
        let view = g.player_decision_view(0);
        let told =
            view.public_science_and_culture(1).1 + view.observed_yield_adjustments[&1].culture;
        let now = g.clone().public_science_and_culture(1).1;
        assert!((told - now).abs() < 1e-9, "told {told}, pays {now}");
        now
    };
    let before = culture(&g);
    let building = crate::name!("grove");
    assert!(g.complete_item(1, sister, &Item::Building { building }));
    assert!(culture(&g) > before, "fixture: the plot is breathtaking");
}

/// What another seat's view is told `pid` makes, which has to be what it makes, and the
/// stamps that is kept under.
fn told(g: &Game, pid: usize) -> ((f64, f64), OwnerRatesStamp) {
    let memo = g.query_memo();
    let told = g.public_science_and_culture_cached(pid, &LentRates::of(g));
    drop(memo);
    let mut clean = g.clone();
    clean.board_written();
    assert_eq!(told, clean.public_science_and_culture(pid));
    let rates = g.query_memo.public_city_rates.borrow();
    (told, rates.entries[pid].as_ref().unwrap().stamps)
}

/// `from` gives `to` one copy of a Luxury for thirty turns.
fn give(g: &mut Game, from: usize, to: usize, luxury: &str) {
    let mut offer = DealItems::default();
    offer.resources.insert(luxury.into(), 1);
    g.active_trade_deals.push(ActiveTradeDeal {
        id: g.active_trade_deals.len() as u32,
        from,
        to,
        offer,
        request: DealItems::default(),
        started: g.turn,
        ends: g.turn + 30,
    });
}

#[test]
fn a_deal_reaches_a_city_by_the_luxuries_it_is_dealt_and_by_nothing_else() {
    let (mut g, home, away, _) = board();
    for (pid, city) in [(0, home), (1, away)] {
        // As many citizens as make one Luxury more tell.
        let tells = |g: &Game, pop: i32| {
            let mut g = g.clone();
            g.cities.get_mut(&city).unwrap().pop = pop;
            let without = fresh(&g, city);
            give(&mut g, 1 - pid, pid, "silk");
            fresh(&g, city) != without
        };
        let pop = (2..20).find(|&pop| tells(&g, pop));
        g.cities.get_mut(&city).unwrap().pop = pop.expect("fixture: a city short of Amenities");
    }
    let start = g;
    for (pid, city) in [(0, home), (1, away)] {
        let mut g = start.clone();
        let own = |g: &Game| g.player_decision_view(pid).city_yields(city);
        let (_, kept) = told(&g, pid);
        let before = own(&g);

        give(&mut g, 1 - pid, pid, "silk");
        let now = fresh(&g, city);
        assert_ne!(now, before, "player {pid}");
        let (_, dealt) = told(&g, pid);
        assert_eq!(own(&g), now);
        assert_ne!(dealt.stamp, kept.stamp);
        assert_eq!(dealt.shared_empire_stamp, kept.shared_empire_stamp);

        // A second copy serves nobody.
        give(&mut g, 1 - pid, pid, "silk");
        assert_eq!(fresh(&g, city), now);
        assert_eq!(own(&g), now);
        told(&g, pid);
    }
}

#[test]
fn an_allys_cards_reach_a_city_along_its_trade_routes_alone() {
    let (mut g, home, away, _) = board();
    let shares = crate::name!("allied_suzerain_trade_food");
    let mut cards = g.rules.policies.iter();
    let card = cards.find(|(_, card)| card.effects.get_name(shares).is_some());
    let card = *card.expect("fixture: a card that pays an ally's city").0;
    for (one, other) in [(0, 1), (1, 0)] {
        let alliance = AllianceState {
            kind: "military".into(),
            points: 0.0,
            level: 1,
            ends: g.turn + 30,
        };
        g.players[one].alliances.insert(other, alliance);
    }
    let (_, kept) = told(&g, 1);
    g.players[0].policies.insert(card);
    let (_, now) = told(&g, 1);
    assert_eq!(now.stamp, kept.stamp, "no route, no share");

    g.players[0].policies.remove(&card);
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    let own = |g: &Game| g.player_decision_view(1).city_yields(away);
    told(&g, 1);
    let before = own(&g);
    assert_eq!(before, fresh(&g, away));
    g.players[0].policies.insert(card);
    let paid = fresh(&g, away);
    assert!(paid.food > before.food, "{} {}", paid.food, before.food);
    told(&g, 1);
    assert_eq!(own(&g), paid);
}

/// `home` of player 0 sends a route to `away` of player 1, on a way that is known.
fn send(g: &mut Game, home: u32, away: u32) {
    let (origin, dest, ends) = (home, away, g.turn + 30);
    g.routes.push(TradeRoute {
        origin,
        dest,
        owner: 0,
        ends,
    });
    let mut tiles = g.cities[&away].owned_tiles.clone();
    tiles.truncate(1);
    g.route_ways.push(RouteWay {
        origin,
        dest,
        share: 0,
        tiles,
    });
}

/// Most tiles that are written pay as before: a Trader lays a road, a storm passes, or the
/// tile was only opened. And what is not beside a city's land pays the city nothing.
#[test]
fn a_city_keeps_its_rates_until_its_land_pays_something_else() {
    let (mut g, home, away, _) = board();
    let center = g.cities[&away].pos;
    let plots = g.cities[&away].owned_tiles.clone();
    let plot = plots.iter().copied().find(|&at| at != center).unwrap();
    let is_near = |g: &Game, at: Pos| plots.iter().any(|&own| g.wdist(own, at) <= 1);
    let at_home = g.cities[&home].pos;
    let far: Vec<Pos> = (g.wring(center, 4).into_iter())
        .filter(|&at| !is_near(&g, at) && g.wdist(at_home, at) > 3)
        .collect();
    let [far, dry, ..] = far[..] else {
        panic!("fixture: two plots off its land")
    };
    // The ground is taken with the second look.
    told(&g, 1);
    g.map.tiles.get_mut(&plot);
    let (_, mut kept) = told(&g, 1);
    let mut stays = |g: &Game, what: &str| {
        let (_, now) = told(g, 1);
        assert_eq!(now.cities_stamp, kept.cities_stamp, "{what}");
        kept = now;
    };
    g.map.tiles.get_mut(&plot);
    stays(&g, "opened");
    g.map.tiles.get_mut(&plot).unwrap().build_road(2);
    stays(&g, "a road");
    g.map.tiles.get_mut(&plot).unwrap().storm = Some(crate::name!("tornado"));
    stays(&g, "a storm");
    g.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("snow");
    stays(&g, "far off");
    let tile = g.map.tiles.get_mut(&far).unwrap();
    (tile.terrain, tile.submerged) = (crate::name!("coast"), true);
    stays(&g, "drowned far off");
    send(&mut g, home, away);
    let (_, mut routed) = told(&g, 0);
    let grown = g.cities.get_mut(&away).unwrap();
    grown.owned_tiles.push(dry);
    g.map.tiles.get_mut(&dry).unwrap().owner_city = Some(away);
    let (_, now) = told(&g, 0);
    assert_eq!(now.stamp, routed.stamp, "the land of a city abroad");
    routed = now;
    let cards: Vec<Name> = (g.rules.policies.iter().map(|(card, _)| *card))
        .take(3)
        .collect();
    told(&g, 1);
    let (_, before) = told(&g, 1);
    for card in cards {
        g.players[0].policies.insert(card);
    }
    let (_, now) = told(&g, 1);
    assert_eq!(now.stamp, before.stamp, "the cards of a stranger");
    assert_ne!(told(&g, 0).1.stamp, routed.stamp, "its own cards");
}

/// Player 1's city, and a second one it has five tiles or fewer from there, both grown.
fn two_sisters(g: &mut Game, away: u32) -> u32 {
    let center = g.cities[&away].pos;
    let near = (g.wring(center, 5).into_iter()).find(|&at| {
        let tile = &g.map.tiles[&at];
        g.city_at(at).is_none() && !g.rules.is_water(tile) && g.rules.is_passable(tile)
    });
    let sister = g.place_city(1, near.expect("fixture: a place for a sister"), None);
    for city in [away, sister] {
        g.cities.get_mut(&city).unwrap().pop = 14;
    }
    sister
}

/// Changes one tile around `away` in one of ten ways.
fn change_the_ground(g: &mut Game, rng: &mut crate::rng::Rng, away: u32, sister: u32) {
    let center = g.cities[&away].pos;
    let sites: Vec<Pos> = (1..=5).flat_map(|ring| g.wring(center, ring)).collect();
    let at = sites[rng.below(sites.len())];
    if g.city_at(at).is_some() {
        return;
    }
    let pick = |rng: &mut crate::rng::Rng, names: &[&str]| Name::new(names[rng.below(names.len())]);
    match rng.below(10) {
        0 => {
            let kind = pick(
                rng,
                &["plains", "grassland", "desert", "tundra", "mountain"],
            );
            g.map.tiles.get_mut(&at).unwrap().terrain = kind;
        }
        1 => {
            let kind = pick(rng, &["forest", "jungle", "marsh", "geothermal_fissure"]);
            let grows = rng.below(2) == 0;
            g.map.tiles.get_mut(&at).unwrap().feature = grows.then_some(kind);
        }
        2 => {
            let kind = pick(rng, &["tea", "coffee", "aluminum", "wheat", "silk"]);
            g.map.tiles.get_mut(&at).unwrap().resource = Some(kind);
        }
        3 => {
            let kind = pick(rng, &["mine", "farm", "plantation", "seaside_resort"]);
            g.map.tiles.get_mut(&at).unwrap().improvement = Some(kind);
        }
        4 => g.map.tiles.get_mut(&at).unwrap().pillaged ^= true,
        5 => g.map.tiles.get_mut(&at).unwrap().disaster_science += 1,
        6 => g.map.tiles.get_mut(&at).unwrap().build_road(1),
        8 if rng.below(6) == 0 => {
            let tile = g.map.tiles.get_mut(&at).unwrap();
            tile.terrain = crate::name!("coast");
            (tile.submerged, tile.hills, tile.pillaged) = (true, false, false);
            (tile.feature, tile.resource, tile.improvement) = (None, None, None);
        }
        7 => {
            // The one sister gives the other a plot and gets another for it.
            let given = |g: &Game, city: u32| {
                let plots = g.cities[&city].owned_tiles.iter().copied();
                let mut plots = plots.filter(|&at| g.city_at(at).is_none());
                plots.find(|at| g.map.tiles[at].district.is_none())
            };
            if let (Some(one), Some(other)) = (given(g, away), given(g, sister)) {
                for (plot, from, to) in [(one, away, sister), (other, sister, away)] {
                    let giver = g.cities.get_mut(&from).unwrap();
                    giver.owned_tiles.retain(|&own| own != plot);
                    g.cities.get_mut(&to).unwrap().owned_tiles.push(plot);
                    let tile = g.map.tiles.get_mut(&plot).unwrap();
                    tile.change_hands(Some(to));
                }
            }
        }
        _ => {
            let owner = g.map.tiles[&at].owner_city;
            let campus = crate::name!("campus");
            if let Some(owner) =
                owner.filter(|owner| !g.cities[owner].districts.contains_key(campus))
            {
                g.map.tiles.get_mut(&at).unwrap().district = Some(campus);
                g.cities
                    .get_mut(&owner)
                    .unwrap()
                    .districts
                    .insert(campus, at);
            }
        }
    }
}

/// Whatever is written on the land of two neighbours and around it, both are told what they
/// make.
#[test]
fn kept_rates_follow_every_change_of_the_ground() {
    let (mut g, _, away, _) = board();
    let sister = two_sisters(&mut g, away);
    let mut rng = crate::rng::Rng::new(20_261_231);
    let (mut changed, mut before) = (0, (0.0, 0.0));
    for _ in 0..800 {
        change_the_ground(&mut g, &mut rng, away, sister);
        let (now, _) = told(&g, 1);
        changed += usize::from(now != before);
        before = now;
    }
    assert!(changed > 40, "fixture: {changed} changes");
}

/// Player 0 looks at the cities of player 1 from all around them.
fn watched(g: &mut Game, cities: [u32; 2]) {
    for city in cities {
        let center = g.cities[&city].pos;
        for at in g.wring(center, 2) {
            g.spawn_unit("scout", 0, at);
        }
    }
    g.refresh_all_visibility();
}

/// What the view of player 0 makes of player 1's cities: its Science and Culture, which has
/// to be what the view itself makes of them, and the signature each city is kept under.
fn modelled(g: &Game) -> ((f64, f64), Vec<(u32, u64)>) {
    let mut view = g.player_decision_view(0);
    view.board_written();
    let modelled = view.public_science_and_culture(1);
    let mut clean = g.clone();
    clean.board_written();
    let made = clean.public_science_and_culture(1);
    let unseen = view.yield_correction(1).expect("a met civilization");
    assert_eq!(unseen.science, made.0 - modelled.0);
    assert_eq!(unseen.culture, made.1 - modelled.1);
    let rates = g.query_memo.public_city_rates.borrow();
    let kept = rates.view_modeled[0].as_ref().unwrap();
    let cities = &kept.entries[1].as_ref().expect("a city in sight").per_city;
    (
        modelled,
        cities.iter().map(|kept| (kept.0, kept.1)).collect(),
    )
}

/// The same of what a player sees of them.
#[test]
fn a_view_follows_every_change_of_a_rivals_ground() {
    let (mut g, _, away, _) = board();
    let sister = two_sisters(&mut g, away);
    watched(&mut g, [away, sister]);
    let mut rng = crate::rng::Rng::new(20_270_101);
    let (mut changed, mut before) = (0, (0.0, 0.0));
    for _ in 0..400 {
        change_the_ground(&mut g, &mut rng, away, sister);
        let (now, _) = modelled(&g);
        changed += usize::from(now != before);
        before = now;
    }
    assert!(changed > 20, "fixture: {changed} changes");
}

#[test]
fn a_view_keeps_a_rivals_city_while_its_sister_grows() {
    let (mut g, home, away, _) = board();
    let sister = two_sisters(&mut g, away);
    watched(&mut g, [away, sister]);
    send(&mut g, home, away);
    let (_, kept) = modelled(&g);
    assert_eq!(kept.len(), 2);
    let of = |cities: &[(u32, u64)], city: u32| {
        let mut cities = cities.iter();
        cities.find(|kept| kept.0 == city).unwrap().1
    };

    g.cities.get_mut(&sister).unwrap().pop += 1;
    let (_, now) = modelled(&g);
    assert_eq!(of(&now, away), of(&kept, away), "it did not grow");
    assert_ne!(of(&now, sister), of(&kept, sister));

    // Far off, the ground changes, and the route is known by another way.
    let center = g.cities[&home].pos;
    g.map.tiles.get_mut(&g.nbrs(center)[0]).unwrap().terrain = crate::name!("mountain");
    g.route_ways[0].share += 1;
    let (_, later) = modelled(&g);
    assert_eq!(later, now);
}

#[test]
fn a_view_pays_a_rivals_rink_for_the_viewers_own_stadium() {
    let (mut g, home, away, _) = board();
    let kind = "entertainment_complex";
    let (plot, _) = next_door(&mut g, away, home, kind, &["arena", "zoo"]);
    g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("ice_hockey_rink"));
    watched(&mut g, [away, away]);
    let ((_, before), _) = modelled(&g);
    let stadium = crate::name!("stadium");
    assert!(g.complete_item(0, home, &Item::Building { building: stadium }));
    let ((_, paid), _) = modelled(&g);
    assert!(paid > before, "{before} {paid}");
}

#[test]
fn a_route_pays_the_same_whatever_its_city_abroad_believes() {
    let (mut g, home, away, _) = board();
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    let (_, kept) = told(&g, 0);
    let abroad = g.cities.get_mut(&away).unwrap();
    abroad.pressure.insert("Buddhism".into(), 500.0);
    abroad.pop += 3;
    let (_, now) = told(&g, 0);
    assert_eq!(now.stamp, kept.stamp);
}

#[test]
fn a_route_pays_for_what_the_owner_of_its_city_abroad_learns_to_see() {
    let (mut g, home, away, _) = board();
    let center = g.cities[&away].pos;
    let mut land = g.cities[&away].owned_tiles.clone();
    land.retain(|&plot| plot != center && g.wdist(center, plot) <= 3);
    for (&plot, resource) in land.iter().zip(["oil", "oil", "silk"]) {
        g.map.tiles.get_mut(&plot).unwrap().resource = Some(Name::new(resource));
    }
    g.players[0].policies.insert(crate::name!("market_economy"));
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    let own = |g: &Game| g.player_decision_view(0).city_yields(home);
    told(&g, 0);
    let before = own(&g);
    assert_eq!(before, fresh(&g, home));

    g.players[1].techs.insert(crate::name!("refining"));
    let now = fresh(&g, home);
    assert!(now.gold > before.gold, "{} {}", now.gold, before.gold);
    told(&g, 0);
    assert_eq!(own(&g), now);
}

#[test]
fn a_route_pays_for_the_bank_its_city_abroad_builds_in_the_league() {
    for base in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        let (mut g, home, away, _) = board_under(base);
        let site = g.nbrs(g.cities[&away].pos)[0];
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("commercial_hub"));
        let abroad = g.cities.get_mut(&away).unwrap();
        abroad
            .districts
            .insert(crate::name!("commercial_hub"), site);
        send(&mut g, home, away);
        let (_, kept) = told(&g, 0);
        let before = fresh(&g, home).gold;

        let abroad = g.cities.get_mut(&away).unwrap();
        abroad.buildings.push(crate::name!("bank"));
        let more = fresh(&g, home).gold - before;
        let (_, now) = told(&g, 0);
        assert_eq!(more > 0.5, base.uses_bbg(), "{base:?}: {more} Gold more");
        assert_eq!(now.stamp != kept.stamp, base.uses_bbg(), "{base:?}");
    }
}
