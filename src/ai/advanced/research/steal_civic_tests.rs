//! `spies-steal-the-lead`'s civic term in `civic_value`.

use super::*;
use crate::ai::advanced::VictoryTarget;

fn value(ai: &AdvancedAi, g: &Game, civic: &str, strategy: GrandStrategy) -> f64 {
    ai.civic_value(g, 0, civic, strategy)
}
