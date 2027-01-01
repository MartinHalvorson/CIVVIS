//! The `buy` and `sell` asks a lobby's trade limits leave standing.
//!
//! Several rules can each add an ask, and each prices it in Gold. A computer
//! player may still answer one with terms of its own: in Series 5 Game 12 RHAI
//! bought 150 Diplomatic Favor from our seats four times, for 46 to 85 Gold a
//! turn over thirty turns, at a table that bars both. This is the last look at
//! the batch. `deal` orders are checked where their terms are made
//! ([`hotseat_deals`](super::hotseat_deals)).

use super::Order;
use civvis::game::Game;
use civvis::mirror::StateSnapshot;
use civvis::trade_decider::limits::TradeLimits;

/// Drop every ask for something barred. A luxury asked for against goods we may
/// trade stays, without the Gold it would have added. Returns how many went.
pub(super) fn keep(state: &StateSnapshot, game: &Game, orders: &mut Vec<Order>) -> usize {
    let limits = TradeLimits::of(&state.seat);
    if limits == TradeLimits::default() {
        return 0;
    }
    let before = orders.len();
    orders.retain_mut(|order| {
        if !matches!(order.kind, "buy" | "sell") {
            return true;
        }
        let Some(verb) = order.verb.as_deref() else {
            return true;
        };
        let (asked, paid) = verb.split_once(';').unwrap_or((verb, ""));
        let mut goods = asked.split(',').chain(paid.split(',')).map(good);
        if goods.any(|good| bars(limits, game, good)) {
            return false;
        }
        // A sale is for Gold. So is a purchase, unless goods of ours pay for it.
        let barter = order.kind == "buy" && paid.split(',').any(|item| tradeable(good(item)));
        if limits.gold && barter {
            order.pos = Some((0, 0));
        }
        !limits.gold || barter || !tradeable(good(asked))
    });
    before - orders.len()
}

/// The good an item of the verb names: `RESOURCE_IRON` of `RESOURCE_IRON=10`.
fn good(item: &str) -> &str {
    item.split('=').next().unwrap_or("")
}

fn tradeable(good: &str) -> bool {
    matches!(good, "LUXURY_ANY" | "OPEN_BORDERS" | "CAPTIVE" | "FAVOR")
        || good.starts_with("RESOURCE_")
        || good.starts_with("GREATWORK")
}

fn bars(limits: TradeLimits, game: &Game, good: &str) -> bool {
    match good {
        "LUXURY_ANY" => limits.luxuries,
        "OPEN_BORDERS" => limits.passage,
        "CAPTIVE" => limits.captives,
        "FAVOR" => limits.favor,
        "GPT_CAP" => limits.gold,
        work if work.starts_with("GREATWORK") => limits.great_works,
        other => other.strip_prefix("RESOURCE_").is_some_and(|name| {
            let class = game.rules.resources.get(name.to_ascii_lowercase().as_str());
            class.is_some_and(|spec| match spec.class.as_str() {
                "strategic" => limits.strategics,
                "luxury" => limits.luxuries,
                _ => false,
            })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: &'static str, verb: &str, gold: i32) -> Order {
        Order {
            kind,
            subject: Some(6),
            verb: Some(verb.into()),
            pos: Some((gold, 0)),
        }
    }

    fn batch() -> Vec<Order> {
        vec![
            ask("sell", "FAVOR=150", 300),
            ask("sell", "RESOURCE_SILK=1", 50),
            ask("sell", "OPEN_BORDERS", 40),
            ask("sell", "GREATWORK_SHAKUNTALA=1", 100),
            ask("buy", "OPEN_BORDERS", 80),
            ask("buy", "LUXURY_ANY", 106),
            ask("buy", "RESOURCE_TEA;GPT_CAP=4", 120),
            ask("buy", "RESOURCE_COAL=20", 200),
            ask("buy", "RESOURCE_OIL=11;RESOURCE_WINE=1", 0),
            ask("buy", "LUXURY_ANY;RESOURCE_IRON=10", 30),
            ask("buy", "LUXURY_ANY;RESOURCE_WINE=1", 30),
            ask("research", "TECH_MINING", 0),
        ]
    }

    #[test]
    fn a_table_that_bars_gold_leaves_luxury_for_luxury() {
        let game = Game::new(2, 8, 8, 7, 100, 0);
        let mut state = StateSnapshot::default();
        state.seat.no_trading_gold = Some(true);
        state.seat.no_trading_favor = Some(true);
        state.seat.no_trading_strategics = Some(true);
        let mut orders = batch();
        assert_eq!(keep(&state, &game, &mut orders), 10);
        let left: Vec<_> = orders
            .iter()
            .map(|order| (order.verb.as_deref().unwrap(), order.pos.unwrap().0))
            .collect();
        assert_eq!(
            left,
            [("LUXURY_ANY;RESOURCE_WINE=1", 0), ("TECH_MINING", 0)]
        );
    }

    #[test]
    fn a_table_without_limits_keeps_every_ask() {
        let game = Game::new(2, 8, 8, 7, 100, 0);
        let mut orders = batch();
        assert_eq!(keep(&StateSnapshot::default(), &game, &mut orders), 0);
        assert_eq!(orders.len(), batch().len());
        assert_eq!(orders[10].pos, Some((30, 0)));
    }
}
