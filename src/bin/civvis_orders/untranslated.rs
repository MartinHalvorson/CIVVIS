//! The planned actions that did not become an order, counted by reason.
//!
//! An action is left out because the bridge has no order for its kind, or
//! because it names a unit or a city the mirror cannot find on the host. Those
//! are completely different repairs, so the note says which.

use super::*;
use std::collections::BTreeMap;

/// How many actions the note spells out in full.
const EXAMPLES: usize = 12;

#[derive(Default)]
pub(super) struct Tally {
    counts: BTreeMap<String, usize>,
    examples: Vec<String>,
}

impl Tally {
    /// Count an action [`translate_with_pos`] had no order for. `positions`
    /// holds where the orders before it leave a unit that moved.
    pub(super) fn record(
        &mut self,
        mirror_state: &mirror::LiveMirror,
        positions: &BTreeMap<u32, civvis::Pos>,
        action: &Action,
    ) {
        if self.examples.len() < EXAMPLES {
            self.examples.push(format!("{action:?}"));
        }
        self.add(&reason(mirror_state, positions, action), 1);
    }

    /// Count `count` orders dropped after translation.
    pub(super) fn add(&mut self, reason: &str, count: usize) {
        if count > 0 {
            *self.counts.entry(reason.to_string()).or_insert(0) += count;
        }
    }

    pub(super) fn note(&self, note_bits: &mut Vec<String>) {
        if self.counts.is_empty() {
            return;
        }
        let counts: Vec<String> = self
            .counts
            .iter()
            .map(|(reason, count)| format!("{reason}={count}"))
            .collect();
        note_bits.push(format!("skipped {}", counts.join(" ")));
        note_bits.push(format!("skipped_examples [{}]", self.examples.join(" | ")));
    }
}

/// Why `action` has no order: a unit or a city the mirror cannot name on the
/// host, a condition the host does not meet, or a kind with no counterpart,
/// which goes by the kind's own name.
fn reason(
    mirror_state: &mirror::LiveMirror,
    positions: &BTreeMap<u32, civvis::Pos>,
    action: &Action,
) -> String {
    let stands_on = |unit: &u32| {
        let seen = || mirror_state.game.units.get(unit).map(|unit| unit.pos);
        positions.get(unit).copied().or_else(seen)
    };
    let unit_or = |unit: u32, otherwise: &str| {
        if rebuilt_unit_missing(mirror_state, unit) {
            "unit_not_mapped".to_string()
        } else {
            otherwise.to_string()
        }
    };
    match action {
        Action::MoveTo { unit, to } | Action::Move { unit, to } if stands_on(unit) == Some(*to) => {
            self_tile_move_key(mirror_state, *unit)
        }
        Action::MoveTo { unit, .. }
        | Action::Move { unit, .. }
        | Action::Attack { unit, .. }
        | Action::Ranged { unit, .. }
        | Action::PriorityTarget { unit, .. }
        | Action::PlunderTradeRoute { unit }
        | Action::BuildRailroad { unit }
        | Action::BuildRoad { unit }
        | Action::PillageRoad { unit }
        | Action::RepairRoad { unit }
        | Action::RemoveImprovement { unit }
        | Action::Swap { unit, .. }
        | Action::AirStrike { unit, .. }
        | Action::AirPillage { unit, .. }
        | Action::AirRebase { unit, .. }
        | Action::Paradrop { unit, .. }
        | Action::Jump { unit, .. }
        | Action::AirPatrol { unit, .. }
        | Action::FoundCity { unit }
        | Action::Improve { unit, .. }
        | Action::ImproveBeside { unit, .. }
        | Action::UpgradeUnit { unit }
        | Action::DisbandUnit { unit } => unit_or(*unit, "unit_action_untranslated"),
        Action::Fortify { unit } => unit_or(*unit, "fortify_ineligible_on_host"),
        Action::Produce { .. } => "produce_not_mapped".to_string(),
        Action::KeepCity { .. }
        | Action::RazeCity { .. }
        | Action::LiberateCity { .. }
        | Action::RestoreCity { .. }
        | Action::RefuseCity { .. } => "city_not_mapped".to_string(),
        Action::FoundReligion { .. } => "prophet_not_on_founding_site".to_string(),
        _ => action_variant(action),
    }
}

/// The reason for a move whose destination is the unit's own tile, by unit kind.
///
/// It was the largest single waste class on the ladder: 25,387 dropped orders
/// across 43 live runs. As a bare total it could not say whether that was one
/// stuck Settler, the whole army, or a Trader with nowhere to go. By kind it
/// answered at once: of 249 in five replayed runs all were military, and none
/// was a Settler, a Builder or a Trader.
///
/// Keep the `self_tile_move` prefix. Readers match on it, and the total is the
/// sum over the prefix.
pub(super) fn self_tile_move_key(mirror_state: &mirror::LiveMirror, unit: u32) -> String {
    mirror_state
        .game
        .units
        .get(&unit)
        .map(|unit| format!("self_tile_move:{}", unit.kind))
        .unwrap_or_else(|| "self_tile_move".to_string())
}

/// The action's own kind, read off its Debug form. A list of labels written by
/// hand goes stale without a word from the compiler: one counted 932 actions
/// as `other` over 81 turns, `Action::Improve` among them.
fn action_variant(action: &Action) -> String {
    let text = format!("{action:?}");
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("other")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_action_is_counted_by_what_went_wrong() {
        let (snapshot, state) = crate::tests::local_barbarian_defense_board();
        let mirror = mirror::LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let (&unit, here) = mirror
            .game
            .units
            .iter()
            .find(|(unit, _)| !rebuilt_unit_missing(&mirror, **unit))
            .map(|(unit, seen)| (unit, seen.pos))
            .expect("the board carries a unit of the host's");
        let kind = &mirror.game.units[&unit].kind;
        let missing = mirror.game.units.keys().max().unwrap() + 1_000;
        // A unit that already moved this turn stands where that left it.
        let next = (here.0 + 1, here.1);
        let back = Action::Move { unit, to: here };
        let moved = BTreeMap::from([(unit, next)]);
        assert_eq!(reason(&mirror, &moved, &back), "unit_action_untranslated");
        let again = Action::Move { unit, to: next };
        assert_eq!(
            reason(&mirror, &moved, &again),
            format!("self_tile_move:{kind}")
        );
        for (action, why) in [
            (
                Action::Move { unit, to: here },
                format!("self_tile_move:{kind}"),
            ),
            (
                Action::Move {
                    unit,
                    to: (here.0 + 1, here.1),
                },
                "unit_action_untranslated".to_string(),
            ),
            (
                Action::Move {
                    unit: missing,
                    to: here,
                },
                "unit_not_mapped".to_string(),
            ),
            (
                Action::Fortify { unit },
                "fortify_ineligible_on_host".to_string(),
            ),
            (
                Action::Fortify { unit: missing },
                "unit_not_mapped".to_string(),
            ),
            (Action::EndTurn, "EndTurn".to_string()),
        ] {
            assert_eq!(
                reason(&mirror, &BTreeMap::new(), &action),
                why,
                "{action:?}"
            );
        }
    }

    #[test]
    fn the_note_adds_up_the_reasons_and_shows_a_few_actions() {
        let (snapshot, state) = crate::tests::local_barbarian_defense_board();
        let mirror = mirror::LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let mut tally = Tally::default();
        let mut note = Vec::new();
        tally.add("fortify_spent_or_swapped", 0);
        tally.note(&mut note);
        assert!(note.is_empty(), "nothing was dropped");

        for _ in 0..EXAMPLES + 3 {
            tally.record(&mirror, &BTreeMap::new(), &Action::EndTurn);
        }
        tally.add("fortify_spent_or_swapped", 2);
        tally.note(&mut note);
        assert_eq!(note[0], "skipped EndTurn=15 fortify_spent_or_swapped=2");
        assert_eq!(note[1].matches("EndTurn").count(), EXAMPLES);
    }
}
