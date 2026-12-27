use super::super::*;
use super::through;
use crate::game::PreviewedCard::{self, OligarchicLegacy, WarsOfReligion};
use std::collections::BTreeSet;

const LINE: &str = "PROMOTION_CLASS_MELEE";

/// Germany with one unit at (6, 6), as a state row has it.
fn state(turn: u32, government: &str, class: &str, more: &str) -> String {
    format!(
        r#"{{"kind":"state","turn":{turn},"rivals":[{{"player":3,"civ":"CIVILIZATION_GERMANY",
        "government":"GOVERNMENT_{government}","at_war":true,
        "units":[{{"id":7,"x":6,"y":6,"kind":"UNIT_LINE_INFANTRY","class":"{class}","combat":65,"hp":100}}{more}]}}]}}"#
    )
    .replace('\n', "")
}

/// A preview of a blow at `(x, 6)`.
fn preview(x: i32, named: bool) -> String {
    let text = if named {
        r#"{"PREVIEW_TEXT_MODIFIER":["+4 [ICON_Strength] Combat Strength from Oligarchy"]}"#
    } else {
        "{}"
    };
    format!(
        r#"{{"kind":"preview","unit":1,"x":{x},"y":6,"verb":"ATTACK","preview":{{"defender_modifier_text":{text}}}}}"#
    )
}

/// What the last state row of the log is told.
fn told(rows: &[String]) -> BTreeSet<(usize, PreviewedCard)> {
    let raw = rows.join("\n");
    let start = raw.rfind(r#"{"kind":"state""#).unwrap();
    let now = state_from_json(raw[start..].lines().next().unwrap()).unwrap();
    through(&raw, start, &now.rivals)
}

#[cfg(any())]
fn the_last_preview_of_a_rival_says_whether_it_holds_the_card() {
    let communist = |turn| state(turn, "COMMUNISM", LINE, "");
    let held = BTreeSet::from([(3, OligarchicLegacy)]);
    let (yes, no) = (preview(6, true), preview(6, false));
    for (rows, says) in [
        (vec![communist(9), yes.clone(), communist(10)], true),
        (vec![communist(9), communist(10)], false),
        (vec![communist(9), communist(10), yes.clone()], false),
        (
            vec![
                communist(8),
                yes.clone(),
                communist(9),
                no.clone(),
                communist(10),
            ],
            false,
        ),
        (
            vec![
                communist(8),
                no.clone(),
                communist(9),
                yes.clone(),
                communist(10),
            ],
            true,
        ),
        // A blow at an empty tile says nothing of anyone.
        (
            vec![
                communist(8),
                yes.clone(),
                communist(9),
                preview(2, false),
                communist(10),
            ],
            true,
        ),
    ] {
        assert_eq!(told(&rows) == held, says, "{rows:#?}");
    }
}

#[cfg(any())]
fn a_preview_under_another_government_is_not_kept() {
    let yes = preview(6, true);
    for (then, now) in [
        ("OLIGARCHY", "COMMUNISM"),
        ("MONARCHY", "COMMUNISM"),
        ("OLIGARCHY", "OLIGARCHY"),
    ] {
        let rows = [
            state(9, then, LINE, ""),
            yes.clone(),
            state(10, now, LINE, ""),
        ];
        assert!(told(&rows).is_empty(), "{then} then {now}");
    }
}

#[cfg(any())]
fn a_unit_the_bonus_cannot_reach_says_nothing() {
    let (yes, no) = (preview(6, true), preview(6, false));
    let shown = state(8, "COMMUNISM", LINE, "");
    let now = state(10, "COMMUNISM", LINE, "");
    let embarked =
        state(9, "COMMUNISM", LINE, "").replace(r#""combat":65"#, r#""combat":65,"embarked":true"#);
    let in_a_city = state(9, "COMMUNISM", LINE, "")
        .replace(r#""units""#, r#""cities":[{"id":2,"x":6,"y":6}],"units""#);
    for between in [
        state(9, "COMMUNISM", "PROMOTION_CLASS_RANGED", ""),
        embarked,
        in_a_city,
    ] {
        let rows = [
            shown.clone(),
            yes.clone(),
            between.clone(),
            no.clone(),
            now.clone(),
        ];
        assert_eq!(
            told(&rows),
            BTreeSet::from([(3, OligarchicLegacy)]),
            "{between}"
        );
    }
}

#[cfg(any())]
fn the_card_is_on_the_units_it_reaches_on_rebuild_and_on_sync() {
    let ground = |turn| {
        let plots = (0..10)
            .flat_map(|x| (0..10).map(move |y| (x, y)))
            .map(|(x, y)| {
                serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"}))
                    .unwrap()
            })
            .collect();
        Snapshot::from_chunks(&[TilesChunk {
            turn,
            width: 20,
            height: 20,
            chunk: 1,
            plots,
        }])
    };
    let guns = r#",{"id":8,"x":8,"y":6,"kind":"UNIT_FIELD_CANNON","class":"PROMOTION_CLASS_RANGED","combat":50,"ranged":60,"hp":100}"#;
    let board = |turn, held: bool| {
        let mut state = state_from_json(&state(turn, "COMMUNISM", LINE, guns)).unwrap();
        state.previewed_cards = held.then_some((3, OligarchicLegacy)).into_iter().collect();
        state
    };
    let strength = |mirror: &LiveMirror| {
        ["line_infantry", "field_cannon"].map(|kind| {
            let mut units = mirror.game.units.values();
            let unit = units.find(|unit| unit.kind == kind).unwrap();
            mirror.game.unit_strength(unit, true)
        })
    };
    let mut mirror = LiveMirror::new(&ground(90), &board(90, true), 4, 0, 250, 0);
    let with = strength(&mirror);
    mirror.sync(&ground(91), &board(91, false), 0);
    let without = strength(&mirror);
    assert_eq!([with[0] - without[0], with[1] - without[1]], [4.0, 0.0]);
    mirror.sync(&ground(92), &board(92, true), 0);
    assert_eq!(strength(&mirror), with);
    let saved = serde_json::to_string(&mirror.game).unwrap();
    let again: crate::game::Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(again.observed_rival_cards, mirror.game.observed_rival_cards);
}

#[cfg(any())]
fn wars_of_religion_is_read_from_any_class_and_beside_the_other_card() {
    let guns = |turn| state(turn, "OLIGARCHY", "PROMOTION_CLASS_SIEGE", "");
    let text = |named: &str| {
        format!(
            r#"{{"kind":"preview","unit":1,"x":6,"y":6,"verb":"ATTACK","preview":{{"defender_modifier_text":{{"PREVIEW_TEXT_MODIFIER":[{named}]}}}}}}"#
        )
    };
    let wars = "\"Wars of Religion: +4 [ICON_Strength] Combat Strength vs. civilizations following another Religion.\"";
    let rows = [guns(9), text(wars), guns(10)];
    assert_eq!(told(&rows), BTreeSet::from([(3, WarsOfReligion)]));
    // Philip II's trait has the same words without the card's name.
    let philip =
        "\"+5 [ICON_Strength] Combat Strength vs. civilizations following another Religion.\"";
    let rows = [guns(8), text(wars), guns(9), text(philip), guns(10)];
    assert!(told(&rows).is_empty());

    let line = |turn| state(turn, "FASCISM", LINE, "");
    let both = format!("{wars},\"+4 [ICON_Strength] Combat Strength from Oligarchy\"");
    let rows = [line(9), text(&both), line(10)];
    assert_eq!(
        told(&rows),
        BTreeSet::from([(3, OligarchicLegacy), (3, WarsOfReligion)])
    );
    // The gunner that comes after says nothing of Oligarchy's.
    let gunner = state(10, "FASCISM", "PROMOTION_CLASS_SIEGE", "");
    let rows = [line(9), text(&both), gunner, text("\"\""), line(11)];
    assert_eq!(told(&rows), BTreeSet::from([(3, OligarchicLegacy)]));
}
