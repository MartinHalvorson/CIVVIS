//! Spare luxuries for luxuries we lack, at a Hot Seat table that bars Gold.
//!
//! The Series 5 lobby bars Gold from every deal, so a seat can neither sell a
//! second copy nor buy a kind it lacks. It may still swap one for the other,
//! and the amenity exchange asks a single player a week. In Games 11 and 12
//! our seats held 3.7 spare copies on the average luxury turn from 100, 1.2 of
//! which fitted a computer player with a kind we lacked, while nine cities in
//! ten stood below the best Amenity step. RHAI met five of the ten such asks
//! on record.
//!
//! A swap costs us nothing: a second copy gives no Amenities.

use super::super::luxury_market::{listens, room};
use super::super::*;
use super::opens_a_session;
use civvis::trade_decider::board::DealBoard;
use std::collections::BTreeSet;

/// Amenities to spare from which a city's yields rise no further.
const BEST_STEP: f64 = 5.0;

/// This turn's swaps: each computer player at peace once, each spare kind
/// once. `lacks` says whether a player holds no copy of a kind, `None` when
/// the board cannot tell. Players with fewer spares to choose from come first,
/// and the one with the best score last: a swap serves both sides.
pub(in super::super) fn asks(
    state: &mirror::StateSnapshot,
    orders: &[Order],
    lacks: &dyn Fn(i64, &str) -> Option<bool>,
) -> Vec<Order> {
    let seat = &state.seat;
    if seat.no_trading_gold != Some(true)
        || seat.no_trading_all == Some(true)
        || seat.no_trading_luxuries == Some(true)
        || state.frame != 0
        || state.turn % LUXURY_BUY_CADENCE != LUXURY_BUY_PHASE
        || !state.cities.iter().any(short_of_the_best_step)
    {
        return Vec::new();
    }
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return Vec::new();
    };
    let Some(counts) = state.luxury_counts.as_ref() else {
        return Vec::new();
    };
    let holds = |name: &str| counts.get(name).copied().unwrap_or(0.0);
    let named = |name: &str| {
        orders.iter().any(|order| {
            let verb = order.verb.as_deref().unwrap_or("");
            matches!(order.kind, "sell" | "buy" | "deal") && verb.contains(name)
        })
    };
    // The kind with the most copies goes first.
    let mut spares: Vec<(&str, f64)> = counts
        .iter()
        .map(|(name, count)| (name.as_str(), *count))
        .filter(|(name, count)| count.is_finite() && *count >= 2.0 && !named(name))
        .collect();
    spares.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(right.0)));

    let best = state.rivals.iter().map(|rival| rival.score).max();
    let mut partners: Vec<(&mirror::StateRival, Vec<&str>)> = state
        .rivals
        .iter()
        .filter(|rival| {
            let kind = board.counterparts.get(&rival.player);
            kind.is_some_and(|kind| kind == "ai") && listens(state, rival)
        })
        .filter(|rival| {
            let kinds = rival.tradeable_luxuries.as_deref().unwrap_or(&[]);
            kinds.iter().any(|name| holds(name) < 1.0)
        })
        .filter(|rival| {
            !orders.iter().any(|order| {
                order.subject == Some(rival.player as i64) && opens_a_session(order.kind)
            })
        })
        .map(|rival| {
            let fits = |name: &&str| {
                room(rival, name) >= 1 && lacks(rival.player as i64, name) != Some(false)
            };
            let fit = spares.iter().map(|(name, _)| *name).filter(fits).collect();
            (rival, fit)
        })
        .collect();
    partners.sort_by_key(|(rival, fit)| (Some(rival.score) == best, fit.len(), rival.player));

    let mut given = BTreeSet::new();
    let mut asks = Vec::new();
    for (rival, fit) in partners {
        let Some(name) = fit.into_iter().find(|name| !given.contains(name)) else {
            continue;
        };
        given.insert(name);
        asks.push(Order {
            kind: "buy",
            subject: Some(rival.player as i64),
            verb: Some(format!("LUXURY_ANY;{name}=1")),
            pos: Some((0, 0)),
        });
    }
    asks
}

fn short_of_the_best_step(city: &mirror::StateCity) -> bool {
    city.amenities >= 0.0
        && city.amenities_needed >= 0.0
        && city.amenities - city.amenities_needed < BEST_STEP
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateCity, StateRival, StateSnapshot};

    fn rival(player: usize, score: i64, sells: &[&str], takes: &[&str]) -> StateRival {
        StateRival {
            player,
            score,
            tradeable_luxuries: Some(sells.iter().map(|name| name.to_string()).collect()),
            our_tradeable_resources: Some(takes.iter().map(|name| (name.to_string(), 1)).collect()),
            ..Default::default()
        }
    }

    /// Two spare kinds, a CIVVIS seat, and three computer players of which
    /// number 5 leads.
    fn table() -> StateSnapshot {
        let mut state = StateSnapshot {
            turn: 100,
            deals: Some(serde_json::json!({
                "v": 1,
                "counterparts": [
                    {"kind": "civvis", "player": 2}, {"kind": "ai", "player": 3},
                    {"kind": "ai", "player": 4}, {"kind": "ai", "player": 5}
                ]
            })),
            luxury_counts: Some(
                [
                    ("RESOURCE_SILK".into(), 2.0),
                    ("RESOURCE_WINE".into(), 3.0),
                    ("RESOURCE_SALT".into(), 1.0),
                ]
                .into(),
            ),
            cities: vec![StateCity {
                amenities: 6.0,
                amenities_needed: 3.0,
                ..Default::default()
            }],
            rivals: vec![
                rival(2, 90, &["RESOURCE_TEA"], &["RESOURCE_WINE"]),
                rival(
                    3,
                    80,
                    &["RESOURCE_TEA"],
                    &["RESOURCE_SILK", "RESOURCE_WINE"],
                ),
                rival(4, 70, &["RESOURCE_DYES"], &["RESOURCE_WINE"]),
                rival(5, 200, &["RESOURCE_FURS"], &["RESOURCE_SILK"]),
            ],
            ..Default::default()
        };
        state.seat.no_trading_gold = Some(true);
        state
    }

    fn swaps(state: &StateSnapshot, orders: &[Order]) -> Vec<(i64, String)> {
        let asks = asks(state, orders, &|_, _| None);
        assert!(asks
            .iter()
            .all(|ask| ask.kind == "buy" && ask.pos == Some((0, 0))));
        let parts = |ask: Order| (ask.subject.unwrap(), ask.verb.unwrap());
        asks.into_iter().map(parts).collect()
    }

    fn swap(player: i64, name: &str) -> (i64, String) {
        (player, format!("LUXURY_ANY;RESOURCE_{name}=1"))
    }

    #[test]
    fn each_computer_player_is_offered_a_different_spare() {
        assert_eq!(swaps(&table(), &[]), [swap(4, "WINE"), swap(3, "SILK")]);
    }

    #[test]
    fn the_leader_gets_a_spare_nobody_else_takes() {
        let mut state = table();
        state.rivals[1].at_war = true;
        assert_eq!(swaps(&state, &[]), [swap(4, "WINE"), swap(5, "SILK")]);
    }

    #[test]
    fn a_player_with_nothing_we_lack_or_a_copy_of_ours_is_not_asked() {
        let mut state = table();
        state.rivals[2].tradeable_luxuries = Some(vec!["RESOURCE_SALT".into()]);
        assert_eq!(swaps(&state, &[]), [swap(3, "WINE"), swap(5, "SILK")]);
        let owns_wine = |player: i64, name: &str| Some(!(player == 3 && name == "RESOURCE_WINE"));
        let asks = asks(&state, &[], &owns_wine);
        assert_eq!(asks.len(), 1);
        assert_eq!(asks[0].verb.as_deref(), Some("LUXURY_ANY;RESOURCE_SILK=1"));
    }

    #[test]
    fn another_order_keeps_its_player_and_its_spare() {
        let order = |kind, subject, verb: &str| Order {
            kind,
            subject: Some(subject),
            verb: Some(verb.into()),
            pos: None,
        };
        let state = table();
        let exchange = order("buy", 4, "LUXURY_ANY;RESOURCE_WINE=1");
        assert_eq!(swaps(&state, &[exchange]), [swap(3, "SILK")]);
        let peace = order("friendship", 3, "PROPOSE");
        assert_eq!(swaps(&state, &[peace]), [swap(4, "WINE"), swap(5, "SILK")]);
    }

    #[test]
    fn a_table_with_gold_an_off_turn_or_content_cities_ask_for_nothing() {
        let mut gold = table();
        gold.seat.no_trading_gold = Some(false);
        let mut luxuries = table();
        luxuries.seat.no_trading_luxuries = Some(true);
        let mut later = table();
        later.turn = 102;
        let mut second_frame = table();
        second_frame.frame = 1;
        let mut content = table();
        content.cities[0].amenities = 8.0;
        let mut solo = table();
        solo.deals = None;
        for state in [gold, luxuries, later, second_frame, content, solo] {
            assert!(swaps(&state, &[]).is_empty());
        }
    }
}
