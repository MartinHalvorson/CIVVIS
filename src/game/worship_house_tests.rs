use super::*;

const MOSQUE: &str = "mosque";
const WAT: &str = "wat";

/// A city with a Holy Site, Shrine and Temple that follows "Ours", founded by
/// player 0 with the Mosque. Player 1 founded "Theirs" with the Wat.
fn temple_city() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 4_242, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found the city");
    let cid = game.player_city_ids(0)[0];
    let center = game.cities[&cid].pos;
    let site = game
        .wdisk(center, 1)
        .into_iter()
        .find(|pos| *pos != center && game.map.get(*pos).is_some_and(|t| t.district.is_none()))
        .expect("a neighbouring tile");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(crate::name!("holy_site"));
    tile.owner_city = Some(cid);
    let city = game.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("holy_site"), site);
    city.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    game.players[0].religion = Some("Ours".to_string());
    game.players[0]
        .religion_beliefs
        .push(crate::name!("mosque"));
    game.players[1].religion = Some("Theirs".to_string());
    game.players[1].religion_beliefs.push(crate::name!("wat"));
    game.players[0].faith = 10_000.0;
    game.players[0].gold = 10_000.0;
    follow(&mut game, cid, Some("Ours"));
    (game, cid)
}

fn follow(game: &mut Game, cid: u32, religion: Option<&str>) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.pressure.clear();
    if let Some(religion) = religion {
        city.pressure.insert(religion.to_string(), 10_000.0);
    }
    // One query scope's list, which an applied action or a new turn drops.
    // The two menu caches behind it must see the conversion by themselves.
    game.query_memo.producible.borrow_mut().clear();
}

/// The worship buildings the city may produce, checked the same by the whole
/// menu and one item at a time.
fn produced(game: &Game, cid: u32) -> Vec<Name> {
    let menu: Vec<Name> = game
        .producible_items(0, cid)
        .into_iter()
        .filter_map(|item| match item {
            Item::Building { building } if game.is_worship_house(building) => Some(building),
            _ => None,
        })
        .collect();
    let mut one_by_one: Vec<Name> = game
        .rules
        .buildings
        .keys()
        .copied()
        .filter(|building| game.is_worship_house(*building))
        .filter(|building| {
            game.can_produce(
                0,
                cid,
                &Item::Building {
                    building: *building,
                },
            )
        })
        .collect();
    let mut sorted = menu.clone();
    sorted.sort();
    one_by_one.sort();
    assert_eq!(sorted, one_by_one, "the menu and the gate disagree");
    menu
}

/// The worship buildings on sale, by currency.
fn sold(game: &Game, cid: u32, wanted: &str) -> Vec<Name> {
    game.legal_actions(0)
        .into_iter()
        .filter_map(|action| match action {
            Action::BuyBuilding {
                city,
                building,
                currency,
            } if city == cid && currency == wanted && game.is_worship_house(building) => {
                Some(building)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_city_is_offered_the_worship_house_of_its_own_religion_alone() {
    let (mut game, cid) = temple_city();
    assert_eq!(produced(&game, cid), [Name::new(MOSQUE)]);
    assert_eq!(sold(&game, cid, "faith"), [Name::new(MOSQUE)]);
    // The religion decides, not the city's owner.
    follow(&mut game, cid, Some("Theirs"));
    assert_eq!(produced(&game, cid), [Name::new(WAT)]);
    assert_eq!(sold(&game, cid, "faith"), [Name::new(WAT)]);
    // No religion, or one without a Worship belief, unlocks nothing.
    game.players[1].religion_beliefs.clear();
    follow(&mut game, cid, Some("Theirs"));
    assert!(produced(&game, cid).is_empty());
    follow(&mut game, cid, None);
    assert!(produced(&game, cid).is_empty());
    assert!(sold(&game, cid, "faith").is_empty());
}

#[test]
fn a_converted_city_keeps_the_one_it_has() {
    let (mut game, cid) = temple_city();
    game.apply(
        0,
        &Action::BuyBuilding {
            city: cid,
            building: Name::new(MOSQUE),
            currency: "faith".to_string(),
        },
    )
    .expect("buy the Mosque");
    follow(&mut game, cid, Some("Theirs"));
    assert!(produced(&game, cid).is_empty());
    assert!(sold(&game, cid, "faith").is_empty());
    assert!(game
        .apply(
            0,
            &Action::BuyBuilding {
                city: cid,
                building: Name::new(WAT),
                currency: "faith".to_string(),
            },
        )
        .is_err());
}

/// Civ sold a worship building 1,574 times in 989 logged games, each time to a city whose
/// build menu held it.
#[test]
fn faith_buys_no_worship_house_the_city_could_not_build() {
    let on_sale = |game: &Game, cid| {
        let listed = sold(game, cid, "faith");
        for house in [MOSQUE, WAT] {
            let price = game.building_purchase_cost(0, cid, house, "faith");
            let is_listed = listed.contains(&Name::new(house));
            assert_eq!(price.is_some(), is_listed, "{house}");
        }
        listed
    };
    let (mut game, cid) = temple_city();
    assert_eq!(on_sale(&game, cid), [Name::new(MOSQUE)]);

    let mut pillaged = game.clone();
    let holy_site = crate::name!("holy_site");
    let site = *pillaged.cities[&cid].districts.get(&holy_site).unwrap();
    pillaged.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(produced(&pillaged, cid).is_empty());
    assert!(on_sale(&pillaged, cid).is_empty());

    // A live board's build menu names the one Civ lets the city have.
    let wat = Item::Building {
        building: Name::new(WAT),
    };
    let menu = BTreeMap::from([(Game::production_block_key(&wat), HostMenuEntry::default())]);
    game.replace_host_menus(
        BTreeMap::from([(cid, menu)]),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    assert_eq!(on_sale(&game, cid), [Name::new(WAT)]);

    let block = BTreeSet::from([Game::production_block_key(&wat)]);
    game.replace_blocked_purchases(BTreeMap::from([(cid, block)]));
    assert!(on_sale(&game, cid).is_empty());
}

#[test]
fn a_worship_house_is_never_sold_for_gold() {
    let (game, cid) = temple_city();
    assert!(sold(&game, cid, "gold").is_empty());
    assert_eq!(
        game.building_purchase_cost(0, cid, MOSQUE, "gold"),
        None,
        "the game prices it in Faith alone"
    );
}

#[test]
fn buying_one_ends_work_on_another_religions() {
    let (mut game, cid) = temple_city();
    let mosque = Item::Building {
        building: Name::new(MOSQUE),
    };
    game.apply(
        0,
        &Action::Produce {
            city: cid,
            item: mosque.clone(),
        },
    )
    .expect("start the Mosque");
    follow(&mut game, cid, Some("Theirs"));
    game.apply(
        0,
        &Action::BuyBuilding {
            city: cid,
            building: Name::new(WAT),
            currency: "faith".to_string(),
        },
    )
    .expect("buy the Wat");
    assert!(!game.cities[&cid].queue.contains(&mosque));
}

#[test]
fn a_finished_one_leaves_the_queue_once() {
    let (mut game, cid) = temple_city();
    let item = Item::Building {
        building: Name::new(MOSQUE),
    };
    game.apply(0, &Action::Produce { city: cid, item })
        .expect("start the Mosque");
    game.cities.get_mut(&cid).unwrap().production = 1_000.0;
    game.apply(0, &Action::EndTurn).expect("end the turn");
    game.apply(1, &Action::EndTurn)
        .expect("end the rival's turn");
    let city = &game.cities[&cid];
    assert!(city.buildings.contains(&Name::new(MOSQUE)));
    assert!(city.queue.is_empty());
}

#[test]
fn a_live_menu_answers_for_itself() {
    let (mut game, cid) = temple_city();
    follow(&mut game, cid, None);
    let menu = [("building:wat".to_string(), HostMenuEntry::default())];
    game.host_buildable =
        std::sync::Arc::new([(cid, menu.into_iter().collect())].into_iter().collect());
    assert_eq!(produced(&game, cid), [Name::new(WAT)]);
}
