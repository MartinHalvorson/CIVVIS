use super::*;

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
