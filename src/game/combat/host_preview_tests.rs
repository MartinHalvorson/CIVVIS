//! What the host's combat previews say, rule by rule. `docs/FIDELITY.md`, the
//! section of that name, has the counts.

use super::*;

const OURS: Pos = (4, 4);
const THEIRS: Pos = (5, 4);

fn board() -> Game {
    let mut game = Game::new_full(2, 20, 14, 591_106, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
        player.religion = None;
    }
    game.handicap_exempt.extend([0, 1]);
    game
}

fn promoted(game: &mut Game, kind: &str, promotion: &str, owner: usize, at: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, owner, at);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.promotions.insert(promotion.into());
    uid
}

#[test]
fn wounds_cost_a_point_for_ten_hit_points_and_halves_round_down() {
    for (hp, points) in [
        (100, 0.0),
        (95, 0.0),
        (94, 1.0),
        (85, 1.0),
        (84, 2.0),
        (55, 4.0),
        (54, 5.0),
        (5, 9.0),
        (4, 10.0),
        (1, 10.0),
    ] {
        assert_eq!(crate::game::wounded_penalty(hp), points, "{hp}");
        assert_eq!(effective_strength(30.0, hp), 30.0 - points, "{hp}");
    }
}

#[test]
fn a_promotion_that_names_only_an_opponent_counts_on_either_side() {
    let mut game = board();
    let horse = promoted(&mut game, "horseman", "caparison", 0, OURS);
    let spear = game.spawn_test_unit("spearman", 1, THEIRS);
    let foe = game.units[&spear].clone();
    assert_eq!(game.matchup_bonus(horse, &foe, true), 5.0);
    assert_eq!(game.matchup_bonus(horse, &foe, false), 5.0);
}

#[test]
fn charge_is_for_the_attack_on_a_unit_in_its_works() {
    let mut game = board();
    let knight = promoted(&mut game, "knight", "charge", 0, OURS);
    let sword = game.spawn_test_unit("swordsman", 1, THEIRS);
    game.units.get_mut(&sword).unwrap().fortify_turns = 2;
    let foe = game.units[&sword].clone();
    assert_eq!(game.matchup_bonus(knight, &foe, true), 10.0);
    assert_eq!(game.matchup_bonus(knight, &foe, false), 0.0);
}

#[test]
fn garrison_reaches_shots_from_a_district_that_is_not_pillaged() {
    let mut game = board();
    let archer = promoted(&mut game, "archer", "garrison", 0, OURS);
    let strength = |game: &Game| {
        let unit = &game.units[&archer];
        [
            game.unit_ranged_strength(unit),
            game.unit_strength(unit, true),
        ]
    };
    let open = strength(&game);
    game.map.tiles.get_mut(&OURS).unwrap().district = Some("campus".into());
    assert_eq!(strength(&game), open.map(|value| value + 10.0));
    game.map.tiles.get_mut(&OURS).unwrap().pillaged = true;
    assert_eq!(strength(&game), open);
}

#[test]
fn visibility_is_worth_nothing_against_those_who_are_no_major_civilization() {
    let mut game = board();
    game.players[0].observed_visibility.insert(1, 1.0);
    game.players[1].observed_visibility.insert(0, 0.0);
    assert_eq!(game.visibility_combat_bonus(0, 1), 3.0);
    for kind in 0..3 {
        let mut other = game.clone();
        let player = &mut other.players[1];
        match kind {
            0 => player.is_minor = true,
            1 => player.is_barbarian = true,
            _ => player.is_free_city = true,
        }
        assert_eq!(other.visibility_combat_bonus(0, 1), 0.0);
    }
}

#[test]
fn an_enemy_varu_takes_five_from_the_units_beside_it() {
    let mut game = board();
    game.players[1].civ = "India".into();
    let warrior = game.spawn_test_unit("warrior", 0, OURS);
    let archer = game.spawn_test_unit("archer", 1, (8, 4));
    let foe = game.units[&archer].clone();
    let before = game.matchup_bonus(warrior, &foe, true);
    game.spawn_test_unit("varu", 1, THEIRS);
    assert!(!game.is_at_war(0, 1));
    assert_eq!(game.matchup_bonus(warrior, &foe, true), before);
    game.at_war.insert((0, 1));
    assert_eq!(game.matchup_bonus(warrior, &foe, true), before - 5.0);
    assert_eq!(game.matchup_bonus(warrior, &foe, false), before - 5.0);
}

#[test]
fn the_great_turkish_bombard_is_for_siege_units() {
    let mut game = board();
    let bombard = game.spawn_test_unit("bombard", 0, OURS);
    let archer = game.spawn_test_unit("archer", 0, THEIRS);
    assert_eq!(game.siege_trait_bonus(&game.units[&bombard]), 0.0);
    game.players[0].civ = "Ottomans".into();
    assert_eq!(game.siege_trait_bonus(&game.units[&bombard]), 5.0);
    assert_eq!(game.siege_trait_bonus(&game.units[&archer]), 0.0);
}

#[test]
fn every_difficulty_above_prince_is_a_point_stronger_than_the_last() {
    let strength =
        |rung: &str| crate::rules::Rules::shipped().difficulties[rung].ai_combat_strength;
    assert_eq!(
        ["prince", "king", "emperor", "immortal", "deity"].map(strength),
        [0.0, 1.0, 2.0, 3.0, 4.0]
    );
}
