//! What a city can build and buy, listed from the purchase menu's prices, is the list that
//! asked for every unit's price one size and one currency at a time.
use super::*;
use crate::ai::{run_game_observed, AdvancedAi, Ai, BasicAi};

impl Game {
    /// `push_city_purchase_actions` as it was until 2026-12-23, kept to compare with.
    fn menu_priced_one_at_a_time(
        &self,
        pid: usize,
        p: &Player,
        purchase_city_ids: Vec<u32>,
        purchasable_units: Vec<Name>,
        acts: &mut Vec<Action>,
    ) {
        if purchase_city_ids.is_empty() {
            return;
        }
        let prefilter = self.purchase_prefilter(pid);
        for cid in purchase_city_ids {
            self.push_legal_plot_purchases_with(pid, cid, &prefilter, acts);
            let producible = self.producible_items(pid, cid);
            for item in &producible {
                acts.push(Action::Produce {
                    city: cid,
                    item: item.clone(),
                });
                if let Item::Building { building } = item {
                    if self
                        .building_gold_purchase_cost(pid, cid, building)
                        .is_some_and(|cost| p.gold + f64::EPSILON >= cost)
                        && !self.purchase_is_blocked(cid, item)
                    {
                        acts.push(Action::BuyBuilding {
                            city: cid,
                            building: *building,
                            currency: "gold".to_string(),
                        });
                    }
                }
            }
            let faith_districts =
                self.governor_effect(pid, cid, crate::name!("faith_purchase_districts")) > 0.0;
            let gold_districts =
                self.governor_effect(pid, cid, crate::name!("gold_purchase_districts")) > 0.0;
            if faith_districts || gold_districts {
                for item in &producible {
                    if let Item::District { district, pos } = item {
                        if self.map.tiles[pos].district_foundation.is_some() {
                            continue;
                        }
                        if self.purchase_is_blocked(cid, item) {
                            continue;
                        }
                        // The host's purchase menu prices a district too, when present.
                        let priced = |currency: &str| match self
                            .host_purchase_price(cid, item, currency)
                        {
                            Some(host) => host,
                            None => Some(self.district_purchase_cost(pid, cid, district, currency)),
                        };
                        if faith_districts
                            && priced("faith").is_some_and(|cost| p.faith + f64::EPSILON >= cost)
                        {
                            acts.push(Action::BuyDistrict {
                                city: cid,
                                district: *district,
                                pos: *pos,
                                currency: "faith".to_string(),
                            });
                        }
                        if gold_districts
                            && priced("gold").is_some_and(|cost| p.gold + f64::EPSILON >= cost)
                        {
                            acts.push(Action::BuyDistrict {
                                city: cid,
                                district: *district,
                                pos: *pos,
                                currency: "gold".to_string(),
                            });
                        }
                    }
                }
            }
            for unit in &purchasable_units {
                for formation in 0..=2 {
                    let item = if formation == 0 {
                        Item::Unit { unit: *unit }
                    } else {
                        Item::Formation {
                            unit: *unit,
                            formation,
                        }
                    };
                    if self.purchase_is_blocked(cid, &item) {
                        continue;
                    }
                    for (currency, bank) in [("gold", p.gold), ("faith", p.faith)] {
                        if self
                            .unit_purchase_cost_for_formation(pid, cid, unit, formation, currency)
                            .is_some_and(|cost| bank + f64::EPSILON >= cost)
                        {
                            acts.push(Action::Buy {
                                city: cid,
                                unit: *unit,
                                formation,
                                currency: currency.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
}

/// Turns 30, 60 and 90 of one game: three majors seated as the site seats them, two
/// city-states.
fn played_boards() -> Vec<Game> {
    let mut game = Game::new_with(GameOptions::new(3, 40, 26, 20_261_223, 90, 2));
    let mut ais: Vec<Box<dyn Ai + Send>> = game
        .players
        .iter()
        .map(|player| -> Box<dyn Ai + Send> {
            if !player.is_major() {
                Box::new(BasicAi::new())
            } else {
                let mut ai = AdvancedAi::new();
                ai.enable_site_deployment();
                Box::new(ai)
            }
        })
        .collect();
    let mut boards = Vec::new();
    run_game_observed(&mut game, &mut ais, |board| {
        if [30, 60, 90].contains(&board.turn) {
            boards.push(board.clone());
        }
    });
    assert_eq!(boards.len(), 3, "fixture: the game reaches turn 90");
    boards
}

/// Everything researched, and enough of every resource.
fn late(game: &mut Game, pid: usize) {
    for tech in game.rules.techs.keys().cloned().collect::<Vec<_>>() {
        game.players[pid].techs.insert(Name::new(&tech));
    }
    for civic in game.rules.civics.keys().cloned().collect::<Vec<_>>() {
        game.players[pid].civics.insert(Name::new(&civic));
    }
    for resource in game.rules.resources.keys().cloned().collect::<Vec<_>>() {
        game.players[pid]
            .strategic_resources
            .insert(Name::new(&resource), 60.0);
    }
}

fn build(game: &mut Game, pid: usize, buildings: &[&str]) {
    for cid in game.player_city_ids(pid) {
        let city = game.cities.get_mut(&cid).unwrap();
        for building in buildings {
            let building = Name::new(building);
            if !city.buildings.contains(&building) {
                city.buildings.push(building);
            }
        }
    }
}

/// Corps, Armies, Fleets and Armadas, where the city has the building they take.
fn formations(game: &mut Game, pid: usize) {
    late(game, pid);
    build(game, pid, &["military_academy", "seaport"]);
}

/// A religion of its own in every city, with what it sells.
fn religion(game: &mut Game, pid: usize) {
    late(game, pid);
    game.players[pid].religion = Some("Home Faith".to_string());
    game.players[pid].religion_beliefs = vec!["warrior_monks".into(), "jesuit_education".into()];
    game.players[pid].counters.insert("inquisition".into(), 1);
    for cid in game.player_city_ids(pid) {
        let has_free_tile = game.cities[&cid].owned_tiles.iter().any(|position| {
            let tile = &game.map.tiles[position];
            *position != game.cities[&cid].pos
                && tile.district.is_none()
                && tile.wonder.is_none()
                && tile.improvement.is_none()
        });
        if has_free_tile
            && !game.cities[&cid]
                .districts
                .contains_key(crate::name!("holy_site"))
        {
            crate::game::install_test_district(game, cid, "holy_site");
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pressure.insert("Home Faith".to_string(), 100_000.0);
    }
    build(game, pid, &["shrine", "temple"]);
}

/// Soldiers and civilians for Faith.
fn golden_theocracy(game: &mut Game, pid: usize) {
    game.players[pid].government = Some("theocracy".to_string());
    game.players[pid].age = "golden".to_string();
    game.players[pid]
        .dedications
        .insert("monumentality".to_string());
}

/// Districts for Gold in one city and for Faith in another, or in the same one.
fn governors(game: &mut Game, pid: usize) {
    late(game, pid);
    let cities = game.player_city_ids(pid);
    for (governor, promotion, city) in [
        ("reyna", "contractor", cities.first()),
        ("moksha", "divine_architect", cities.last()),
    ] {
        game.players[pid].governor_roster.insert(
            governor.into(),
            GovernorState {
                city: city.copied(),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: [promotion.to_string()].into(),
            },
        );
    }
    game.sync_governor_cities(pid);
}

/// What the host has refused to sell.
fn refused(game: &mut Game, pid: usize) {
    let blocked: BTreeMap<u32, BTreeSet<String>> = game
        .player_city_ids(pid)
        .into_iter()
        .map(|cid| {
            let every_other = game.producible_items(pid, cid).into_iter().step_by(2);
            let keys = every_other.map(|item| Game::production_block_key(&item));
            (cid, keys.collect())
        })
        .collect();
    game.replace_blocked_purchases(blocked);
}

/// One city whose menu is the host's own.
fn host_menu(game: &mut Game, pid: usize) {
    let Some(&cid) = game.player_city_ids(pid).first() else {
        return;
    };
    let entry = |gold, faith| HostPurchaseEntry { gold, faith };
    let unit = |unit: &str| {
        Game::production_block_key(&Item::Unit {
            unit: Name::new(unit),
        })
    };
    let building = |building: &str| {
        Game::production_block_key(&Item::Building {
            building: Name::new(building),
        })
    };
    let menu = BTreeMap::from([
        (unit("builder"), entry(Some(55.0), None)),
        (unit("trader"), entry(Some(90.0), Some(45.0))),
        (unit("missionary"), entry(None, Some(40.0))),
        (building("library"), entry(Some(13.0), Some(17.0))),
        (building("market"), entry(Some(80.0), None)),
    ]);
    game.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(cid, menu)]),
        BTreeMap::new(),
    );
}

/// Dear mercenaries, and city-states that sell what nobody else does.
fn patronage(game: &mut Game, pid: usize) {
    late(game, pid);
    let expires = game.turn + 10;
    game.active_congress_effects.push(CongressEffect {
        resolution: "mercenary_companies".to_string(),
        outcome: "A".to_string(),
        target: "gold".to_string(),
        expires,
    });
    let minors: Vec<usize> = game
        .players
        .iter()
        .filter(|player| player.is_city_state())
        .map(|player| player.id)
        .collect();
    for player in game.players.iter_mut() {
        player.envoys.clear();
    }
    for (minor, name) in minors.into_iter().zip(["Lahore", "Ngazargamu"]) {
        game.players[minor].civ = name.to_string();
        game.players[pid].envoys.push((minor, 9));
    }
    build(game, pid, &["barracks", "armory"]);
}

type Setup = fn(&mut Game, usize);

#[test]
fn the_city_menu_is_the_one_priced_a_unit_at_a_time() {
    let setups: [(&str, &[Setup]); 9] = [
        ("as played", &[]),
        ("late", &[late]),
        ("formations", &[formations]),
        ("a religion", &[religion]),
        ("a golden theocracy", &[late, golden_theocracy]),
        ("governors", &[governors]),
        ("refused", &[late, refused]),
        ("a host's menu", &[religion, host_menu]),
        (
            "all of it",
            &[
                formations,
                religion,
                golden_theocracy,
                governors,
                patronage,
                refused,
            ],
        ),
    ];
    let mut sold: BTreeMap<&str, usize> = BTreeMap::new();
    let mut bought_with_faith = 0;
    for board in played_boards() {
        let majors: Vec<usize> = board
            .players
            .iter()
            .filter(|player| player.alive && player.is_major())
            .map(|player| player.id)
            .collect();
        for pid in majors {
            for (name, steps) in setups {
                for (gold, faith) in [(90.0, 60.0), (700.0, 400.0), (50_000.0, 50_000.0)] {
                    let mut game = board.clone();
                    game.current = pid;
                    for step in steps {
                        step(&mut game, pid);
                    }
                    game.players[pid].gold = gold;
                    game.players[pid].faith = faith;
                    let cities = game.player_city_ids(pid);
                    let units: Vec<Name> = game.rules.units.keys().cloned().collect();
                    let (mut listed, mut stock) = (Vec::new(), Vec::new());
                    {
                        let _memo = game.query_memo();
                        game.push_city_purchase_actions(pid, cities.clone(), &mut listed);
                    }
                    {
                        let _memo = game.query_memo();
                        let seat = &game.players[pid];
                        game.menu_priced_one_at_a_time(pid, seat, cities, units, &mut stock);
                    }
                    let differs = listed.iter().zip(&stock).position(|(new, old)| new != old);
                    let differs = differs.unwrap_or(listed.len().min(stock.len()));
                    assert_eq!(
                        (listed.len(), listed.get(differs)),
                        (stock.len(), stock.get(differs)),
                        "turn {} seat {pid}, {name}, {gold} Gold and {faith} Faith",
                        board.turn
                    );
                    let mut buildings = game.legal_purchase_actions(pid);
                    buildings.retain(|act| {
                        matches!(act, Action::BuyBuilding { currency, .. } if currency == "faith")
                    });
                    assert_eq!(game.legal_faith_building_purchases(pid), buildings);
                    bought_with_faith += buildings.len();
                    for act in &stock {
                        let kind = match act {
                            Action::BuyPlot { .. } => "a plot",
                            Action::BuyBuilding { .. } => "a building",
                            Action::BuyDistrict { .. } => "a district",
                            Action::Buy { formation: 1.., .. } => "a formation",
                            Action::Buy { currency, .. } if currency == "faith" => "a unit, Faith",
                            Action::Buy { .. } => "a unit, Gold",
                            _ => "made",
                        };
                        *sold.entry(kind).or_default() += 1;
                    }
                }
            }
        }
    }
    assert_eq!(sold.len(), 7, "not every kind was on sale: {sold:?}");
    assert!(bought_with_faith > 0, "no building was for sale for Faith");
}
