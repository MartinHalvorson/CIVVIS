use super::*;

fn religion_game(head: Option<Item>) -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for uid in game.player_unit_ids(0) {
        if game.units[&uid].kind == "settler" {
            game.units.remove(&uid);
        }
    }
    for tech in [
        "pottery",
        "astrology",
        "mining",
        "bronze_working",
        "irrigation",
        "masonry",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.barb_camps.clear();
    let capital = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 3;
    city.queue = head.into_iter().collect();
    game.turn = 14;
    (game, capital)
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_religion_seat_founds_first();
    ai.enable_religion_seat_second_city_first();
    ai.enable_religion_seat_third_city_first();
    ai.enable_religion_seat_races_the_prophet();
    if gene {
        ai.enable_prophet_race_holds_the_queue();
    }
    ai
}

fn holy_site_item(g: &Game, cid: u32) -> Item {
    g.producible_items(0, cid)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "holy_site")
        })
        .expect("fixture: holy site producible")
}

fn place_completed_holy_site(g: &mut Game, cid: u32) {
    let Item::District { district, pos } = holy_site_item(g, cid) else {
        unreachable!();
    };
    g.map.tiles.get_mut(&pos).unwrap().district = Some(district);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(district, pos);
}

fn prayers() -> Item {
    Item::Project {
        project: crate::name!("holy_site_prayers"),
    }
}

fn settler() -> Item {
    Item::Unit {
        unit: crate::name!("settler"),
    }
}

/// Off, or for another victory target, the gene is an exact no-op.
#[cfg(any())]
fn off_and_other_targets_are_noops() {
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    for ai in [
        seat(VictoryTarget::Religion, false),
        seat(VictoryTarget::Science, true),
    ] {
        let (mut g, capital) = religion_game(Some(monument.clone()));
        let mut plan = ai.assess(&g, 0);
        plan.threatened_city = Some(capital);
        ai.claim_prophet_race_holds_the_queue(&mut g, 0, &plan);
        assert_eq!(g.cities[&capital].queue.first(), Some(&monument));
    }
}

/// Mirrors `civvis-t12-20261214T012549Z` (Prince Khmer t18): when a
/// distant barbarian camp marks `plan.threatened_city`, a Monument yields the
/// queue to the founding Holy Site while uncontested (`claimed == 0`), a
/// Settler keeps its place while `claimed == 0`, and once `claimed >= 1` a
/// Settler yields to the founding Holy Site too.
#[cfg(any())]
fn threatened_city_starts_holy_site_over_monument_and_over_settler_when_contested() {
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let (mut g, capital) = religion_game(Some(monument.clone()));
    let ai = seat(VictoryTarget::Religion, true);
    let mut plan = ai.assess(&g, 0);
    plan.threatened_city = Some(capital);
    ai.claim_prophet_race_holds_the_queue(&mut g, 0, &plan);
    assert!(matches!(
        g.cities[&capital].queue.first(),
        Some(Item::District { district, .. }) if g.district_family(*district) == "holy_site"
    ));

    // With 0 religions claimed and no paused Holy Site foundation, a Settler
    // keeps its place so expansion is not stalled prematurely.
    let (mut uncontested, capital) = religion_game(Some(settler()));
    let mut plan = ai.assess(&uncontested, 0);
    plan.threatened_city = Some(capital);
    ai.claim_prophet_race_holds_the_queue(&mut uncontested, 0, &plan);
    assert_eq!(uncontested.cities[&capital].queue.first(), Some(&settler()));

    // Once a rival claims a Prophet (`claimed >= 1`), the Settler yields to
    // the founding Holy Site.
    let (mut contested, capital) = religion_game(Some(settler()));
    contested.players[1].prophet_pending = true;
    let mut plan = ai.assess(&contested, 0);
    plan.threatened_city = Some(capital);
    ai.claim_prophet_race_holds_the_queue(&mut contested, 0, &plan);
    assert!(matches!(
        contested.cities[&capital].queue.first(),
        Some(Item::District { district, .. }) if contested.district_family(*district) == "holy_site"
    ));
}

/// Mirrors `civvis-t12-20261214T011135Z` (King Georgia t14): an already-placed
/// paused Holy Site foundation reclaims the queue from a peacetime Slinger
/// when at least one home defender stands, but a recently hit city or Walls
/// keeps its defence.
#[cfg(any())]
fn paused_holy_site_reclaims_from_peacetime_slinger_but_yields_to_attack_and_walls() {
    let (mut g, capital) = religion_game(Some(Item::Unit {
        unit: crate::name!("slinger"),
    }));
    let site = holy_site_item(&g, capital);
    let Item::District { district, pos } = site else {
        unreachable!();
    };
    g.map.tiles.get_mut(&pos).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district,
            cost: 41.0,
        });
    // Ensure a home defender stands in the capital.
    assert!(
        seat(VictoryTarget::Religion, true)
            .base
            .barbarian_local_defenders_for_controller(&g, 0, capital)
            >= 1
    );

    let ai = seat(VictoryTarget::Religion, true);
    let plan = ai.assess(&g, 0);
    let mut hit = g.clone();
    hit.cities.get_mut(&capital).unwrap().last_attacked = hit.turn;
    ai.claim_prophet_race_holds_the_queue(&mut hit, 0, &plan);
    assert_eq!(
        hit.cities[&capital].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("slinger"),
        })
    );

    let mut walled = g.clone();
    walled.cities.get_mut(&capital).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    ai.claim_prophet_race_holds_the_queue(&mut walled, 0, &plan);
    assert_eq!(
        walled.cities[&capital].queue.first(),
        Some(&Item::Building {
            building: crate::name!("walls"),
        })
    );

    ai.claim_prophet_race_holds_the_queue(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&site));

    // Even when the peacetime Slinger carries saved production finishing this
    // turn (mirroring Tbilisi t14, Slinger 7/17 vs paused Holy Site 19/29),
    // the already-invested Holy Site foundation still reclaims the queue.
    let mut almost_done = g.clone();
    let slinger = Item::Unit {
        unit: crate::name!("slinger"),
    };
    let slinger_cost = almost_done.item_cost_for_city(0, capital, &slinger);
    almost_done.cities.get_mut(&capital).unwrap().queue = vec![slinger.clone()];
    almost_done.cities.get_mut(&capital).unwrap().production = slinger_cost - 1.0;
    ai.claim_prophet_race_holds_the_queue(&mut almost_done, 0, &plan);
    assert_eq!(almost_done.cities[&capital].queue.first(), Some(&site));
}

/// Mirrors `civvis-t12-20261214T011135Z` (t19, 1 of 4 founded) and
/// `civvis-t12-20261213T094432Z` (Deity Matthias t29, 2 of 4 founded): once
/// any rival claims a Prophet (`claimed >= 1`), `second_city_slot_guard` fires
/// and Prayers stays at the head ahead of Settlers and Shrines.
#[cfg(any())]
fn prayers_holds_ahead_of_settler_and_shrine_once_rival_founds() {
    let (mut g, capital) = religion_game(Some(prayers()));
    place_completed_holy_site(&mut g, capital);
    // Rival player 1 holds a pending Prophet -> 1 slot already claimed.
    g.players[1].prophet_pending = true;

    let ai = seat(VictoryTarget::Religion, true);
    assert!(ai.second_city_slot_guard(&g, 0));

    let plan = ai.assess(&g, 0);
    // Neither `second_city` nor `third_city` displaces Prayers.
    ai.claim_religion_seat_second_city(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&prayers()));

    // Even if a Shrine or Settler sits at the head while `claimed >= 1`,
    // `claim_prophet_race_holds_the_queue` puts Prayers back at the head.
    for displaced in [
        settler(),
        Item::Building {
            building: crate::name!("shrine"),
        },
    ] {
        let mut h = g.clone();
        h.cities.get_mut(&capital).unwrap().queue = vec![displaced];
        ai.claim_prophet_race_holds_the_queue(&mut h, 0, &plan);
        assert_eq!(h.cities[&capital].queue.first(), Some(&prayers()));
    }
}

/// Once founded, or for Arabia, or with the Prophet class exhausted, the gene
/// stands down cleanly.
#[cfg(any())]
fn stands_down_for_arabia_or_founded_or_exhausted() {
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let ai = seat(VictoryTarget::Religion, true);

    let (mut arabia, capital) = religion_game(Some(monument.clone()));
    arabia.players[0].civ = "Arabia".to_string();
    let plan = ai.assess(&arabia, 0);
    ai.claim_prophet_race_holds_the_queue(&mut arabia, 0, &plan);
    assert_eq!(arabia.cities[&capital].queue.first(), Some(&monument));

    let (mut exhausted, capital) = religion_game(Some(monument.clone()));
    exhausted.players[0].live_great_person_exhausted =
        Some(BTreeSet::from(["prophet".to_string()]));
    let plan = ai.assess(&exhausted, 0);
    ai.claim_prophet_race_holds_the_queue(&mut exhausted, 0, &plan);
    assert_eq!(exhausted.cities[&capital].queue.first(), Some(&monument));

    let (mut founded, capital) = religion_game(Some(monument.clone()));
    founded.players[0].religion = Some("buddhism".to_string());
    let plan = ai.assess(&founded, 0);
    ai.claim_prophet_race_holds_the_queue(&mut founded, 0, &plan);
    assert_eq!(founded.cities[&capital].queue.first(), Some(&monument));
}
