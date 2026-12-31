use super::*;
use crate::ai::{AdvancedAi, BasicAi};

const RIVAL: usize = 1;

/// A board whose rival has two grown cities and the figures `told`.
fn board(told: ToldYields) -> (Game, Vec<u32>) {
    let mut game = Game::new(3, 24, 20, 71, 500, 0);
    let cities = [((6, 6), 4), ((13, 6), 7)].map(|(pos, pop)| {
        let cid = game.place_city(RIVAL, pos, None);
        game.cities.get_mut(&cid).unwrap().pop = pop;
        cid
    });
    game.tell_yields_of(RIVAL, told);
    (game, cities.to_vec())
}

fn figures() -> ToldYields {
    ToldYields {
        food: Some(60.5),
        production: Some(48.25),
        science: Some(41.5),
        culture: Some(23.25),
        faith: Some(9.0),
    }
}

/// What a rule adds up that knows nothing of the figures.
fn added_up(game: &Game, seat: usize) -> Yields {
    let mut sum = game.modeled_yields(seat);
    sum.add(game.yield_correction(seat).unwrap_or_default());
    sum
}

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-9
}

#[test]
fn what_a_rival_makes_is_read_without_working_out_its_cities() {
    let (game, _) = board(figures());
    assert_eq!(AdvancedAi::seat_science_per_turn(&game, RIVAL), 41.5);
    assert_eq!(BasicAi::seat_culture_per_turn(&game, RIVAL), 23.25);
    assert_eq!(BasicAi::seat_production_per_turn(&game, RIVAL), 48.25);
    let rival = &game.observed_rival_yields[&RIVAL];
    assert!(rival.correction.get().is_none(), "nobody asked for it");

    let sum = added_up(&game, RIVAL);
    assert!(close(sum.science, 41.5) && close(sum.culture, 23.25) && close(sum.faith, 9.0));
    assert!(close(sum.food, 60.5) && close(sum.production, 48.25));
    assert_eq!(crate::obs::empire_output(&game, RIVAL).science, sum.science);
}

#[test]
fn a_figure_that_was_not_told_is_what_the_cities_make() {
    let (game, _) = board(ToldYields {
        production: None,
        ..figures()
    });
    let made = game.modeled_yields(RIVAL).production;
    assert!(made > 0.0);
    assert_eq!(BasicAi::seat_production_per_turn(&game, RIVAL), made);
    assert_eq!(game.yield_correction(RIVAL).unwrap().production, 0.0);
}

#[test]
fn a_seat_the_host_told_nothing_of_has_no_correction() {
    let (mut game, _) = board(figures());
    assert!(game.has_yield_correction(RIVAL) && !game.has_yield_correction(2));
    game.tell_yields_of(RIVAL, ToldYields::default());
    assert!(!game.has_yield_correction(RIVAL));
    assert_eq!(game.yield_correction(RIVAL), None);
}

/// Every way a city leaves or joins its owner takes what it made along with it.
#[test]
fn a_lost_city_takes_its_yields_out_of_the_figure() {
    type Change = fn(&mut Game, u32);
    let ways: [(&str, Change); 3] = [
        ("taken", |game, cid| game.transfer_city(cid, 0, true)),
        ("changed on the host", |game, cid| {
            game.mirror_set_city_owner(cid, 0);
        }),
        ("gone from the host", |game, cid| {
            game.mirror_remove_city(cid);
        }),
    ];
    for (way, change) in ways {
        let (mut game, cities) = board(figures());
        let lost = game.city_yields(cities[1]).science;
        assert!(lost > 0.0);
        change(&mut game, cities[1]);
        assert!(game.told_yields(RIVAL).is_none(), "{way}");
        let science = AdvancedAi::seat_science_per_turn(&game, RIVAL);
        assert!(
            science < 41.5 - 0.5 * lost,
            "{way}: {science} without {lost}"
        );
    }
    let (mut game, _) = board(figures());
    game.place_city(RIVAL, (6, 13), None);
    assert!(AdvancedAi::seat_science_per_turn(&game, RIVAL) > 41.5);
}

#[test]
fn a_saved_board_reads_the_same_figures() {
    let (game, _) = board(figures());
    let json = serde_json::to_string(&game).unwrap();
    let loaded: Game = serde_json::from_str(&json).unwrap();
    assert!(loaded.told_yields(RIVAL).is_none());
    let science = AdvancedAi::seat_science_per_turn(&loaded, RIVAL);
    assert!(close(science, 41.5), "{science}");
}

/// A rule that looks into the field itself finds nothing of a rival on a live board, and
/// everything in the simulator, where it is tested.
#[test]
fn no_rule_reads_the_corrections_past_the_figures() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    // Where the corrections are made, kept and handed out.
    let own = ["game", "game.rs", "mirror", "mirror.rs", "bin"].map(|name| source.join(name));
    let mut folders = vec![source];
    let mut read = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if own.contains(&path) {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.contains("tests") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for (number, line) in source.lines().enumerate() {
                let writes = line.contains("&mut ") || line.contains("= Arc::new(");
                let tells = line.trim_start().starts_with("//");
                if line.contains("observed_yield_adjustments") && !writes && !tells {
                    read.push(format!("{name}:{}", number + 1));
                }
            }
        }
    }
    assert!(read.is_empty(), "ask `Game::yield_correction`: {read:?}");
}
