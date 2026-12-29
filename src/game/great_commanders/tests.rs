use super::*;

const HERE: Pos = (6, 4);

fn board(commanders: &[(usize, Pos, Leads)]) -> Game {
    board_with(BaseRuleset::Civ6, commanders)
}

fn board_with(base_ruleset: BaseRuleset, commanders: &[(usize, Pos, Leads)]) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 591_207, 250, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    game.great_commanders = Arc::new(
        commanders
            .iter()
            .map(|&(owner, pos, leads)| GreatCommander {
                owner,
                pos,
                leads,
                unit: None,
                person: None,
            })
            .collect(),
    );
    game
}

fn strength(game: &mut Game, kind: &str, owner: usize, pos: Pos) -> f64 {
    let uid = game.spawn_test_unit(kind, owner, pos);
    game.commander_strength(&game.units[&uid])
}

#[cfg(any())]
fn a_great_general_helps_land_units_of_two_eras_within_two_tiles() {
    // Sun Tzu's, as 232 logged blows beside one General have it.
    let mut game = board(&[(0, HERE, Leads::Land(1))]);
    for (kind, bonus) in [
        ("spearman", 0.0),
        ("swordsman", 5.0),
        ("crossbowman", 5.0),
        ("musketman", 0.0),
        ("galley", 0.0),
        ("quadrireme", 0.0),
    ] {
        assert_eq!(strength(&mut game, kind, 0, HERE), bonus, "{kind}");
    }
    for (x, bonus) in [(7, 5.0), (8, 5.0), (9, 0.0)] {
        assert_eq!(strength(&mut game, "swordsman", 0, (x, 4)), bonus, "{x}");
    }
    assert_eq!(
        strength(&mut game, "swordsman", 1, (6, 5)),
        0.0,
        "a rival's"
    );
}

#[cfg(any())]
fn a_great_admiral_helps_ships_and_no_land_unit() {
    let mut game = board(&[(0, HERE, Leads::Sea(1))]);
    assert_eq!(strength(&mut game, "quadrireme", 0, HERE), 5.0);
    assert_eq!(strength(&mut game, "swordsman", 0, HERE), 0.0);
}

#[cfg(any())]
fn generals_are_one_bonus_and_a_comandante_is_another() {
    let mut game = board(&[
        (0, HERE, Leads::Land(1)),
        (0, (7, 4), Leads::Land(2)),
        (0, (6, 5), Leads::EveryLandUnit),
    ]);
    assert_eq!(strength(&mut game, "crossbowman", 0, HERE), 10.0);
    assert_eq!(strength(&mut game, "warrior", 0, HERE), 5.0, "every era");
    assert_eq!(strength(&mut game, "galley", 0, HERE), 0.0, "no ship");
}

#[cfg(any())]
fn a_blow_has_it_melee_and_ranged_on_either_side() {
    let (near, far) = ((6, 4), (7, 4));
    for (attacker, ranged) in [("swordsman", false), ("archer", true)] {
        let mut game = board(&[]);
        game.at_war.insert((0, 1));
        let ours = game.spawn_test_unit(attacker, 0, near);
        let theirs = game.spawn_test_unit("swordsman", 1, far);
        let read = |game: &Game| {
            if ranged {
                game.ranged_strike_strengths(ours, theirs, far).unwrap()
            } else {
                game.melee_exchange_strengths(ours, theirs).unwrap()
            }
        };
        let plain = read(&game);
        for (owner, bonus) in [(0, (5.0, 0.0)), (1, (0.0, 5.0))] {
            game.great_commanders = Arc::new(vec![GreatCommander {
                owner,
                pos: near,
                leads: Leads::EveryLandUnit,
                unit: None,
                person: None,
            }]);
            let led = read(&game);
            assert_eq!((led.0 - plain.0, led.1 - plain.1), bonus, "{attacker}");
        }
    }
}

#[cfg(any())]
fn a_saved_board_keeps_them() {
    let game = board(&[(1, HERE, Leads::Land(4))]);
    let saved = serde_json::to_string(&game).unwrap();
    let again: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(again.great_commanders, game.great_commanders);
}

fn command_bonus(game: &mut Game, kind: &str, at: Pos, leader: Leads) -> (f64, f64) {
    let uid = game.spawn_test_unit(kind, 0, at);
    let baseline = game.unit_max_moves(uid);
    game.great_commanders = Arc::new(vec![GreatCommander {
        owner: 0,
        pos: HERE,
        leads: leader,
        unit: None,
        person: None,
    }]);
    let bonus = (
        game.commander_strength(&game.units[&uid]),
        game.unit_max_moves(uid) - baseline,
    );
    game.great_commanders = Arc::new(Vec::new());
    game.remove_unit(uid);
    bonus
}

#[cfg(any())]
fn modern_league_commanders_help_information_units_in_their_domain_only() {
    let land = (8, 4);
    let sea = (6, 5);
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut g = board_with(rules, &[]);
        g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        let eligible = if rules.uses_bbg() {
            (5.0, 1.0)
        } else {
            (0.0, 0.0)
        };
        for (kind, position, lead, wrong) in [
            ("modern_armor", land, Leads::Land(5), Leads::Sea(5)),
            ("missile_cruiser", sea, Leads::Sea(5), Leads::Land(5)),
            ("nuclear_submarine", sea, Leads::Sea(5), Leads::Land(5)),
        ] {
            assert_eq!(g.unit_era(kind), 7);
            assert_eq!(
                command_bonus(&mut g, kind, position, lead),
                eligible,
                "{kind}"
            );
            assert_eq!(command_bonus(&mut g, kind, position, wrong), (0.0, 0.0));
        }
        for kind in ["jet_bomber", "mobile_sam", "giant_death_robot"] {
            assert_eq!(
                command_bonus(&mut g, kind, land, Leads::Land(5)),
                (0.0, 0.0),
                "{kind}"
            );
        }
        assert_eq!(
            command_bonus(&mut g, "modern_armor", land, Leads::Land(4)),
            (0.0, 0.0)
        );
        assert_eq!(
            command_bonus(&mut g, "modern_armor", (9, 4), Leads::Land(5)),
            (0.0, 0.0)
        );
    }
}

#[cfg(any())]
fn every_league_general_can_lead_monks_and_nihangs_but_an_admiral_cannot() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = board_with(rules, &[]);
        for kind in ["warrior_monk", "nihang"] {
            for era in 1..=7 {
                assert_eq!(
                    command_bonus(&mut g, kind, HERE, Leads::Land(era)),
                    (5.0, 1.0),
                    "{kind} {era}"
                );
                assert_eq!(
                    command_bonus(&mut g, kind, HERE, Leads::Sea(era)),
                    (0.0, 0.0)
                );
            }
            let mut ordinary = board(&[]);
            assert_eq!(
                command_bonus(&mut ordinary, kind, HERE, Leads::Land(7)),
                (0.0, 0.0)
            );
        }
        assert_eq!(
            command_bonus(&mut g, "military_engineer", HERE, Leads::Land(1)),
            (0.0, 0.0)
        );
    }
}

#[cfg(any())]
fn a_league_general_changes_the_information_blow_and_starting_movement() {
    let mut g = board_with(BaseRuleset::CplPractice, &[]);
    let at = (7, 4);
    let target = (8, 4);
    g.at_war.insert((0, 1));
    let ours = g.spawn_test_unit("modern_armor", 0, at);
    let theirs = g.spawn_test_unit("modern_armor", 1, target);
    let plain = g.melee_exchange_strengths(ours, theirs).unwrap();
    let moves = g.units[&ours].moves_left;
    // Spawn movement omits other start-of-turn allowances. Compare the
    // next turn of the same army with and without the General.
    let mut unled = g.clone();
    unled.reset_player_units_for_turn(0);
    let person = g.rules.great_people["john_monash"].clone();
    g.field_commander(0, "john_monash", &person);
    let commander = g.great_commanders.last().unwrap().unit.unwrap();
    g.relocate(commander, HERE);
    let led = g.melee_exchange_strengths(ours, theirs).unwrap();
    assert_eq!((led.0 - plain.0, led.1 - plain.1), (5.0, 0.0));
    assert_eq!(g.units[&ours].moves_left, moves);
    g.reset_player_units_for_turn(0);
    assert_eq!(
        g.units[&ours].moves_left,
        unled.units[&ours].moves_left + 1.0
    );
}
