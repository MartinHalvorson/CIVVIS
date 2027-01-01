use super::*;
use crate::mirror::{StateCityPower, StateDistrict};
use crate::trade_decider::answer::margin;
use crate::trade_decider::board::{BoardItem, Terms};
use crate::trade_decider::fixtures::{board, CANADA_T32, OTTOMAN_T32};

fn ottoman() -> Position {
    Position::from_board(&board(OTTOMAN_T32), Some(VictoryTarget::Religion))
}

fn canada() -> Position {
    Position::from_board(&board(CANADA_T32), Some(VictoryTarget::Science))
}

fn rival(state: &StateSnapshot, player: usize) -> StateRival {
    state
        .rivals
        .iter()
        .find(|rival| rival.player == player)
        .cloned()
        .expect("the rival is on the board")
}

fn getting(items: Vec<Item>) -> Deal {
    Deal {
        give: Vec::new(),
        get: items,
    }
}

fn giving(items: Vec<Item>) -> Deal {
    Deal {
        give: items,
        get: Vec::new(),
    }
}

fn silver() -> Item {
    Item::Luxury("RESOURCE_SILVER".to_string())
}

fn sugar() -> Item {
    Item::Luxury("RESOURCE_SUGAR".to_string())
}

fn furs() -> Item {
    Item::Luxury("RESOURCE_FURS".to_string())
}

#[test]
fn a_city_below_zero_amenities_has_a_mood_and_a_failed_read_has_none() {
    let weights = canada().weights;
    let mut city = board(CANADA_T32).cities[0].clone();
    city.amenities = -1.0;
    city.amenities_needed = 6.0;
    let mood = CityMood::from_city(&city, &weights).expect("the host reported this city");
    assert_eq!(mood.score, -7);
    city.amenities_needed = -1.0;
    assert_eq!(CityMood::from_city(&city, &weights), None);
}

#[test]
fn the_happiness_table_is_the_one_the_host_applies_on_real_boards() {
    let mut seen = 0;
    for json in [OTTOMAN_T32, CANADA_T32] {
        for city in &board(json).cities {
            let mood = mood((city.amenities - city.amenities_needed).round() as i32);
            assert_eq!(mood.yield_pct, city.happiness_yield_mult, "{}", city.name);
            assert_eq!(mood.growth_pct, city.happiness_growth_mult, "{}", city.name);
            seen += 1;
        }
    }
    assert_eq!(seen, 5);
    // The rest of the Gathering Storm table, level by level.
    let table = [
        (-7, -100.0, -40.0),
        (-5, -100.0, -30.0),
        (-3, -30.0, -20.0),
        (-1, -15.0, -10.0),
        (2, 0.0, 0.0),
        (3, 10.0, 10.0),
        (5, 20.0, 20.0),
    ];
    for (score, growth, yields) in table {
        assert_eq!(
            (mood(score).growth_pct, mood(score).yield_pct),
            (growth, yields),
            "score {score}"
        );
    }
    assert_eq!(
        [1, 2, 3, 4].map(amenities_needed),
        [1, 1, 2, 2],
        "the live boards' needs"
    );
}

#[test]
fn a_real_board_reads_into_a_position() {
    let ottoman = ottoman();
    assert_eq!(ottoman.cities.len(), 3);
    assert_eq!(ottoman.gold, 47.0);
    assert_eq!(ottoman.gold_per_turn, 2.0);
    assert!(ottoman.luxuries.is_empty());
    assert!(
        ottoman.luxuries_known,
        "no luxury count is exported and no city has a luxury Amenity: none is held"
    );
    assert_eq!(ottoman.turns_left, 250 - 32);
    // The Displeased city's yields are read back to their unmodified base.
    let trabzon = &ottoman.cities[1];
    assert_eq!(trabzon.score, -2);
    let shown = 7.20312 * ottoman.weights.production
        + 1.35156 * ottoman.weights.science
        + 0.808594 * ottoman.weights.culture
        + 3.60156 * ottoman.weights.faith;
    assert!((trabzon.base_nonfood_gold - shown / 0.9).abs() < 1e-9);
    let canada = canada();
    assert_eq!(canada.luxuries.get("RESOURCE_FURS"), Some(&1));
    assert_eq!(canada.cities[0].luxury_amenities, Some(1));
}

#[test]
fn per_turn_gold_is_discounted_by_the_game_speed() {
    let online = ottoman();
    assert!((online.annuity(DEAL_TURNS) - 19.600).abs() < 0.01);
    let mut state = board(OTTOMAN_T32);
    state.seat.speed = "GAMESPEED_STANDARD".to_string();
    let standard = Position::from_board(&state, None);
    assert!((standard.annuity(DEAL_TURNS) - 24.016).abs() < 0.01);
    // A Gold a turn is worth less than 30 Gold now, and more than one.
    let per_turn = online.value_of_getting(&Item::GoldPerTurn(1), None);
    assert!(per_turn > 1.0 && per_turn < 30.0, "{per_turn}");
    assert_eq!(online.value_of_getting(&Item::Gold(25), None), 25.0);
}

#[test]
fn reviewing_offers_keeps_only_the_prices_common_to_this_position() {
    let mut seat = canada();
    let offers = [
        getting(vec![Item::GoldPerTurn(3)]),
        getting(vec![silver()]),
        getting(vec![sugar(), silver()]),
        giving(vec![furs()]),
        Deal {
            give: vec![furs(), Item::Gold(1)],
            get: vec![silver(), Item::GoldPerTurn(1)],
        },
        getting(vec![furs(), silver()]),
    ];
    for copies in [1, 2] {
        seat.luxuries.insert("RESOURCE_FURS".into(), copies);
        seat.rate *= 0.5;
        let prices = seat.prices();
        assert!(prices.annuity.get().is_none());
        assert!(prices.luxuries.iter().all(|slot| slot.get().is_none()));
        for deal in offers.iter().chain(offers.iter().rev()) {
            assert_eq!(
                prices.net(deal, None).to_bits(),
                seat.net(deal, None).to_bits()
            );
        }
        assert_eq!(prices.annuity.get(), Some(&seat.annuity(DEAL_TURNS)));
        for (gained, slot) in prices.luxuries.iter().enumerate() {
            assert_eq!(slot.get(), Some(&seat.luxury_types_value(gained, 0)));
        }
    }
}

#[test]
fn shared_prices_still_check_the_partner_and_nonfinite_values() {
    let state = board(OTTOMAN_T32);
    let mut seat = ottoman();
    let prices = seat.prices();
    let friend = getting(vec![Item::Friendship]);
    let mut person = rival(&state, 0);
    assert!(prices.net(&friend, Some(&person)) > 0.0);
    person.at_war = true;
    assert_eq!(prices.net(&friend, Some(&person)), f64::NEG_INFINITY);

    seat.cities[0].base_nonfood_gold = f64::INFINITY;
    let prices = seat.prices();
    assert!(seat.luxury_types_value(0, 0).is_nan());
    for gold in [1, 2] {
        assert_eq!(
            prices.net(&getting(vec![Item::Gold(gold)]), None),
            f64::NEG_INFINITY
        );
    }
}

#[test]
fn a_seat_cannot_promise_what_it_does_not_have() {
    let ottoman = ottoman();
    assert_eq!(ottoman.cost_of_giving(&Item::Gold(47), None), 47.0);
    assert_eq!(ottoman.cost_of_giving(&Item::Gold(48), None), f64::INFINITY);
    assert!(ottoman
        .cost_of_giving(&Item::GoldPerTurn(2), None)
        .is_finite());
    assert_eq!(
        ottoman.cost_of_giving(&Item::GoldPerTurn(3), None),
        f64::INFINITY,
        "more Gold a turn than the income"
    );
    assert_eq!(
        ottoman.cost_of_giving(&Item::Gold(30), None)
            + ottoman.cost_of_giving(&Item::Gold(30), None),
        60.0
    );
    assert_eq!(
        ottoman.net(&giving(vec![Item::Gold(30), Item::Gold(30)]), None),
        f64::NEG_INFINITY,
        "two lumps that together exceed the treasury"
    );
    assert_eq!(ottoman.cost_of_giving(&silver(), None), f64::INFINITY);
    assert_eq!(ottoman.cost_of_giving(&Item::Favor(1), None), f64::INFINITY);
    assert_eq!(
        canada().cost_of_giving(&Item::Strategic("RESOURCE_HORSES".into(), 13), None),
        f64::INFINITY
    );
    assert_eq!(
        ottoman.net(&getting(vec![Item::Gold(-5)]), None),
        f64::NEG_INFINITY,
        "a negative amount is no deal"
    );
}

#[test]
fn a_first_luxury_is_worth_its_amenities_and_a_duplicate_nothing() {
    // The Ottomans run two Displeased cities and hold no luxury: Silver from
    // the person lifts Ankara to Content now and keeps Istanbul Content as it
    // grows.
    let first = ottoman().value_of_getting(&silver(), None);
    assert!(first > 100.0 && first < 200.0, "{first}");
    // Canada already holds Furs: another copy changes nothing.
    assert_eq!(canada().value_of_getting(&furs(), None), 0.0);
}

#[test]
fn the_only_copy_costs_its_amenities_and_a_spare_almost_nothing() {
    let canada = canada();
    let only = canada.cost_of_giving(&furs(), None);
    // Halifax falls Displeased then Unhappy as it grows, Ottawa four turns
    // sooner.
    assert!(only > 30.0, "{only}");
    let mut state = board(CANADA_T32);
    state.luxury_counts = Some(BTreeMap::from([("RESOURCE_FURS".to_string(), 2.0)]));
    let spare =
        Position::from_board(&state, Some(VictoryTarget::Science)).cost_of_giving(&furs(), None);
    assert_eq!(spare, LUXURY_SPARE_GOLD);
    assert!(only > 5.0 * spare);
}

#[test]
fn unhappy_cities_pay_more_for_a_luxury_than_content_ones() {
    let unhappy = ottoman();
    let mut content = ottoman();
    for city in &mut content.cities {
        // Ecstatic with room for every citizen the deal's thirty turns can
        // grow: one Amenity more changes nothing.
        city.score = 10;
    }
    let paid = unhappy.value_of_getting(&silver(), None);
    let spare = content.value_of_getting(&silver(), None);
    assert!(paid > spare + 50.0, "{paid} vs {spare}");
}

#[test]
fn two_luxuries_into_the_same_cities_are_worth_less_than_twice_one() {
    let ottoman = ottoman();
    let one = ottoman.value_of_getting(&silver(), None);
    let two = ottoman.net(&getting(vec![silver(), sugar()]), None);
    assert!(two > one, "the second type still helps: {two} vs {one}");
    assert!(
        two < 2.0 * one,
        "but it lands on cities the first lifted: {two} vs {one}"
    );
    assert_eq!(
        ottoman.net(&getting(vec![silver(), silver()]), None),
        one,
        "two copies of one type are one type"
    );
}

#[test]
fn a_luxury_count_the_board_cannot_read_trades_nothing() {
    let mut state = board(CANADA_T32);
    state.luxury_counts = None;
    let blind = Position::from_board(&state, Some(VictoryTarget::Science));
    assert!(
        !blind.luxuries_known,
        "Halifax has a luxury Amenity of unknown type"
    );
    assert_eq!(blind.value_of_getting(&silver(), None), 0.0);
    assert_eq!(blind.cost_of_giving(&furs(), None), f64::INFINITY);
}

/// The seat's only copy lets it build its army. Two let every city, a third
/// nothing more.
#[test]
fn without_stockpiles_the_first_two_copies_count() {
    let mut seat = ottoman();
    seat.strategics_are_copies = true;
    let horses = |amount| Item::Strategic("RESOURCE_HORSES".to_string(), amount);
    let all = DEFENCE_STRATEGIC_NEED * STRATEGIC_NEEDED_GOLD;
    assert_eq!(seat.value_of_getting(&horses(1), None), all);
    assert_eq!(seat.value_of_getting(&horses(2), None), all * 1.5);
    let three = all * 1.5 + STRATEGIC_IDLE_GOLD;
    assert_eq!(seat.value_of_getting(&horses(3), None), three);
    assert_eq!(seat.cost_of_giving(&horses(1), None), f64::INFINITY);
    let hold = |copies: f64| {
        let mut holder = seat.clone();
        holder
            .strategics
            .insert("RESOURCE_HORSES".to_string(), copies);
        holder.cost_of_giving(&horses(1), None)
    };
    assert_eq!(hold(1.0), all * STRATEGIC_NEED_GIVE_PREMIUM);
    assert_eq!(hold(2.0), all * 0.5 * STRATEGIC_NEED_GIVE_PREMIUM);
    assert_eq!(hold(3.0), STRATEGIC_IDLE_GOLD);
}

#[test]
fn strategics_fill_the_need_first_and_nothing_past_the_cap() {
    // The Ottomans hold no Horses and earn none; their era's army needs a few.
    let ottoman = ottoman();
    let horses = |amount| Item::Strategic("RESOURCE_HORSES".to_string(), amount);
    let five = ottoman.value_of_getting(&horses(5), None);
    assert_eq!(five, 5.0 * STRATEGIC_NEEDED_GOLD);
    let ten = ottoman.value_of_getting(&horses(10), None);
    assert_eq!(
        ten,
        five + 5.0 * STRATEGIC_IDLE_GOLD,
        "past the need, idle units"
    );
    let mut full = ottoman.clone();
    full.strategics
        .insert("RESOURCE_HORSES".to_string(), STRATEGIC_CAP_DEFAULT);
    assert_eq!(
        full.value_of_getting(&horses(10), None),
        0.0,
        "no room past the cap"
    );
    // Canada's 12 Horses rise 2 a turn: in thirty turns the cap wastes more
    // than the whole stockpile, so the stockpile goes for nothing.
    let canada = canada();
    assert_eq!(canada.cost_of_giving(&horses(10), None), 0.0);
    // A seat that will need what it gives pays the need price and more.
    let mut needy = canada.clone();
    needy
        .strategic_income
        .insert("RESOURCE_HORSES".to_string(), 0.0);
    needy
        .strategic_needs
        .insert("RESOURCE_HORSES".to_string(), 12.0);
    assert_eq!(
        needy.cost_of_giving(&horses(10), None),
        10.0 * STRATEGIC_NEEDED_GOLD * STRATEGIC_NEED_GIVE_PREMIUM
    );
    assert!(needy.cost_of_giving(&horses(10), None) > needy.value_of_getting(&horses(10), None));
}

#[test]
fn a_domination_seat_needs_its_eras_army_resources() {
    let state = board(OTTOMAN_T32);
    let siege = Position::from_board(&state, Some(VictoryTarget::Domination));
    let holy = Position::from_board(&state, Some(VictoryTarget::Religion));
    let iron = Item::Strategic("RESOURCE_IRON".to_string(), 20);
    assert!(siege.value_of_getting(&iron, None) > 2.0 * holy.value_of_getting(&iron, None));
    let oil = Item::Strategic("RESOURCE_OIL".to_string(), 20);
    assert_eq!(
        siege.value_of_getting(&oil, None),
        20.0 * STRATEGIC_IDLE_GOLD,
        "the Classical army has no use for Oil"
    );
}

/// The science seat of filmed game 5, turn 140: seven Labs, three Coal plants,
/// 3 Coal a turn and none banked.
#[test]
fn the_coal_our_plants_burn_is_a_need() {
    let city = |x: i32, required: f64, free: f64, plant: bool| StateCity {
        x,
        y: 10,
        power: Some(StateCityPower {
            required: Some(required),
            free: Some(free),
            ..StateCityPower::default()
        }),
        buildings: if plant {
            vec!["BUILDING_COAL_POWER_PLANT".to_string()]
        } else {
            Vec::new()
        },
        districts: vec![StateDistrict {
            kind: "DISTRICT_INDUSTRIAL_ZONE".to_string(),
            x: x + 1,
            y: 10,
            complete: true,
            ..StateDistrict::default()
        }],
        ..StateCity::default()
    };
    let mut state = board(OTTOMAN_T32);
    let coal = "RESOURCE_COAL".to_string();
    let lot = Item::Strategic(coal.clone(), 10);
    state.strategic_resources = Some([(coal.clone(), 0.0)].into());
    state.strategic_resource_income = Some([(coal.clone(), 3.0)].into());
    // Five Power is two Coal, three is one, wind for two leaves one more, and
    // the last city is out of the plant's reach.
    state.cities = vec![
        city(10, 5.0, 0.0, true),
        city(14, 3.0, 0.0, false),
        city(6, 3.0, 2.0, false),
        city(17, 2.0, 2.0, false),
        city(40, 5.0, 0.0, false),
    ];
    assert_eq!(plant_fuel_burn(&state.cities), [(coal.clone(), 4.0)].into());
    let science = Position::from_board(&state, Some(VictoryTarget::Science));
    assert_eq!(
        science.value_of_getting(&lot, None),
        10.0 * STRATEGIC_NEEDED_GOLD
    );
    // With no plant to burn it, Coal is stock like any other.
    state.cities[0].buildings.clear();
    assert!(plant_fuel_burn(&state.cities).is_empty());
    let idle = Position::from_board(&state, Some(VictoryTarget::Science));
    assert_eq!(
        idle.value_of_getting(&lot, None),
        10.0 * STRATEGIC_IDLE_GOLD
    );
}

#[test]
fn a_great_work_needs_a_slot_and_is_worth_most_to_a_culture_seat() {
    let state = board(OTTOMAN_T32);
    let writing = Item::GreatWork("GREATWORKOBJECT_WRITING".to_string());
    let mut culture = Position::from_board(&state, Some(VictoryTarget::Culture));
    assert_eq!(
        culture.value_of_getting(&writing, None),
        0.0,
        "nowhere to put it"
    );
    culture
        .great_work_room
        .insert("GREATWORKOBJECT_WRITING".to_string(), 1);
    let mut science = Position::from_board(&state, Some(VictoryTarget::Science));
    science
        .great_work_room
        .insert("GREATWORKOBJECT_WRITING".to_string(), 1);
    let to_culture = culture.value_of_getting(&writing, None);
    let to_science = science.value_of_getting(&writing, None);
    assert!(to_science > 0.0);
    assert!(
        to_culture > 2.0 * to_science,
        "{to_culture} vs {to_science}"
    );
    // One slot holds one work.
    assert_eq!(
        culture.net(&getting(vec![writing.clone(), writing]), None),
        to_culture
    );
}

#[test]
fn the_last_great_work_of_its_class_costs_more_than_one_of_several() {
    let mut seat = ottoman();
    let relic = Item::GreatWork("GREATWORKOBJECT_RELIC".to_string());
    assert_eq!(seat.cost_of_giving(&relic, None), f64::INFINITY);
    seat.great_works
        .insert("GREATWORKOBJECT_RELIC".to_string(), 1);
    let last = seat.cost_of_giving(&relic, None);
    seat.great_works
        .insert("GREATWORKOBJECT_RELIC".to_string(), 2);
    let one_of_two = seat.cost_of_giving(&relic, None);
    assert!(last > 0.0);
    assert!((last / one_of_two - LAST_GREAT_WORK_PREMIUM / SPARE_GREAT_WORK_DISCOUNT).abs() < 1e-9);
}

#[test]
fn favor_is_a_diplomacy_seats_votes() {
    let state = board(OTTOMAN_T32);
    let favor = Item::Favor(10);
    let diplomat = Position::from_board(&state, Some(VictoryTarget::Diplomacy));
    let general = Position::from_board(&state, None);
    assert_eq!(
        general.value_of_getting(&favor, None),
        10.0 * FAVOR_GOLD_PER_POINT
    );
    assert_eq!(
        diplomat.value_of_getting(&favor, None),
        10.0 * FAVOR_GOLD_PER_POINT * DIPLOMACY_FAVOR_PREMIUM
    );
    let idle = |position: Position| Position {
        idle_favor_gold: Some(1.5),
        ..position
    };
    assert_eq!(idle(general).value_of_getting(&favor, None), 15.0);
    let votes = diplomat.favor_point_gold();
    assert_eq!(idle(diplomat).favor_point_gold(), votes);
}

#[test]
fn passage_follows_the_engines_book_and_the_partners_army() {
    let state = board(OTTOMAN_T32);
    let ottoman = ottoman();
    let person = rival(&state, 0);
    let canada = rival(&state, 3);
    assert_eq!(
        ottoman.value_of_getting(&Item::OpenBorders, Some(&person)),
        OPEN_BORDERS_BASE_GOLD
    );
    let to_the_strong = ottoman.cost_of_giving(&Item::OpenBorders, Some(&person));
    let to_the_weak = ottoman.cost_of_giving(&Item::OpenBorders, Some(&canada));
    // 123 against our 53, and 38 against it.
    assert!((to_the_strong - (9.0 + 8.0 * 123.0 / 53.0)).abs() < 1e-9);
    assert!(to_the_strong > to_the_weak);
    let culture = Position::from_board(&state, Some(VictoryTarget::Culture));
    assert!(
        culture.value_of_getting(&Item::OpenBorders, Some(&person))
            > ottoman.value_of_getting(&Item::OpenBorders, Some(&person))
    );
    assert_eq!(ottoman.enforces_borders, None);
    let mut early = state.clone();
    early.civic = Some("CIVIC_CODE_OF_LAWS".into());
    assert_eq!(
        Position::from_board(&early, None).enforces_borders,
        Some(false)
    );
    early.civics = vec!["CIVIC_CODE_OF_LAWS".into(), "CIVIC_EARLY_EMPIRE".into()];
    assert_eq!(
        Position::from_board(&early, None).enforces_borders,
        Some(true)
    );
}

#[test]
fn friendship_is_worth_more_with_the_strong_and_ties_a_conquerors_hands() {
    let state = board(OTTOMAN_T32);
    let person = rival(&state, 0);
    let canada = rival(&state, 3);
    let holy = ottoman();
    let friendship = Item::Friendship;
    let with_strong = holy.value_of_getting(&friendship, Some(&person));
    let with_weak = holy.value_of_getting(&friendship, Some(&canada));
    assert!(with_strong > with_weak, "{with_strong} vs {with_weak}");
    assert_eq!(with_weak, FRIENDSHIP_GOLD);
    let siege = Position::from_board(&state, Some(VictoryTarget::Domination));
    assert!(
        siege.value_of_getting(&friendship, Some(&canada)) < 0.0,
        "Canada fields 38 against our 53: the Domination seat's target"
    );
    assert!(siege.value_of_getting(&friendship, Some(&person)) > 0.0);
    // The same declaration on either side of the deal, counted once.
    assert_eq!(
        holy.net(
            &Deal {
                give: vec![Item::Friendship],
                get: vec![Item::Friendship],
            },
            Some(&person)
        ),
        with_strong
    );
    let mut at_war = person.clone();
    at_war.at_war = true;
    assert_eq!(
        holy.value_of_getting(&friendship, Some(&at_war)),
        f64::NEG_INFINITY
    );
}

#[test]
fn a_delegation_is_hosted_unless_we_are_at_war_or_denounced() {
    let state = board(OTTOMAN_T32);
    let holy = ottoman();
    let person = rival(&state, 0);
    assert!(
        holy.cost_of_giving(&Item::Delegation, Some(&person)) < 0.0,
        "goodwill exceeds the cost"
    );
    assert_eq!(
        holy.value_of_getting(&Item::Delegation, Some(&person)),
        DELEGATION_GOLD - DELEGATION_FEE
    );
    let mut denounced = person.clone();
    denounced.their_denounce_turn = Some(20);
    assert_eq!(
        holy.cost_of_giving(&Item::Embassy, Some(&denounced)),
        f64::INFINITY
    );
    denounced.their_denounce_turn = Some(1);
    assert!(
        holy.cost_of_giving(&Item::Embassy, Some(&denounced))
            .is_finite(),
        "31 turns ago"
    );
}

#[test]
fn a_swap_both_seats_gain_from_is_priced_positive_by_each_from_its_own_board() {
    // The worked example: Canada's 10 spare Horses for 20 Gold from the
    // Ottomans, priced by each side from its own board alone.
    let horses = Item::Strategic("RESOURCE_HORSES".to_string(), 10);
    let canada_side = Deal {
        give: vec![horses.clone()],
        get: vec![Item::Gold(20)],
    };
    let ottoman_side = canada_side.mirrored();
    assert_eq!(ottoman_side.mirrored(), canada_side);
    assert_eq!(canada().net(&canada_side, None), 20.0);
    let ottoman_gain = ottoman().net(&ottoman_side, None);
    assert_eq!(
        ottoman_gain,
        5.0 * STRATEGIC_NEEDED_GOLD + 5.0 * STRATEGIC_IDLE_GOLD - 20.0
    );
    assert!(ottoman_gain > 0.0);
    // The same Horses for 60 Gold: the Ottomans cannot pay it, and would not.
    let dear = Deal {
        give: vec![Item::Gold(60)],
        get: vec![horses],
    };
    assert_eq!(ottoman().net(&dear, None), f64::NEG_INFINITY);
}

#[test]
fn every_item_is_priced_on_a_real_board_without_a_nan() {
    let state = board(OTTOMAN_T32);
    let person = rival(&state, 0);
    let items = [
        Item::Gold(10),
        Item::GoldPerTurn(1),
        silver(),
        Item::Strategic("RESOURCE_IRON".to_string(), 5),
        Item::Favor(5),
        Item::OpenBorders,
        Item::GreatWork("GREATWORKOBJECT_MUSIC".to_string()),
        Item::GreatWork("GREATWORK_NOT_A_CLASS".to_string()),
        Item::Delegation,
        Item::Embassy,
        Item::Friendship,
    ];
    for seat in [ottoman(), canada()] {
        for item in &items {
            for partner in [None, Some(&person)] {
                let get = seat.value_of_getting(item, partner);
                let give = seat.cost_of_giving(item, partner);
                assert!(!get.is_nan() && !give.is_nan(), "{item:?}");
                assert!(get.is_finite(), "{item:?} received is always priced");
            }
        }
    }
}

/// ★ THE WORKSHOP MOD ANSWERS A PERSON'S TRADE BY THIS PRICE, IN LUA
/// (`tools/civ6_control/rivals/Price.lua`). `workshop_trade_price_test.lua`
/// wrote the prices of these deals; this file has to give the same. When it
/// changes, make the same change there and run that test with `--write`.
#[test]
fn the_workshop_mod_prices_a_deal_the_same() {
    let mut deals = 0;
    let cases = include_str!("../../../data/fixtures/trade_price/cases.jsonl");
    for (index, line) in cases.lines().enumerate() {
        let case: serde_json::Value = serde_json::from_str(line).expect("a case");
        let state: StateSnapshot = serde_json::from_value(case["board"].clone()).expect("a board");
        let lane = case["lane"]
            .as_str()
            .map(|lane| lane.parse::<VictoryTarget>().expect("a victory"));
        let numbers = |key: &str| -> BTreeMap<String, f64> {
            serde_json::from_value(case[key].clone()).expect("numbers by name")
        };
        let mut position = Position::from_board(&state, lane);
        position.strategic_cap = case["strategic_cap"].as_f64().expect("a cap");
        for (object, slots) in numbers("great_work_room") {
            position.great_work_room.insert(object, slots as i64);
        }
        for (fuel, a_turn) in numbers("fuel") {
            *position.strategic_needs.entry(fuel).or_insert(0.0) += a_turn * f64::from(DEAL_TURNS);
        }
        let partner: StateRival =
            serde_json::from_value(case["partner"].clone()).expect("the other side");
        let prices = case["prices"].as_array().expect("prices");
        let list = case["deals"].as_array().expect("deals");
        assert_eq!(prices.len(), list.len(), "board {}", index + 1);
        for (number, (deal, price)) in list.iter().zip(prices).enumerate() {
            let side = |key: &str| -> Vec<BoardItem> {
                let items = deal[key].as_array().expect("a side");
                items.iter().filter_map(BoardItem::from_json).collect()
            };
            let terms = Terms {
                give: side("give"),
                get: side("get"),
            };
            let deal = terms
                .deal(&BTreeMap::new())
                .expect("only items with a price");
            let net = position.net(&deal, Some(&partner));
            let least = margin(&position, &deal, Some(&partner));
            let close = |ours: f64, theirs: f64| (ours - theirs).abs() < 0.001;
            assert!(
                price[0]
                    .as_f64()
                    .map_or(net == f64::NEG_INFINITY, |theirs| close(net, theirs))
                    && price[1].as_f64().is_some_and(|theirs| close(least, theirs)),
                "board {}, deal {}: {net} and at least {least} here, {price} in Lua",
                index + 1,
                number + 1
            );
            deals += 1;
        }
    }
    assert!(deals > 150, "{deals} deals");
}
