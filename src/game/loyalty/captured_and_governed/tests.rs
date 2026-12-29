use super::*;

/// Player 0's capital, a second city of its own six tiles off, and a city of
/// player 1's six tiles beyond that, on open grass.
fn three_cities(civ: &str) -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 44, 24, 86_941, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = g.place_city(0, (8, 12), None);
    let second = g.place_city(0, (14, 12), None);
    let abroad = g.place_city(1, (20, 12), None);
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Rome".to_string();
    (g, home, second, abroad)
}

/// Assigned this turn, so not established yet.
fn assign(g: &mut Game, cid: u32) {
    g.turn = 50;
    g.players[0].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: Some(cid),
            assigned_turn: 50,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
}

/// Toqui's part of a city's Loyalty, asked both ways the game asks.
fn toqui(g: &Game, cid: u32) -> f64 {
    let city = &g.cities[&cid];
    let direct = g.toqui_loyalty(&g.toqui_reaches(city.owner), city.pos, Some(city));
    let ctx = g.loyalty_empire_ctx(city.owner);
    assert_eq!(direct, g.toqui_loyalty(&ctx.toqui, city.pos, Some(city)));
    let with = g.loyalty_change_for_city_with_ctx(city.owner, cid, None, false, Some(&ctx));
    let without = g.loyalty_change_for_city_with_ctx(city.owner, cid, None, false, None);
    assert_eq!(with.delta.to_bits(), without.delta.to_bits());
    direct
}

#[cfg(any())]
fn a_mapuche_governor_steadies_every_city_within_nine_tiles() {
    let (mut g, home, second, abroad) = three_cities("Mapuche");
    assert_eq!(toqui(&g, home), 0.0);
    assign(&mut g, home);
    // Its own city and the next one, but not the one twelve tiles off.
    assert_eq!(toqui(&g, home), 4.0);
    assert_eq!(toqui(&g, second), 4.0);
    assert_eq!(toqui(&g, abroad), 0.0);

    // Six tiles from the rival, the Governor draws its Citizens away.
    assign(&mut g, second);
    assert_eq!(toqui(&g, abroad), -4.0);

    // A second Governor in reach adds nothing.
    let pingala = g.players[0].governor_roster["pingala"].clone();
    g.players[0].governor_roster.insert(
        "magnus".to_string(),
        GovernorState {
            city: Some(home),
            ..pingala
        },
    );
    assert_eq!(toqui(&g, home), 4.0);

    // Neutralized, neither does anything.
    for state in g.players[0].governor_roster.values_mut() {
        state.disabled_until = 60;
    }
    assert_eq!(toqui(&g, home), 0.0);
}

#[cfg(any())]
fn only_the_mapuche_have_toqui() {
    let (mut g, home, second, abroad) = three_cities("Rome");
    assign(&mut g, second);
    for cid in [home, second, abroad] {
        assert_eq!(toqui(&g, cid), 0.0);
    }
}

#[cfg(any())]
fn toqui_reaches_a_city_still_being_planned() {
    let (mut g, _, second, _) = three_cities("Mapuche");
    assign(&mut g, second);
    for site in [(14, 18), (32, 12)] {
        let ctx = g.loyalty_empire_ctx(0);
        let planned = g.speculative_settlement_loyalty_per_turn(0, site, Some(&ctx));
        let mut founded = g.speculative_clone();
        let cid = founded.found_city_for(0, site, None);
        let real = founded.settlement_loyalty_per_turn(&founded.cities[&cid]);
        assert_eq!(planned.to_bits(), real.to_bits(), "{site:?}");
    }
}

#[cfg(any())]
fn an_ottoman_conquest_keeps_its_people_and_steadies() {
    let taken = |civ: &str| {
        let (mut g, home, _, abroad) = three_cities(civ);
        g.cities.get_mut(&abroad).unwrap().pop = 8;
        g.transfer_city(abroad, 0, true);
        assert_eq!(g.captured_city_loyalty(0, &g.cities[&home]), 0.0);
        let city = &g.cities[&abroad];
        (city.pop, g.captured_city_loyalty(0, city))
    };
    assert_eq!(taken("Ottomans"), (8, 4.0));
    assert_eq!(taken("Rome"), (6, 0.0));
}

#[cfg(any())]
fn three_quarters_of_a_conquered_city_rounds_down_and_never_to_nobody() {
    let (g, ..) = three_cities("Rome");
    let kept = [1, 2, 3, 5, 6, 7, 9, 10, 12].map(|pop| g.population_after_conquest(0, pop));
    assert_eq!(kept, [1, 1, 2, 3, 4, 5, 6, 7, 9]);
}

/// `TOQUI_GOVERNOR_UNIT_EXPERIENCE` and its `_NOT_FOUNDED` twin.
#[cfg(any())]
fn a_mapuche_governor_teaches_the_units_his_city_trains() {
    for (civ, taught, abroad) in [("Mapuche", 10.0, 30.0), ("Rome", 0.0, 0.0)] {
        let (mut g, home, second, _) = three_cities(civ);
        assign(&mut g, second);
        let learns = |g: &mut Game, cid: u32, kind: &str| {
            let at = g.cities[&cid].pos;
            let unit = g.spawn_unit(kind, 0, at);
            g.apply_training_district_effects(cid, unit);
            let pct = g.units[&unit].xp_bonus_pct;
            g.remove_unit(unit);
            pct
        };
        assert_eq!(learns(&mut g, second, "warrior"), 0.0, "on his way");
        g.turn += 10;
        for kind in ["warrior", "scout", "archer", "catapult", "knight", "bomber"] {
            assert_eq!(learns(&mut g, second, kind), taught, "{civ} {kind}");
        }
        for kind in ["builder", "warrior_monk", "giant_death_robot"] {
            assert_eq!(learns(&mut g, second, kind), 0.0, "{civ} {kind}");
        }
        assert_eq!(learns(&mut g, home, "warrior"), 0.0, "no Governor there");
        g.cities.get_mut(&second).unwrap().original_owner = 1;
        assert_eq!(learns(&mut g, second, "warrior"), abroad, "{civ}");
    }
}

#[cfg(any())]
fn gunpowder_brings_suleiman_a_governor_title() {
    let titles = |civ: &str, leader: Option<&str>| {
        let (mut g, ..) = three_cities(civ);
        if let Some(leader) = leader {
            Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
                .insert(0, leader.to_string());
        }
        let before = g.governor_titles(0);
        g.grant_free_technology(0, crate::name!("gunpowder"));
        g.governor_titles(0) - before
    };
    assert_eq!(titles("Ottomans", None), 1);
    assert_eq!(titles("Ottomans", Some("LEADER_SULEIMAN")), 1);
    assert_eq!(titles("Ottomans", Some("LEADER_SULEIMAN_ALT")), 0);
    assert_eq!(titles("Rome", None), 0);
}

/// A player's view keeps each city's Loyalty rate until something it is made
/// of changes, and a Mapuche Governor nearby is one of those things.
#[cfg(any())]
fn a_kept_rate_follows_a_mapuche_governor_across_the_border() {
    let (mut g, _, second, abroad) = three_cities("Mapuche");
    let rate = |g: &Game| {
        let view = g.player_decision_view(1);
        let shown = view.city_loyalty_per_turn(&view.cities[&abroad]);
        assert_eq!(shown, g.city_loyalty_per_turn(&g.cities[&abroad]));
        shown
    };
    let before = rate(&g);
    assign(&mut g, second);
    assert_eq!(rate(&g), before - 4.0);
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .disabled_until = 60;
    assert_eq!(rate(&g), before);
}

/// A city's Loyalty rate, asked with the empire's facts gathered once and
/// without, and for a city still being planned there.
fn rate_at(g: &Game, at: Pos) -> f64 {
    let ctx = g.loyalty_empire_ctx(0);
    let planned = g.speculative_settlement_loyalty_per_turn(0, at, Some(&ctx));
    let mut founded = g.speculative_clone();
    let cid = founded.found_city_for(0, at, None);
    let real = founded.settlement_loyalty_per_turn(&founded.cities[&cid]);
    assert_eq!(planned.to_bits(), real.to_bits(), "{at:?}");
    let ctx = founded.loyalty_empire_ctx(0);
    let with = founded.loyalty_change_for_city_with_ctx(0, cid, None, false, Some(&ctx));
    let without = founded.loyalty_change_for_city_with_ctx(0, cid, None, false, None);
    assert_eq!(with.delta.to_bits(), without.delta.to_bits(), "{at:?}");
    with.delta
}

/// Victor stood ten tiles from nine cities of the logged games, and each was
/// paid his 4. Eleven tiles off none was.
#[cfg(any())]
fn garrison_commander_and_toqui_reach_the_tenth_tile() {
    let paid = |civ: &str, governor: &str, title: Option<&str>, off: i32| {
        let (mut g, home, _, _) = three_cities(civ);
        let from = g.cities[&home].pos;
        let at = (from.0, from.1 + off);
        assert_eq!(g.wdist(from, at), off);
        let before = rate_at(&g, at);
        assign(&mut g, home);
        let mut state = g.players[0].governor_roster.remove("pingala").unwrap();
        state.promotions.extend(title.map(String::from));
        g.players[0]
            .governor_roster
            .insert(governor.to_string(), state);
        g.turn += 10;
        rate_at(&g, at) - before
    };
    for (off, worth) in [(9, 4.0), (10, 4.0), (11, 0.0)] {
        let victor = paid("Rome", "victor", Some("garrison_commander"), off);
        assert_eq!(victor, worth, "Victor, {off}");
        assert_eq!(paid("Mapuche", "pingala", None, off), worth, "Toqui, {off}");
        assert_eq!(paid("Rome", "pingala", None, off), 0.0, "{off}");
    }
}

fn led_by(g: &mut Game, leader: &str) {
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(0, leader.to_string());
}

/// `TRAIT_TOKUGAWA_LOYALTY_NEAR_CAPITAL`: 1,039 readings of his cities up to
/// four tiles off all said 0 a turn at 100, and those from eight tiles on had a
/// rate of their own.
#[cfg(any())]
fn tokugawas_cities_near_the_capital_never_revolt() {
    for (civ, leader, held) in [
        ("Japan", Some("LEADER_TOKUGAWA"), true),
        ("Japan", Some("LEADER_HOJO"), false),
        ("Japan", None, false),
        ("Rome", Some("LEADER_TOKUGAWA"), false),
    ] {
        let (mut g, home, second, _) = three_cities(civ);
        if let Some(leader) = leader {
            led_by(&mut g, leader);
        }
        let further = g.place_city(0, (15, 12), None);
        for (cid, near) in [(home, true), (second, true), (further, false)] {
            g.cities.get_mut(&cid).unwrap().loyalty = 40.0;
            let change = g.loyalty_change_for_city(0, cid);
            assert_eq!(change.locked, held && near, "{civ} {leader:?} {cid}");
            if change.locked {
                assert_eq!(change.delta, 60.0);
            }
        }
        rate_at(&g, (8, 17));
    }
}

/// Amsterdam and Haarlem gained 2 for each route home while it ran, and
/// nothing for one abroad.
#[cfg(any())]
fn wilhelminas_routes_home_steady_the_city_they_leave() {
    for (civ, leader, each) in [
        ("Netherlands", None, 2.0),
        ("Netherlands", Some("LEADER_WILHELMINA"), 2.0),
        ("Rome", None, 0.0),
    ] {
        let (mut g, home, second, abroad) = three_cities(civ);
        if let Some(leader) = leader {
            led_by(&mut g, leader);
        }
        let rate = |g: &Game, cid: u32| {
            let view = g.player_decision_view(0);
            let shown = view.city_loyalty_per_turn(&view.cities[&cid]);
            assert_eq!(shown, g.city_loyalty_per_turn(&g.cities[&cid]));
            shown
        };
        let before = (rate(&g, home), rate(&g, second));
        let send = |g: &mut Game, dest: u32| {
            g.routes.push(TradeRoute {
                origin: second,
                dest,
                owner: 0,
                ends: 90,
            });
        };
        send(&mut g, abroad);
        assert_eq!(rate(&g, second), before.1, "{civ}: abroad");
        send(&mut g, home);
        assert_eq!(rate(&g, second), before.1 + each, "{civ}: one home");
        send(&mut g, home);
        assert_eq!(rate(&g, second), before.1 + 2.0 * each, "{civ}: two home");
        assert_eq!(rate(&g, home), before.0, "{civ}: where they go");
    }
}
