//! The rivals that hold the Oligarchic Legacy card, as this run's previews
//! tell it.
//!
//! A government leaves a policy card behind (`POLICY_GOV_OLIGARCHY`), and with
//! that one in a wildcard slot a Communist's Line Infantry still has
//! Oligarchy's +4. The host does not show a rival's cards. The preview of a
//! blow does name the bonus on the unit that would take it, so what the last
//! one said of a rival is what it is taken to have, until the next one or its
//! next government.
//!
//! In 1,635 previews from 60 logged games on such units of rivals that were no
//! Oligarchy, that is right 1,580 times. A rival's past governments say much
//! less: of the units of former Oligarchies, one in four had the bonus.

use super::{line_ranges_containing_rc, HostStepCtx, StateRival};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const OLIGARCHY: &str = "GOVERNMENT_OLIGARCHY";
const NAMED: &str = "from Oligarchy";

/// The classes the bonus reaches, as `Game::oligarchy_applies` has them.
const REACHED: [&str; 4] = [
    "PROMOTION_CLASS_MELEE",
    "PROMOTION_CLASS_ANTI_CAVALRY",
    "PROMOTION_CLASS_NAVAL_MELEE",
    "PROMOTION_CLASS_MONK",
];

#[derive(Deserialize)]
struct Asked {
    kind: String,
    x: i32,
    y: i32,
    preview: Answer,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    defender_modifier_text: serde_json::Value,
}

/// What a state row says of the rivals, and nothing else of it.
#[derive(Deserialize)]
struct Board {
    kind: String,
    #[serde(default)]
    rivals: Vec<Rival>,
}

#[derive(Deserialize)]
struct Rival {
    player: usize,
    government: Option<String>,
    #[serde(default)]
    units: Vec<Unit>,
    #[serde(default)]
    cities: Vec<City>,
}

#[derive(Deserialize)]
struct Unit {
    x: i32,
    y: i32,
    class: Option<String>,
    #[serde(default)]
    combat: f64,
    embarked: Option<bool>,
}

#[derive(Deserialize)]
struct City {
    x: i32,
    y: i32,
}

impl Board {
    /// Whose unit a blow at `(x, y)` meets, when the bonus could be on it. An
    /// embarked one never has it, and in a city the city is met.
    fn reached_at(&self, x: i32, y: i32) -> Option<&Rival> {
        self.rivals.iter().find(|rival| {
            let mut there = rival
                .units
                .iter()
                .filter(|unit| (unit.x, unit.y) == (x, y) && unit.combat > 0.0)
                .peekable();
            there.peek().is_some()
                && there.all(|unit| {
                    unit.embarked != Some(true)
                        && unit
                            .class
                            .as_deref()
                            .is_some_and(|class| REACHED.contains(&class))
                })
                && !rival.cities.iter().any(|city| (city.x, city.y) == (x, y))
        })
    }
}

/// The host players whose last preview before the state row at `state_start`
/// named the bonus, under the government they still have.
pub(super) fn through(raw: &str, state_start: usize, rivals: &[StateRival]) -> BTreeSet<usize> {
    let mut held = BTreeSet::new();
    let previews = line_ranges_containing_rc(raw, "\"preview\"");
    let previews = &previews[..previews.partition_point(|&(start, _)| start < state_start)];
    if !previews
        .iter()
        .any(|&(start, end)| raw[start..end].contains(NAMED))
    {
        return held;
    }
    let mut open: BTreeMap<usize, &str> = rivals
        .iter()
        .filter_map(|rival| Some((rival.player, rival.government.as_deref()?)))
        .filter(|&(_, government)| government != OLIGARCHY)
        .collect();
    let states = line_ranges_containing_rc(raw, "\"state\"");
    // Several blows are asked about on one board: it is read once.
    let mut read: Option<(usize, Board)> = None;
    for &(start, end) in previews.iter().rev() {
        if open.is_empty() {
            break;
        }
        let Some(asked) = serde_json::from_str::<Asked>(&raw[start..end])
            .ok()
            .filter(|asked| asked.kind == "preview")
        else {
            continue;
        };
        let before = states.partition_point(|&(state, _)| state < start);
        let kept = read.take().filter(|&(at, _)| at == before);
        let Some((at, board)) = kept.or_else(|| {
            let mut earlier = states[..before].iter().rev();
            earlier
                .find_map(|&(start, end)| {
                    serde_json::from_str::<Board>(&raw[start..end])
                        .ok()
                        .filter(|board| board.kind == "state")
                })
                .map(|board| (before, board))
        }) else {
            continue;
        };
        if let Some(rival) = board.reached_at(asked.x, asked.y) {
            if let Some(now) = open.remove(&rival.player) {
                let named = asked
                    .preview
                    .defender_modifier_text
                    .to_string()
                    .contains(NAMED);
                if named && rival.government.as_deref() == Some(now) {
                    held.insert(rival.player);
                }
            }
        }
        read = Some((at, board));
    }
    held
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let seats = ctx
        .state
        .rivals_with_oligarchic_legacy
        .iter()
        .filter_map(|player| ctx.seat_of_host.get(player).copied())
        .collect();
    ctx.game.observed_oligarchic_legacies = Arc::new(seats);
}

#[cfg(test)]
mod tests;
