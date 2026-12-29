//! Attribute current-turn rejected Builder work to its exact unit and tile.

use super::{line_ranges_containing_rc, turn_may_be_any, StateSnapshot};
use crate::Pos;
use serde::Deserialize;
use std::collections::BTreeSet;

pub(super) mod held_steps;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BuilderWorkVerb {
    HarvestResource,
    RemoveFeature,
    PlantForest,
    ClearContamination,
    Repair,
}

impl BuilderWorkVerb {
    pub fn wire(self) -> &'static str {
        match self {
            Self::HarvestResource => "HARVEST_RESOURCE",
            Self::RemoveFeature => "REMOVE_FEATURE",
            Self::PlantForest => "PLANT_FOREST",
            Self::ClearContamination => "CLEAR_CONTAMINATION",
            Self::Repair => "REPAIR",
        }
    }

    fn denial(self) -> &'static str {
        match self {
            Self::HarvestResource => "cannot_HARVEST_RESOURCE",
            Self::RemoveFeature => "cannot_REMOVE_FEATURE",
            Self::PlantForest => "cannot_PLANT_FOREST",
            Self::ClearContamination => "cannot_CLEAR_CONTAMINATION",
            Self::Repair => "cannot_REPAIR",
        }
    }

    const ALL: [Self; 5] = [
        Self::HarvestResource,
        Self::RemoveFeature,
        Self::PlantForest,
        Self::ClearContamination,
        Self::Repair,
    ];

    pub fn from_wire(verb: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.wire() == verb)
    }
}

#[derive(Deserialize)]
struct Denial<'a> {
    kind: &'a str,
    ctx: &'a str,
    turn: u32,
    frame: u32,
    unit: i64,
    unit_kind: &'a str,
    at: [i32; 2],
    x: i32,
    y: i32,
    moves: f64,
    verb: BuilderWorkVerb,
    why: &'a str,
}

pub(super) fn before(
    raw: &str,
    board_start: usize,
    state: &StateSnapshot,
) -> BTreeSet<(i64, Pos, BuilderWorkVerb)> {
    let mut denied = BTreeSet::new();
    if state.frame == 0 {
        return denied;
    }
    for operation in BuilderWorkVerb::ALL {
        let hits = line_ranges_containing_rc(raw, operation.denial());
        for &(start, end) in hits.iter().take_while(|&&(start, _)| start < board_start) {
            let line = &raw[start..end];
            if !turn_may_be_any(line, &[state.turn]) {
                continue;
            }
            let Ok(event) = serde_json::from_str::<Denial<'_>>(line) else {
                continue;
            };
            if event.kind != "order_refused"
                || event.ctx != "agent"
                || event.turn != state.turn
                || event.frame >= state.frame
                || event.unit_kind != "UNIT_BUILDER"
                || event.verb != operation
                || event.why != operation.denial()
                || event.at != [event.x, event.y]
                || event.moves <= 0.0
            {
                continue;
            }
            if state.units.iter().any(|unit| {
                unit.id == event.unit
                    && unit.kind == "UNIT_BUILDER"
                    && (unit.x, unit.y) == (event.x, event.y)
                    && unit.build_charges.is_some_and(|charges| charges > 0)
                    && unit.moves == event.moves
            }) {
                denied.insert((event.unit, (event.x, event.y), operation));
            }
        }
    }
    denied
}

#[cfg(test)]
mod tests {
    use super::*;

    // Amanitore original two-seat game 191200Z, Builder 262146 on t9.
    const REFUSED: &str = r#"{"kind":"order_refused","ctx":"agent","turn":9,"frame":0,"unit":262146,"unit_kind":"UNIT_BUILDER","at":[31,17],"x":31,"y":17,"moves":2,"verb":"HARVEST_RESOURCE","why":"cannot_HARVEST_RESOURCE"}"#;
    const BOARD: &str = r#"{"kind":"state","turn":9,"frame":1,"units":[{"id":262146,"kind":"UNIT_BUILDER","x":31,"y":17,"moves":2,"build_charges":2}]}"#;

    #[cfg(any())]
    fn native_state_loader_populates_only_the_selected_boards_denials() {
        let path = std::env::temp_dir().join(format!(
            "civvis-builder-denials-{}.jsonl",
            std::process::id()
        ));
        let next = BOARD.replace("\"turn\":9", "\"turn\":10");
        let future = REFUSED.replace("HARVEST_RESOURCE", "PLANT_FOREST");
        std::fs::write(&path, format!("{REFUSED}\n{BOARD}\n{future}\n{next}\n")).unwrap();
        let wanted = crate::mirror::state_from_events(&path, Some(9)).unwrap();
        let latest = crate::mirror::state_from_events(&path, None).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            wanted.refused_builder_sites,
            BTreeSet::from([(262146, (31, 17), BuilderWorkVerb::HarvestResource)])
        );
        assert!(latest.refused_builder_sites.is_empty());
    }

    #[cfg(any())]
    fn builder_denial_is_seen_only_by_the_later_matching_board() {
        let refused = REFUSED;
        let mut state: StateSnapshot = serde_json::from_str(BOARD).unwrap();
        let board = r#"{"kind":"state","turn":9,"frame":1}"#;
        let future = refused.replace("HARVEST_RESOURCE", "PLANT_FOREST");
        let raw = format!("{refused}\n{board}\n{future}\n");
        let start = raw.find(board).unwrap();
        assert_eq!(
            before(&raw, start, &state),
            BTreeSet::from([(262146, (31, 17), BuilderWorkVerb::HarvestResource)])
        );
        for altered in [
            refused.replace("\"frame\":0", "\"frame\":1"),
            refused.replace("\"turn\":9", "\"turn\":8"),
            refused.replace("\"moves\":2", "\"moves\":0"),
            refused.replace("[31,17]", "[31,16]"),
            refused.replace("cannot_HARVEST_RESOURCE", "builder_work_position_changed"),
            refused.replace("\"unit\":262146", "\"unit\":262147"),
        ] {
            assert!(before(&altered, altered.len(), &state).is_empty());
        }
        state.units[0].x -= 1;
        assert!(before(&raw, start, &state).is_empty());
        state.units[0].x += 1;
        state.units[0].moves = 1.0;
        assert!(before(&raw, start, &state).is_empty());
    }

    #[cfg(any())]
    fn cannot_repair_denial_is_attributed_to_the_standing_builder_and_tile() {
        // Series 3 Game 5 (rhai5-ffa-20261227T140851Z-p3), Builder 7929887 on
        // a drought-pillaged Farm at (11, 36) on t166.
        let refused = r#"{"at":[11,36],"ctx":"agent","frame":0,"kind":"order_refused","max_moves":2,"moves":2,"turn":166,"unit":7929887,"unit_kind":"UNIT_BUILDER","verb":"REPAIR","why":"cannot_REPAIR","x":11,"y":36}"#;
        let board = r#"{"kind":"state","turn":166,"frame":1,"units":[{"id":7929887,"kind":"UNIT_BUILDER","x":11,"y":36,"moves":2,"build_charges":3}]}"#;
        let state: StateSnapshot = serde_json::from_str(board).unwrap();
        let raw = format!("{refused}\n{board}\n");
        let start = raw.find(board).unwrap();
        assert_eq!(
            before(&raw, start, &state),
            BTreeSet::from([(7929887, (11, 36), BuilderWorkVerb::Repair)])
        );
        assert_eq!(
            BuilderWorkVerb::from_wire("REPAIR"),
            Some(BuilderWorkVerb::Repair)
        );
    }
}
