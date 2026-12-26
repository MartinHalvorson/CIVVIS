//! The policy cards this run's previews show the rivals to hold.
//!
//! The host does not show a rival's cards. The preview of a blow does name a
//! card's bonus on the unit that would take it, so what the last one said of a
//! rival is what it is taken to have, until the next one or its next
//! government.
//!
//! Two cards are read this way, both +4. A government leaves one behind
//! (`POLICY_GOV_OLIGARCHY`), and with it in a wildcard slot a Communist's Line
//! Infantry still has Oligarchy's bonus: 60 logged games say so of 377 units,
//! and the preview before had said it of 333 of them, with 11 false. Of Wars of
//! Religion it is 163 of 182, with 6 false. A rival's past governments say much
//! less: of the units of former Oligarchies, one in four had the bonus.
//!
//! Cyber Warfare was named 16 times in all, 11 of them after a preview that
//! had named it and with 4 false: too few to go by.

use super::{line_ranges_containing_rc, HostStepCtx, StateRival};
use crate::game::PreviewedCard;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const OLIGARCHY: &str = "GOVERNMENT_OLIGARCHY";

/// The classes Oligarchy reaches, as `Game::oligarchy_applies` has them.
const OLIGARCHY_REACHES: [&str; 4] = [
    "PROMOTION_CLASS_MELEE",
    "PROMOTION_CLASS_ANTI_CAVALRY",
    "PROMOTION_CLASS_NAVAL_MELEE",
    "PROMOTION_CLASS_MONK",
];

const CARDS: [PreviewedCard; 2] = [
    PreviewedCard::OligarchicLegacy,
    PreviewedCard::WarsOfReligion,
];

/// The words the preview has for a card's bonus.
fn words(card: PreviewedCard) -> &'static str {
    match card {
        PreviewedCard::OligarchicLegacy => "from Oligarchy",
        PreviewedCard::WarsOfReligion => "Wars of Religion:",
    }
}

fn reaches(card: PreviewedCard, class: Option<&str>) -> bool {
    match card {
        PreviewedCard::OligarchicLegacy => {
            class.is_some_and(|class| OLIGARCHY_REACHES.contains(&class))
        }
        PreviewedCard::WarsOfReligion => true,
    }
}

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

impl Rival {
    /// Whether a blow at `(x, y)` meets a unit `card` would be named on. An
    /// embarked one never has a bonus, and in a city the city is met.
    fn shows(&self, card: PreviewedCard, x: i32, y: i32) -> bool {
        let mut there = self
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == (x, y) && unit.combat > 0.0)
            .peekable();
        there.peek().is_some()
            && there.all(|unit| unit.embarked != Some(true) && reaches(card, unit.class.as_deref()))
            && !self.cities.iter().any(|city| (city.x, city.y) == (x, y))
    }
}

/// The last state row before a preview, read once for all the blows asked
/// about on it.
fn board_before(raw: &str, states: &[(usize, usize)]) -> Option<Board> {
    states.iter().rev().find_map(|&(start, end)| {
        serde_json::from_str::<Board>(&raw[start..end])
            .ok()
            .filter(|board| board.kind == "state")
    })
}

/// The cards each host player's last preview before the state row at
/// `state_start` named, under the government it still has.
pub(super) fn through(
    raw: &str,
    state_start: usize,
    rivals: &[StateRival],
) -> BTreeSet<(usize, PreviewedCard)> {
    let previews = line_ranges_containing_rc(raw, "\"preview\"");
    let previews = &previews[..previews.partition_point(|&(start, _)| start < state_start)];
    let mut open: BTreeMap<(usize, PreviewedCard), &str> = BTreeMap::new();
    for card in CARDS {
        let words = memchr::memmem::Finder::new(words(card));
        if !previews
            .iter()
            .any(|&(start, end)| words.find(&raw.as_bytes()[start..end]).is_some())
        {
            continue;
        }
        for rival in rivals {
            // An Oligarchy has the bonus of its government, not the card's.
            if let Some(now) = rival.government.as_deref().filter(|government| {
                card != PreviewedCard::OligarchicLegacy || *government != OLIGARCHY
            }) {
                open.insert((rival.player, card), now);
            }
        }
    }
    let states = line_ranges_containing_rc(raw, "\"state\"");
    let mut held = BTreeSet::new();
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
        let at = states.partition_point(|&(state, _)| state < start);
        if read.as_ref().is_none_or(|&(kept, _)| kept != at) {
            read = board_before(raw, &states[..at]).map(|board| (at, board));
        }
        let Some((_, board)) = &read else {
            continue;
        };
        let text = asked.preview.defender_modifier_text.to_string();
        for card in CARDS {
            let met = |rival: &&Rival| rival.shows(card, asked.x, asked.y);
            let Some(rival) = board.rivals.iter().find(met) else {
                continue;
            };
            if let Some(now) = open.remove(&(rival.player, card)) {
                if text.contains(words(card)) && rival.government.as_deref() == Some(now) {
                    held.insert((rival.player, card));
                }
            }
        }
    }
    held
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let cards = ctx.state.previewed_cards.iter();
    let seated = cards
        .filter_map(|&(player, card)| Some((*ctx.seat_of_host.get(&player)?, card)))
        .collect();
    ctx.game.observed_rival_cards = Arc::new(seated);
}

#[cfg(test)]
mod tests;
