//! Favor at a Hot Seat table: keep the same hold, reserve, and valuation as
//! every other table while skipping human/CIVVIS counterparts that cannot
//! answer an AI-style Favor ask (`hotseat_deals::drop_human_seat_asks`).

use super::luxury_market::listens;
use super::*;
use civvis::trade_decider::board::DealBoard;

/// The Diplomatic Victory points at which the bank is votes at this table.
/// Hot Seat uses the exact same [`FAVOR_HOLD_DVP`] threshold as every other
/// table instead of keeping Favor sales open to farm AI income.
pub(super) fn hold_dvp(_state: &mirror::StateSnapshot) -> i64 {
    FAVOR_HOLD_DVP
}

/// The players a sale can be asked of, best first by treasury (`rival.gold`),
/// matching non-Hot Seat tables. A person or another CIVVIS seat cannot answer
/// the ask ([`hotseat_deals::drop_human_seat_asks`]), and a computer player
/// inside a denouncement is asked only when nobody else is left.
pub(super) fn buyer<'a>(
    state: &mirror::StateSnapshot,
    rivals: impl Iterator<Item = &'a mirror::StateRival>,
) -> Option<&'a mirror::StateRival> {
    let board = state.deals.as_ref().and_then(DealBoard::from_json);
    let purse = |rival: &mirror::StateRival| {
        if rival.gold.is_finite() {
            rival.gold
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
            let hears = |rival| board.is_none() || listens(state, rival);
            hears(left)
                .cmp(&hears(right))
                .then_with(|| purse(left).total_cmp(&purse(right)))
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
                rival(3, 470.0, 282.0, 2),
                rival(4, 641.0, -13.0, 2),
                rival(5, 117.0, 372.0, 2),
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
    fn a_hot_seat_bank_keeps_standard_reserve_and_picks_richest_ai_treasury() {
        // Below the standard 120-Favor reserve, nothing is sold in Hot Seat either.
        assert_eq!(sale(&table(120.0)).err(), Some("favor_hold:reserve"));
        let sold = sale(&table(180.0)).unwrap();
        // Skips the CIVVIS seat (0) and picks the richest AI treasury (4), selling
        // only the surplus above FAVOR_RESERVE (120).
        assert_eq!(sold.subject, Some(4));
        assert_eq!(sold.verb.as_deref(), Some("FAVOR=60"));
        assert_eq!(sold.pos, Some((120, 0)));
    }

    #[test]
    fn a_player_that_denounced_us_is_asked_last() {
        let mut state = table(180.0);
        state.rivals[2].their_denounce_turn = Some(100);
        assert_eq!(sale(&state).unwrap().subject, Some(3));
        state.rivals[2].their_denounce_turn = Some(1);
        assert_eq!(sale(&state).unwrap().subject, Some(4), "long over");
        state.rivals.remove(3);
        state.rivals.remove(1);
        state.rivals[1].their_denounce_turn = Some(100);
        assert_eq!(sale(&state).unwrap().subject, Some(4), "nobody else");
    }

    #[test]
    fn four_points_hold_the_bank_in_hot_seat_as_elsewhere() {
        let mut rival_at_four = table(300.0);
        rival_at_four.rivals[1].dvp = Some(FAVOR_HOLD_DVP);
        assert_eq!(sale(&rival_at_four).err(), Some("favor_hold:contender"));
        let mut own_at_four = table(300.0);
        own_at_four.dvp = Some(FAVOR_HOLD_DVP);
        assert_eq!(sale(&own_at_four).err(), Some("favor_hold:contender"));
        let mut ladder = table(300.0);
        ladder.deals = None;
        let sold = sale(&ladder).unwrap();
        assert_eq!(sold.subject, Some(0), "the richest treasury");
        assert_eq!(sold.verb.as_deref(), Some("FAVOR=150"));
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
