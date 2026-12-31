//! What a city would sell if its owner had the price: Civilization VI lists such a thing in
//! its purchase menu, greyed, with what it costs. The legal actions cannot name it.

use super::*;

impl Game {
    /// Every unit, building and district that `cid` sells `pid` for more Gold or Faith than
    /// they have, with its price. The money is all that is wanting: a thing the city lacks a
    /// building, a resource or the room for is not here. Plots are not either.
    pub(crate) fn purchases_out_of_reach(&self, pid: usize, cid: u32) -> Vec<(Action, f64)> {
        if !self.purchase_action_city_ids(pid).contains(&cid) {
            return Vec::new();
        }
        let mut buyer = Buyer::of(self, pid);
        buyer.only_looks = true;
        let Some(shop) = Shop::of(&buyer, cid) else {
            return Vec::new();
        };
        let mut sold = Vec::new();
        shop.add_buildings(Currency::Gold, &mut sold);
        shop.add_districts(&mut sold);
        shop.add_units(&Currency::ALL, false, &mut sold);
        shop.add_empire_purchases(false, &mut sold);
        // Missionaries and their like stand among the units and again among the preachers.
        let mut seen = Vec::new();
        for purchase in sold {
            let Some(price) = self.purchase_quote(pid, &purchase) else {
                continue;
            };
            if !buyer.has_the_price(&purchase, price) && !seen.contains(&(purchase.clone(), price))
            {
                seen.push((purchase, price));
            }
        }
        seen
    }
}

impl Buyer<'_> {
    fn has_the_price(&self, purchase: &Action, price: f64) -> bool {
        let (Action::Buy { currency, .. }
        | Action::BuyBuilding { currency, .. }
        | Action::BuyDistrict { currency, .. }) = purchase
        else {
            return true;
        };
        Currency::named(currency)
            .is_some_and(|currency| currency.held_by(self.player) + f64::EPSILON >= price)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bought(purchase: &Action) -> bool {
        matches!(
            purchase,
            Action::Buy { .. } | Action::BuyBuilding { .. } | Action::BuyDistrict { .. }
        )
    }

    /// The menu of a poor owner and what is out of their reach are together the menu of a
    /// rich one, at the same prices.
    #[test]
    fn what_is_out_of_reach_is_what_money_alone_would_buy() {
        let mut game = Game::new_full(2, 24, 16, 912_241, 200, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        let cid = game.found_city_for(0, (6, 6), None);
        game.current = 0;
        for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
            game.players[0].techs.insert(tech);
        }
        for civic in game.rules.civics.keys().copied().collect::<Vec<_>>() {
            game.players[0].civics.insert(civic);
        }
        let site = game.nbrs((6, 6))[0];
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 6;
        city.districts.insert(crate::name!("holy_site"), site);
        city.buildings.push(crate::name!("shrine"));
        city.pressure.insert("Buddhism".into(), 900.0);
        let menu = |game: &Game| -> Vec<Action> {
            // The engine's own list names a Missionary twice.
            let mut menu = Vec::new();
            for purchase in game.legal_purchase_actions(0) {
                if bought(&purchase) && !menu.contains(&purchase) {
                    menu.push(purchase);
                }
            }
            menu
        };

        (game.players[0].gold, game.players[0].faith) = (1.0e9, 1.0e9);
        let everything = menu(&game);
        assert!(game.purchases_out_of_reach(0, cid).is_empty());

        (game.players[0].gold, game.players[0].faith) = (300.0, 0.0);
        let within = menu(&game);
        let beyond = game.purchases_out_of_reach(0, cid);
        assert!(!within.is_empty() && !beyond.is_empty());
        let missionary = beyond.iter().find(|(purchase, _)| {
            matches!(purchase, Action::Buy { unit, currency, .. }
                if *unit == crate::name!("missionary") && currency == "faith")
        });
        assert!(missionary.is_some_and(|(_, price)| *price > 0.0));
        for (purchase, price) in &beyond {
            assert!(!within.contains(purchase), "{purchase:?} can be bought");
            assert_eq!(game.purchase_quote(0, purchase), Some(*price));
            assert!(game.clone().apply(0, purchase).is_err());
        }
        assert_eq!(within.len() + beyond.len(), everything.len());
        for purchase in &everything {
            assert!(within.contains(purchase) || beyond.iter().any(|(held, _)| held == purchase));
        }
        // Another's city sells nothing.
        assert!(game.purchases_out_of_reach(1, cid).is_empty());
    }
}
