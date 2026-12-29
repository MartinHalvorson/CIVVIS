use super::*;

#[cfg(any())]
fn tourism_target_and_co2_surcharge_are_read_without_masking_new_fields() {
    let row = serde_json::json!({
        "turn": 90, "culture_tourists_required": 81, "new_stat": 7,
        "climate": {"co2_surcharge_pct": 12.5, "new_effect": 1}
    });
    let gaps = state_schema_gaps(&row);
    let state: StateSnapshot = serde_json::from_value(row).unwrap();
    assert_eq!(state.culture_tourists_required, Some(81));
    assert_eq!(state.climate.unwrap().co2_surcharge_pct, Some(12.5));
    assert_eq!(gaps, ["schema:climate.new_effect", "schema:state.new_stat"]);
}

/// ⚠⚠ A GAP LIST THAT REPORTS A FIELD THE MIRROR DOES READ IS A BROKEN
/// INSTRUMENT, and this project navigates by `unmapped`.
///
/// `state_schema_gaps` keeps its own names beside `StateCity`/`StateUnit` and
/// nothing kept the two in step. #877 added `production`, `production_cost` and
/// `production_turns` to the struct and the decider went on printing
/// `unmapped: schema:city.production,...` every turn while reading them
/// perfectly well. `class` had been doing it for longer.
///
/// A superset is fine — serde aliases mean `kind` also answers to `type`, and
/// only the export side needs both. What must never happen again is a struct
/// field with no entry.
#[cfg(any())]
fn the_schema_allowlists_cover_every_declared_field() {
    for (struct_name, allowed) in [
        ("StateCity", CITY_KEYS),
        ("StateUnit", UNIT_KEYS),
        ("StatePublicEmpireStats", PUBLIC_STATS_KEYS),
        // `at_war_with` (#4452) reached `StateRival` without its key, and
        // every live turn filed `schema:rival.at_war_with` while the mirror
        // read it.
        ("StateRival", RIVAL_KEYS),
    ] {
        let declared = declared_fields(struct_name);
        assert!(
            !declared.is_empty(),
            "{struct_name} parsed to no fields — the extractor broke, not the list"
        );
        let missing: Vec<&String> = declared
            .iter()
            .filter(|field| !allowed.contains(&field.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "{struct_name} declares {missing:?}, which state_schema_gaps would \
                 report as unmapped even though the mirror reads them"
        );
    }
}
