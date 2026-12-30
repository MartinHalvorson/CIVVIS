//! What the seat trades with its rivals beside resources: Favor, passage over
//! a border, its captured Spies, and a warmer opinion.
//!
//! Each deal adds at most one order to the batch, or says in the note why it
//! held when the reason is worth a glance.

use super::*;
use civvis::ai::AdvancedAi;

/// The plan's strategy and the victory it is aimed at.
type Plan<'a> = Option<(&'a str, Option<&'a str>)>;

/// Favor sold when the plan has no use for it, and bought when a session of
/// the World Congress is at hand and the bank is short.
pub(super) fn favor(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    plan: Plan,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    let held = hold_planner_favor_sales(plan, state, orders);
    note_bits.push_count("favor_hold:planner_sales_dropped", held);
    let value = mirror_state.game.favor_gold_value(0);
    match append_favor_sale_order(plan, state, orders, value) {
        None => note_bits.push("favor_sale=1".to_string()),
        // A bank sitting on a plan that would sell it, with nobody to sell to.
        Some(why @ ("favor_hold:no_buyer" | "favor_hold:contender")) => {
            note_bits.push(why.to_string())
        }
        Some(_) => {}
    }
    match append_favor_buy_order(ai.favor_bought_before_congress_enabled(), state, orders) {
        None => note_bits.push("favor_buy=1".to_string()),
        // A session at hand and a bank short of it, with the treasury or the
        // sellers missing.
        Some(why @ ("favor_buy_hold:treasury" | "favor_buy_hold:no_seller")) => {
            note_bits.push(why.to_string())
        }
        Some(_) => {}
    }
}

/// Open borders, for the Culture lane's rock bands first, else for the
/// explorers standing at a sealed border.
pub(super) fn passage(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    snapshot: &mirror::Snapshot,
    state: &mirror::StateSnapshot,
    plan: Plan,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    let game = &mirror_state.game;
    let book = game.passage_gold_value(0);
    // `find-the-capital`: passage to a rival whose needed original capital
    // we have never seen is worth more than the tourism book (28 Gold for a
    // seat with no tourism, under the lane's 30 Gold minimum ask). See
    // `AdvancedAi::find_the_capital_passage_gold`.
    let value = |seat: usize| {
        ai.find_the_capital_passage_gold(game, 0, seat)
            .map_or(book, |floor| book.max(floor))
    };
    // The planner's own purchase goes out at the book's price, and then holds
    // this lane back from the same rival. Live civvis-t12-20261229T014207Z
    // offered the coming Science winner 28 Gold from turn 106 to 121, each
    // time against a quote of 69 to 100.
    let seats = mirror::host_major_seat_map(state, mirror::modeled_major_player_count(game));
    raise_passage_ceilings(state.gold, orders, |host| {
        ai.find_the_capital_passage_gold(game, 0, *seats.get(&host)?)
    });
    let mut targets =
        border_buy_exploration_targets(snapshot, state, game, &game.sealed_border_owners);
    // `unseen-capital-is-unseen`: the lane asks one rival a cadence, the one
    // with the most explorers at its border, and a rival the book prices
    // under the 30 Gold minimum ask can only ever hold. Keep the rivals it
    // would ask, so a rival whose capital we have never seen is not starved
    // by one whose capital we know: G120134Z t121 held on Babylon's 28 Gold
    // book with 314 Gold in the bank while France, the culture winner, was
    // never seen.
    if ai.unseen_capital_is_unseen() {
        targets.retain(|seat, _| value(*seat) >= BORDER_BUY_CEILING_MIN as f64);
    }
    // `passage-waits-past-the-opening`: this lane buys no passage before
    // Online turn 80 either, nor after it from a rival over 1.5x our military;
    // one journal line per target on the turns the lane would ask. See
    // `AdvancedAi::passage_hold`.
    if ai.passage_waits_past_the_opening_enabled() {
        let asking = state.turn % BORDER_BUY_CADENCE == BORDER_BUY_PHASE;
        targets.retain(|seat, _| !ai.passage_withheld_on_the_bridge(game, 0, *seat, asking));
    }
    let races_culture =
        plan.is_some_and(|(_, lane)| lane == Some("culture")) && game.victory_conditions.culture;
    if races_culture {
        let open_to_passage = |host| {
            mirror::host_major_seat_map(state, mirror::modeled_major_player_count(game))
                .get(&host)
                .is_some_and(|seat| ai.passage_hold(game, 0, *seat).is_none())
        };
        if let Some(host) =
            native_band_passage::append_order(snapshot, state, orders, book, open_to_passage)
        {
            note_bits.push(format!("band_passage={host}"));
            return;
        }
    }
    match append_border_buy_order(&game.sealed_border_owners, &targets, state, orders, &value) {
        None => note_bits.push("border_buy=1".to_string()),
        // Something is wrong on the ground: a seal standing while the treasury
        // cannot meet the minimum ask, or while another deal holds the same
        // rival's working deal.
        Some(why @ ("border_buy_hold:treasury" | "border_buy_hold:deal_in_flight")) => {
            note_bits.push(why.to_string())
        }
        Some(_) => {}
    }
}

/// Lift the ceiling of each passage purchase in the batch to what the passage
/// to that rival is worth to us, as far as the treasury carries it.
pub(super) fn raise_passage_ceilings(
    gold: i64,
    orders: &mut [Order],
    worth: impl Fn(usize) -> Option<f64>,
) {
    let affordable = (gold - BORDER_BUY_GOLD_RESERVE).min(BORDER_BUY_CEILING_MAX as i64) as i32;
    for order in orders {
        if order.kind != "buy" || order.verb.as_deref() != Some("OPEN_BORDERS") {
            continue;
        }
        let host = order.subject.and_then(|host| usize::try_from(host).ok());
        if let (Some((ceiling, _)), Some(worth)) = (order.pos.as_mut(), host.and_then(&worth)) {
            *ceiling = (worth.ceil() as i32).min(affordable).max(*ceiling);
        }
    }
}

/// `captives-come-home`: our captured Spies bought back while the network is
/// short of its slots. See `append_captive_ransom_order`.
pub(super) fn captives(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    plan: Plan,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    if !ai.captives_come_home_enabled() {
        return;
    }
    let spies = state
        .units
        .iter()
        .filter(|unit| unit.kind == "UNIT_SPY")
        .count();
    let capacity = state.spy_capacity.unwrap_or(0).max(0) as usize;
    if !ai.captives_come_home_wanted(&mirror_state.game, 0, spies, capacity) {
        return;
    }
    let favor = ai
        .captives_come_home_pays_favor()
        .then(|| ransom_favor(state, plan))
        .flatten();
    match append_captive_ransom_order(state, orders, favor) {
        None => note_bits.push("captive_ransom=1".to_string()),
        Some("ransom_hold:no_captor") => {}
        Some(why) => note_bits.push(why.to_string()),
    }
}

/// `captives-come-home-2`: the Favor a ransom may offer beside the Gold. A bank
/// held for Congress keeps a vote reserve; a rival near a Diplomatic Victory,
/// or a seat racing Diplomacy itself, keeps all of it.
fn ransom_favor(state: &mirror::StateSnapshot, plan: Plan) -> Option<u32> {
    let rival_near_victory = state
        .rivals
        .iter()
        .any(|rival| rival.dvp.unwrap_or(0) >= RANSOM_FAVOR_DVP_CEILING);
    if rival_near_victory || plan_races_diplomacy(plan) {
        return None;
    }
    let reserve = if favor_banked_for_votes(state) {
        RANSOM_FAVOR_VOTE_RESERVE
    } else {
        RANSOM_FAVOR_RESERVE
    };
    let spare = state.favor.unwrap_or(0.0).floor() as i64 - reserve;
    (spare >= RANSOM_FAVOR_MIN).then(|| spare.min(RANSOM_FAVOR_CAP) as u32)
}

/// Gold that warms a neighbour until it can be asked for a friendship, for a
/// seat whose board does not carry the host's own price (`friend_price`).
pub(super) fn tributes(
    ai: &AdvancedAi,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    // `tribute-and-friendship-land`: a point of opinion at what Gold buys in
    // the world's era.
    let gold_per_point = ai
        .tribute_gold_per_point(state.world_era)
        .unwrap_or(TRIBUTE_GOLD_PER_POINT);
    // `tribute-buys-the-friendship`: the strongest neighbour at peace, while it
    // is too cold for the friendship ask. See `append_tribute_order`.
    if ai.tribute_buys_the_friendship_enabled() {
        let past_the_line = ai.tribute_aims_past_the_line();
        match append_tribute_order_priced(state, orders, past_the_line, gold_per_point) {
            None => note_bits.push("tribute=1".to_string()),
            Some(why @ ("tribute_hold:treasury" | "tribute_hold:deal_in_flight")) => {
                note_bits.push(why.to_string())
            }
            Some(_) => {}
        }
    }
    // `tribute-warms-the-neighbour`: the nearest stronger neighbour. See
    // `append_neighbour_tribute_order`.
    if ai.tribute_warms_the_neighbour_enabled() {
        match append_neighbour_tribute_order_priced(state, orders, gold_per_point) {
            None => note_bits.push("neighbour_tribute=1".to_string()),
            Some("neighbour_tribute_hold:no_neighbour") => {}
            Some(why) => note_bits.push(why.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror::{StateOpinionModifier, StateRival, StateSnapshot};

    const SCIENCE: Plan<'static> = Some(("science", Some("science")));

    #[test]
    fn a_ransom_leaves_the_votes_their_favor() {
        let bank = |favor: f64, rival_dvp: i64| StateSnapshot {
            favor: Some(favor),
            rivals: vec![StateRival {
                dvp: Some(rival_dvp),
                ..StateRival::default()
            }],
            ..StateSnapshot::default()
        };
        assert_eq!(ransom_favor(&bank(100.0, 0), SCIENCE), Some(70));
        assert_eq!(ransom_favor(&bank(49.0, 0), SCIENCE), None, "too little");
        assert_eq!(ransom_favor(&bank(900.0, 0), SCIENCE), Some(150), "capped");
        // A rival whose points hold the bank for Congress, then one near the win.
        let holds = FAVOR_HOLD_DVP;
        assert_eq!(ransom_favor(&bank(300.0, holds), SCIENCE), Some(36));
        assert_eq!(
            ransom_favor(&bank(900.0, RANSOM_FAVOR_DVP_CEILING), SCIENCE),
            None
        );
        let diplomatic = Some(("diplomacy", Some("diplomatic")));
        assert_eq!(ransom_favor(&bank(900.0, 0), diplomatic), None);
    }

    #[test]
    fn a_tribute_goes_out_only_with_its_gene_on() {
        // Player 3's cadence turn; it is stronger than us and three points cold.
        let state = StateSnapshot {
            turn: 13,
            gold: 400,
            military: 200.0,
            rivals: vec![StateRival {
                player: 3,
                military: 600.0,
                diplomatic_state: Some("DIPLO_STATE_UNFRIENDLY".to_string()),
                opinion_modifiers: Some(vec![StateOpinionModifier {
                    text: "Unknown Reason".to_string(),
                    score: -3.0,
                }]),
                ..StateRival::default()
            }],
            ..StateSnapshot::default()
        };
        let mut ai = AdvancedAi::new();
        ai.disable_tribute_buys_the_friendship();
        ai.disable_tribute_buys_the_friendship_2();
        ai.disable_tribute_warms_the_neighbour();
        let (mut orders, mut note) = (Vec::new(), Vec::new());
        tributes(&ai, &state, &mut orders, &mut note);
        assert!(orders.is_empty() && note.is_empty());

        ai.enable_tribute_buys_the_friendship();
        tributes(&ai, &state, &mut orders, &mut note);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].subject, Some(3));
        assert_eq!(note, ["tribute=1"]);
    }
}
