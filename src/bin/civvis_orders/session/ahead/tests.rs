use super::*;
use civvis::mirror::{StateCity, StateDistrict, StateMenuItem};

const MARS: &str = "PROJECT_LAUNCH_MARS_BASE";
const GRANTS: &str = "PROJECT_ENHANCE_DISTRICT_CAMPUS";
const MEND: &str = "PROJECT_REPAIR_OUTER_DEFENSES";

/// Two cities with a Spaceport each, the first with a turn to go on `build`.
fn two_pads(build: &str) -> (LiveMirror, StateSnapshot) {
    let (snapshot, mut state) = crate::tests::local_barbarian_defense_board();
    let pad = |id: i64, x: i32| StateCity {
        id,
        name: format!("Pad {id}"),
        x,
        y: 4,
        pop: 9,
        districts: [("DISTRICT_SPACEPORT", 1), ("DISTRICT_CAMPUS", -1)]
            .map(|(kind, dx)| StateDistrict {
                kind: kind.to_owned(),
                x: x + dx,
                y: 4,
                complete: true,
                ..Default::default()
            })
            .to_vec(),
        buildable: Some(
            [MARS, GRANTS, MEND, "UNIT_BUILDER"]
                .map(|t| StateMenuItem {
                    t: t.to_owned(),
                    ..Default::default()
                })
                .to_vec(),
        ),
        ..Default::default()
    };
    state.hostiles.clear();
    state.units.clear();
    state.cities = vec![pad(7, 2), pad(8, 8)];
    state.cities[0].producing = Some(build.to_owned());
    state.cities[0].production_turns = 1.0;
    state.techs = [
        "TECH_WRITING",
        "TECH_NANOTECHNOLOGY",
        "TECH_SMART_MATERIALS",
    ]
    .map(str::to_owned)
    .to_vec();
    state.science_projects = Some(vec![
        "PROJECT_LAUNCH_EARTH_SATELLITE".to_owned(),
        "PROJECT_LAUNCH_MOON_LANDING".to_owned(),
    ]);
    (LiveMirror::new(&snapshot, &state, 2, 1, 500, 0), state)
}

fn can(board: &LiveMirror, city: i64, project: &str) -> bool {
    let project = civvis::name::Name::new(project);
    let item = civvis::game::Item::Project { project };
    board.game.can_produce(0, board.cid_of[&city], &item)
}

fn menus(state: &StateSnapshot) -> Vec<Vec<&str>> {
    (state.cities.iter())
        .map(|city| {
            city.buildable
                .iter()
                .flatten()
                .map(|row| row.t.as_str())
                .collect()
        })
        .collect()
}

#[test]
fn a_flown_stage_is_not_asked_for_again_and_the_next_one_may_be() {
    let (mut board, mut state) = two_pads(MARS);
    assert!(can(&board, 8, "launch_mars_colony"));
    assert!(!can(&board, 8, "exoplanet_expedition"), "Mars first");
    assert_eq!(foresee(&mut board, &mut state), [(7, MARS.to_owned())]);
    for city in [7, 8] {
        assert!(!can(&board, city, "launch_mars_colony"), "{city}");
        assert!(can(&board, city, "exoplanet_expedition"), "{city}");
    }
    assert_eq!(menus(&state), vec![vec![GRANTS, MEND, "UNIT_BUILDER"]; 2]);
    assert!(state.science_projects.unwrap().contains(&MARS.to_owned()));
    assert_eq!(state.cities[0].producing, None);
    // A host that names no stages is not given any.
    let (mut board, mut state) = two_pads(MARS);
    state.science_projects = None;
    foresee(&mut board, &mut state);
    assert_eq!(state.science_projects, None);
}

#[test]
fn a_project_that_repeats_stays_on_the_menus() {
    let (mut board, mut state) = two_pads(GRANTS);
    let (flown, before) = (state.science_projects.clone(), state.clone());
    assert_eq!(foresee(&mut board, &mut state), [(7, GRANTS.to_owned())]);
    assert_eq!(menus(&state), menus(&before));
    assert_eq!(state.science_projects, flown);
    assert!(can(&board, 7, "campus_research_grants"));
    assert!(can(&board, 7, "launch_mars_colony"));
}

/// A city asked for a second repair of a wall that was whole by then (turn 123 of a game
/// with six civilizations, 2027-01-02). The host refused, and the city stood idle.
#[test]
fn a_wall_mended_by_then_is_not_mended_again() {
    let (mut board, mut state) = two_pads(MEND);
    assert_eq!(foresee(&mut board, &mut state), [(7, MEND.to_owned())]);
    assert_eq!(
        menus(&state),
        [
            vec![MARS, GRANTS, "UNIT_BUILDER"],
            vec![MARS, GRANTS, MEND, "UNIT_BUILDER"],
        ]
    );
    assert!(!can(&board, 7, "repair_outer_defenses"));
}
