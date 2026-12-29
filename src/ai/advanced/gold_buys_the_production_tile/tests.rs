use super::*;

/// One major, our capital founded at turn 20 at population 3 with every unit
/// removed, a bank of `gold`, and every land tile within three of the capital
/// made bare Grassland (2 Food, 0 Production). Returns the game and the
/// capital.
fn grassland_capital(gold: f64) -> Option<(Game, u32)> {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    game.turn = 20;
    game.cities.get_mut(&capital).unwrap().pop = 3;
    game.players[0].gold = gold;
    game.players[0].gold_per_turn = 0.0;
    let center = game.cities[&capital].pos;
    for pos in game.wdisk(center, 3) {
        if pos == center {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    Some((game, capital))
}

/// The first border tile the capital may buy, made a forested Plains Hill
/// (1 Food, 3 Production).
fn forested_hill(game: &mut Game, capital: u32) -> Option<Pos> {
    let center = game.cities[&capital].pos;
    let pos = game
        .wdisk(center, 3)
        .into_iter()
        .filter(|pos| game.plot_purchase_cost(0, capital, *pos).is_some())
        .min()?;
    let tile = game.map.tiles.get_mut(&pos)?;
    tile.terrain = crate::name!("plains");
    tile.hills = true;
    tile.feature = Some(crate::name!("forest"));
    Some(pos)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_production_tile();
    ai
}

/// Gao, turn 64 of civvis-t11-20261206T001209Z. Its two citizens worked
/// 2 Food / 1 Production and 2 / 2. The 1 / 2 purchase stayed idle.
fn observed_hill_choice() -> (Game, u32, Pos, Pos) {
    let (mut game, city) = grassland_capital(500.0).unwrap();
    let hill = forested_hill(&mut game, city).unwrap();
    game.map.tiles.get_mut(&hill).unwrap().feature = None;
    let center = game.cities[&city].pos;
    let worked: Vec<_> = game
        .nbrs(center)
        .into_iter()
        .filter(|p| game.map.tiles[p].owner_city == Some(city))
        .take(2)
        .collect();
    let [first, second] = worked[..] else {
        panic!("fixture needs two owned tiles");
    };
    game.cities.get_mut(&city).unwrap().pop = 2;
    game.map.tiles.get_mut(&first).unwrap().hills = true;
    let other = game.map.tiles.get_mut(&second).unwrap();
    other.hills = true;
    other.feature = Some(crate::name!("forest"));
    Arc::make_mut(&mut game.observed_city_worked_tiles).insert(city, worked);
    (game, city, hill, first)
}

/// An offer and two unused plots each pay 2 Food and 2 Production.
/// The city also works a 2/2 and a poorer job that qualifies the offer.
fn two_spare_hills() -> (Game, u32, Pos, [Pos; 2]) {
    let (mut game, city, offer, _) = observed_hill_choice();
    let centre = game.cities[&city].pos;
    let worked = &game.observed_city_worked_tiles[&city];
    let mut free = game
        .nbrs(centre)
        .into_iter()
        .filter(|p| game.map.tiles[p].owner_city == Some(city) && !worked.contains(p));
    let spare = [free.next().unwrap(), free.next().unwrap()];
    for pos in [offer, spare[0], spare[1]] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = Some(crate::name!("forest"));
        Arc::make_mut(&mut game.host_observed).insert(pos);
    }
    (game, city, offer, spare)
}

#[cfg(any())]
fn the_next_two_citizens_already_have_the_offered_job() {
    let (mut game, city, offer, spare) = two_spare_hills();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(!ai.production_tile_purchase(&mut game, 0, &plan));
    assert_eq!(game.players[0].gold, 500.0);
    // One matching spare leaves room to buy another. The occupied 2/2
    // cannot be counted again.
    game.map.tiles.get_mut(&spare[0]).unwrap().feature = None;
    assert!(ai.production_tile_purchase(&mut game, 0, &plan));
    assert_eq!(game.map.tiles[&offer].owner_city, Some(city));
}

#[cfg(any())]
fn more_production_with_less_food_cannot_replace_the_offered_job() {
    let (mut game, _, offer, spare) = two_spare_hills();
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        spare[1],
        Yields {
            food: -1.0,
            production: 1.0,
            ..Yields::default()
        },
    );
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, offer);
}

#[cfg(any())]
fn two_shared_plots_leave_the_purchase_open() {
    let (mut game, city, offer, spare) = two_spare_hills();
    let mut neighbor = game.cities[&city].clone();
    neighbor.id = 999;
    let centre = neighbor.pos;
    neighbor.pos = game
        .wdisk(centre, 4)
        .into_iter()
        .find(|&p| game.wdist(p, centre) == 4 && spare.iter().all(|&s| game.wdist(p, s) <= 3))
        .unwrap();
    neighbor.owned_tiles.clear();
    game.cities.insert(neighbor.id, neighbor);
    assert!(!plain_tile_lacks_upgrade(&game, 0, city, offer));
    game.cities.remove(&999);
    assert!(plain_tile_lacks_upgrade(&game, 0, city, offer));
}

#[cfg(any())]
fn the_city_can_still_buy_the_mix_of_food_and_production_it_lacks() {
    let (mut game, city, offer, spare) = two_spare_hills();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let extra = game
        .wdisk(game.cities[&city].pos, 3)
        .into_iter()
        .find(|&p| p != offer && game.plot_purchase_cost(0, city, p).is_some())
        .unwrap();
    Arc::make_mut(&mut game.host_observed).insert(extra);
    let alternative = game.map.tiles.get_mut(&extra).unwrap();
    alternative.terrain = crate::name!("plains");
    alternative.hills = true;
    alternative.feature = Some(crate::name!("forest"));
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, extra);
    for pos in spare {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("plains");
    }
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, offer);
}

#[cfg(any())]
fn only_visible_available_land_in_the_same_city_counts() {
    let (game, city, offer, [spare, _]) = two_spare_hills();
    assert!(plain_tile_lacks_upgrade(&game, 0, city, offer));
    let mut unknown = game.clone();
    Arc::make_mut(&mut unknown.host_observed).remove(&spare);
    assert!(!plain_tile_lacks_upgrade(&unknown, 0, city, offer));
    let mut other = game.clone();
    other.map.tiles.get_mut(&spare).unwrap().owner_city = None;
    assert!(!plain_tile_lacks_upgrade(&other, 0, city, offer));
    let mut built = game.clone();
    built.map.tiles.get_mut(&spare).unwrap().district = Some(crate::name!("campus"));
    assert!(!plain_tile_lacks_upgrade(&built, 0, city, offer));
    let mut ordinary = game;
    Arc::make_mut(&mut ordinary.observed_city_worked_tiles).clear();
    assert!(!plain_tile_lacks_upgrade(&ordinary, 0, city, offer));
}

#[cfg(any())]
fn an_idle_mine_counts_until_pillaged() {
    let (mut game, city, offer, [spare, _]) = two_spare_hills();
    let tile = game.map.tiles.get_mut(&spare).unwrap();
    tile.feature = None;
    tile.improvement = Some(crate::name!("mine"));
    assert!(plain_tile_lacks_upgrade(&game, 0, city, offer));
    game.map.tiles.get_mut(&spare).unwrap().pillaged = true;
    assert!(!plain_tile_lacks_upgrade(&game, 0, city, offer));
}

#[cfg(any())]
fn a_resource_or_an_extra_yield_is_more_than_a_duplicate() {
    let (mut game, city, offer, _) = two_spare_hills();
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        offer,
        Yields {
            gold: 1.0,
            ..Yields::default()
        },
    );
    assert!(!plain_tile_lacks_upgrade(&game, 0, city, offer));
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).clear();
    game.map.tiles.get_mut(&offer).unwrap().resource = Some(crate::name!("deer"));
    assert!(!plain_tile_lacks_upgrade(&game, 0, city, offer));
}

#[cfg(any())]
fn the_city_keeps_its_gold_when_the_only_production_gain_costs_as_much_food() {
    let (mut game, city, hill, _) = observed_hill_choice();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(game.plot_purchase_cost(0, city, hill).is_some());
    assert!(!ai.production_tile_purchase(&mut game, 0, &plan));
    assert_eq!(game.players[0].gold, 500.0);
    assert_eq!(game.map.tiles[&hill].owner_city, None);
}

#[cfg(any())]
fn a_real_gain_can_still_replace_the_same_citizens_job() {
    let (mut game, city, hill, first) = observed_hill_choice();
    game.map.tiles.get_mut(&first).unwrap().hills = false;
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(ai.production_tile_purchase(&mut game, 0, &plan));
    assert_eq!(game.map.tiles[&hill].owner_city, Some(city));
}

#[cfg(any())]
fn a_plain_hill_has_to_pay_for_the_gold_or_other_yields_the_citizen_leaves() {
    let (mut game, _, hill, first) = observed_hill_choice();
    game.map.tiles.get_mut(&first).unwrap().hills = false;
    let ai = armed();
    let plan = ai.assess(&game, 0);
    for bonus in [
        Yields {
            gold: 3.0,
            ..Yields::default()
        },
        Yields {
            science: 2.0,
            ..Yields::default()
        },
        Yields {
            culture: 1.0,
            faith: 1.0,
            ..Yields::default()
        },
    ] {
        Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(first, bonus);
        assert!(!ai.production_tile_purchase(&mut game, 0, &plan));
        assert_eq!(game.players[0].gold, 500.0);
    }
    // Two Gold still leave a gain of half a Food on the same job.
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        first,
        Yields {
            gold: 2.0,
            ..Yields::default()
        },
    );
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
    assert_eq!(game.map.tiles[&hill].owner_city, None);
}

#[cfg(any())]
fn an_expensive_job_does_not_hide_an_upgrade_for_a_different_citizen() {
    let (mut game, city, hill, first) = observed_hill_choice();
    game.map.tiles.get_mut(&first).unwrap().hills = false;
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        first,
        Yields {
            gold: 3.0,
            ..Yields::default()
        },
    );
    let second = game.observed_city_worked_tiles[&city][1];
    let tile = game.map.tiles.get_mut(&second).unwrap();
    tile.hills = false;
    tile.feature = None;
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn the_comparison_uses_the_food_the_host_pays_on_the_new_tile() {
    let (mut game, _, hill, _) = observed_hill_choice();
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        hill,
        Yields {
            food: 1.0,
            ..Yields::default()
        },
    );
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn a_food_bonus_on_the_worked_tile_can_erase_the_gain() {
    let (mut game, _, _, first) = observed_hill_choice();
    game.map.tiles.get_mut(&first).unwrap().hills = false;
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        first,
        Yields {
            food: 1.0,
            ..Yields::default()
        },
    );
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan), None);
}

#[cfg(any())]
fn a_housing_bound_city_can_still_trade_food_for_production() {
    let (mut game, city, hill, _) = observed_hill_choice();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let room = game.city_housing_headroom(&game.cities[&city]);
    Arc::make_mut(&mut game.observed_city_housing_adjustments).insert(city, 1.0 - room);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan), None);
    Arc::make_mut(&mut game.observed_city_housing_adjustments).insert(city, -room);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn a_third_production_is_worth_the_food_trade() {
    let (mut game, _, hill, first) = observed_hill_choice();
    game.map.tiles.get_mut(&hill).unwrap().feature = Some(crate::name!("forest"));
    game.map.tiles.get_mut(&first).unwrap().feature = Some(crate::name!("forest"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn an_extra_yield_on_the_host_is_worth_keeping() {
    let (mut game, _, hill, _) = observed_hill_choice();
    Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        hill,
        Yields {
            gold: 2.0,
            ..Yields::default()
        },
    );
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn the_simulated_governor_can_still_trade_food_for_production() {
    let (mut game, _, hill, _) = observed_hill_choice();
    Arc::make_mut(&mut game.observed_city_worked_tiles).clear();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

#[cfg(any())]
fn a_visible_resource_still_has_value_beyond_a_citizen_swap() {
    let (mut game, _, hill, _) = observed_hill_choice();
    let tile = game.map.tiles.get_mut(&hill).unwrap();
    tile.terrain = crate::name!("tundra");
    tile.hills = false;
    tile.feature = Some(crate::name!("forest"));
    tile.resource = Some(crate::name!("deer"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan).unwrap().2, hill);
}

/// A citizen on bare Grassland beside a buyable forested Hill: the gene buys
/// the Hill, and with the gene off the bank is untouched.
#[cfg(any())]
fn a_city_on_grassland_buys_the_forested_hill() {
    let Some((mut game, capital)) = grassland_capital(500.0) else {
        panic!("fixture: a young empire");
    };
    let Some(hill) = forested_hill(&mut game, capital) else {
        panic!("fixture: a buyable border tile");
    };
    assert!(
        game.modeled_tile_yields(hill).production >= PRODUCTION_TILE_MIN_PRODUCTION,
        "fixture: the hill pays Production"
    );

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    assert!(!stock.production_tile_purchase(&mut off, 0, &plan));
    assert_eq!(off.players[0].gold, game.players[0].gold);
    assert_eq!(off.map.tiles[&hill].owner_city, None);

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert_eq!(
        ai.production_tile_choice(&on, 0, &plan)
            .map(|(_, _, pos)| pos),
        Some(hill)
    );
    assert!(ai.production_tile_purchase(&mut on, 0, &plan));
    assert_eq!(on.map.tiles[&hill].owner_city, Some(capital));
    assert!(on.players[0].gold < game.players[0].gold, "on: Gold spent");
}

/// A border tile no richer in Production than what the city already works is
/// not bought.
#[cfg(any())]
fn a_tile_no_better_than_the_worked_ones_is_left() {
    let Some((mut game, capital)) = grassland_capital(500.0) else {
        panic!("fixture: a young empire");
    };
    // Every tile in range is a forested Plains Hill: nothing to upgrade to.
    let center = game.cities[&capital].pos;
    for pos in game.wdisk(center, 3) {
        if pos == center {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("plains");
            tile.hills = true;
            tile.feature = Some(crate::name!("forest"));
        }
    }
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert_eq!(ai.production_tile_choice(&game, 0, &plan), None);
}

/// An empty bank buys nothing, and the window shuts at the standard turn
/// limit.
#[cfg(any())]
fn the_purchase_needs_the_gold_and_the_opening() {
    let ai = armed();
    let Some((mut poor, capital)) = grassland_capital(0.0) else {
        panic!("fixture: a young empire");
    };
    forested_hill(&mut poor, capital);
    let plan = ai.assess(&poor, 0);
    assert_eq!(ai.production_tile_choice(&poor, 0, &plan), None);

    let Some((mut late, capital)) = grassland_capital(500.0) else {
        panic!("fixture: a young empire");
    };
    forested_hill(&mut late, capital);
    late.turn = late.standard_duration(PRODUCTION_TILE_END_STANDARD);
    let plan = ai.assess(&late, 0);
    assert_eq!(ai.production_tile_choice(&late, 0, &plan), None);
}

/// `gold-buys-the-opening-builder` armed beside the tile (owner's hot seat
/// game `p5-pericles-20261204T0221Z` p2, turns 10-16): a bank that pays the
/// tile and not the Builder as well is left for the Builder, Gold over the
/// Builder's price buys the tile, and a Builder afield ends the saving.
#[cfg(any())]
fn the_opening_builder_keeps_its_price_ahead_of_the_tile() {
    let Some((mut game, capital)) = grassland_capital(500.0) else {
        panic!("fixture: a young empire");
    };
    let Some(hill) = forested_hill(&mut game, capital) else {
        panic!("fixture: a buyable border tile");
    };
    let tile_only = armed();
    let mut both = armed();
    both.enable_gold_buys_the_opening_builder();
    let plan = both.assess(&game, 0);
    let Some((cost, _, _)) = tile_only.production_tile_choice(&game, 0, &plan) else {
        panic!("fixture: the tile gene buys the hill from a full bank");
    };
    let Some(price) = game.unit_purchase_cost(0, capital, "builder", "gold") else {
        panic!("fixture: the capital can buy a Builder");
    };
    assert!(
        both.opening_builder_purchase_open(&game, 0, &plan),
        "fixture: no Builder afield and work for one"
    );
    assert_eq!(both.opening_builder_reserve(&game, 0, &plan), price);
    assert_eq!(
        tile_only.opening_builder_reserve(&game, 0, &plan),
        0.0,
        "that gene off: nothing is kept"
    );
    let floor = both.purchase_upkeep_floor(&game, 0, 0.0);
    let chosen = |ai: &AdvancedAi, game: &Game| {
        let plan = ai.assess(game, 0);
        ai.production_tile_choice(game, 0, &plan)
            .map(|(_, _, pos)| pos)
    };

    game.players[0].gold = floor + cost + price - 1.0;
    assert_eq!(chosen(&tile_only, &game), Some(hill), "alone, it buys");
    assert_eq!(chosen(&both, &game), None, "the Builder's price stays");

    game.players[0].gold = floor + cost + price;
    assert_eq!(chosen(&both, &game), Some(hill), "Gold over the price buys");

    // A live host's purchase menu lists only what the bank pays for now, so
    // the unaffordable Builder is not on it: the reserve prices it by the
    // rule and the tile still waits.
    let mut hosted = game.clone();
    Arc::make_mut(&mut hosted.host_purchasable).insert(capital, BTreeMap::new());
    assert_eq!(
        hosted.unit_purchase_cost(0, capital, "builder", "gold"),
        None,
        "fixture: the host's menu does not list the Builder"
    );
    let plan = both.assess(&hosted, 0);
    let kept = both.opening_builder_reserve(&hosted, 0, &plan);
    assert!(kept > 0.0, "the unlisted Builder still has a price");
    hosted.players[0].gold = floor + cost + kept - 1.0;
    assert_eq!(chosen(&tile_only, &hosted), Some(hill));
    assert_eq!(chosen(&both, &hosted), None);

    game.players[0].gold = floor + cost;
    let center = game.cities[&capital].pos;
    game.spawn_test_unit("builder", 0, center);
    let plan = both.assess(&game, 0);
    assert_eq!(both.opening_builder_reserve(&game, 0, &plan), 0.0);
    assert_eq!(
        chosen(&both, &game),
        Some(hill),
        "a Builder afield: as before"
    );
}

/// The search ends at once when the bank is below `Game::least_plot_price`,
/// so no plot may ever cost less, and a bank of just one plot's price buys it.
#[cfg(any())]
fn no_plot_costs_less_than_the_least_price() {
    let (mut game, capital) = grassland_capital(0.0).unwrap();
    let hill = forested_hill(&mut game, capital).unwrap();
    let ai = armed();
    for (turn, techs) in [(20, 0), (60, 12), (90, 40)] {
        game.turn = turn;
        let known: Vec<_> = game.rules.techs.keys().copied().take(techs).collect();
        game.players[0].techs.extend(known);
        let least = game.least_plot_price(0);
        let center = game.cities[&capital].pos;
        let prices: Vec<f64> = game
            .wdisk(center, 3)
            .into_iter()
            .filter_map(|pos| game.plot_purchase_cost(0, capital, pos))
            .collect();
        assert!(prices.iter().all(|price| *price >= least));
        let price = game.plot_purchase_cost(0, capital, hill).unwrap();
        let plan = ai.assess(&game, 0);
        game.players[0].gold = price;
        let choice = ai.production_tile_choice(&game, 0, &plan);
        assert_eq!(choice, Some((price, capital, hill)), "turn {turn}");
        game.players[0].gold = least - 1.0;
        assert_eq!(ai.production_tile_choice(&game, 0, &plan), None);
    }
    // A host's own quotes may be lower than the model's.
    Arc::make_mut(&mut game.host_plot_purchases).insert(capital, Vec::new());
    assert_eq!(game.least_plot_price(0), 0.0);
}
