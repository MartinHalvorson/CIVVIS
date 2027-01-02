//! A public limit known before the opening. No player receives a clock
//! computed from the actual army sizes, cities or wars of other players.
use super::{review, NonZeroUsize, Value};
use serde_json::json;

// Leave one second for planning and five for other overhead. Even
// the shortest regular turn must allow at least one submission.
const RESERVED: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inputs {
    Fixed(Option<NonZeroUsize>),
    Paced(NonZeroUsize),
}

impl Default for Inputs {
    fn default() -> Self {
        Self::Fixed(None)
    }
}

impl Inputs {
    pub fn parse(
        limit: Option<NonZeroUsize>,
        seconds: Option<NonZeroUsize>,
    ) -> Result<Self, String> {
        match (limit, seconds) {
            (Some(_), Some(_)) => {
                Err("choose only one of --seconds-per-order and --order-limit".into())
            }
            (None, Some(n)) if n.get() > review::base_seconds(1) - RESERVED => {
                Err("need 1 to 24 seconds per order".into())
            }
            (None, Some(n)) => Ok(Self::Paced(n)),
            (_, None) => Ok(Self::Fixed(limit)),
        }
    }

    pub fn at(self, turn: u32) -> Option<NonZeroUsize> {
        match self {
            Self::Fixed(n) => n,
            Self::Paced(seconds) => {
                let n = (review::base_seconds(turn) - RESERVED) / seconds;
                Some(NonZeroUsize::new(n).expect("at least one order fits the shortest turn"))
            }
        }
    }

    pub fn limited(self) -> bool {
        !matches!(self, Self::Fixed(None))
    }

    pub(super) fn settings(self, row: &mut Value) {
        match self {
            Self::Fixed(n) => row["order_limit"] = json!(n),
            Self::Paced(seconds) => {
                row["order_limit"] = Value::Null;
                row["seconds_per_order"] = json!(seconds);
            }
        }
    }

    pub(super) fn record(self, row: &mut Value, limit: Option<NonZeroUsize>) {
        if matches!(self, Self::Paced(_)) {
            row["input_limit"] = json!(limit);
        }
    }
}
