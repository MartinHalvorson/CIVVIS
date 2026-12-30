use super::*;
use crate::ai::{Ai, BasicAi};

/// A world its civilizations have built up, with everything modern paid for:
/// what makes a yield early is a Farm, and late a dozen things.
fn grown_world(turns: usize) -> Game {
    let mut game = Game::new_full(4, 40, 26, 7_301, 250, 4, false);
    let mut players: Vec<BasicAi> = game.players.iter().map(|_| BasicAi::new()).collect();
    for _ in 0..turns {
        for (pid, player) in players.iter_mut().enumerate() {
            if game.players[pid].alive {
                player.take_turn(&mut game, pid);
            }
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    game
}

fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 1e-6, "{what}: {a} and {b}");
}

/// The lines of every box add up to its figure, and the figure is the one the
/// standings show.
fn boxes_agree(game: &Game) {
    for pid in 0..game.players.len() {
        if !game.players[pid].is_major() {
            continue;
        }
        let ids = game.player_city_ids(pid);
        for id in &ids {
            let books = game.city_books(*id);
            let made = game.city_yields(*id);
            assert_eq!(books.yields, made, "the notes change nothing");
            for (key, of, _) in YIELDS {
                let mut lines = Lines::default();
                books.tell(of, &mut lines);
                near(lines.sum(), of(&made), key);
                let unnamed = lines.paid.get(&PaidBy::Other).map_or(0.0, |line| line.0);
                near(unnamed, 0.0, "every source of a yield is named");
            }
            let city = &game.cities[id];
            let rates = game.city_production_rates(city, made.production);
            let told = game.city_stat_sources(city);
            near(told["production"].total, rates.base, "a city's base");
            near(
                told["production_effective"].total,
                rates.effective,
                "effective",
            );
            for (key, sources) in &told {
                adds_up(key, sources);
            }
        }
        let told = game.stat_sources(pid);
        for (key, sources) in &told {
            adds_up(key, sources);
        }
        let output = crate::obs::empire_output(game, pid);
        near(told["science"].total, output.science, "science");
        near(told["culture"].total, output.culture, "culture");
        near(told["faith"].total, output.faith, "faith");
        near(told["gold"].total, game.players[pid].gold_per_turn, "gold");
        near(told["tourism"].total, game.tourism_per_turn(pid), "tourism");
        near(told["military"].total, game.military_power(pid), "military");
        near(told["score"].total, game.score(pid) as f64, "score");
        let mut rates = ProductionRates::default();
        for id in &ids {
            let made = game.city_yields(*id).production;
            rates.add(game.city_production_rates(&game.cities[id], made));
        }
        near(told["production"].total, rates.base, "base");
        near(
            told["production_effective"].total,
            rates.effective,
            "effective",
        );
    }
}

fn adds_up(key: &str, sources: &StatSources) {
    if sources.lines.is_empty() {
        return;
    }
    let sum: f64 = sources.lines.iter().map(|line| line.amount).sum();
    near(sum, sources.total, key);
}

#[test]
fn the_lines_of_every_box_add_up_to_the_figure_beside_it() {
    let game = grown_world(110);
    assert!(game.cities.len() > 8, "a world with something in it");
    boxes_agree(&game);
}

/// Player 0's one city under Rome, with nothing beside it but a city-state.
fn one_city(rules: BaseRuleset) -> (Game, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(2, 32, 20, 91_986, 120, 1)
    });
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("a Settler");
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    game.players[0].civ = "Rome".to_string();
    (game, city)
}

fn galley() -> Item {
    Item::Unit {
        unit: crate::name!("galley"),
    }
}

/// The city's two rates, which its boxes agree with line by line.
fn rates_of(game: &Game, id: u32) -> ProductionRates {
    let city = &game.cities[&id];
    let rates = game.city_production_rates(city, game.city_yields(id).production);
    let told = game.city_stat_sources(city);
    near(told["production"].total, rates.base, "base");
    near(told["production_effective"].total, rates.effective, "both");
    for (key, sources) in &told {
        adds_up(key, sources);
    }
    rates
}

fn line(game: &Game, id: u32, key: &str, label: &str) -> f64 {
    let told = game.city_stat_sources(&game.cities[&id]);
    let mut lines = told[key].lines.iter();
    lines
        .find(|line| line.label == label)
        .map_or(0.0, |line| line.amount)
}

/// Envoys are there to stay: what they pay toward a unit is base, and a card on
/// top of it is not.
#[test]
fn what_envoys_pay_toward_the_build_is_base_production() {
    let (mut game, city) = one_city(BaseRuleset::Civ6);
    game.cities.get_mut(&city).expect("it").queue = vec![galley()];
    let before = rates_of(&game, city);
    let minor = (0..game.players.len())
        .find(|&pid| game.players[pid].is_city_state())
        .expect("a city-state");
    game.players[minor].civ = "Carthage".to_string();
    assert_eq!(game.cs_type("Carthage"), "militaristic");
    game.record_contact(0, minor);
    game.set_envoys(0, minor, 1);
    let with_envoy = rates_of(&game, city);
    assert!(with_envoy.base > before.base, "{before:?} {with_envoy:?}");
    near(
        with_envoy.effective,
        with_envoy.base,
        "nothing to rearrange",
    );
    let paid = line(&game, city, "production", "City-state envoys");
    near(paid, with_envoy.base - before.base, "the box says who");

    let card = crate::name!("maritime_industries");
    game.players[0].policies.insert(card);
    let with_card = rates_of(&game, city);
    near(with_card.base, with_envoy.base, "the card is no base");
    near(
        with_card.effective,
        2.0 * with_envoy.base,
        "it doubles both",
    );
}

/// Mali's own -30% toward a building multiplies what its cards add, and its
/// base is what is left without them.
#[test]
fn a_civilizations_own_percentage_is_base_and_a_card_is_not() {
    let (mut game, city) = one_city(BaseRuleset::Civ6);
    game.players[0].civ = "Mali".to_string();
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    game.cities.get_mut(&city).expect("it").queue = vec![walls];
    let made = game.city_yields(city).production;
    let plain = rates_of(&game, city);
    near(plain.base, 0.7 * made, "less for a building");
    near(plain.effective, 0.7 * made, "and no card");
    game.players[0].policies.insert(crate::name!("limes"));
    let hurried = rates_of(&game, city);
    near(hurried.base, 0.7 * made, "Limes is no base");
    near(hurried.effective, 1.4 * made, "twice what is left");
    let cards = line(&game, city, "production_effective", "Policy cards");
    near(cards, 0.7 * made, "all of it the card's");
}

/// A league game's Victor adds to the city's own Production while it trains, and
/// can be sent elsewhere.
#[test]
fn a_governors_percentage_toward_units_is_no_base_production() {
    let (mut game, city) = one_city(BaseRuleset::Bbg);
    game.cities.get_mut(&city).expect("it").queue = vec![galley()];
    let titles = "district_governor_titles".to_string();
    game.players[0].counters.insert(titles, 10);
    game.do_appoint_governor(0, "victor", city)
        .expect("a Governor");
    game.do_promote_governor(0, "victor", "defense_logistics")
        .expect("a title");
    let before = rates_of(&game, city);
    game.turn += 10;
    let kind = crate::game::build_speed::OrderKind::Unit;
    assert_eq!(game.order_production_pct(&game.cities[&city], kind), 25.0);
    let after = rates_of(&game, city);
    near(after.base, before.base, "he may leave");
    near(after.effective, 1.25 * before.effective, "+25%");
    let his = line(&game, city, "production_effective", "Governors");
    near(his, 0.25 * before.base, "the box says so");
}

#[test]
fn a_city_with_double_production_toward_ships_puts_twice_its_base_into_one() {
    let (mut game, city) = one_city(BaseRuleset::Civ6);
    game.cities.get_mut(&city).expect("it").queue = vec![galley()];
    let plain = game.city_yields(city).production;
    let before = game.city_production_rates(&game.cities[&city], plain);
    near(before.effective, before.base, "nothing hurries it yet");

    let card = crate::name!("maritime_industries");
    game.players[0].policies.insert(card);
    let made = game.city_yields(city).production;
    let after = game.city_production_rates(&game.cities[&city], made);
    near(after.base, before.base, "the card pays only toward ships");
    near(after.effective, 2.0 * after.base, "+100% toward the Galley");

    let told = game.stat_sources(0);
    let sources = &told["production_effective"];
    near(told["production"].total, after.base, "base");
    near(sources.total, after.effective, "effective");
    assert_eq!(sources.lines[0].label, "Base production");
    assert_eq!(sources.lines[1].label, "Policy cards");
    let list = sources.list.as_ref().expect("what the city builds");
    assert!(list.rows[0].0.ends_with("Galley"), "{:?}", list.rows);
    assert!(list.rows[0].1.contains('→'), "{:?}", list.rows);
}

#[test]
fn a_box_names_the_campuses_and_what_they_draw_from_their_surroundings() {
    let mut game = grown_world(110);
    let (pid, campuses) = (0..game.players.len())
        .filter(|&pid| game.players[pid].is_major())
        .map(|pid| {
            let campus = crate::name!("campus");
            let ids = game.player_city_ids(pid);
            let with = |id: &&u32| game.cities[id].districts.contains_key(campus);
            (pid, ids.iter().filter(with).count())
        })
        .max_by_key(|&(_, campuses)| campuses)
        .expect("a civilization");
    assert!(campuses > 0, "somebody has built one");
    game.players[pid].gold_per_turn += 5.0;
    let told = game.stat_sources(pid);
    let (name, said) = &told["science"].facts[0];
    assert_eq!(name, "Campus");
    assert!(said.starts_with(&campuses.to_string()), "{said}");
    assert!(said.contains("adjacency"), "{said}");
    let changed = |line: &&StatLine| line.label == "Changed since the turn began";
    let gold = told["gold"].lines.iter().find(changed);
    assert!(gold.is_some(), "the treasury's figure is the last turn's");
}
