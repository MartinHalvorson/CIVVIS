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
fn a_hit_point_lost_costs_a_tenth_of_a_point_and_the_preview_prints_it_whole() {
    // `(hit points, the penalty the host prints)`.
    for (hp, printed) in [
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
        let penalty = crate::game::wounded_penalty(hp);
        // Ten times the share lost, cut to a 256th first.
        let tenths = f64::from(100 - hp) / 10.0;
        assert!(penalty <= tenths && tenths - penalty < 10.0 / 256.0, "{hp}");
        assert_eq!(effective_strength(30.0, hp), 30.0 - penalty, "{hp}");
        // Its totals are whole numbers, a half going to the unit.
        assert_eq!(effective_strength(30.0, hp).round(), 30.0 - printed, "{hp}");
    }
}

#[test]
fn a_blow_kept_by_its_step_is_the_one_worked_out() {
    // Every 256th of a point up to 130, past both ends of what is kept.
    for apart in -130 * 256..=130 * 256 {
        let gap = f64::from(apart) / 256.0;
        let steps = (f64::from(apart) * 10.0 / 256.0).floor();
        assert_eq!(
            crate::game::blow_scale(200.0 + gap, 200.0),
            crate::math::exp(steps / 256.0),
            "{gap}"
        );
    }
}

#[test]
fn a_blow_is_one_and_four_hundredths_a_point_as_the_host_previews_it() {
    // `(attacker less defender, damage)` of live previews, both sides unhurt:
    // the host previews the middle of its roll as 30.
    for (gap, previewed) in [
        (-40, 6),
        (-30, 9),
        (-20, 14),
        (-10, 20),
        (0, 30),
        (5, 36),
        (10, 44),
        (15, 54),
        (20, 66),
        (25, 80),
        (28, 90),
        (30, 97),
    ] {
        let ours = 30.0 * crate::game::blow_scale(50.0 + f64::from(gap), 50.0);
        assert_eq!(ours.round() as i32, previewed, "{gap}");
    }
}

/// Live previews where 1.04 to the power of the gap says one point more or less:
/// `(attacker less defender before wounds, the defender's hit points, damage)`,
/// each seen 4 to 10 times, the attacker unhurt.
#[test]
fn a_blow_is_reckoned_in_256ths() {
    for (gap, defender, previewed) in [
        (27.0, 100, 86),
        (-11.0, 100, 20),
        (-39.0, 100, 7),
        (29.0, 100, 93),
        (-22.0, 17, 17),
        (5.0, 1, 53),
        (10.0, 56, 52),
        (7.0, 63, 45),
        (2.0, 62, 37),
        (-5.0, 72, 27),
        (15.0, 46, 66),
        (0.0, 29, 39),
        (20.0, 48, 80),
        (0.0, 64, 34),
        (-10.0, 13, 28),
    ] {
        let struck = crate::game::strength_in_a_blow(40.0, defender);
        let ours = (30.0 * crate::game::blow_scale(40.0 + gap, struck)).round();
        assert_eq!(ours as i32, previewed, "{gap} {defender}");
        let powers = 30.0 * 1.04_f64.powf(gap + f64::from(100 - defender) / 10.0);
        assert_eq!(
            (powers.round() as i32 - previewed).abs(),
            1,
            "{gap} {defender}"
        );
    }
}

/// The preview prints 0 for a unit its wounds and penalties take below zero, and
/// strikes it as weaker than that: 88 for an Archer at 25 against a Slinger with 24
/// hit points, where 0 would give 78. At exactly 0 it is not reckoned with.
#[test]
fn a_strength_may_fall_below_zero_and_none_at_all_is_struck_down() {
    use crate::game::{blow_scale, strength_in_a_blow};
    let slinger = strength_in_a_blow(5.0, 24);
    assert!(slinger < 0.0);
    assert_eq!((30.0 * blow_scale(25.0, slinger)).round(), 88.0);
    let mut rng = Rng::new(4);
    let parameters = &crate::rules::Rules::shared().parameters;
    assert_eq!(strength_in_a_blow(5.0, 50), 0.0);
    assert_eq!(
        damage(25.0, strength_in_a_blow(5.0, 50), parameters, &mut rng),
        100
    );
    assert_eq!(damage(0.0, 25.0, parameters, &mut rng), 1);
}

#[test]
fn a_melee_that_would_kill_both_kills_the_one_carried_further_past_its_last_hit_point() {
    // `(attacker's hit points, defender's, dealt, taken)` as the formula has
    // them in live previews where both would die, and who stood in the host's.
    for (attacker, defender, dealt, taken, defender_stands) in [
        (25, 14, 24, 38, true),
        (25, 8, 18, 51, true),
        (9, 14, 21, 42, true),
        (10, 21, 35, 26, true),
        (12, 15, 31, 29, true),
        (16, 4, 38, 24, false),
        (23, 12, 34, 27, false),
        (44, 13, 20, 44, false),
        (26, 27, 32, 28, false),
        (12, 37, 49, 18, false),
        (15, 4, 28, 32, false),
        (100, 5, 7, 100, false),
    ] {
        let settled = crate::game::settle_melee(dealt, defender, taken, attacker);
        let expected = if defender_stands {
            (defender - 1, taken)
        } else {
            (dealt, attacker - 1)
        };
        assert_eq!(settled, expected, "{attacker} against {defender}");
    }
    // One death, or none, is left as it was rolled.
    assert_eq!(crate::game::settle_melee(30, 30, 30, 31), (30, 30));
    assert_eq!(crate::game::settle_melee(29, 30, 31, 31), (29, 31));
}

#[test]
fn two_wounded_warriors_never_kill_each_other_in_one_blow() {
    let mut fell = [0, 0];
    for seed in 0..24 {
        let mut game = board();
        game.at_war.insert((0, 1));
        game.rng = crate::rng::Rng::new(seed);
        let ours = game.spawn_test_unit("warrior", 0, OURS);
        let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
        for uid in [ours, theirs] {
            game.units.get_mut(&uid).unwrap().hp = 5;
        }
        game.current = 0;
        game.apply(
            0,
            &Action::Attack {
                unit: ours,
                target: THEIRS,
            },
        )
        .unwrap();
        let standing = [ours, theirs].map(|uid| game.units.get(&uid).map(|unit| unit.hp));
        assert!(
            matches!(standing, [Some(_), None] | [None, Some(_)]),
            "{standing:?}"
        );
        fell[usize::from(standing[1].is_none())] += 1;
    }
    assert!(fell[0] > 0 && fell[1] > 0, "{fell:?}");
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
