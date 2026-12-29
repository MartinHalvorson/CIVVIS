use super::super::*;
use super::{board_before, through, words, Asked, Board, Rival, CARDS, OLIGARCHY};
use crate::game::PreviewedCard::{self, OligarchicLegacy, WarsOfReligion};
use std::collections::{BTreeMap, BTreeSet};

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

/// [`through`] as it was written first: from the board back to the last preview
/// of each rival, over the whole log.
fn walked_back(
    raw: &str,
    state_start: usize,
    rivals: &[StateRival],
) -> BTreeSet<(usize, PreviewedCard)> {
    let mut open: BTreeMap<(usize, PreviewedCard), &str> = BTreeMap::new();
    for (rival, card) in rivals
        .iter()
        .flat_map(|rival| CARDS.map(|card| (rival, card)))
    {
        if let Some(now) = rival.government.as_deref() {
            if card != OligarchicLegacy || now != OLIGARCHY {
                open.insert((rival.player, card), now);
            }
        }
    }
    let states = line_ranges_containing(raw, "\"state\"");
    let mut held = BTreeSet::new();
    for (start, end) in line_ranges_containing(raw, "\"preview\"").into_iter().rev() {
        if start >= state_start {
            continue;
        }
        let asked: Asked = serde_json::from_str(&raw[start..end]).unwrap();
        let at = states.partition_point(|&(state, _)| state < start);
        let Some(Board { rivals: then, .. }) = board_before(raw, &states[..at]) else {
            continue;
        };
        let text = asked.preview.defender_modifier_text.to_string();
        for card in CARDS {
            let met = |rival: &&Rival| rival.shows(card, asked.x, asked.y);
            let Some(rival) = then.iter().find(met) else {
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

/// The kept log grows by a look at a time and is asked on every one of them, now
/// and then for a board it has passed. Each time it says what the whole log says.
#[cfg(any())]
fn a_growing_log_is_read_once_and_says_what_the_whole_one_says() {
    let path = std::path::Path::new("/seat/previewed-cards.jsonl");
    let mut seed = 20_261_227u64;
    let mut pick = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % n
    };
    let texts = [
        "",
        r#""+4 [ICON_Strength] Combat Strength from Oligarchy""#,
        r#""Wars of Religion: +4 [ICON_Strength] Combat Strength""#,
        r#""Wars of Religion: +4", "+4 from Oligarchy""#,
        r#""+5 [ICON_Strength] Combat Strength vs. other Religions""#,
    ];
    let mut starts = Vec::new();
    let mut answers = BTreeSet::new();
    for turn in 1..=400u32 {
        let rivals: Vec<_> = [(3usize, 6), (5, 7)]
            .map(|(player, x)| {
                let class =
                    ["PROMOTION_CLASS_MELEE", "PROMOTION_CLASS_SIEGE"][pick(6) as usize / 5];
                let embarked = pick(9) == 0;
                let government = (pick(8) > 0).then(|| {
                    ["GOVERNMENT_COMMUNISM", "GOVERNMENT_OLIGARCHY"][pick(7) as usize / 6]
                });
                serde_json::json!({"player":player, "civ":"CIVILIZATION_GERMANY",
                    "government":government,
                    "units":[{"id":player, "x":x, "y":6, "kind":"UNIT_LINE_INFANTRY", "hp":100,
                        "class":class, "combat":65, "embarked":embarked}]})
            })
            .into();
        let mut rows =
            serde_json::json!({"kind":"state", "turn":turn, "rivals":rivals}).to_string();
        for _ in 0..pick(4) {
            // The third place is empty.
            let (x, text) = ([6, 7, 2][pick(3) as usize], texts[pick(5) as usize]);
            rows += &format!(
                "\n{{\"kind\":\"preview\",\"turn\":{turn},\"unit\":1,\"x\":{x},\"y\":6,\"verb\":\"ATTACK\",\
                 \"preview\":{{\"defender_modifier_text\":{{\"PREVIEW_TEXT_MODIFIER\":[{text}]}}}}}}"
            );
        }
        append_embedded_events(path, &rows, turn == 1);
        let raw = read_events(path).unwrap();
        starts.push(raw.rfind(r#"{"kind":"state""#).unwrap());
        let mut asked = vec![*starts.last().unwrap()];
        if pick(10) == 0 {
            asked.insert(0, starts[pick(u64::from(turn)) as usize]);
        }
        for start in asked {
            let now = state_from_json(raw[start..].lines().next().unwrap()).unwrap();
            let said = through(&raw, start, &now.rivals);
            assert_eq!(said, walked_back(&raw, start, &now.rivals), "turn {turn}");
            answers.insert(said);
        }
    }
    // Each rival with neither card, with one of them and with both.
    assert_eq!(answers.len(), 16, "{answers:?}");
    append_embedded_events(path, "", true);
}
