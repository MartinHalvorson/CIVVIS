//! Favor at a Hot Seat table: when the bank is votes, and who buys the rest.
//!
//! The World Congress hold ([`FAVOR_HOLD_DVP`], four points) was read on Deity
//! ladder games, where a rival's Diplomatic Victory is a common loss. At the
//! Hot Seat tables on record (96 seat-games to turn 120 or later, three CIVVIS
//! seats and three RHAI players) nobody won that way. Some player stood at
//! four points by turn 109 in the median and no RHAI player reached twelve
//! before turn 182, so the hold kept a median 142 Favor idle at turn 100 and
//! 323 at turn 160.
//!
//! RHAI buys Favor out of its income. Game 4, turn 111: 150 Favor for 66 Gold
//! a turn from a rival earning 282; turn 131: 22 Favor for 12 a turn from one
//! earning 536. A rival with 428 Gold banked and an income of -13 answered 150
//! Favor with 20 Gold once.

use super::*;
use civvis::trade_decider::board::DealBoard;

/// Half of the twenty points. From here on the Favor is the vote against the
/// leader, or our own claim, at a Hot Seat table too.
pub(super) const HOTSEAT_FAVOR_HOLD_DVP: i64 = 10;

/// The Diplomatic Victory points at which the bank is votes at this table.
pub(super) fn hold_dvp(state: &mirror::StateSnapshot) -> i64 {
    if state.deals.is_some() {
        HOTSEAT_FAVOR_HOLD_DVP
    } else {
        FAVOR_HOLD_DVP
    }
}

/// The players a sale can be asked of, best first by what they pay out of: the
/// income of a computer player at a Hot Seat table, the treasury elsewhere. A
/// person or another CIVVIS seat cannot answer the ask
/// ([`hotseat_deals::drop_human_seat_asks`]).
pub(super) fn buyer<'a>(
    state: &mirror::StateSnapshot,
    rivals: impl Iterator<Item = &'a mirror::StateRival>,
) -> Option<&'a mirror::StateRival> {
    let board = state.deals.as_ref().and_then(DealBoard::from_json);
    let purse = |rival: &mirror::StateRival| {
        let gold = if board.is_some() {
            rival.gold_per_turn
        } else {
            rival.gold
        };
        if gold.is_finite() {
            gold
        } else {
            0.0
        }
    };
    rivals
        .filter(|rival| {
            !board.as_ref().is_some_and(|board| {
                hotseat_deals::human_counterpart(board, Some(rival.player as i64))
            })
        })
        .max_by(|left, right| {
            purse(left)
                .total_cmp(&purse(right))
                .then_with(|| right.player.cmp(&left.player))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateRival, StateSnapshot};

    const SCIENCE: Option<(&str, Option<&str>)> = Some(("science", Some("science")));

    fn rival(player: usize, gold: f64, gold_per_turn: f64, dvp: i64) -> StateRival {
        StateRival {
            player,
            gold,
            gold_per_turn,
            dvp: Some(dvp),
            ..StateRival::default()
        }
    }

    /// Game 4 of the filmed series, seat 1, a turn on the sale cadence: seats 0
    /// and 2 are CIVVIS, 3 to 5 RHAI.
    fn table(favor: f64) -> StateSnapshot {
        StateSnapshot {
            turn: 111,
            favor: Some(favor),
            gold: 113,
            gold_per_turn: Some(10.0),
            dvp: Some(1),
            deals: Some(serde_json::json!({
                "v": 1,
                "counterparts": [
                    {"kind": "civvis", "player": 0}, {"kind": "civvis", "player": 2},
                    {"kind": "ai", "player": 3}, {"kind": "ai", "player": 4},
                    {"kind": "ai", "player": 5}
                ]
            })),
            rivals: vec![
                rival(0, 900.0, 600.0, 2),
                rival(3, 470.0, 282.0, 4),
                rival(4, 641.0, -13.0, 2),
                rival(5, 117.0, 372.0, 6),
            ],
            ..StateSnapshot::default()
        }
    }

    fn sale(state: &StateSnapshot) -> Result<Order, &'static str> {
        assert_eq!(state.turn % FAVOR_SALE_CADENCE, FAVOR_SALE_PHASE);
        let mut orders = Vec::new();
        match append_favor_sale_order(SCIENCE, state, &mut orders, 2.0) {
            None => Ok(orders.pop().unwrap()),
            Some(why) => Err(why),
        }
    }

    #[test]
    fn a_hot_seat_bank_sells_past_four_points_to_the_best_income() {
        let sold = sale(&table(60.0)).unwrap();
        // Not the CIVVIS seat with the largest income, and not the treasury
        // with nothing coming in.
        assert_eq!(sold.subject, Some(5));
        assert_eq!(sold.verb.as_deref(), Some("FAVOR=40"));
        assert_eq!(sold.pos, Some((80, 0)));
    }

    #[test]
    fn the_same_board_off_hot_seat_holds_its_bank() {
        let mut ladder = table(300.0);
        ladder.deals = None;
        assert_eq!(sale(&ladder).err(), Some("favor_hold:contender"));
        for rival in &mut ladder.rivals {
            rival.dvp = Some(FAVOR_HOLD_DVP - 1);
        }
        let sold = sale(&ladder).unwrap();
        assert_eq!(sold.subject, Some(0), "the richest treasury");
        assert_eq!(sold.verb.as_deref(), Some("FAVOR=150"));
    }

    #[test]
    fn ten_points_make_the_hot_seat_bank_votes_again() {
        let mut rival_near = table(300.0);
        rival_near.rivals[2].dvp = Some(HOTSEAT_FAVOR_HOLD_DVP);
        assert_eq!(sale(&rival_near).err(), Some("favor_hold:contender"));
        let mut own_claim = table(300.0);
        own_claim.dvp = Some(HOTSEAT_FAVOR_HOLD_DVP);
        assert_eq!(sale(&own_claim).err(), Some("favor_hold:contender"));
    }

    #[test]
    fn a_table_with_no_computer_player_has_no_buyer() {
        let mut friends = table(300.0);
        friends.rivals.truncate(1);
        assert_eq!(sale(&friends).err(), Some("favor_hold:no_buyer"));
    }

    #[test]
    fn a_seat_racing_for_diplomacy_keeps_every_point() {
        let mut orders = Vec::new();
        assert_eq!(
            append_favor_sale_order(
                Some(("diplomacy", Some("diplomatic"))),
                &table(300.0),
                &mut orders,
                2.0
            ),
            Some("favor_hold:diplomatic_lane")
        );
    }
}
