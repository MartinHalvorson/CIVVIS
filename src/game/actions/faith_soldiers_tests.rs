//! Who may buy land soldiers with Faith: the owner of a Grand Master's Chapel
//! and nobody else (`Expansion2_RemoveData.xml` takes it from Theocracy), unless
//! the game's own menu says so.

use super::*;

impl Game {
    /// Stand a Government Plaza with the Grand Master's Chapel in `cid`.
    pub(crate) fn raise_test_chapel(&mut self, cid: u32) {
        let center = self.cities[&cid].pos;
        let site = self.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|position| {
                let tile = &self.map.tiles[position];
                *position != center && tile.district.is_none() && tile.wonder.is_none()
            })
            .expect("the city owns a free tile");
        let plaza = crate::name!("government_plaza");
        self.map.tiles.get_mut(&site).unwrap().district = Some(plaza);
        let city = self.cities.get_mut(&cid).unwrap();
        city.districts.insert(plaza, site);
        city.buildings.push(crate::name!("warlords_throne"));
        city.buildings.push(crate::name!("grand_masters_chapel"));
    }
}

fn offers_a_soldier_for_faith(game: &Game) -> bool {
    game.legal_actions(0).iter().any(|action| {
        matches!(action, Action::Buy { unit, currency, .. }
            if currency == "faith" && game.rules.units[*unit].class == "military")
    })
}

#[cfg(any())]
fn only_the_grand_masters_chapel_sells_soldiers_for_faith() {
    let mut game = Game::new_full(2, 24, 16, 912_240, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let city = game.found_city_for(0, (6, 6), None);
    game.current = 0;
    game.players[0].faith = 1_000.0;
    let price = |game: &Game| game.unit_purchase_cost(0, city, "warrior", "faith");
    let buy = Action::Buy {
        city,
        unit: crate::name!("warrior"),
        formation: 0,
        currency: "faith".to_string(),
    };

    for government in ["chiefdom", "monarchy", "theocracy"] {
        game.players[0].government = Some(government.to_string());
        assert_eq!(price(&game), None, "{government} has no price for one");
        assert!(
            !offers_a_soldier_for_faith(&game),
            "{government} offers one"
        );
        assert!(game.apply(0, &buy).is_err(), "{government} sells one");
    }

    game.raise_test_chapel(city);
    let theocracy = price(&game).expect("the Chapel sells them");
    game.players[0].government = Some("monarchy".to_string());
    let monarchy = price(&game).expect("under any government");
    // 40 Production is 80 Faith, and 15% off is 68, cut to a multiple of 5.
    assert_eq!((monarchy, theocracy), (80.0, 65.0));
    assert!(offers_a_soldier_for_faith(&game));
    game.apply(0, &buy).unwrap();
    assert_eq!(game.players[0].faith, 1_000.0 - monarchy);
}

/// On a live board the game's purchase menu is the answer, whatever our rules would say.
#[cfg(any())]
fn a_city_sells_what_the_hosts_menu_offers() {
    let mut game = Game::new_full(2, 24, 16, 912_241, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let city = game.found_city_for(0, (6, 6), None);
    game.current = 0;
    game.players[0].faith = 100.0;
    let buy = Action::Buy {
        city,
        unit: crate::name!("warrior"),
        formation: 0,
        currency: "faith".to_string(),
    };
    assert!(game.clone().apply(0, &buy).is_err());

    let offer = HostPurchaseEntry {
        faith: Some(70.0),
        ..Default::default()
    };
    let menu = BTreeMap::from([("unit:warrior".to_string(), offer)]);
    Arc::make_mut(&mut game.host_purchasable).insert(city, menu);
    assert!(game.legal_actions(0).contains(&buy));
    game.apply(0, &buy).unwrap();
    assert_eq!(game.players[0].faith, 30.0);
    assert_eq!(game.player_unit_ids(0).len(), 1);
}
