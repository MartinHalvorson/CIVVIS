//! What the lobby keeps people from trading.
//!
//! Multiplayer Helper's `NO_TRADING_*` switches take the barred goods off a
//! person's deal screen and do nothing else: a deal built in script still
//! closes. A CIVVIS seat plays as a person, so it keeps the switches itself.
//! Before it did, the five CIVVIS seats of Series 5 Game 12 closed 58 deals
//! with one another in Gold or strategic resources, both barred there.
//!
//! The switches bind people. An offer a computer player makes is its own, and
//! a person may accept it as it stands.

use super::board::{BoardItem, Terms};
use crate::mirror::Seat;

/// The goods barred on this table, from the seat's own lobby.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TradeLimits {
    pub gold: bool,
    pub favor: bool,
    pub strategics: bool,
    pub luxuries: bool,
    pub great_works: bool,
    pub passage: bool,
    pub cities: bool,
    pub captives: bool,
}

impl TradeLimits {
    pub fn of(seat: &Seat) -> TradeLimits {
        let off = |switch: Option<bool>| seat.no_trading_all == Some(true) || switch == Some(true);
        TradeLimits {
            gold: off(seat.no_trading_gold),
            favor: off(seat.no_trading_favor),
            strategics: off(seat.no_trading_strategics),
            luxuries: off(seat.no_trading_luxuries),
            great_works: off(seat.no_trading_greatworks),
            passage: off(seat.no_trading_agreements),
            cities: off(seat.no_trading_cities),
            captives: off(seat.no_trading_captives),
        }
    }

    fn bars_item(&self, item: &BoardItem) -> bool {
        match item.kind.as_str() {
            "GOLD" => self.gold,
            "FAVOR" => self.favor,
            "RESOURCE" if item.is_luxury() => self.luxuries,
            "RESOURCE" => self.strategics,
            "GREATWORK" => self.great_works,
            "AGREEMENT" => self.passage && item.name.as_deref() == Some("OPEN_BORDERS"),
            "CITY" | "CITIES" => self.cities,
            "CAPTIVE" => self.captives,
            _ => false,
        }
    }

    /// Whether either side of `terms` holds something barred.
    pub fn bar(&self, terms: &Terms) -> bool {
        terms
            .give
            .iter()
            .chain(&terms.get)
            .any(|item| self.bars_item(item))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resource(name: &str, class: &str) -> BoardItem {
        BoardItem {
            kind: "RESOURCE".into(),
            name: Some(name.into()),
            amount: 1,
            class: Some(class.into()),
            ..BoardItem::default()
        }
    }

    fn swap(give: BoardItem, get: BoardItem) -> Terms {
        Terms {
            give: vec![give],
            get: vec![get],
        }
    }

    #[test]
    fn the_series_lobby_leaves_luxuries_works_and_passage_to_trade() {
        let seat = Seat {
            no_trading_gold: Some(true),
            no_trading_favor: Some(true),
            no_trading_strategics: Some(true),
            no_trading_cities: Some(true),
            no_trading_captives: Some(true),
            ..Seat::default()
        };
        let limits = TradeLimits::of(&seat);
        let silk = || resource("RESOURCE_SILK", "luxury");
        let passage = BoardItem {
            kind: "AGREEMENT".into(),
            name: Some("OPEN_BORDERS".into()),
            ..BoardItem::default()
        };
        assert!(!limits.bar(&swap(silk(), resource("RESOURCE_TEA", "luxury"))));
        assert!(!limits.bar(&swap(silk(), passage)));
        for barred in [
            BoardItem::gold(20),
            BoardItem::gold_per_turn(2),
            resource("RESOURCE_IRON", "strategic"),
        ] {
            assert!(limits.bar(&swap(silk(), barred.clone())), "received");
            assert!(limits.bar(&swap(barred, silk())), "given");
        }
    }

    #[test]
    fn a_table_without_the_switches_bars_nothing_and_a_closed_one_everything() {
        let sale = swap(
            resource("RESOURCE_SILK", "luxury"),
            BoardItem::gold_per_turn(4),
        );
        assert!(!TradeLimits::of(&Seat::default()).bar(&sale));
        let closed = Seat {
            no_trading_all: Some(true),
            ..Seat::default()
        };
        assert!(TradeLimits::of(&closed).bar(&sale));
    }
}
