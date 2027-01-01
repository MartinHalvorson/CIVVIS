use super::*;
use crate::setup::BaseRuleset;

fn board(ruleset: BaseRuleset, players: usize, barbarians: bool) -> Game {
    let mut options = crate::game::GameOptions::new(players, 76, 48, 713_017, 250, 0);
    options.barbarians = barbarians;
    options.base_ruleset = ruleset;
    let mut g = Game::new_with(options);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].faith = 200.0;
    // One kind of ground everywhere, so that only what a test adds pays.
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    for pos in g.wdisk(home, 6) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        g.players[0].explored.insert(pos);
    }
    g
}

/// Put `resource` on `count` plots `ring` tiles from the capital.
fn sow(g: &mut Game, resource: &str, ring: i32, count: usize) {
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let plots: Vec<Pos> = g
        .wdisk(home, ring)
        .into_iter()
        .filter(|pos| g.wdist(home, *pos) == ring)
        .take(count)
        .collect();
    assert_eq!(plots.len(), count);
    for pos in plots {
        g.map.tiles.get_mut(&pos).unwrap().resource = Some(Name::new(resource));
    }
}

fn founded(g: &mut Game, by_the_land: bool) -> Option<String> {
    let mut ai = BasicAi::new();
    ai.pantheon_by_the_land = by_the_land;
    ai.research_with_government(g, 0, false, None);
    g.players[0].pantheon.clone()
}

fn take(g: &mut Game, beliefs: &[&str]) {
    for (seat, belief) in beliefs.iter().enumerate() {
        g.players[seat + 1].pantheon = Some(belief.to_string());
    }
}

#[test]
fn the_pastures_around_the_capital_choose_the_open_sky() {
    let mut g = board(BaseRuleset::Bbg, 6, false);
    sow(&mut g, "horses", 2, 4);
    assert_eq!(
        founded(&mut g.clone(), true).as_deref(),
        Some("god_of_the_open_sky")
    );
    assert_ne!(
        founded(&mut g, false).as_deref(),
        Some("god_of_the_open_sky"),
        "the standing order does not look"
    );
}

#[test]
fn free_plots_count_once_seen_and_only_within_three_rings() {
    let ai = {
        let mut ai = BasicAi::new();
        ai.pantheon_by_the_land = true;
        ai
    };
    let mut g = board(BaseRuleset::Bbg, 6, false);
    let bare = ai.pantheon_worth_on_the_land(&g, 0, "god_of_the_open_sky");
    sow(&mut g, "horses", 4, 4);
    assert_eq!(
        ai.pantheon_worth_on_the_land(&g, 0, "god_of_the_open_sky"),
        bare,
        "no citizen works the fourth ring"
    );
    sow(&mut g, "horses", 3, 4);
    let seen = ai.pantheon_worth_on_the_land(&g, 0, "god_of_the_open_sky");
    assert!(seen > bare, "{seen} against {bare}");
    g.players[0].explored.clear();
    assert_eq!(
        ai.pantheon_worth_on_the_land(&g, 0, "god_of_the_open_sky"),
        bare,
        "we never saw them"
    );
}

#[test]
fn a_late_seat_does_not_take_what_the_alphabet_left() {
    let mut g = board(BaseRuleset::Bbg, 8, false);
    take(
        &mut g,
        &[
            "divine_spark",
            "city_patron_goddess",
            "religious_settlements",
            "god_of_the_forge",
            "god_of_the_open_sky",
            "god_of_the_sea",
        ],
    );
    sow(&mut g, "wheat", 2, 3);
    assert_eq!(
        founded(&mut g.clone(), false).as_deref(),
        Some("dance_of_the_aurora")
    );
    assert_eq!(founded(&mut g, true).as_deref(), Some("fertility_rites"));
}

#[test]
fn the_race_for_a_prophet_still_takes_divine_spark() {
    let mut g = board(BaseRuleset::Bbg, 6, false);
    let mut ai = BasicAi::new();
    ai.pantheon_by_the_land = true;
    ai.pantheon_for_the_prophet_race = true;
    ai.research_with_government(&mut g, 0, false, None);
    assert_eq!(g.players[0].pantheon.as_deref(), Some("divine_spark"));
}

#[test]
fn the_stock_beliefs_keep_the_standing_order() {
    let mut g = board(BaseRuleset::Civ6, 6, false);
    sow(&mut g, "horses", 2, 4);
    assert_eq!(founded(&mut g.clone(), true), founded(&mut g, false));
}

#[test]
fn only_the_large_table_without_barbarians_asks_the_land() {
    let ai = AdvancedAi::new();
    let asks = |players, barbarians| {
        ai.chooses_the_pantheon_by_the_land(&board(BaseRuleset::Bbg, players, barbarians))
    };
    assert!(asks(6, false));
    assert!(!asks(6, true), "Barbarians");
    assert!(!asks(2, false), "a duel");
}

#[test]
fn russia_mali_and_brazil_choose_their_holy_site_biome_pantheons() {
    for (civ, terrain, feature, expected) in [
        ("Russia", "tundra", None, "dance_of_the_aurora"),
        ("Mali", "desert", None, "desert_folklore"),
        ("Brazil", "plains", Some("jungle"), "sacred_path"),
    ] {
        let mut g = board(BaseRuleset::Bbg, 6, false);
        g.players[0].civ = civ.to_string();
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        for pos in g.wdisk(home, 3) {
            if pos == home {
                continue;
            }
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = Name::new(terrain);
            tile.feature = feature.map(Name::new);
        }
        assert_eq!(
            founded(&mut g, true).as_deref(),
            Some(expected),
            "{civ} surrounded by {terrain}/{feature:?} should claim {expected}"
        );
    }
}
