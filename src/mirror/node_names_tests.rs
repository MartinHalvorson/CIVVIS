use super::*;
use crate::specmap::SpecMap;

/// The search for the one longer name, as it read every key of the table.
fn by_a_walk<T>(table: &SpecMap<T>, civ6: &str, prefix: &'static str) -> Option<String> {
    let base = civ6.strip_prefix(prefix).unwrap_or(civ6).to_lowercase();
    let short = base.strip_prefix("the_").unwrap_or(&base);
    if table.contains_key(&base) || table.contains_key(short) {
        return civvis_node_name(table, civ6, prefix);
    }
    if ["temple", "university"].contains(&base.as_str()) {
        return None;
    }
    let mut longer = table.keys().filter(|known| {
        (known.as_str().strip_prefix(base.as_str())).is_some_and(|rest| rest.starts_with('_'))
    });
    let only = longer.next()?.to_string();
    longer.next().is_none().then_some(only)
}

fn host_names() -> Vec<String> {
    serde_json::from_str(include_str!("../../data/civ6_type_names.json")).unwrap()
}

/// Every name the host has, and every beginning of one, in every table.
#[cfg(any())]
fn a_shortened_host_name_finds_the_entry_a_walk_over_the_table_finds() {
    fn compare<T>(table: &SpecMap<T>, prefix: &'static str, names: &[String], found: &mut usize) {
        for name in names {
            let mut cut = name.len();
            while cut > 0 {
                let part = &name[..cut];
                let answer = civvis_node_name(table, part, prefix);
                let alias = answer.as_ref().is_some_and(|answer| {
                    let base = part.strip_prefix(prefix).unwrap_or(part).to_lowercase();
                    !answer.starts_with(base.trim_start_matches("the_"))
                });
                if !alias {
                    assert_eq!(answer, by_a_walk(table, part, prefix), "{part} as {prefix}");
                }
                *found += usize::from(answer.is_some());
                cut = name[..cut].rfind('_').unwrap_or(0);
            }
        }
    }
    let rules = crate::rules::Rules::embedded();
    let names = host_names();
    assert!(names.len() > 600);
    let mut found = 0;
    compare(&rules.units, "UNIT_", &names, &mut found);
    compare(&rules.buildings, "BUILDING_", &names, &mut found);
    compare(&rules.wonders, "BUILDING_", &names, &mut found);
    compare(&rules.projects, "PROJECT_", &names, &mut found);
    compare(&rules.districts, "DISTRICT_", &names, &mut found);
    compare(&rules.techs, "TECH_", &names, &mut found);
    compare(&rules.civics, "CIVIC_", &names, &mut found);
    assert!(found > 400, "{found}");
}

/// Buildings and wonders have one prefix, and a wonder's name may begin with a building's.
#[cfg(any())]
fn a_building_is_no_wonder_whose_name_begins_with_its_own() {
    let rules = crate::rules::Rules::embedded();
    let is = |name: &str| {
        let building = civvis_node_name(&rules.buildings, name, "BUILDING_");
        (
            building,
            civvis_node_name(&rules.wonders, name, "BUILDING_"),
        )
    };
    let temple = (Some("temple".to_string()), None);
    assert_eq!(is("BUILDING_TEMPLE"), temple);
    let wonder = (None, Some("temple_artemis".to_string()));
    assert_eq!(is("BUILDING_TEMPLE_ARTEMIS"), wonder);
    let names = host_names();
    for name in names.iter().filter(|name| name.starts_with("BUILDING_")) {
        let (building, wonder) = is(name);
        assert!(building.is_none() || wonder.is_none(), "{name}");
    }
}

/// What a city makes is looked for only among its own kind.
#[cfg(any())]
fn no_table_answers_to_the_name_of_another_kind() {
    fn answers<T>(table: &SpecMap<T>, prefix: &'static str, names: &[String]) {
        for name in names {
            assert_eq!(
                named_as(table, name, prefix),
                civvis_node_name(table, name, prefix),
                "{name} as {prefix}"
            );
        }
        for key in table.keys() {
            // A bare name says nothing of its kind and is looked up as before.
            assert_eq!(named_as(table, key, prefix), Some(key.to_string()));
        }
    }
    let rules = crate::rules::Rules::embedded();
    let names = host_names();
    answers(&rules.units, "UNIT_", &names);
    answers(&rules.buildings, "BUILDING_", &names);
    answers(&rules.wonders, "BUILDING_", &names);
    answers(&rules.projects, "PROJECT_", &names);
    answers(&rules.districts, "DISTRICT_", &names);
}

/// What [`civvis_node`] remembers is what [`spelled_node`] works out: for every
/// host name in every table, asked in turn and asked again, and for a table
/// that has lost a name or got one since.
#[cfg(any())]
fn a_name_asked_for_before_gets_the_answer_it_would_get_now() {
    fn compare<T>(table: &SpecMap<T>, prefix: &'static str, names: &[String]) {
        for name in names.iter().chain(names) {
            assert_eq!(
                civvis_node_name(table, name, prefix),
                spelled_node(table, name, prefix),
                "{name} as {prefix}"
            );
        }
    }
    let rules = crate::rules::Rules::embedded();
    let names = host_names();
    for _ in 0..2 {
        compare(&rules.units, "UNIT_", &names);
        compare(&rules.buildings, "BUILDING_", &names);
        compare(&rules.wonders, "BUILDING_", &names);
        compare(&rules.districts, "DISTRICT_", &names);
        compare(&rules.techs, "TECH_", &names);
        compare(&rules.civics, "CIVIC_", &names);
    }
    let pottery = Some(crate::name!("pottery"));
    let mut techs = rules.techs.clone();
    let ask = |table: &SpecMap<_>, prefix| civvis_node(table, "TECH_POTTERY", prefix);
    assert_eq!(ask(&techs, "TECH_"), pottery);
    assert_eq!(ask(&techs, "CIVIC_"), None);
    let spec = techs.remove("pottery").unwrap();
    assert_eq!(
        (ask(&techs, "TECH_"), ask(&rules.techs, "TECH_")),
        (None, pottery)
    );
    techs.insert("pottery".to_string(), spec);
    assert_eq!(ask(&techs, "TECH_"), pottery);
}
