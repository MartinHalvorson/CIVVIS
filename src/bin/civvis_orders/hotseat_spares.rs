//! Spare resources at a Hot Seat table: one lot to each computer player that
//! can pay for it.
//!
//! The Quick Deals market ([`super::luxury_market`]) is closed there, and the
//! amenity exchange asks one rival a week. From turn 90 a third of the
//! recorded market turns still held a second copy of a luxury, or ten of a
//! strategic resource, that an RHAI player at peace had room for.
//!
//! RHAI pays out of its income. For one luxury, 43 answers from players
//! earning under sixty Gold a turn had a median of 7 Gold over the thirty
//! turns, and the five from players earning 60 to 150 a median of 120. Under
//! that income the Amenities help the buyer more than the Gold helps us.

use super::luxury_market::{listens, room, STRATEGICS, STRATEGIC_FLOOR, STRATEGIC_LOT};
use super::*;
use civvis::ai::BarterSpare;
use civvis::trade_decider::board::DealBoard;
use std::collections::BTreeSet;

#[path = "hotseat_spares/swaps.rs"]
pub(super) mod swaps;

/// The turn of the six-turn deal week for these asks: the mod refuses a sale to
/// a rival that heard one less than three turns ago (`TradeRetryTurns`), and
/// the Favor sale goes to the same best earner on turn 3 ([`FAVOR_SALE_PHASE`]).
/// The mod exports what a computer player can take on this turn for it.
const PHASE: u32 = 0;
/// The Gold a turn from which a computer player is asked.
const BUYER_INCOME: f64 = 60.0;

/// This turn's asks: at most one for each computer player, the best income
/// first, and each resource once. A rival or a resource that another order of
/// the batch names is left alone.
pub(super) fn asks(
    state: &mirror::StateSnapshot,
    orders: &[Order],
    spares: &[BarterSpare],
) -> Vec<Order> {
    if state.seat.no_trading_all == Some(true) || state.seat.no_trading_gold == Some(true) {
        return Vec::new();
    }
    let Some(board) = state.deals.as_ref().and_then(DealBoard::from_json) else {
        return Vec::new();
    };
    if state.frame != 0 || state.turn % LUXURY_BUY_CADENCE != PHASE {
        return Vec::new();
    }
    let mut buyers: Vec<_> = state
        .rivals
        .iter()
        .filter(|rival| {
            board
                .counterparts
                .get(&rival.player)
                .is_some_and(|kind| kind == "ai")
                && rival.gold_per_turn.is_finite()
                && rival.gold_per_turn >= BUYER_INCOME
                && listens(state, rival)
                && !orders.iter().any(|order| {
                    order.subject == Some(rival.player as i64) && opens_a_session(order.kind)
                })
        })
        .collect();
    buyers.sort_by(|left, right| {
        right
            .gold_per_turn
            .total_cmp(&left.gold_per_turn)
            .then_with(|| left.player.cmp(&right.player))
    });
    // A city short of Amenities needs the last transferable spare for barter.
    let keep = if amenity_deficit(state) >= LUXURY_SWAP_2_MIN_DEFICIT {
        3.0
    } else {
        2.0
    };
    let mut lots: Vec<(&str, i32, i32)> = if state.seat.no_trading_luxuries == Some(true) {
        Vec::new()
    } else {
        state
            .luxury_counts
            .iter()
            .flatten()
            .filter(|(name, count)| {
                count.is_finite() && **count >= keep && name.starts_with("RESOURCE_")
            })
            .map(|(name, _)| (name.as_str(), 1, LUXURY_BUY_CEILING_MIN))
            .collect()
    };
    if state.seat.no_trading_strategics != Some(true) {
        lots.extend(
            STRATEGICS
                .into_iter()
                .filter(|name| {
                    spares.iter().any(|spare| {
                        !spare.luxury && spare.resource == *name && spare.amount >= STRATEGIC_LOT
                    })
                })
                .map(|name| (name, STRATEGIC_LOT as i32, STRATEGIC_FLOOR)),
        );
    }
    let mut sold: BTreeSet<&str> = lots
        .iter()
        .map(|(name, ..)| *name)
        .filter(|name| {
            orders.iter().any(|order| {
                matches!(order.kind, "sell" | "buy" | "deal")
                    && order
                        .verb
                        .as_deref()
                        .is_some_and(|verb| verb.contains(name))
            })
        })
        .collect();
    let mut asks = Vec::new();
    for buyer in buyers {
        let Some((name, amount, floor)) = lots.iter().copied().find(|(name, amount, _)| {
            !sold.contains(name) && room(buyer, name) >= i64::from(*amount)
        }) else {
            continue;
        };
        sold.insert(name);
        asks.push(Order {
            kind: "sell",
            subject: Some(buyer.player as i64),
            verb: Some(format!("{name}={amount}")),
            pos: Some((floor, 0)),
        });
    }
    asks
}

/// An order that opens a deal or a session with the rival it names.
fn opens_a_session(kind: &str) -> bool {
    matches!(
        kind,
        "sell"
            | "buy"
            | "deal"
            | "favor_market"
            | "war"
            | "peace"
            | "alliance"
            | "friendship"
            | "aid_gift"
            | "delegation"
            | "denounce"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateCity, StateRival, StateSnapshot};

    fn rival(player: usize, income: f64, room: &[(&str, i64)]) -> StateRival {
        StateRival {
            player,
            gold_per_turn: income,
            our_tradeable_resources: Some(
                room.iter()
                    .map(|(name, limit)| (name.to_string(), *limit))
                    .collect(),
            ),
            ..Default::default()
        }
    }

    /// Seat 1 at a table with CIVVIS in seats 0 and 2 and RHAI in 3 to 5.
    fn table() -> StateSnapshot {
        let room = [("RESOURCE_SILK", 1), ("RESOURCE_WINE", 2)];
        StateSnapshot {
            turn: 102,
            deals: Some(serde_json::json!({
                "v": 1,
                "counterparts": [
                    {"kind": "civvis", "player": 0}, {"kind": "civvis", "player": 2},
                    {"kind": "ai", "player": 3}, {"kind": "ai", "player": 4},
                    {"kind": "ai", "player": 5}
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
            rivals: vec![
                rival(0, 400.0, &room),
                rival(3, 90.0, &room),
                rival(4, 250.0, &room),
                rival(5, 12.0, &room),
            ],
            ..Default::default()
        }
    }

    fn niter(amount: u32) -> BarterSpare {
        BarterSpare {
            resource: "RESOURCE_NITER".into(),
            resource_id: "niter".into(),
            amount,
            luxury: false,
        }
    }

    fn named(orders: &[Order]) -> Vec<(i64, &str, i32)> {
        orders
            .iter()
            .map(|order| {
                assert_eq!(order.kind, "sell");
                (
                    order.subject.unwrap(),
                    order.verb.as_deref().unwrap(),
                    order.pos.unwrap().0,
                )
            })
            .collect()
    }

    #[test]
    fn each_paying_computer_player_is_asked_for_a_different_spare() {
        assert_eq!(
            named(&asks(&table(), &[], &[])),
            [(4, "RESOURCE_SILK=1", 50), (3, "RESOURCE_WINE=1", 50)],
            "the CIVVIS seat and the player earning twelve are not asked"
        );
    }

    #[test]
    fn a_strategic_lot_goes_only_where_the_whole_lot_fits() {
        let mut state = table();
        state.luxury_counts = None;
        state.rivals[1] = rival(3, 90.0, &[("RESOURCE_NITER", 10)]);
        state.rivals[2] = rival(4, 250.0, &[("RESOURCE_NITER", 9)]);
        assert_eq!(
            named(&asks(&state, &[], &[niter(10)])),
            [(3, "RESOURCE_NITER=10", 100)]
        );
        assert!(asks(&state, &[], &[niter(9)]).is_empty());
        assert!(asks(&state, &[], &[]).is_empty());
    }

    #[test]
    fn an_order_already_in_the_batch_keeps_its_rival_and_its_resource() {
        let order = |kind, subject, verb: &str| Order {
            kind,
            subject: Some(subject),
            verb: Some(verb.into()),
            pos: None,
        };
        let state = table();
        let swap = order("buy", 4, "RESOURCE_TEA=1;RESOURCE_SILK=1");
        assert_eq!(
            named(&asks(&state, &[swap], &[])),
            [(3, "RESOURCE_WINE=1", 50)]
        );
        let war = order("war", 3, "SURPRISE");
        assert_eq!(
            named(&asks(&state, &[war], &[])),
            [(4, "RESOURCE_SILK=1", 50)]
        );
        let city = order("produce", 4, "UNIT_BUILDER");
        assert_eq!(asks(&state, &[city], &[]).len(), 2);
    }

    #[test]
    fn a_short_city_keeps_the_last_transferable_spare() {
        let mut state = table();
        state.cities.push(StateCity {
            amenities: 1.0,
            amenities_needed: 1.0 + LUXURY_SWAP_2_MIN_DEFICIT,
            ..Default::default()
        });
        assert_eq!(named(&asks(&state, &[], &[])), [(4, "RESOURCE_WINE=1", 50)]);
    }

    #[test]
    fn nothing_is_asked_at_war_off_the_opening_frame_or_off_a_hot_seat_table() {
        let mut state = table();
        state.rivals[2].at_war = true;
        assert_eq!(named(&asks(&state, &[], &[])), [(3, "RESOURCE_SILK=1", 50)]);
        state.rivals[1].our_tradeable_resources = None;
        assert!(asks(&state, &[], &[]).is_empty(), "no payment column");
        let mut later = table();
        later.frame = 1;
        assert!(asks(&later, &[], &[]).is_empty());
        let mut swap_turn = table();
        swap_turn.turn = 100;
        assert!(asks(&swap_turn, &[], &[]).is_empty(), "the exchange's turn");
        let mut solo = table();
        solo.deals = None;
        assert!(asks(&solo, &[], &[]).is_empty());
    }
}
