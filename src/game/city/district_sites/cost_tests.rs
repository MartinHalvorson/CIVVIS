use super::*;

fn capital() -> (Game, u32, Pos) {
    let mut g = Game::new_full(1, 20, 14, 5157, 100, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    let cid = g.found_city_for(0, g.units[&settler].pos, None);
    g.game_speed = GameSpeed::Online;
    g.players[0].civ = "Rome".to_string();
    g.players[0].techs.clear();
    g.players[0].civics.clear();
    g.players[0].techs.extend([
        crate::name!("mining"),
        crate::name!("writing"),
        crate::name!("pottery"),
        crate::name!("animal_husbandry"),
        crate::name!("sailing"),
    ]);
    let pos = g.district_sites(cid, crate::name!("campus"))[0];
    (g, cid, pos)
}

#[cfg(any())]
fn a_whole_online_quote_finishes_on_the_first_affordable_turn() {
    let (mut g, cid, pos) = capital();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    // Five of 77 techs. The stock quote was 41 in
    // civvis-t11-20261212T012206Z on turn 24.
    assert_eq!(g.item_cost_for_city(0, cid, &campus), 41.0);
    g.do_produce(0, cid, &campus).unwrap();
    let production = g.city_yields(cid).production * g.item_prod_mult(0, cid, Some(&campus));
    assert!(production > 0.25 && production < 41.0);
    for (total, finished) in [(40.75, false), (41.25, true)] {
        let mut after = g.clone();
        after.cities.get_mut(&cid).unwrap().production = total - production;
        after.process_city(0, cid);
        assert_eq!(after.map.tiles[&pos].district.is_some(), finished);
        assert_eq!(
            after.map.tiles[&pos].district_foundation.is_some(),
            !finished
        );
    }
}

#[cfg(any())]
fn both_specialty_rates_cut_the_base_before_scaling() {
    let (mut g, cid, pos) = capital();
    g.players[0].techs.extend([
        crate::name!("irrigation"),
        crate::name!("archery"),
        crate::name!("wheel"),
    ]);
    g.players[0].civics.insert(crate::name!("state_workforce"));
    for _ in 0..2 {
        crate::game::install_test_district(&mut g, cid, "campus");
    }
    let plaza = Item::District {
        district: crate::name!("government_plaza"),
        pos,
    };
    // Two available families and two completed Campuses, 10% progress.
    // 30 -> 22 -> 41 -> 20. The host offered 20 in
    // civvis-t11-20261211T194525Z on turn 34.
    assert_eq!(g.game_progress_ratio(0), 0.10);
    assert_eq!(g.item_cost_for_city(0, cid, &plaza), 20.0);

    g.players[0].civics.clear();
    g.players[0].techs.insert(crate::name!("astrology"));
    let holy = Item::District {
        district: crate::name!("holy_site"),
        pos,
    };
    // Nine of 77 techs, 11% progress. 54 -> 32 -> 63 -> 31.
    assert_eq!(g.game_progress_ratio(0), 0.11);
    assert_eq!(g.item_cost_for_city(0, cid, &holy), 31.0);
    // Gold and Faith pay for the same 63 (before the speed) as Production.
    assert_eq!(g.district_cost_for_placement(0, "holy_site"), 63.0);
}

#[cfg(any())]
fn placement_locks_the_city_quote_and_resuming_keeps_it() {
    let (mut g, cid, pos) = capital();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    let key = Game::production_block_key(&campus);
    let menu = |g: &mut Game, cost| {
        let entry = HostMenuEntry { cost, turns: None };
        g.replace_host_menus(
            [(cid, [(key.clone(), entry)].into())].into(),
            BTreeMap::new(),
            BTreeMap::new(),
        );
    };
    for missing in [None, Some(0.0), Some(-1.0), Some(f64::INFINITY)] {
        menu(&mut g, missing);
        assert_eq!(g.item_cost_for_city(0, cid, &campus), 41.0);
    }
    menu(&mut g, Some(24.0));
    assert_eq!(g.item_cost_for_city(0, cid, &campus), 24.0);
    g.do_produce(0, cid, &campus).unwrap();
    assert_eq!(
        g.map.tiles[&pos].district_foundation.as_ref().unwrap().cost,
        24.0
    );
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    menu(&mut g, Some(270.0));
    assert_eq!(g.item_cost_for_city(0, cid, &campus), 24.0);
    assert!(g.place_district_foundation(0, cid, "campus", pos));
    assert_eq!(g.item_cost_for_city(0, cid, &campus), 24.0);
}

#[cfg(any())]
fn leading_tree_quotes_match_integer_progress_for_every_research_count() {
    let (mut g, cid, pos) = capital();
    let aqueduct = Item::District {
        district: crate::name!("aqueduct"),
        pos,
    };
    let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
    g.players[0].techs.clear();
    for t in 0..=techs.len() {
        g.players[0].civics.clear();
        for c in 0..=civics.len() {
            let percent = (100 * t / techs.len()).max(100 * c / civics.len());
            let expected = 36 * (100 + 9 * percent) / 200;
            assert_eq!(
                g.item_cost_for_city(0, cid, &aqueduct),
                expected as f64,
                "{t} techs, {c} civics"
            );
            if let Some(&next) = civics.get(c) {
                g.players[0].civics.insert(next);
            }
        }
        if let Some(&next) = techs.get(t) {
            g.players[0].techs.insert(next);
        }
    }
}
