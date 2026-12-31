//! Ask the native Quick Deals market for gold on one uncommitted duplicate.
//!
//! A tile on the reconstructed map can be leased out, and an imported copy
//! can count toward amenities without being tradeable. Intersect the host's
//! net stock with its payment column for *each* rival. On the turn after the
//! amenity exchange, keep a transferable spare for barter if we are short.
//! An older exporter has no payment column on this turn and places no order.
//!
//! The same quiet turn, and a second one three turns away, can sell a lot of
//! a strategic resource the army does not need. In 93 six-player live games of 2026-12-20 to 22 the planner's
//! own sale named one rival without reading its column: 215 of 297 asks died
//! in the mod as `nothing_tradeable`, 122 of them while another rival had
//! room for the whole lot, and 16 closed.
//!
//! The luxury takes that second turn when no strategic lot does. In 24 live
//! games of 2026-12-23 and 24, 187 of the 285 market turns with a spare that a
//! rival could take priced nothing, most often because another sale, a
//! friendship or a delegation had the turn. An ask costs nothing: from turn 80
//! a rival bid enough on 18 asks of 33 at Deity and 25 of 34 at Prince, for a
//! median of 180 to 240 and 280 to 325 Gold over 30 turns.

use super::{
    amenity_deficit, Order, LUXURY_BUY_CADENCE, LUXURY_BUY_CEILING_MIN, LUXURY_BUY_PHASE,
    LUXURY_SWAP_2_MIN_DEFICIT, LUXURY_SWAP_DENOUNCE_TURNS,
};
use civvis::ai::BarterSpare;
use civvis::hex::{offset_to_axial, wdistance};
use civvis::mirror::{StateRival, StateSnapshot};

/// One strategic lot, the size the planner's own sale offers.
pub(super) const STRATEGIC_LOT: u32 = 10;
/// The least a strategic lot goes for. Of 161 live answers (2026-12-16 to
/// 22) most were either under a Gold a unit or well above ten: the average
/// lot of Iron or Niter brings as much at this floor as at the book's 200.
pub(super) const STRATEGIC_FLOOR: i32 = 100;
/// A rival with a known city nearer than this to one of ours is not armed.
const STRATEGIC_BUYER_TILES: i32 = 8;
/// What may be sold, best paid first. Oil, Aluminum and Uranium stay home:
/// see `AdvancedAi::military_strategic_deal_allowed`. Horses bring about a
/// quarter of the others' price and go only when nothing else is spare.
pub(super) const STRATEGICS: [&str; 3] = ["RESOURCE_NITER", "RESOURCE_IRON", "RESOURCE_COAL"];
const HORSES: &str = "RESOURCE_HORSES";

/// The first rival to ask, the order's verb and the least it may close at.
pub(super) type Offer = (i64, String, i32);

/// A second quiet turn in each cycle, for the strategics first. The first is
/// often another order's: over eight replayed live games of 2026-12-21 and 22
/// an aid gift, a peace ask or a purchase held it on 25 of the 57 market
/// turns that had a lot of 20 on hand and a buyer, and a luxury took others.
const STRATEGIC_PHASE: u32 = 2;

/// The market's one offer for this turn: a spare luxury first on the turn after
/// the amenity exchange, a strategic lot first on the second turn.
pub(super) fn offer(
    state: &StateSnapshot,
    orders: &[Order],
    spares: &[BarterSpare],
    width: i32,
) -> Option<Offer> {
    if state.seat.no_trading_all == Some(true) || state.seat.no_trading_gold == Some(true) {
        return None;
    }
    let luxury = |phase| {
        if state.seat.no_trading_luxuries == Some(true) {
            return None;
        }
        sale(state, orders, phase).map(|(first, verb)| (first, verb, LUXURY_BUY_CEILING_MIN))
    };
    luxury(LUXURY_BUY_PHASE + 1)
        .or_else(|| {
            if state.seat.no_trading_strategics == Some(true) {
                return None;
            }
            strategic_sale(state, orders, spares, width)
                .map(|(first, verb)| (first, verb, STRATEGIC_FLOOR))
        })
        .or_else(|| luxury(STRATEGIC_PHASE))
}

/// A turn's first frame with no other deal or diplomatic order to share the
/// working deal with.
pub(super) fn quiet(state: &StateSnapshot, orders: &[Order]) -> bool {
    state.frame == 0
        && state.deals.is_none()
        && !orders.iter().any(|order| {
            matches!(
                order.kind,
                "sell"
                    | "buy"
                    | "deal"
                    | "favor_market"
                    | "luxury_market"
                    | "war"
                    | "peace"
                    | "alliance"
                    | "friendship"
                    | "aid_gift"
                    | "delegation"
                    | "denounce"
            )
        })
}

/// A rival that will hear an offer: at peace, with no fresh denouncement.
pub(super) fn listens(state: &StateSnapshot, rival: &StateRival) -> bool {
    let recent = |turn: Option<i64>| {
        turn.is_some_and(|at| at >= 0 && i64::from(state.turn) - at < LUXURY_SWAP_DENOUNCE_TURNS)
    };
    !rival.at_war && !recent(rival.our_denounce_turn) && !recent(rival.their_denounce_turn)
}

/// How much of `name` the host would let us hand this rival, if it said.
pub(super) fn room(rival: &StateRival, name: &str) -> i64 {
    rival
        .our_tradeable_resources
        .as_ref()
        .and_then(|column| column.get(name))
        .copied()
        .unwrap_or(0)
}

/// The rival to ask first and up to four more, starting one further along
/// each time the resource comes round.
fn ask_in_turn(name: &str, buyers: &[usize], turn_about: usize) -> (i64, String) {
    let start = turn_about % buyers.len();
    let others = buyers
        .iter()
        .cycle()
        .skip(start + 1)
        .take((buyers.len() - 1).min(4))
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    (buyers[start] as i64, format!("{name};{others}"))
}

/// One spare luxury, when this turn is `phase` of the deal week.
fn sale(state: &StateSnapshot, orders: &[Order], phase: u32) -> Option<(i64, String)> {
    if state.turn % LUXURY_BUY_CADENCE != phase || !quiet(state, orders) {
        return None;
    }
    let mut lots = Vec::new();
    for (name, &count) in state.luxury_counts.as_ref()? {
        if !count.is_finite() || count < 2.0 || !name.starts_with("RESOURCE_") {
            continue;
        }
        let mut buyers = Vec::new();
        let mut available = 0;
        for rival in state.rivals.iter().filter(|rival| listens(state, rival)) {
            let limit = room(rival, name);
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
    // The second market turn comes first in its week and takes the next lot in
    // line, so with three lots or more neither turn repeats the one before.
    let round = (state.turn / LUXURY_BUY_CADENCE + u32::from(phase == STRATEGIC_PHASE)) as usize;
    let (name, buyers, _) = &lots[round % lots.len()];
    Some(ask_in_turn(name, buyers, round / lots.len()))
}

/// One lot of a strategic held above every need of the army (`spares`, the
/// planner's own barter rule), for the rivals whose column has room for all
/// of it. Never in a duel, where every buyer is the enemy.
fn strategic_sale(
    state: &StateSnapshot,
    orders: &[Order],
    spares: &[BarterSpare],
    width: i32,
) -> Option<(i64, String)> {
    let phase = state.turn % LUXURY_BUY_CADENCE;
    if (phase != LUXURY_BUY_PHASE + 1 && phase != STRATEGIC_PHASE)
        || !quiet(state, orders)
        || state.rivals.len() < 2
    {
        return None;
    }
    let far = |rival: &StateRival| {
        rival.cities.iter().all(|theirs| {
            state.cities.iter().all(|ours| {
                wdistance(
                    offset_to_axial(theirs.x, theirs.y),
                    offset_to_axial(ours.x, ours.y),
                    state.seat.lap(width),
                ) >= STRATEGIC_BUYER_TILES
            })
        })
    };
    let hearers: Vec<&StateRival> = state
        .rivals
        .iter()
        .filter(|rival| listens(state, rival) && far(rival))
        .collect();
    let lot = |name: &'static str| {
        spares
            .iter()
            .find(|spare| !spare.luxury && spare.resource == name)
            .filter(|spare| spare.amount >= STRATEGIC_LOT)?;
        let mut buyers: Vec<usize> = hearers
            .iter()
            .filter(|rival| room(rival, name) >= i64::from(STRATEGIC_LOT))
            .map(|rival| rival.player)
            .collect();
        buyers.sort_unstable();
        buyers.dedup();
        (!buyers.is_empty()).then_some((name, buyers))
    };
    let mut lots: Vec<_> = STRATEGICS.into_iter().filter_map(lot).collect();
    if lots.is_empty() {
        lots.extend(lot(HORSES));
    }
    if lots.is_empty() {
        return None;
    }
    // Two market turns a cycle, each a round of its own.
    let round = (state.turn / (LUXURY_BUY_CADENCE / 2)) as usize;
    let (name, buyers) = &lots[round % lots.len()];
    Some(ask_in_turn(
        &format!("{name}={STRATEGIC_LOT}"),
        buyers,
        round / lots.len(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{StateCity, StateRival};

    const MAIN: u32 = LUXURY_BUY_PHASE + 1;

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
    fn a_market_sale_leaves_no_session_for_a_lab_refill() {
        let mut state = board();
        assert!(quiet(&state, &[]));
        let niter = Order {
            kind: "luxury_market",
            subject: Some(1),
            verb: Some("RESOURCE_NITER=10;2".into()),
            pos: Some((100, 0)),
        };
        assert!(!quiet(&state, &[niter]));
        state.frame = 1;
        assert!(!quiet(&state, &[]));
    }

    #[test]
    fn only_our_current_payment_column_can_release_a_spare() {
        let mut state = board();
        assert_eq!(sale(&state, &[], MAIN), Some((2, "RESOURCE_SILK;5".into())));
        state.rivals[0].our_tradeable_resources = None;
        assert_eq!(sale(&state, &[], MAIN), Some((2, "RESOURCE_SILK;".into())));
        state.rivals[1] = buyer(2, 0);
        assert_eq!(sale(&state, &[], MAIN), None);
        state.rivals[1] = buyer(2, 1);
        for n in [0.0, 1.0, 1.5, f64::NAN, f64::INFINITY] {
            state.luxury_counts = Some([("RESOURCE_SILK".into(), n)].into());
            assert_eq!(sale(&state, &[], MAIN), None);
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
        assert_eq!(sale(&state, &[], MAIN), None);
        state.luxury_counts = Some([("RESOURCE_SILK".into(), 3.0)].into());
        assert!(sale(&state, &[], MAIN).is_some());
        state.rivals[1] = buyer(2, 1);
        assert_eq!(
            sale(&state, &[], MAIN),
            None,
            "one offer repeated by two buyers"
        );
        state
            .luxury_counts
            .as_mut()
            .unwrap()
            .insert("RESOURCE_SALT".into(), 2.0);
        assert_eq!(sale(&state, &[], MAIN), None, "the salt is imported");
        state.rivals[1]
            .our_tradeable_resources
            .as_mut()
            .unwrap()
            .insert("RESOURCE_SALT".into(), 1);
        assert_eq!(sale(&state, &[], MAIN).unwrap().1, "RESOURCE_SALT;");
        state.turn += 6;
        assert!(sale(&state, &[], MAIN)
            .unwrap()
            .1
            .starts_with("RESOURCE_SILK;"));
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
            assert_eq!(sale(&state, &[prior], MAIN), None);
        }
        state.rivals[0].at_war = true;
        state.rivals[1].our_denounce_turn = Some(52);
        assert_eq!(sale(&state, &[], MAIN), None);
        state.rivals[1].our_denounce_turn = Some(-1);
        state.rivals[1].their_denounce_turn = Some(52);
        assert_eq!(sale(&state, &[], MAIN), None);
        state.rivals[1].their_denounce_turn = Some(1);
        assert!(sale(&state, &[], MAIN).is_some());
        state.turn = 52;
        assert_eq!(sale(&state, &[], MAIN), None);
        state.turn = 53;
        state.frame = 1;
        assert_eq!(sale(&state, &[], MAIN), None);
        state.frame = 0;
        state.deals = Some(serde_json::json!({}));
        assert_eq!(sale(&state, &[], MAIN), None);
    }
    fn spare(name: &str, amount: u32) -> BarterSpare {
        BarterSpare {
            resource: name.into(),
            resource_id: name.trim_start_matches("RESOURCE_").to_lowercase(),
            amount,
            luxury: false,
        }
    }

    fn city(x: i32, y: i32) -> StateCity {
        StateCity {
            x,
            y,
            ..Default::default()
        }
    }

    /// Turn 59 is the turn after an amenity exchange, turn 62 the second
    /// market turn.
    fn armoury() -> StateSnapshot {
        let taker = |player: usize, room: &[(&str, i64)], at: (i32, i32)| StateRival {
            player,
            our_tradeable_resources: Some(
                room.iter()
                    .map(|(name, limit)| (name.to_string(), *limit))
                    .collect(),
            ),
            cities: vec![city(at.0, at.1)],
            ..Default::default()
        };
        StateSnapshot {
            turn: 59,
            cities: vec![city(10, 10)],
            rivals: vec![
                taker(3, &[("RESOURCE_IRON", 30)], (30, 10)),
                taker(1, &[("RESOURCE_HORSES", 30)], (10, 30)),
                taker(4, &[("RESOURCE_IRON", 10), ("RESOURCE_NITER", 9)], (40, 12)),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_second_market_turn_sells_a_luxury_when_no_strategic_lot_does() {
        let mut state = armoury();
        state.turn = 62;
        state.luxury_counts = Some(
            [
                ("RESOURCE_SALT".into(), 2.0),
                ("RESOURCE_SILK".into(), 2.0),
                ("RESOURCE_TEA".into(), 2.0),
            ]
            .into(),
        );
        for name in ["RESOURCE_SALT", "RESOURCE_SILK", "RESOURCE_TEA"] {
            state.rivals[0]
                .our_tradeable_resources
                .as_mut()
                .unwrap()
                .insert(name.into(), 1);
        }
        let iron = [spare("RESOURCE_IRON", 10)];
        assert_eq!(
            offer(&state, &[], &iron, 80).unwrap().1,
            "RESOURCE_IRON=10;4",
            "a strategic lot keeps the turn"
        );
        let mut asked = Vec::new();
        for turn in [59, 62, 65] {
            state.turn = turn;
            let (first, verb, floor) = offer(&state, &[], &[], 80).unwrap();
            assert_eq!((first, floor), (3, LUXURY_BUY_CEILING_MIN));
            asked.push(verb);
        }
        assert_eq!(
            asked,
            ["RESOURCE_SALT;", "RESOURCE_TEA;", "RESOURCE_SILK;"],
            "three market turns in a row, three luxuries"
        );
        for turn in [60, 61, 63, 64] {
            state.turn = turn;
            assert_eq!(offer(&state, &[], &[], 80), None);
        }
        state.turn = 62;
        let busy = Order {
            kind: "friendship",
            subject: Some(4),
            verb: None,
            pos: None,
        };
        assert_eq!(offer(&state, &[busy], &[], 80), None);
    }

    #[test]
    fn a_strategic_lot_goes_to_every_rival_with_room_for_it() {
        let state = armoury();
        let iron = [spare("RESOURCE_IRON", 10), spare("RESOURCE_NITER", 40)];
        assert_eq!(
            offer(&state, &[], &iron, 80),
            Some((4, "RESOURCE_IRON=10;3".into(), STRATEGIC_FLOOR)),
            "nobody has room for ten Niter, and rival 1 none for Iron"
        );
        let mut later = state.clone();
        for turn in [57, 58, 60, 61] {
            later.turn = turn;
            assert_eq!(offer(&later, &[], &iron, 80), None);
        }
        later.turn = 62;
        assert_eq!(
            offer(&later, &[], &iron, 80).unwrap().1,
            "RESOURCE_IRON=10;4",
            "the other buyer is asked first next time"
        );
        assert_eq!(
            offer(&state, &[], &[spare("RESOURCE_IRON", 9)], 80),
            None,
            "a part lot is the army's"
        );
        let mut luxury = spare("RESOURCE_IRON", 10);
        luxury.luxury = true;
        assert_eq!(offer(&state, &[], &[luxury], 80), None);
        assert_eq!(offer(&state, &[], &[spare("RESOURCE_OIL", 50)], 80), None);
        let busy = Order {
            kind: "peace",
            subject: Some(4),
            verb: None,
            pos: None,
        };
        assert_eq!(offer(&state, &[busy], &iron, 80), None);
    }

    #[test]
    fn horses_wait_until_nothing_better_is_spare() {
        let state = armoury();
        let both = [spare("RESOURCE_HORSES", 30), spare("RESOURCE_IRON", 30)];
        assert!(offer(&state, &[], &both, 80).unwrap().1.contains("IRON"));
        assert_eq!(
            offer(&state, &[], &both[..1], 80),
            Some((1, "RESOURCE_HORSES=10;".into(), STRATEGIC_FLOOR))
        );
    }

    #[test]
    fn a_neighbour_an_enemy_and_a_duel_rival_are_never_armed() {
        let iron = [spare("RESOURCE_IRON", 30)];
        let mut state = armoury();
        state.rivals[0].cities.push(city(17, 10));
        assert_eq!(
            offer(&state, &[], &iron, 80).unwrap().1,
            "RESOURCE_IRON=10;",
            "rival 3 has settled seven tiles away"
        );
        state.rivals[2].cities = vec![city(77, 10)];
        assert_eq!(
            offer(&state, &[], &iron, 74),
            None,
            "seven tiles away across the edge of the map"
        );
        state.seat.walled = true;
        assert_eq!(
            offer(&state, &[], &iron, 74).unwrap().0,
            4,
            "and far away where the map ends at that edge"
        );
        state.seat.walled = false;
        state.rivals[2].cities.clear();
        assert_eq!(offer(&state, &[], &iron, 80).unwrap().0, 4, "not yet found");
        state.rivals[2].at_war = true;
        assert_eq!(offer(&state, &[], &iron, 80), None);
        let mut duel = armoury();
        duel.rivals.truncate(1);
        assert_eq!(offer(&duel, &[], &iron, 80), None);
    }

    #[test]
    fn a_luxury_goes_first_and_a_strategic_lot_first_on_the_second_turn() {
        let mut state = armoury();
        state.luxury_counts = Some([("RESOURCE_SILK".into(), 2.0)].into());
        state.rivals[1]
            .our_tradeable_resources
            .as_mut()
            .unwrap()
            .insert("RESOURCE_SILK".into(), 1);
        let iron = [spare("RESOURCE_IRON", 30)];
        let first = offer(&state, &[], &iron, 80).unwrap();
        assert_eq!((first.1.as_str(), first.2), ("RESOURCE_SILK;", 50));
        state.turn = 62;
        let second = offer(&state, &[], &iron, 80).unwrap();
        assert_eq!((second.1.as_str(), second.2), ("RESOURCE_IRON=10;4", 100));
    }
}
