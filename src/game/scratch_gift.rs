//! SCRATCH, never merged: free inputs for the measured seat (`handicap_exempt`), read once from `CIVVIS_GIFT`.
//! Comma-separated `what:amount:from:to`, e.g. `production:30:1:250,peace:0:1:100,onlyus:0:1:250`.
use crate::rules::Yields;
use std::sync::OnceLock;

pub struct Gift {
    pub what: String,
    pub amount: f64,
    pub from: u32,
    pub to: u32,
}

pub fn gifts() -> &'static [Gift] {
    static GIFTS: OnceLock<Vec<Gift>> = OnceLock::new();
    GIFTS.get_or_init(|| {
        std::env::var("CIVVIS_GIFT")
            .unwrap_or_default()
            .split(',')
            .filter(|part| !part.is_empty())
            .map(|part| {
                let p: Vec<&str> = part.split(':').collect();
                Gift {
                    what: p[0].to_string(),
                    amount: p[1].parse().expect("gift amount"),
                    from: p[2].parse().expect("gift from"),
                    to: p[3].parse().expect("gift to"),
                }
            })
            .collect()
    })
}

pub fn amount(what: &str, turn: u32) -> f64 {
    gifts()
        .iter()
        .filter(|gift| gift.what == what && (gift.from..=gift.to).contains(&turn))
        .map(|gift| gift.amount)
        .sum()
}

pub fn active(what: &str, turn: u32) -> bool {
    gifts()
        .iter()
        .any(|gift| gift.what == what && (gift.from..=gift.to).contains(&turn))
}

pub fn yields(turn: u32) -> Yields {
    let all = amount("all", turn);
    Yields {
        food: all + amount("food", turn),
        production: all + amount("production", turn),
        gold: all + amount("gold", turn),
        science: all + amount("science", turn),
        culture: all + amount("culture", turn),
        faith: all + amount("faith", turn),
    }
}
