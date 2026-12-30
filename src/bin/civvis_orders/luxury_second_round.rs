//! `luxury-asks-twice-a-week` (opt-in, off): a second Gold round for a luxury,
//! three turns after the first.
//!
//! The first round (`append_luxury_buy_order`) goes out on one turn in six. In
//! 203 six-player live games of 2026-12-11 to 12-23 the seat stood with a city
//! an Amenity step short and a peaceful seller of a kind it lacked on 57 turns
//! a game, 31 of them only waiting for that turn, and lost 3.0% of all its
//! yields to Amenities. A Gold purchase closed at a median of 52
//! Gold-equivalent for 30 turns. Replayed on those games with the odds the
//! rivals really showed, this round bought about 2.1 luxuries a game for 110
//! Gold and gave back 1.5% of all yields. That is an upper figure: the replay
//! does not take away the first-round purchases it makes needless.
//!
//! It asks for less than the first round does:
//! - only while one more Amenity in the four worst-off cities lifts a city over
//!   a step of the host's table (a city two short gains nothing from one), and
//!   it pays by the number of cities lifted;
//! - only with Gold above a reserve, twice as high while any rival is at war
//!   with us;
//! - never a rival with a fresh denouncement (their Gold asks closed 14% of
//!   the time against 56% from declared friends), nor one that has put no price
//!   on anything it sells in the last two rounds.
//!
//! How RHAI answers cannot be simulated, so only live games can judge it.
//!
//! **At a Hot Seat table the round is always on, and it asks for more.** Of 133
//! answers RHAI gave there to a Gold ask for one luxury, half cost 14 Gold or
//! less over the 30 turns, nine in ten 43 or less, and none over 112; our seats
//! took 102. Yet in the five verified matches a quarter of our cities stood
//! short of Amenities from turn 90 while about four kinds we lacked were for
//! sale. So every computer player at peace is asked, until each city has the
//! three Amenities to spare that pay 10% more yields; our own price
//! ([`super::hotseat_deals`]) still answers each offer.

use super::luxury_market::listens;
use super::{hotseat_deals, Order, LUXURY_BUY_CADENCE, LUXURY_BUY_INCOME_FLOOR, LUXURY_BUY_PHASE};
use civvis::mirror::{StateRival, StateSnapshot};

/// Three turns from the first round either way, the mod's own retry wait.
const PHASE: u32 = (LUXURY_BUY_PHASE + LUXURY_BUY_CADENCE / 2) % LUXURY_BUY_CADENCE;
/// Gold no ask may touch at peace, and with any rival at war with us.
const PEACE_RESERVE: i64 = 100;
const WAR_RESERVE: i64 = 200;
/// What a copy is worth for each city it lifts: 10% of a city's yields is
/// about four points a turn for 30 turns, so this is well under its value, and
/// three recorded purchases in four cost less.
const WORTH_PER_CITY: i32 = 75;
/// The least one ask may carry; half the recorded purchases cost no more.
const LEAST_ASK: i32 = 50;
/// Copies one round tries for.
const MOST_COPIES: usize = 3;
/// At a Hot Seat table: the most one ask may carry, the Gold a seat must hold
/// for the round, and the Amenities to spare it buys toward.
const HOTSEAT_ASK: i32 = 75;
const HOTSEAT_GOLD: i64 = 30;
const HOTSEAT_SPARE: f64 = 3.0;

/// The host's non-food yield change, in percent, at an Amenity balance. Read
/// from 214,000 live city-turns (`happiness_yield_mult`); 20 of them, at +3 and
/// +4, read 12 where the rest read 10.
fn step(balance: f64) -> i32 {
    match balance {
        b if b >= 5.0 => 20,
        b if b >= 3.0 => 10,
        b if b >= 0.0 => 0,
        b if b >= -2.0 => -10,
        b if b >= -4.0 => -20,
        b if b >= -6.0 => -30,
        _ => -40,
    }
}

/// For each further copy in turn, how many cities it lifts over a step. A copy
/// gives one Amenity to each of the four cities that need it most. Stops at
/// the first copy that lifts none.
fn lifts(state: &StateSnapshot) -> Vec<usize> {
    let mut balances = balances(state);
    let mut copies = Vec::new();
    while copies.len() < MOST_COPIES {
        balances.sort_by(f64::total_cmp);
        let mut lifted = 0;
        for balance in balances.iter_mut().take(4) {
            lifted += usize::from(step(*balance + 1.0) > step(*balance));
            *balance += 1.0;
        }
        if lifted == 0 {
            break;
        }
        copies.push(lifted);
    }
    copies
}

/// The balances of the cities whose ledger the host reports.
fn balances(state: &StateSnapshot) -> Vec<f64> {
    state
        .cities
        .iter()
        .filter(|city| city.amenities >= 0.0 && city.amenities_needed >= 0.0)
        .map(|city| city.amenities - city.amenities_needed)
        .collect()
}

/// What a round may do: the asks it sends at most, what one copy is worth, and
/// the Gold all its asks together may carry.
type Round = (usize, i32, i32);

/// The round of a table with one CIVVIS seat, or the reason for none.
fn priced_round(state: &StateSnapshot) -> Result<Round, &'static str> {
    let copies = lifts(state);
    let Some(&first) = copies.first() else {
        return Err("luxury_second_hold:no_lift");
    };
    let Some(income) = state.gold_per_turn.filter(|income| income.is_finite()) else {
        return Err("luxury_second_hold:income_unknown");
    };
    let reserve = if state.rivals.iter().any(|rival| rival.at_war) {
        WAR_RESERVE
    } else {
        PEACE_RESERVE
    };
    // A price is part lump, part Gold a turn: both must be there.
    let carried = (25.0 * (income - LUXURY_BUY_INCOME_FLOOR)).clamp(0.0, 1e6) as i64;
    let budget = (state.gold - reserve).min(carried).clamp(0, 1_000_000) as i32;
    if budget < LEAST_ASK {
        return Err("luxury_second_hold:budget");
    }
    // About half the asks close: two for each copy wanted, as in round one.
    Ok((
        (2 * copies.len()).min((budget / LEAST_ASK) as usize),
        WORTH_PER_CITY * first as i32,
        budget,
    ))
}

/// The round of a Hot Seat table, or the reason for none. A copy gives one
/// Amenity in four cities, and about half the asks close.
fn hotseat_round(state: &StateSnapshot) -> Result<Round, &'static str> {
    let missing: f64 = balances(state)
        .into_iter()
        .map(|balance| (HOTSEAT_SPARE - balance).max(0.0))
        .sum();
    if missing < 1.0 {
        return Err("luxury_second_hold:no_lift");
    }
    let earns = state.gold_per_turn.is_some_and(|income| income > 0.0);
    if state.gold < HOTSEAT_GOLD || !earns {
        return Err("luxury_second_hold:budget");
    }
    let most = 2 * (missing / 4.0).ceil() as usize;
    Ok((most, HOTSEAT_ASK, i32::MAX))
}

/// Append the round's asks; the reason for none, for the note.
pub(super) fn append(state: &StateSnapshot, orders: &mut Vec<Order>) -> Option<&'static str> {
    if state.seat.no_trading_all == Some(true)
        || state.seat.no_trading_luxuries == Some(true)
        || state.seat.no_trading_gold == Some(true)
    {
        return Some("luxury_second_hold:trade_banned");
    }
    if state.turn % LUXURY_BUY_CADENCE != PHASE {
        return Some("luxury_second_hold:cadence");
    }
    let round = if state.deals.is_some() {
        hotseat_round(state)
    } else {
        priced_round(state)
    };
    let (most, worth, budget) = match round {
        Ok(round) => round,
        Err(why) => return Some(why),
    };
    let lacked = |name: &String| {
        state
            .luxury_counts
            .as_ref()
            .is_some_and(|counts| counts.get(name).copied().unwrap_or(0.0) < 1.0)
    };
    let mut sellers: Vec<&StateRival> = state
        .rivals
        .iter()
        .filter(|rival| listens(state, rival) && !rival.luxury_asks_unpriced)
        .filter(|rival| hotseat_deals::answers_asks(state, rival.player))
        .filter(|rival| {
            rival
                .tradeable_luxuries
                .as_ref()
                .is_some_and(|names| names.iter().any(lacked))
        })
        // One deal a rival a turn.
        .filter(|rival| {
            !orders.iter().any(|order| {
                order.subject == Some(rival.player as i64)
                    && matches!(
                        order.kind,
                        "sell"
                            | "buy"
                            | "deal"
                            | "aid_gift"
                            | "war"
                            | "peace"
                            | "friendship"
                            | "alliance"
                            | "denounce"
                    )
            })
        })
        .collect();
    if sellers.is_empty() {
        return Some("luxury_second_hold:no_seller");
    }
    let gold = |rival: &StateRival| Some(rival.gold).filter(|gold| gold.is_finite());
    sellers.sort_by(|left, right| {
        gold(right)
            .unwrap_or(0.0)
            .total_cmp(&gold(left).unwrap_or(0.0))
            .then_with(|| left.player.cmp(&right.player))
    });
    let asks = most.min(sellers.len());
    let price = worth.min(budget / asks as i32);
    for seller in sellers.into_iter().take(asks) {
        orders.push(Order {
            kind: "buy",
            subject: Some(seller.player as i64),
            verb: Some("LUXURY_ANY".to_string()),
            pos: Some((price, 0)),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::StateCity;

    fn city(balance: f64) -> StateCity {
        StateCity {
            amenities: 10.0 + balance,
            amenities_needed: 10.0,
            ..Default::default()
        }
    }

    fn seller(player: usize, gold: f64, luxury: &str) -> StateRival {
        StateRival {
            player,
            gold,
            tradeable_luxuries: Some(vec![luxury.into()]),
            ..Default::default()
        }
    }

    fn board() -> StateSnapshot {
        StateSnapshot {
            turn: 103,
            gold: 400,
            gold_per_turn: Some(40.0),
            cities: vec![city(-1.0), city(-1.0), city(0.0)],
            luxury_counts: Some([("RESOURCE_SILK".to_string(), 1.0)].into()),
            rivals: vec![
                seller(1, 100.0, "RESOURCE_WINE"),
                seller(2, 300.0, "RESOURCE_AMBER"),
                seller(3, 200.0, "RESOURCE_JADE"),
                seller(4, 900.0, "RESOURCE_SILK"),
            ],
            ..Default::default()
        }
    }

    fn asked(state: &StateSnapshot) -> Vec<(i64, i32)> {
        let mut orders = Vec::new();
        append(state, &mut orders);
        orders
            .iter()
            .map(|order| {
                assert_eq!(order.kind, "buy");
                assert_eq!(order.verb.as_deref(), Some("LUXURY_ANY"));
                (order.subject.unwrap(), order.pos.unwrap().0)
            })
            .collect()
    }

    #[test]
    fn a_copy_counts_the_cities_it_lifts_over_a_step() {
        let mut state = board();
        for (balances, copies) in [
            // One short: content again. Then nothing before +3.
            (vec![-1.0, -1.0], vec![2]),
            // Two short: one Amenity changes nothing.
            (vec![-2.0, -2.0], vec![]),
            (vec![0.0, 1.0], vec![]),
            // One under happy, one under ecstatic.
            (vec![2.0, 4.0], vec![2]),
            // Three short to two short, and no further.
            (vec![-3.0], vec![1]),
            // Four cities to a copy: the fifth needs a second one.
            (vec![-1.0; 5], vec![4, 1]),
            (vec![-5.0, -1.0], vec![2]),
        ] {
            state.cities = balances.into_iter().map(city).collect();
            assert_eq!(lifts(&state), copies);
        }
        state.cities = vec![StateCity {
            amenities: -1.0,
            amenities_needed: 0.0,
            ..Default::default()
        }];
        assert!(lifts(&state).is_empty(), "an unread city is not short");
    }

    #[test]
    fn two_rivals_are_asked_for_one_copy_at_what_it_is_worth() {
        // Two cities lifted: 150 each. Seat 4 sells only the Silk we own.
        assert_eq!(asked(&board()), [(2, 150), (3, 150)]);
        let mut state = board();
        state.cities.truncate(1);
        assert_eq!(asked(&state), [(2, 75), (3, 75)]);
        state.turn = 100;
        assert!(asked(&state).is_empty(), "the first round's own turn");
    }

    /// Two boards as the host sent them, a turn on which nothing was asked.
    #[test]
    fn recorded_boards() {
        let names = |list: &[&str]| -> Vec<String> {
            list.iter().map(|name| format!("RESOURCE_{name}")).collect()
        };
        // civvis-t12-20261222T080057Z t115, King, at peace. The round of t112
        // got no price, rival 2 had priced nothing twice, and six of eleven
        // cities ran 10% short.
        let mut state = StateSnapshot {
            turn: 115,
            gold: 207,
            gold_per_turn: Some(44.4),
            cities: [0, -1, -1, 0, -1, -1, 0, 0, -1, 0, -1]
                .map(|balance: i32| city(f64::from(balance)))
                .to_vec(),
            luxury_counts: Some(
                names(&["COFFEE", "FURS", "GYPSUM", "JADE", "SALT", "TURTLES"])
                    .into_iter()
                    .map(|name| (name, 1.0))
                    .collect(),
            ),
            rivals: vec![
                seller(1, 88.0, "RESOURCE_AMBER"),
                seller(2, 25.0, "RESOURCE_PEARLS"),
                seller(5, 31.0, "RESOURCE_COTTON"),
            ],
            ..Default::default()
        };
        state.rivals[0].tradeable_luxuries =
            Some(names(&["AMBER", "COTTON", "INCENSE", "MERCURY", "SPICES"]));
        state.rivals[1].luxury_asks_unpriced = true;
        assert_eq!(lifts(&state), [4, 2]);
        assert_eq!(asked(&state), [(1, 53), (5, 53)]);

        // civvis-t12-20261220T173635Z t139, Immortal, at war with 227 Gold;
        // rivals 1 and 3 had denounced us on t128 and t133.
        state.turn = 139;
        state.gold = 227;
        state.gold_per_turn = Some(31.5);
        state.cities = [-1, -2, -1, -1, -2]
            .map(|balance: i32| city(f64::from(balance)))
            .to_vec();
        state.rivals = vec![
            seller(1, 46.0, "RESOURCE_AMBER"),
            seller(2, 188.0, "RESOURCE_DYES"),
            seller(3, 416.0, "RESOURCE_TOYS"),
            seller(4, 0.0, "RESOURCE_WINE"),
        ];
        state.rivals[0].their_denounce_turn = Some(128);
        state.rivals[2].their_denounce_turn = Some(133);
        state.rivals[3].at_war = true;
        assert!(asked(&state).is_empty(), "the war keeps its Gold");
        state.gold = 337;
        assert_eq!(asked(&state), [(2, 137)], "never the two that denounced us");
    }

    #[test]
    fn gold_for_defence_is_left_alone() {
        let mut state = board();
        state.gold = 200;
        assert_eq!(asked(&state), [(2, 50), (3, 50)]);
        state.gold = 199;
        assert_eq!(asked(&state), [(2, 99)]);
        state.gold = 149;
        assert!(asked(&state).is_empty());
        state.gold = 249;
        state.rivals[0].at_war = true;
        assert!(asked(&state).is_empty(), "at war the reserve is doubled");
        state.gold = 250;
        assert_eq!(asked(&state), [(2, 50)]);
        state.gold = 4000;
        state.gold_per_turn = Some(5.0);
        assert!(asked(&state).is_empty(), "no income to carry a price");
        state.gold_per_turn = None;
        assert!(asked(&state).is_empty());
    }

    #[test]
    fn a_rival_that_will_not_sell_is_not_asked() {
        let mut state = board();
        state.rivals[1].their_denounce_turn = Some(90);
        assert_eq!(asked(&state), [(3, 150), (1, 150)]);
        state.rivals[2].luxury_asks_unpriced = true;
        assert_eq!(asked(&state), [(1, 150)]);
        state.rivals[0].tradeable_luxuries = None;
        assert!(asked(&state).is_empty());
        let mut orders = vec![Order {
            kind: "sell",
            subject: Some(2),
            verb: None,
            pos: None,
        }];
        append(&board(), &mut orders);
        let subjects: Vec<_> = orders.iter().filter_map(|order| order.subject).collect();
        assert_eq!(subjects, [2, 3, 1], "one deal a rival a turn");
    }

    #[test]
    fn a_hot_seat_round_buys_cheaply_toward_three_to_spare() {
        // Nobody is short, and off Hot Seat one copy would lift no city.
        let mut state = board();
        state.cities = vec![city(0.0), city(1.0), city(1.0)];
        assert!(asked(&state).is_empty());
        state.deals = Some(serde_json::json!({
            "v": 1,
            "counterparts": [
                {"kind": "ai", "player": 1}, {"kind": "civvis", "player": 2},
                {"kind": "ai", "player": 3}, {"kind": "ai", "player": 4}
            ]
        }));
        assert_eq!(
            asked(&state),
            [(3, 75), (1, 75)],
            "not the CIVVIS seat, nor the player with only a kind we hold"
        );
        state.gold = 30;
        assert_eq!(asked(&state).len(), 2, "the price is small change");
        state.gold = 29;
        assert!(asked(&state).is_empty());
        state.gold = 400;
        state.gold_per_turn = Some(0.0);
        assert!(asked(&state).is_empty());
        state.gold_per_turn = Some(40.0);
        state.cities = vec![city(3.0), city(4.0)];
        assert!(asked(&state).is_empty(), "every city has three to spare");
        state.cities = vec![city(-1.0)];
        state.turn += 1;
        assert!(asked(&state).is_empty(), "one turn in six");
    }
}
