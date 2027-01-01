//! What the seat asks its rivals for: the resource a siege gun waits on, fuel
//! for a power bridge, a luxury for a spare copy, and army upgrade material.
//!
//! Each ask adds at most one order to the batch, or says in the note why it
//! held when the reason is worth a glance.

use super::*;
use civvis::ai::{AdvancedAi, GunResourceWant};

/// The model's seat for the host player `seller`.
fn seat_of(
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    seller: i64,
) -> Option<usize> {
    (1..mirror_state.game.players.len())
        .find(|seat| host_player_target(mirror_state, state, *seat) == Some(seller))
}

/// A barter item at what it is worth to the seller's mirrored seat; nothing
/// when the seat cannot be named.
fn worth_to_seller(
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    seller: i64,
    resource: &str,
    amount: u32,
) -> f64 {
    seat_of(mirror_state, state, seller).map_or(0.0, |seat| {
        mirror_state
            .game
            .resource_gold_value(seat, resource, amount)
    })
}

/// `siege-buys-the-gun-resource`: the Niter or Oil the campaign's better
/// siege gun waits on, bought from a met major's trade screen. See
/// `append_gun_resource_buy_order`.
pub(super) fn gun_resource(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    refusals: &HostOrderRefusals,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    if !ai.siege_buys_the_gun_resource_enabled() {
        return;
    }
    let game = &mirror_state.game;
    let wants = ai.siege_gun_resource_wants(game, 0);
    let held = ai.siege_gun_resources_held(game, 0, &wants);
    let kept = drop_held_resource_sales(&held, orders);
    note_bits.push_count("gun_resource_sale_held", kept);
    let spares = ai.siege_barter_spares(game, 0, &held);
    let worth = |resource: &str, amount: u32| game.strategic_gold_value(0, resource, amount);
    let give_worth = |seller: i64, resource: &str, amount: u32| {
        worth_to_seller(mirror_state, state, seller, resource, amount)
    };
    match append_gun_resource_buy_order(&wants, &spares, state, orders, &worth, &give_worth) {
        None => {
            note_bits.push("gun_resource_buy=1".to_string());
            let cash_retry = orders.last_mut().is_some_and(|order| {
                refusals.aluminum_barter.retry(
                    state,
                    order,
                    ai.purchase_upkeep_floor_reading(game, 0),
                    |count| worth("aluminum", count),
                )
            });
            if cash_retry {
                note_bits.push("aluminum_barter_short_cash_retry=1".to_string());
            }
        }
        // The holds worth a glance: a gun waiting on its resource while the
        // treasury, the sellers or their working deals stand in the way.
        Some("gun_resource_buy_hold:no_need" | "gun_resource_buy_hold:cadence") => {}
        Some(why) => note_bits.push(why.to_string()),
    }
}

/// Return the refill that can wait until the market has had its turn.
pub(super) fn science_power_fuel(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) -> Option<GunResourceWant> {
    if orders.iter().any(|order| order.kind == "buy") {
        return None;
    }
    let (wants, refill) = ai.science_power_fuel_plan(&mirror_state.game, 0);
    if !wants.is_empty() {
        buy_lab_fuel(
            ai,
            &mirror_state.game,
            state,
            orders,
            note_bits,
            &wants,
            None,
        );
    }
    refill
}

pub(super) fn buy_lab_fuel(
    ai: &AdvancedAi,
    game: &civvis::game::Game,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
    wants: &[GunResourceWant],
    late: Option<&HostOrderRefusals>,
) {
    let reserve = (ai.purchase_upkeep_floor_reading(game, 0).ceil() as i64).max(100);
    let bought = append_resource_buy_order(
        wants,
        &[],
        state,
        orders,
        &|resource: &str, amount: u32| game.strategic_gold_value(0, resource, amount),
        &|_: i64, _: &str, _: u32| 0.0,
        ResourceBuyBudget {
            reserve,
            gold_limit: Some(game.players[0].gold.floor() as i64),
            credit_income: true,
            cadence: true,
        },
    );
    // The ordinary request goes through Turn::withhold_refused. The late
    // refill comes after that pass, so check the same identity here.
    if bought.is_none() {
        if let Some(reason) = late.and_then(|refusals| {
            orders
                .last()
                .and_then(|order| refusals.withheld(order, state.turn))
        }) {
            orders.pop();
            note_bits.push(format!("science_power_fuel:withheld_refused={reason}"));
            return;
        }
    }
    note_bits.push(match bought {
        None => "science_power_fuel_buy=1".to_string(),
        Some(why) => format!("science_power_fuel:{why}"),
    });
}

/// `luxury-swap-asks`: a spare copy for a luxury the seat lacks, ahead of
/// the Gold-only ask on the same slot. `luxury-swap-asks-2` fits the spare to
/// the partner by the board: the rival's seat holds no copy of it. A Hot Seat
/// table that bars Gold asks every partner a spare fits ([`hotseat_spares::swaps`]).
pub(super) fn luxury_swap(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    if !ai.luxury_swap_asks_enabled() && !ai.luxury_swap_asks_2_enabled() {
        return;
    }
    let game = &mirror_state.game;
    let lacks = |seller: i64, resource: &str| {
        let id = resource.strip_prefix("RESOURCE_")?.to_ascii_lowercase();
        game.rules.resources.get(id.as_str())?;
        seat_of(mirror_state, state, seller).map(|seat| game.resource_access_count(seat, &id) == 0)
    };
    let stale = ai.luxury_swap_stale_luxuries(game);
    let takes = |player: i64, resource: &str| {
        let refused = stale.contains(resource);
        lacks(player, resource).map_or(refused.then_some(false), |lacks| Some(lacks && !refused))
    };
    let swaps = hotseat_spares::swaps::asks(state, orders, &takes);
    if !swaps.is_empty() {
        note_bits.push(format!("luxury_swap={}", swaps.len()));
        orders.extend(swaps);
        return;
    }
    let fit = ai
        .luxury_swap_asks_2_enabled()
        .then_some(&lacks as &dyn Fn(i64, &str) -> Option<bool>);
    let swapped = if ai.luxury_asks_pay_in_strategics_2_enabled() {
        append_luxury_swap_order_2(state, orders, fit, &stale)
    } else {
        append_luxury_swap_order(state, orders, fit)
    };
    let Some(why) = swapped else {
        note_bits.push("luxury_swap=1".to_string());
        return;
    };
    let no_copy_fits = matches!(why, "luxury_swap_hold:no_spare" | "luxury_swap_hold:no_fit");
    if no_copy_fits || why == "luxury_swap_hold:no_partner" {
        note_bits.push(why.to_string());
    }
    if no_copy_fits && ai.luxury_asks_pay_in_strategics_enabled() {
        luxury_for_strategics(ai, mirror_state, state, orders, note_bits);
    }
}

/// The host picks a type for each LUXURY_ANY in order, skipping types
/// already requested this turn. On 014207Z t94 it took Gypsum from a seller
/// with Amber too, leaving the Gypsum-only seller with `buy_no_luxury`.
/// Move that seller just ahead of the first competing menu. Keep every
/// seller's own payment, and keep unpriced offers behind fresh ones.
pub(super) fn order_luxury_round(state: &mirror::StateSnapshot, round: &mut [Order]) {
    if round.len() < 2 {
        return;
    }
    let seller = |ask: &Order| {
        state
            .rivals
            .iter()
            .find(|rival| ask.subject == Some(rival.player as i64))
    };
    for i in 1..round.len() {
        let Some(rival) = seller(&round[i]) else {
            continue;
        };
        if rival.luxury_asks_unpriced {
            continue;
        }
        let Some([only]) = rival.tradeable_luxuries.as_deref() else {
            continue;
        };
        let Some((first, flexible)) = round[..i].iter().enumerate().find_map(|(j, ask)| {
            let other = seller(ask)?;
            let menu = other.tradeable_luxuries.as_ref()?;
            menu.contains(only).then_some((j, menu.len() > 1))
        }) else {
            continue;
        };
        if flexible {
            round[first..=i].rotate_right(1);
        }
    }
}

/// `luxury-asks-pay-in-strategics`: no spare copy fits, so the slot pays in
/// strategics the army does not need. See `append_luxury_strategic_ask`.
fn luxury_for_strategics(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    let game = &mirror_state.game;
    let mut held = ai.siege_gun_resources_held(game, 0, &ai.siege_gun_resource_wants(game, 0));
    if ai.army_upgrade_materials_enabled() {
        held.extend(
            ai.army_upgrade_material_wants(game, 0)
                .into_iter()
                .map(|want| want.resource),
        );
    }
    let spares = ai.luxury_ask_strategic_spares(game, 0, &held);
    let give_worth = |seller: i64, resource: &str, amount: u32| {
        worth_to_seller(mirror_state, state, seller, resource, amount)
    };
    let asked = if ai.luxury_asks_pay_in_strategics_2_enabled() {
        append_luxury_strategic_ask_2(
            state,
            orders,
            &spares,
            &give_worth,
            &ai.luxury_barter_shorted_partners(game),
        )
    } else {
        append_luxury_strategic_ask(state, orders, &spares, &give_worth)
    };
    note_bits.push(asked.unwrap_or("luxury_strategic_ask=1").to_string());
}

/// The material an army upgrade waits on, within the `gold` the turn has left.
/// Returns whether it was bought for the seat's own defence.
pub(super) fn army_materials(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    gold: i64,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) -> bool {
    if !ai.army_upgrade_materials_enabled() {
        return false;
    }
    let game = &mirror_state.game;
    let (wants, native_defense) =
        ai.army_upgrade_material_wants_after_spending(game, 0, gold as f64);
    let (held, kept) = protect_army_upgrade_material_sales(ai, game, &wants, orders);
    note_bits.push_count("army_material_sale_held", kept);
    // A model spare is not proof that the host can put that resource on
    // our side of this rival's deal. Native 084123-cont1 t169 refused
    // the whole Oil request as barter_short. Use the already bounded
    // cash budget for native defensive materials; keep the upgrade bill.
    let spares = if native_defense {
        Vec::new()
    } else {
        ai.siege_barter_spares(game, 0, &held)
    };
    let worth = |resource: &str, amount: u32| {
        if native_defense {
            // Ask the host for its price within the carried cash ceiling.
            // The model valued native t169's 30 Oil at 891 Gold; no
            // native quote existed. Zero selects the transport's existing
            // unpriced-book path, retaining all native reply checks.
            0.0
        } else {
            game.strategic_gold_value(0, resource, amount)
        }
    };
    let give_worth = |seller: i64, resource: &str, amount: u32| {
        worth_to_seller(mirror_state, state, seller, resource, amount)
    };
    let held_why = append_army_upgrade_material_buy_order(
        &wants,
        &spares,
        state,
        orders,
        &worth,
        &give_worth,
        gold,
    );
    match held_why {
        None => {
            if let Some(want) = wants.first() {
                note_bits.push(format!(
                    "army_material_buy=1 upgrade={} unit={} cash_kept={:.0}",
                    want.unit, want.uid, want.gold_reserve
                ));
            }
        }
        Some("no_need") => {}
        Some(why) => note_bits.push(format!("army_material_buy_hold:{why}")),
    }
    if let Some(resource) = renewable_surplus::price_sale(state, &spares, orders, || {
        game.strategic_stockpile_capacity(0)
    }) {
        note_bits.push(format!("renewable_surplus={resource}"));
    }
    native_defense && held_why.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror::{LiveMirror, Plot, Snapshot, StateCity, StateRival, StateSnapshot, TilesChunk};

    /// A luxury turn (94 % 6 == 4) two amenities short, beside host player 4,
    /// who is at peace with us and offers Silk. We hold `spices` copies.
    fn board(spices: f64) -> (LiveMirror, StateSnapshot) {
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 94,
            width: 20,
            height: 20,
            chunk: 1,
            plots: (0..8)
                .flat_map(|x| (0..8).map(move |y| (x, y)))
                .map(|(x, y)| {
                    serde_json::from_value::<Plot>(serde_json::json!({
                        "x": x, "y": y, "t": "TERRAIN_GRASS"
                    }))
                    .unwrap()
                })
                .collect(),
        }]);
        let state = StateSnapshot {
            turn: 94,
            gold: 200,
            gold_per_turn: Some(12.0),
            cities: vec![StateCity {
                id: 7,
                name: "Amphipolis".into(),
                x: 4,
                y: 4,
                pop: 4,
                capital: true,
                amenities: 3.0,
                amenities_needed: 5.0,
                ..StateCity::default()
            }],
            luxury_counts: Some([("RESOURCE_SPICES".to_string(), spices)].into()),
            rivals: vec![StateRival {
                player: 4,
                tradeable_luxuries: Some(vec!["RESOURCE_SILK".to_string()]),
                ..StateRival::default()
            }],
            ..StateSnapshot::default()
        };
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        (mirror, state)
    }

    #[test]
    fn a_late_coal_refill_obeys_the_sellers_refusal_cooldown() {
        let (mirror, mut state) = board(0.0);
        state.rivals[0].tradeable_strategics = Some([("RESOURCE_COAL".into(), 20)].into());
        let coal = GunResourceWant {
            resource: "RESOURCE_COAL".into(),
            resource_id: "coal".into(),
            amount: 20,
            minimum: 10,
            unit: "coal_power_plant".into(),
            guns: 1,
            hit: 0.0,
            renewal: false,
        };
        let ai = AdvancedAi::new();
        let mut bid = |turn, blocked: &HostOrderRefusals| {
            state.turn = turn;
            let (mut orders, mut note) = (Vec::new(), Vec::new());
            buy_lab_fuel(
                &ai,
                &mirror.game,
                &state,
                &mut orders,
                &mut note,
                std::slice::from_ref(&coal),
                Some(blocked),
            );
            (orders, note)
        };
        let mut refusals = HostOrderRefusals::default();
        let (orders, _) = bid(146, &refusals);
        let [ask] = orders.as_slice() else {
            panic!("expected one refill")
        };
        assert_eq!(ask.verb.as_deref(), Some("RESOURCE_COAL=20"));
        refusals.seen.insert(
            (ask.kind.into(), ask.verb.clone(), ask.subject, ask.pos),
            RefusalRecord {
                strikes: 3,
                reason: "refused".into(),
                until: Some(149),
            },
        );
        let (held, note) = bid(146, &refusals);
        assert!(held.is_empty());
        assert_eq!(note, ["science_power_fuel:withheld_refused=refused"]);
        assert_eq!(bid(149, &refusals).0.len(), 1);
    }

    fn swap(ai: &AdvancedAi, spices: f64) -> (Vec<Order>, Vec<String>) {
        let (mirror, state) = board(spices);
        let (mut orders, mut note) = (Vec::new(), Vec::new());
        luxury_swap(ai, &mirror, &state, &mut orders, &mut note);
        (orders, note)
    }

    #[test]
    fn an_only_choice_survives_the_swap_and_keeps_its_own_price() {
        let (_, mut state) = board(2.0);
        state.rivals[0].tradeable_luxuries =
            Some(vec!["RESOURCE_AMBER".into(), "RESOURCE_GYPSUM".into()]);
        state.rivals.push(StateRival {
            player: 2,
            tradeable_luxuries: Some(vec!["RESOURCE_GYPSUM".into()]),
            ..StateRival::default()
        });
        let mut asks = Vec::new();
        assert_eq!(append_luxury_swap_order(&state, &mut asks, None), None);
        assert_eq!(asks[0].subject, Some(4));
        assert_eq!(append_luxury_buy_order(&state, &mut asks), None);
        assert_eq!(asks.len(), 2);
        let swap_price = asks[0].pos;
        let cash_price = asks[1].pos;
        order_luxury_round(&state, &mut asks);
        assert_eq!((asks[0].subject, asks[0].pos), (Some(2), cash_price));
        assert_eq!(asks[0].verb.as_deref(), Some("LUXURY_ANY"));
        assert_eq!((asks[1].subject, asks[1].pos), (Some(4), swap_price));
        assert_eq!(
            asks[1].verb.as_deref(),
            Some("LUXURY_ANY;RESOURCE_SPICES=1")
        );
    }

    #[test]
    fn independent_sellers_and_duplicate_only_offers_keep_their_priority() {
        let mut state = StateSnapshot::default();
        let mut asks = Vec::new();
        for (player, menu) in [
            (1, vec!["A", "B"]),
            (2, vec!["C"]),
            (3, vec!["B"]),
            (4, vec!["B"]),
            (5, vec!["A"]),
        ] {
            state.rivals.push(StateRival {
                player,
                tradeable_luxuries: Some(menu.into_iter().map(String::from).collect()),
                luxury_asks_unpriced: player == 5,
                ..StateRival::default()
            });
            asks.push(Order {
                kind: "buy",
                subject: Some(player as i64),
                verb: Some("LUXURY_ANY".into()),
                pos: Some((75, 0)),
            });
        }
        order_luxury_round(&state, &mut asks);
        let ids = asks.iter().map(|a| a.subject.unwrap()).collect::<Vec<_>>();
        assert_eq!(ids, [3, 1, 2, 4, 5]);
    }

    #[test]
    fn a_seller_is_priced_by_its_own_seat() {
        let (mirror, state) = board(3.0);
        assert_eq!(seat_of(&mirror, &state, 4), Some(1));
        assert_eq!(
            worth_to_seller(&mirror, &state, 4, "spices", 1),
            mirror.game.resource_gold_value(1, "spices", 1)
        );
        assert_eq!(seat_of(&mirror, &state, 9), None);
        assert_eq!(worth_to_seller(&mirror, &state, 9, "spices", 1), 0.0);
    }

    #[test]
    fn a_spare_luxury_is_swapped_only_with_the_gene_on() {
        let mut ai = AdvancedAi::new();
        ai.disable_luxury_swap_asks();
        ai.disable_luxury_swap_asks_2();
        let (orders, note) = swap(&ai, 3.0);
        assert!(orders.is_empty() && note.is_empty());

        ai.enable_luxury_swap_asks();
        let (orders, note) = swap(&ai, 3.0);
        assert_eq!(orders.len(), 1);
        assert_eq!((orders[0].kind, orders[0].subject), ("buy", Some(4)));
        assert_eq!(note, ["luxury_swap=1"]);
    }

    #[test]
    fn a_table_without_gold_swaps_a_spare_though_no_city_is_short() {
        let mut ai = AdvancedAi::new();
        ai.enable_luxury_swap_asks_2();
        let (mirror, mut state) = board(3.0);
        state.cities[0].amenities = state.cities[0].amenities_needed + 1.0;
        state.rivals[0].our_tradeable_resources = Some([("RESOURCE_SPICES".into(), 1)].into());
        let ask = |state: &StateSnapshot| {
            let (mut orders, mut note) = (Vec::new(), Vec::new());
            luxury_swap(&ai, &mirror, state, &mut orders, &mut note);
            (orders, note)
        };
        assert!(ask(&state).0.is_empty());
        state.deals = Some(serde_json::json!({
            "v": 1, "counterparts": [{"kind": "ai", "player": 4}]
        }));
        state.seat.no_trading_gold = Some(true);
        let (orders, note) = ask(&state);
        assert_eq!(note, ["luxury_swap=1"]);
        assert_eq!(
            (orders[0].subject, orders[0].verb.as_deref(), orders[0].pos),
            (Some(4), Some("LUXURY_ANY;RESOURCE_SPICES=1"), Some((0, 0)))
        );
    }

    #[test]
    fn with_no_spare_copy_the_ask_turns_to_strategics() {
        let mut ai = AdvancedAi::new();
        ai.disable_luxury_swap_asks_2();
        ai.disable_luxury_asks_pay_in_strategics();
        ai.disable_luxury_asks_pay_in_strategics_2();
        ai.enable_luxury_swap_asks();
        assert_eq!(swap(&ai, 1.0).1, ["luxury_swap_hold:no_spare"]);

        ai.enable_luxury_asks_pay_in_strategics();
        let (orders, note) = swap(&ai, 1.0);
        assert!(orders.is_empty(), "the seat has no strategics to pay with");
        assert_eq!(
            note,
            [
                "luxury_swap_hold:no_spare",
                "luxury_strategic_hold:no_strategic"
            ]
        );
    }

    #[test]
    fn a_seat_that_asks_for_no_material_bought_none_for_its_defence() {
        let mut ai = AdvancedAi::new();
        ai.disable_army_upgrade_materials();
        let (mirror, state) = board(3.0);
        let (mut orders, mut note) = (Vec::new(), Vec::new());
        assert!(!army_materials(
            &ai,
            &mirror,
            &state,
            200,
            &mut orders,
            &mut note
        ));
        assert!(orders.is_empty() && note.is_empty());
    }
}
