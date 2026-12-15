use super::*;

fn recruit(unit: &str) -> Item {
    Item::Unit {
        unit: Name::new(unit),
    }
}

fn quote(g: &mut Game, cid: u32, kind: &str, cost: f64, turns: f64) {
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&recruit(kind)),
            crate::game::HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

fn board() -> (Game, u32, crate::Pos) {
    let mut g = Game::new_full(2, 40, 24, 32_198, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let cid = g.found_city_for(0, (8, 10), None);
    g.found_city_for(1, (26, 10), None);
    g.current = 0;
    g.turn = 150;
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].techs.insert(crate::name!("metal_casting"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = 142;
    city.queue = vec![recruit("spy")];
    let nearby = (9, 10);
    g.spawn_test_unit("line_infantry", 1, nearby);
    quote(&mut g, cid, "pike_and_shot", 125.0, 5.0);
    quote(&mut g, cid, "cuirassier", 165.0, 9.0);
    std::sync::Arc::make_mut(&mut g.host_saved_work)
        .entry(cid)
        .or_default()
        .insert("unit:pike_and_shot".into(), 43.0);
    (g, cid, nearby)
}

fn rescue(g: &Game, cid: u32) -> Option<Item> {
    AdvancedAi::native_paid_capital_garrison(g, 0, cid, &recruit("cuirassier"))
}

#[cfg(any())]
fn the_native_paid_defender_survives_a_temporary_spy_queue_in_the_planning_clone() {
    let (g, cid, _) = board();
    assert!(g.can_produce(0, cid, &recruit("pike_and_shot")));
    assert_eq!(rescue(&g, cid), Some(recruit("pike_and_shot")));
    assert_eq!(g.cities[&cid].queue.first(), Some(&recruit("spy")));
}

#[cfg(any())]
fn missing_quotes_illegal_restarts_and_no_real_arrival_advantage_do_not_restore() {
    let (fixture, cid, _) = board();
    for case in ["slow", "no quote", "no bank", "forbidden", "little paid"] {
        let mut g = fixture.clone();
        match case {
            "slow" => quote(&mut g, cid, "cuirassier", 165.0, 6.0),
            "no quote" => {
                std::sync::Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut("unit:pike_and_shot")
                    .unwrap()
                    .turns = None
            }
            "no bank" => std::sync::Arc::make_mut(&mut g.host_saved_work).clear(),
            "forbidden" => {
                std::sync::Arc::make_mut(&mut g.blocked_production)
                    .entry(cid)
                    .or_default()
                    .insert("unit:pike_and_shot".into());
            }
            "little paid" => {
                *std::sync::Arc::make_mut(&mut g.host_saved_work)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut("unit:pike_and_shot")
                    .unwrap() = 4.0;
            }
            _ => unreachable!(),
        }
        assert_eq!(rescue(&g, cid), None, "{case}");
    }
}

#[cfg(any())]
fn walls_and_non_certified_sieges_keep_their_existing_queue_choice() {
    let (fixture, cid, nearby) = board();
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    assert_eq!(
        AdvancedAi::native_paid_capital_garrison(&fixture, 0, cid, &walls),
        None
    );
    for case in ["peace", "fog", "standard", "healthy", "not our capital"] {
        let mut g = fixture.clone();
        match case {
            "peace" => g.at_war.clear(),
            "fog" => {
                std::sync::Arc::make_mut(&mut g.host_observed).remove(&nearby);
            }
            "standard" => g.game_speed = crate::setup::GameSpeed::Standard,
            "healthy" => g.cities.get_mut(&cid).unwrap().hp = CITY_MAX_HP,
            "not our capital" => g.cities.get_mut(&cid).unwrap().original_owner = 1,
            _ => unreachable!(),
        }
        assert_eq!(rescue(&g, cid), None, "{case}");
    }
}

#[cfg(any())]
fn the_second_siege_pass_can_unwind_a_slower_military_replacement() {
    let (mut g, cid, _) = board();
    g.cities.get_mut(&cid).unwrap().queue = vec![recruit("field_cannon")];
    g.players[0].techs.insert(crate::name!("ballistics"));
    quote(&mut g, cid, "field_cannon", 165.0, 9.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_siege_preempts_the_queue();
    assert_eq!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid)),
        Some((cid, recruit("pike_and_shot")))
    );
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&recruit("pike_and_shot"))
    );

    g.cities.get_mut(&cid).unwrap().queue = vec![recruit("field_cannon")];
    quote(&mut g, cid, "field_cannon", 165.0, 3.0);
    assert_eq!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid)),
        Some((cid, recruit("field_cannon")))
    );
}
