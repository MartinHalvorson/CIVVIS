//! Ask the native Quick Deals market for gold on one uncommitted duplicate.
//!
//! A tile on the reconstructed map can be leased out, and an imported copy
//! can count toward amenities without being tradeable. Intersect the host's
//! net stock with its payment column for *each* rival. On the turn after the
//! amenity exchange, keep a transferable spare for barter if we are short.
//! An older exporter has no payment column on this turn and places no order.

use super::{
    amenity_deficit, Order, LUXURY_BUY_CADENCE, LUXURY_BUY_PHASE, LUXURY_SWAP_2_MIN_DEFICIT,
    LUXURY_SWAP_DENOUNCE_TURNS,
};
use civvis::mirror::StateSnapshot;

pub(super) fn sale(state: &StateSnapshot, orders: &[Order]) -> Option<(i64, String)> {
    if state.frame != 0
        || state.turn % LUXURY_BUY_CADENCE != LUXURY_BUY_PHASE + 1
        || state.deals.is_some()
        || orders.iter().any(|order| {
            matches!(
                order.kind,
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
        })
    {
        return None;
    }
    let recent = |turn: Option<i64>| {
        turn.is_some_and(|at| at >= 0 && i64::from(state.turn) - at < LUXURY_SWAP_DENOUNCE_TURNS)
    };
    let mut lots = Vec::new();
    for (name, &count) in state.luxury_counts.as_ref()? {
        if !count.is_finite() || count < 2.0 || !name.starts_with("RESOURCE_") {
            continue;
        }
        let mut buyers = Vec::new();
        let mut available = 0;
        for rival in &state.rivals {
            if rival.at_war || recent(rival.our_denounce_turn) || recent(rival.their_denounce_turn)
            {
                continue;
            }
            let Some(&limit) = rival
                .our_tradeable_resources
                .as_ref()
                .and_then(|r| r.get(name))
            else {
                continue;
            };
            if limit > 0 {
                // Every row quotes the same stock. Never add them together.
                available = available.max(limit);
                buyers.push(rival.player);
            }
        }
        if !buyers.is_empty() {
            buyers.sort_unstable();
            buyers.dedup();
            lots.push((name, buyers, count >= 3.0 && available >= 2));
        }
    }
    if lots.is_empty()
        || (lots.len() == 1 && !lots[0].2 && amenity_deficit(state) >= LUXURY_SWAP_2_MIN_DEFICIT)
    {
        return None;
    }

    // Give a refused resource and the buyers beyond the five-session cap
    // another chance without continually asking the same first five.
    let round = (state.turn / LUXURY_BUY_CADENCE) as usize;
    let (name, buyers, _) = &lots[round % lots.len()];
    let start = (round / lots.len()) % buyers.len();
    let others = buyers
        .iter()
        .cycle()
        .skip(start + 1)
        .take((buyers.len() - 1).min(4))
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Some((buyers[start] as i64, format!("{name};{others}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateCity, StateRival};

    fn buyer(player: usize, limit: i64) -> StateRival {
        StateRival {
            player,
            our_tradeable_resources: Some([("RESOURCE_SILK".into(), limit)].into()),
            ..Default::default()
        }
    }

    fn board() -> StateSnapshot {
        StateSnapshot {
            turn: 53,
            luxury_counts: Some([("RESOURCE_SILK".into(), 2.0)].into()),
            rivals: vec![buyer(5, 1), buyer(2, 2)],
            ..Default::default()
        }
    }

    #[test]
    fn only_our_current_payment_column_can_release_a_spare() {
        let mut state = board();
        assert_eq!(sale(&state, &[]), Some((2, "RESOURCE_SILK;5".into())));
        state.rivals[0].our_tradeable_resources = None;
        assert_eq!(sale(&state, &[]), Some((2, "RESOURCE_SILK;".into())));
        state.rivals[1] = buyer(2, 0);
        assert_eq!(sale(&state, &[]), None);
        state.rivals[1] = buyer(2, 1);
        for n in [0.0, 1.0, 1.5, f64::NAN, f64::INFINITY] {
            state.luxury_counts = Some([("RESOURCE_SILK".into(), n)].into());
            assert_eq!(sale(&state, &[]), None);
        }
    }

    #[test]
    fn preserve_one_transferable_spare_for_a_short_city() {
        let mut state = board();
        state.cities.push(StateCity {
            amenities: 1.0,
            amenities_needed: 2.0,
            ..Default::default()
        });
        assert_eq!(sale(&state, &[]), None);
        state.luxury_counts = Some([("RESOURCE_SILK".into(), 3.0)].into());
        assert!(sale(&state, &[]).is_some());
        state.rivals[1] = buyer(2, 1);
        assert_eq!(sale(&state, &[]), None, "one offer repeated by two buyers");
        state
            .luxury_counts
            .as_mut()
            .unwrap()
            .insert("RESOURCE_SALT".into(), 2.0);
        assert_eq!(sale(&state, &[]), None, "the salt is imported");
        state.rivals[1]
            .our_tradeable_resources
            .as_mut()
            .unwrap()
            .insert("RESOURCE_SALT".into(), 1);
        assert_eq!(sale(&state, &[]).unwrap().1, "RESOURCE_SALT;");
        state.turn += 6;
        assert!(sale(&state, &[]).unwrap().1.starts_with("RESOURCE_SILK;"));
    }

    #[test]
    fn keep_the_session_clear_and_skip_unavailable_buyers() {
        let mut state = board();
        for kind in [
            "buy",
            "sell",
            "deal",
            "war",
            "peace",
            "friendship",
            "delegation",
            "denounce",
            "alliance",
            "favor_market",
            "aid_gift",
        ] {
            let prior = Order {
                kind,
                subject: Some(4),
                verb: None,
                pos: None,
            };
            assert_eq!(sale(&state, &[prior]), None);
        }
        state.rivals[0].at_war = true;
        state.rivals[1].our_denounce_turn = Some(52);
        assert_eq!(sale(&state, &[]), None);
        state.rivals[1].our_denounce_turn = Some(-1);
        state.rivals[1].their_denounce_turn = Some(52);
        assert_eq!(sale(&state, &[]), None);
        state.rivals[1].their_denounce_turn = Some(1);
        assert!(sale(&state, &[]).is_some());
        state.turn = 52;
        assert_eq!(sale(&state, &[]), None);
        state.turn = 53;
        state.frame = 1;
        assert_eq!(sale(&state, &[]), None);
        state.frame = 0;
        state.deals = Some(serde_json::json!({}));
        assert_eq!(sale(&state, &[]), None);
    }
}
