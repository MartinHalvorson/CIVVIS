use super::*;

/// A Religion seat that has founded, on a coast, with every starting unit
/// gone and no city-states; player 1 holds `rival_cities` cities the seat has
/// met but not seen.
fn founder(rival_cities: usize) -> (Game, Vec<Pos>) {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 911_300 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let Some(home) = land.iter().copied().find(|pos| {
            game.nbrs(*pos).into_iter().any(|next| {
                game.map
                    .get(next)
                    .is_some_and(|tile| game.rules.is_water(tile))
            })
        }) else {
            refusals.push(format!("{seed}: no coastal site"));
            continue;
        };
        let mut sites: Vec<Pos> = Vec::new();
        for pos in land {
            if sites.len() == rival_cities {
                break;
            }
            if game.wdist(pos, home) >= 6 && sites.iter().all(|site| game.wdist(pos, *site) >= 4) {
                sites.push(pos);
            }
        }
        if sites.len() < rival_cities {
            refusals.push(format!("{seed}: room for {} rival cities", sites.len()));
            continue;
        }
        game.place_city(0, home, None);
        for site in &sites {
            game.place_city(1, *site, None);
        }
        game.players[0].religion = Some("Buddhism".to_string());
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        for site in &sites {
            game.players[0].explored.remove(site);
        }
        game.turn = 60;
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return (game, sites);
    }
    panic!("fixture: no seed gave a coastal founder and its rival: {refusals:?}");
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_religion_seat_charts_the_rivals();
    }
    ai
}

fn see(game: &mut Game, sites: &[Pos]) {
    for site in sites {
        game.players[0].explored.insert(*site);
    }
}

#[test]
fn ocean_research_waits_for_a_ready_corps_a_known_ocean_and_an_unmet_rival() {
    let (mut g, _) = founder(3);
    let on = seat(VictoryTarget::Religion, true);
    let needed = |game: &Game| on.religion_corps_needs_ocean(game, 0);
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let sea = g.nbrs(home).into_iter().next().unwrap();
    g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("ocean");
    g.players[0].met.remove(&1);
    g.players[1].met.remove(&0);
    let mut add = |kind: &str| {
        let uid = g.spawn_test_unit(kind, 0, home);
        let unit = g.units.get_mut(&uid).unwrap();
        unit.religion = Some("Buddhism".to_string());
        unit.charges = 3;
        uid
    };
    add("missionary");
    let second = add("apostle");
    g.players[0].explored.clear();
    assert!(!needed(&g), "unseen water supplies no evidence");
    see(&mut g, &[sea]);
    assert!(needed(&g));
    assert!(!seat(VictoryTarget::Religion, false).religion_corps_needs_ocean(&g, 0));
    assert!(!seat(VictoryTarget::Science, true).religion_corps_needs_ocean(&g, 0));
    g.units.get_mut(&second).unwrap().charges = 1;
    assert!(!needed(&g));
    g.units.get_mut(&second).unwrap().charges = 3;
    g.units.get_mut(&second).unwrap().religion = Some("Catholicism".to_string());
    assert!(!needed(&g));
    g.units.get_mut(&second).unwrap().religion = Some("Buddhism".to_string());
    assert!(needed(&g));
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    war.at_war.insert((1, 0));
    assert!(!needed(&war));
    let mut known = g.clone();
    known.players[0].met.insert(1);
    assert!(!needed(&known));
    g.players[0].techs.insert(crate::name!("cartography"));
    assert!(!needed(&g));
}

/// ★ The 012017Z shape: a met rival of twelve cities, two of them seen. The
/// seat needs eight (a strict majority of seven, and one to spare), counted
/// against the host's public figure when the board shows only what was seen.
#[test]
fn a_rival_is_under_charted_until_a_majority_and_one_are_known() {
    let (mut game, sites) = founder(5);
    assert_eq!(BasicAi::rival_cities_known(&game, 0, 1), 0);
    assert!(BasicAi::rival_is_under_charted(&game, 0, 1));
    // Five cities: a majority is three, so four are wanted.
    see(&mut game, &sites[..3]);
    assert_eq!(BasicAi::rival_cities_known(&game, 0, 1), 3);
    assert!(BasicAi::rival_is_under_charted(&game, 0, 1));
    see(&mut game, &sites[..4]);
    assert!(!BasicAi::rival_is_under_charted(&game, 0, 1));
    assert_eq!(BasicAi::under_charted_majors(&game, 0), 0);

    // The host says twelve: four known of the eight wanted.
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(12);
    assert!(BasicAi::rival_is_under_charted(&game, 0, 1));
    assert_eq!(BasicAi::under_charted_majors(&game, 0), 1);

    // A rival of one city is charted by its one city.
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert!(!BasicAi::rival_is_under_charted(&game, 0, 1));

    // An unmet rival is the ordinary gap's business, not this count's.
    game.players[0].met.remove(&1);
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(12);
    assert_eq!(BasicAi::under_charted_majors(&game, 0), 0);
}

/// The gap stays open past the first city only for a Religion-target founder
/// with the gene on.
#[test]
fn the_contact_gap_stays_open_only_for_an_active_religion_founder() {
    let (mut game, sites) = founder(5);
    see(&mut game, &sites[..1]);
    assert!(
        !BasicAi::contact_fleet_gap(&game, 0),
        "met and located, no city-state: the shipped gap is closed"
    );
    let arm = |game: &Game, target: VictoryTarget, gene: bool| {
        let mut ai = seat(target, gene);
        ai.base.charts_rival_majorities = ai.religion_seat_charts_the_rivals_active(game, 0);
        ai.base.contact_gap_open(game, 0)
    };
    assert!(arm(&game, VictoryTarget::Religion, true));
    assert!(!arm(&game, VictoryTarget::Religion, false));
    assert!(!arm(&game, VictoryTarget::Culture, true));

    let mut unfounded = game.clone();
    unfounded.players[0].religion = None;
    assert!(!arm(&unfounded, VictoryTarget::Religion, true));

    see(&mut game, &sites[..4]);
    assert!(
        !arm(&game, VictoryTarget::Religion, true),
        "four of five known closes it"
    );
}

/// Each step toward Cartography is worth more while a rival is unmet or
/// under-charted, and nothing once Cartography is known or every rival is
/// charted.
#[test]
fn the_way_to_cartography_is_worth_more_while_a_rival_is_under_charted() {
    let (mut game, sites) = founder(5);
    see(&mut game, &sites[..1]);
    let on = seat(VictoryTarget::Religion, true);
    // Gathering Storm: Cartography needs Buttress, which needs Shipbuilding
    // and Mathematics, so the Currency line is on the way as well.
    for tech in [
        "sailing",
        "shipbuilding",
        "currency",
        "mathematics",
        "buttress",
        "cartography",
    ] {
        assert_eq!(
            on.religion_seat_cartography_value(&game, 0, tech),
            CARTOGRAPHY_VALUE,
            "{tech}"
        );
    }
    for tech in ["archery", "bronze_working", "celestial_navigation"] {
        assert_eq!(
            on.religion_seat_cartography_value(&game, 0, tech),
            0.0,
            "{tech}"
        );
    }
    assert_eq!(
        seat(VictoryTarget::Religion, false).religion_seat_cartography_value(
            &game,
            0,
            "cartography"
        ),
        0.0
    );
    assert_eq!(
        seat(VictoryTarget::Science, true).religion_seat_cartography_value(&game, 0, "cartography"),
        0.0
    );

    // An unmet rival counts as well as an under-charted one.
    let mut unmet = game.clone();
    see(&mut unmet, &sites);
    assert_eq!(
        on.religion_seat_cartography_value(&unmet, 0, "shipbuilding"),
        0.0
    );
    unmet.players[0].met.remove(&1);
    assert_eq!(
        on.religion_seat_cartography_value(&unmet, 0, "shipbuilding"),
        CARTOGRAPHY_VALUE
    );

    game.players[0].techs.insert(Name::new("cartography"));
    assert_eq!(
        on.religion_seat_cartography_value(&game, 0, "shipbuilding"),
        0.0
    );
}

/// A founder whose every known city already follows its faith, beside a
/// rival the host says holds five cities of which it has seen one. Everything
/// is explored except the ground within three tiles of that city. Returns
/// the game, the Missionary and the rival city's tile.
fn charted_out() -> (Game, u32, Pos) {
    let mut refusals = Vec::new();
    for seed in 0..80u64 {
        let mut game = Game::new_full(2, 40, 24, 912_700 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let Some(home) = land.first().copied() else {
            continue;
        };
        let home_city = game.place_city(0, home, None);
        let missionary = game.spawn_test_unit("missionary", 0, home);
        {
            let unit = game.units.get_mut(&missionary).unwrap();
            unit.religion = Some("Buddhism".to_string());
            unit.charges = 3;
            unit.hp = 100;
        }
        let Some(site) = land.iter().copied().find(|pos| {
            (10..=16).contains(&game.wdist(*pos, home))
                && game.route_step(missionary, *pos, 1).is_some()
        }) else {
            refusals.push(format!("{seed}: no rival site on a road from home"));
            continue;
        };
        let rival_city = game.place_city(1, site, None);
        for cid in [home_city, rival_city] {
            let city = game.cities.get_mut(&cid).unwrap();
            city.atheist_pressure = 0.0;
            city.pressure.clear();
            city.pressure.insert("Buddhism".to_string(), 100.0);
        }
        game.players[0].religion = Some("Buddhism".to_string());
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(1)
            .or_default()
            .city_count = Some(5);
        let every: Vec<Pos> = game.map.tiles.keys().copied().collect();
        game.players[0].explored.extend(every);
        let fog: Vec<Pos> = game
            .wdisk(site, 3)
            .into_iter()
            .filter(|pos| *pos != site)
            .collect();
        let dry_fog = fog
            .iter()
            .filter(|pos| {
                game.map
                    .get(**pos)
                    .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            })
            .count();
        if dry_fog < 3 {
            refusals.push(format!("{seed}: {dry_fog} dry tiles beside the rival city"));
            continue;
        }
        for pos in fog {
            game.players[0].explored.remove(&pos);
        }
        game.turn = 90;
        return (game, missionary, site);
    }
    panic!("fixture: no seed gave a founder a road to a rival city: {refusals:?}");
}

/// ★ The 054430Z shape: nothing the seat knows is left to convert and the
/// rival holds four cities it has never seen. Off, the spreader stands; on,
/// it walks toward the unexplored ground beside the one city it knows, and
/// keeps its charges.
#[test]
fn an_idle_spreader_walks_into_an_under_charted_rivals_ground() {
    let (game, missionary, site) = charted_out();
    assert!(BasicAi::rival_is_under_charted(&game, 0, 1));

    let mut off = game.clone();
    let start = off.units[&missionary].pos;
    assert!(!seat(VictoryTarget::Religion, false)
        .advanced_missionary_step(&mut off, 0, missionary, true));
    assert_eq!(off.units[&missionary].pos, start, "off: nothing to do");

    let on_seat = seat(VictoryTarget::Religion, true);
    let goal = on_seat
        .religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true)
        .expect("on: unexplored ground beside the rival's city is a goal");
    assert!(!game.players[0].explored.contains(&goal));
    assert!(
        (1..=3).contains(&game.wdist(goal, site)),
        "the goal is beside the known city"
    );
    assert!(game
        .map
        .get(goal)
        .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile)));
    let mut on = game.clone();
    assert!(on_seat.advanced_missionary_step(&mut on, 0, missionary, true));
    let unit = &on.units[&missionary];
    assert_ne!(unit.pos, start, "on: it sets out");
    assert_eq!(unit.charges, 3, "it keeps its charges");

    // Not for a seat aiming elsewhere, and not on the defensive.
    let mut elsewhere = game.clone();
    assert!(
        !seat(VictoryTarget::Culture, true).advanced_missionary_step(
            &mut elsewhere,
            0,
            missionary,
            true
        )
    );
    let mut defensive = game.clone();
    assert!(
        !seat(VictoryTarget::Religion, true).advanced_missionary_step(
            &mut defensive,
            0,
            missionary,
            false
        )
    );
}

/// Once the rival is charted the spreader stands again: the walk is for
/// finding cities, not for wandering.
#[test]
fn a_charted_rival_draws_no_walk() {
    let (mut game, missionary, _) = charted_out();
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert!(!BasicAi::rival_is_under_charted(&game, 0, 1));
    let start = game.units[&missionary].pos;
    assert!(!seat(VictoryTarget::Religion, true)
        .advanced_missionary_step(&mut game, 0, missionary, true));
    assert_eq!(game.units[&missionary].pos, start);
}

/// ★ The 073607Z shape: the corps has work, so nobody idles, and the rival
/// stays unseen. One spreader in four charts instead: the one with the
/// fewest charges left.
#[test]
fn the_most_spent_spreader_scouts_while_the_corps_works() {
    let (mut game, spent, site) = charted_out();
    // The known rival city is a target again, so no spreader is idle.
    {
        let cid = game.city_at(site).unwrap();
        let city = game.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 150.0;
    }
    let home = game.units[&spent].pos;
    game.units.get_mut(&spent).unwrap().charges = 1;
    let fresh: Vec<u32> = (0..3)
        .map(|_| {
            let uid = game.spawn_test_unit("missionary", 0, home);
            let unit = game.units.get_mut(&uid).unwrap();
            unit.religion = Some("Buddhism".to_string());
            unit.charges = 3;
            unit.hp = 100;
            uid
        })
        .collect();
    let on = seat(VictoryTarget::Religion, true);

    // Four spreaders and one under-charted rival: one scout, the spent one.
    let mut board = game.clone();
    assert!(!on.religion_seat_scout_charts(&mut board, 0, fresh[0], "Buddhism", true));
    assert_eq!(board.units[&fresh[0]].pos, home);
    assert!(on.religion_seat_scout_charts(&mut board, 0, spent, "Buddhism", true));
    assert_ne!(board.units[&spent].pos, home, "the scout sets out");
    assert_eq!(board.units[&spent].charges, 1, "and keeps its charge");

    // Not with the gene off, on the defensive, or for a seat aiming elsewhere.
    let mut board = game.clone();
    assert!(!seat(VictoryTarget::Religion, false)
        .religion_seat_scout_charts(&mut board, 0, spent, "Buddhism", true));
    assert!(!on.religion_seat_scout_charts(&mut board, 0, spent, "Buddhism", false));
    assert!(!seat(VictoryTarget::Culture, true)
        .religion_seat_scout_charts(&mut board, 0, spent, "Buddhism", true));

    // A corps of three sends nobody.
    let mut small = game.clone();
    small.remove_unit(fresh[2]);
    assert!(!on.religion_seat_scout_charts(&mut small, 0, spent, "Buddhism", true));

    // A charted rival needs no scout.
    let mut charted = game.clone();
    std::sync::Arc::make_mut(&mut charted.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert!(!on.religion_seat_scout_charts(&mut charted, 0, spent, "Buddhism", true));
}

/// ★ The 100022Z shape: a corps of eight with one cheap target in sight and
/// four of the rival's cities unseen. The rows price the known work at one
/// charge, so all but the spreaders that work needs chart; without rows the
/// corps sends its one scout in four.
#[test]
fn a_corps_far_past_its_known_work_sends_the_surplus_to_chart() {
    let (mut game, first, site) = charted_out();
    let rival_city = game.city_at(site).unwrap();
    {
        let city = game.cities.get_mut(&rival_city).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 150.0;
    }
    let home = game.units[&first].pos;
    let mut corps = vec![first];
    for _ in 0..7 {
        let uid = game.spawn_test_unit("missionary", 0, home);
        let unit = game.units.get_mut(&uid).unwrap();
        unit.religion = Some("Buddhism".to_string());
        unit.charges = 3;
        unit.hp = 100;
        corps.push(uid);
    }
    corps.sort();
    let on = seat(VictoryTarget::Religion, true);

    // No rows: one scout for the one under-charted rival, the oldest unit.
    let mut bare = game.clone();
    assert!(on.religion_seat_scout_charts(&mut bare, 0, corps[0], "Buddhism", true));
    assert!(!on.religion_seat_scout_charts(&mut bare, 0, corps[1], "Buddhism", true));

    // Rows: the one known city asks one Apostle charge. 24 charges in the
    // corps less twice that leaves 22, which is seven spreaders.
    std::sync::Arc::make_mut(&mut game.observed_city_faiths).insert(
        rival_city,
        vec![crate::game::ObservedCityFaith {
            religion: None,
            followers: 1,
            pressure: 150.0,
            per_turn: 0.0,
        }],
    );
    assert_eq!(
        AdvancedAi::campaign_charges_known(&game, 0, "Buddhism"),
        Some(1)
    );
    let mut board = game.clone();
    assert!(on.religion_seat_scout_charts(&mut board, 0, corps[6], "Buddhism", true));
    assert_ne!(board.units[&corps[6]].pos, home, "the seventh sets out");
    assert!(
        !on.religion_seat_scout_charts(&mut board, 0, corps[7], "Buddhism", true),
        "the eighth stays for the city in sight"
    );

    // Eight promoted spreaders with four charges each used to send all
    // eight away (30 spare charges divided by three). Keep one at work.
    let mut promoted = game.clone();
    for id in &corps {
        promoted.units.get_mut(id).unwrap().charges = 4;
    }
    assert!(on.religion_seat_scout_charts(&mut promoted, 0, corps[6], "Buddhism", true));
    assert!(!on.religion_seat_scout_charts(&mut promoted, 0, corps[7], "Buddhism", true));

    // Work that asks as much as the corps holds leaves only the one scout.
    let mut busy = game.clone();
    std::sync::Arc::make_mut(&mut busy.observed_city_faiths).insert(
        rival_city,
        vec![
            crate::game::ObservedCityFaith {
                religion: None,
                followers: 0,
                pressure: 150.0,
                per_turn: 0.0,
            },
            crate::game::ObservedCityFaith {
                religion: Some("Hinduism".to_string()),
                followers: 1,
                pressure: 60_000.0,
                per_turn: 0.0,
            },
        ],
    );
    assert_eq!(
        AdvancedAi::campaign_charges_known(&busy, 0, "Buddhism"),
        Some(12)
    );
    assert!(on.religion_seat_scout_charts(&mut busy, 0, corps[0], "Buddhism", true));
    assert!(!on.religion_seat_scout_charts(&mut busy, 0, corps[1], "Buddhism", true));
}

/// ★ The 110341Z shape: a goal picked afresh each turn sent the corps in
/// circles. A charting unit keeps its tile from turn to turn, and takes a new
/// one only once the old one has been seen.
#[test]
fn a_charting_spreader_keeps_its_goal_until_it_is_seen() {
    let (game, missionary, _) = charted_out();
    let on = seat(VictoryTarget::Religion, true);
    let first = on
        .religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true)
        .expect("unexplored ground beside the rival's city is a goal");

    // A turn's walk later the goal is the same tile.
    let mut walked = game.clone();
    assert!(on.advanced_missionary_step(&mut walked, 0, missionary, true));
    assert_ne!(walked.units[&missionary].pos, game.units[&missionary].pos);
    assert_eq!(
        on.religion_seat_charting_goal(&walked, 0, missionary, "Buddhism", true),
        Some(first)
    );

    // Seen, it is dropped for another tile still in the dark.
    walked.players[0].explored.insert(first);
    let second = on.religion_seat_charting_goal(&walked, 0, missionary, "Buddhism", true);
    assert_ne!(second, Some(first));
    if let Some(second) = second {
        assert!(!walked.players[0].explored.contains(&second));
    }
}

/// The contact hull may be laid down once Buttress is known, a technology
/// before a ship can cross Ocean, and only for a seat the gene acts for.
#[test]
fn the_contact_hull_may_be_laid_down_at_buttress() {
    let (mut game, _) = founder(5);
    let on = seat(VictoryTarget::Religion, true);
    assert!(!on.religion_seat_hull_before_cartography(&game, 0));
    game.players[0].techs.insert(Name::new("buttress"));
    assert!(on.religion_seat_hull_before_cartography(&game, 0));
    assert!(!seat(VictoryTarget::Religion, false).religion_seat_hull_before_cartography(&game, 0));
    assert!(!seat(VictoryTarget::Culture, true).religion_seat_hull_before_cartography(&game, 0));
    game.players[0].religion = None;
    assert!(!on.religion_seat_hull_before_cartography(&game, 0));
}

/// ★ The 125333Z shape: the ground beside the one city we know is walked,
/// the rival still holds four cities we have never seen, and they are over
/// the water. Before the seat can embark there is nowhere to go; once it
/// can, the charting spreader takes the sea's fog; with the rival charted it
/// stays ashore.
#[test]
fn a_charting_spreader_with_no_dry_ground_left_takes_the_sea() {
    let (mut game, missionary, site) = charted_out();
    let walked = game.wdisk(site, 3);
    game.players[0].explored.extend(walked);
    let water: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    assert!(!water.is_empty(), "fixture: the map has a sea");
    for pos in &water {
        game.players[0].explored.remove(pos);
    }
    let on = seat(VictoryTarget::Religion, true);
    assert_eq!(
        on.religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true),
        None,
        "no embarkation yet"
    );

    for tech in [
        "sailing",
        "shipbuilding",
        "celestial_navigation",
        "cartography",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let goal = on
        .religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true)
        .expect("the sea's fog is a goal once the seat can embark");
    assert!(!game.players[0].explored.contains(&goal));
    assert!(game.route_step(missionary, goal, 0).is_some());
    let off = seat(VictoryTarget::Religion, false);
    assert_eq!(
        off.religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true),
        None
    );

    // Every rival met and charted: nobody sails.
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert_eq!(
        seat(VictoryTarget::Religion, true)
            .religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true),
        None
    );
}

#[test]
fn already_converted_under_charted_rival_does_not_divert_charting_or_scouts() {
    let (mut game, missionary, _) = charted_out();
    let on = seat(VictoryTarget::Religion, true);
    assert_eq!(BasicAi::under_charted_majors(&game, 0), 1);
    assert!(on
        .religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true)
        .is_some());

    // Once the host reports that rival 1 already follows our religion, even if
    // most of its cities remain unseen, charting stops instead of pulling
    // Apostles away from unconverted rivals.
    std::sync::Arc::make_mut(&mut game.observed_majority_religion)
        .insert(1, "Buddhism".to_string());
    assert_eq!(BasicAi::under_charted_majors(&game, 0), 0);
    assert_eq!(
        on.religion_seat_charting_goal(&game, 0, missionary, "Buddhism", true),
        None
    );
    let mut board = game.clone();
    assert!(!on.religion_seat_scout_charts(&mut board, 0, missionary, "Buddhism", true));
}

#[test]
fn finding_the_first_routes_probes_the_same_tiles_in_the_same_order_as_a_full_sort() {
    use crate::world::Topology;
    let (mut g, _) = founder(2);
    let at = |x| crate::hex::offset_to_axial(x, 12);
    let origin = at(10);
    let open = |p: Pos| p != origin && (p.0 + 2 * p.1).rem_euclid(5) != 0;
    for shape in [Topology::Cylinder, Topology::Rectangle] {
        g.map.topology = shape;
        // Overlapping disks, tied cities, the same city listed twice and a seam.
        for cities in [
            vec![],
            vec![at(39)],
            vec![at(13), at(7), at(13)],
            vec![at(7), at(13), at(1), at(30)],
            vec![at(30), at(1), at(13), at(7)],
        ] {
            let mut ranked = Vec::new();
            for &city in &cities {
                for p in g.wdisk(city, CHARTING_RADIUS) {
                    if open(p)
                        && g.map.get(p).is_some_and(|tile| {
                            g.rules.is_passable(tile) && !g.rules.is_water(tile)
                        })
                    {
                        ranked.push((g.wdist(origin, city), g.wdist(city, p), p));
                    }
                }
            }
            ranked.sort();
            for stride in [0, 1, 4, 29, 101] {
                let pass = |n: usize| stride != 0 && n.is_multiple_of(stride);
                let mut expected = Vec::new();
                let mut seen = BTreeSet::new();
                let mut probes = Vec::new();
                for &(_, _, p) in &ranked {
                    if seen.insert(p) {
                        probes.push(p);
                        if pass(probes.len()) {
                            expected.push(p);
                            if expected.len() == CHARTING_ROUTE_TRIES {
                                break;
                            }
                        }
                    }
                }
                let mut asked = Vec::new();
                let found = charting_choices(&g, origin, &cities, open, |p| {
                    asked.push(p);
                    pass(asked.len())
                });
                assert_eq!(asked, probes);
                assert_eq!(found, expected);
            }
        }
    }
}

#[test]
fn eight_nearby_routes_leave_the_farther_city_unsearched() {
    let (g, _) = founder(2);
    let origin = crate::hex::offset_to_axial(1, 12);
    let far = crate::hex::offset_to_axial(21, 12);
    assert!(g.wdist(origin, far) > 2 * CHARTING_RADIUS);
    let choices = charting_choices(
        &g,
        origin,
        &[far, origin],
        |p| {
            assert!(g.wdist(origin, p) <= CHARTING_RADIUS);
            p != origin
        },
        |_| true,
    );
    assert_eq!(choices.len(), CHARTING_ROUTE_TRIES);
}

#[test]
fn charting_brings_raiders_to_the_first_step_but_does_not_keep_them() {
    let (game, unit, _) = charted_out();
    let mut ai = seat(VictoryTarget::Religion, true);
    ai.enable_missionary_evades_raiders();
    let (goal, clear) = ai
        .charting_course(&game, 0, unit, "Buddhism", true)
        .expect("there is ground to chart");
    assert!(clear.is_empty());
    let step = game.route_step(unit, goal, 0).unwrap();
    let raider = BarbarianCaptureThreat {
        capture_tiles: vec![step],
        sea: false,
    };
    let march = ai.march_with_raiders(&game, 0, unit, Some(vec![raider.clone()]));
    assert!(march.field_active);
    assert_eq!(march.field_threats, [raider]);
    assert!(!march.field_safe_legal_nbrs.tiles.contains(&step));

    let (kept, raiders) = ai
        .charting_course(&game, 0, unit, "Buddhism", true)
        .expect("the goal is still worth the walk");
    assert_eq!(kept, goal);
    assert!(raiders.is_empty());
    assert!(
        !ai.march_with_raiders(&game, 0, unit, Some(raiders))
            .field_active
    );
}

#[test]
fn a_clear_raider_report_still_checks_for_hostile_soldiers() {
    let (mut game, unit, _) = charted_out();
    let mut ai = seat(VictoryTarget::Religion, true);
    ai.enable_corps_comes_home_alive();
    let start = game.units[&unit].pos;
    let next = game
        .nbrs(start)
        .into_iter()
        .find(|&p| game.can_move(unit, p))
        .unwrap();
    game.at_war.extend([(0, 1), (1, 0)]);
    game.spawn_test_unit("warrior", 1, next);
    let raiders = ai.religious_raider_threats(&game, 0);
    assert!(raiders.is_empty());
    let direct = ai.religious_march_context(&game, 0, unit);
    let shared = ai.march_with_raiders(&game, 0, unit, Some(raiders));
    assert!(direct.field_active && !direct.field_threats.is_empty());
    assert_eq!(direct.field_threats, shared.field_threats);
    assert_eq!(
        direct.field_safe_legal_nbrs.tiles,
        shared.field_safe_legal_nbrs.tiles
    );
}
