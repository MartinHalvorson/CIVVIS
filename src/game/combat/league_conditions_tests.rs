//! BBG 7.5.1 changes who gets these bonuses as well as the amounts.

use super::*;
use crate::setup::BaseRuleset;

const RULESETS: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];
const OURS: Pos = (6, 6);
const THEIRS: Pos = (7, 6);

fn board(base_ruleset: BaseRuleset) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 591_107, 200, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for player in g.players.iter_mut() {
        player.civ = "Rome".into();
        player.civics.clear();
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g
}

#[cfg(any())]
fn fionn_keeps_the_attack_bonus_but_only_stock_keeps_the_defense() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        let archer = g.spawn_unit("archer", 0, OURS);
        let foe = g.spawn_unit("warrior", 1, THEIRS);
        let strengths = |g: &Game| {
            let u = &g.units[&archer];
            [
                g.unit_strength(u, false),
                g.ranged_strike_strengths(archer, foe, THEIRS).unwrap().0,
                g.melee_exchange_strengths(foe, archer).unwrap().1,
                g.strength_under_city_fire(u, 1, true),
            ]
        };
        let before = strengths(&g);
        let causeway = (12, 8);
        g.map.tiles.get_mut(&causeway).unwrap().feature = Some(crate::name!("giants_causeway"));
        g.relocate(archer, g.nbrs(causeway)[0]);
        g.relocate(archer, OURS);
        let after = strengths(&g);
        let expected = if ruleset == BaseRuleset::Civ6 {
            [5.0; 4]
        } else {
            [3.0, 3.0, 0.0, 0.0]
        };
        for i in 0..4 {
            assert_eq!(after[i] - before[i], expected[i], "{ruleset:?} case {i}");
        }
    }
}

#[cfg(any())]
fn battlecry_tests_the_opponents_class_only_when_attacking() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        let warrior = g.spawn_unit("warrior", 0, OURS);
        let stock = ruleset == BaseRuleset::Civ6;
        for (kind, value) in [
            ("warrior", if stock { 7.0 } else { 5.0 }),
            ("archer", if stock { 7.0 } else { 5.0 }),
            ("spearman", if stock { 7.0 } else { 5.0 }),
            ("scout", if stock { 0.0 } else { 5.0 }),
            ("warrior_monk", if stock { 0.0 } else { 5.0 }),
            ("nihang", if stock { 0.0 } else { 5.0 }),
            ("horseman", 0.0),
            ("catapult", 0.0),
        ] {
            let foe = g.spawn_unit(kind, 1, THEIRS);
            let strength =
                |g: &Game| [true, false].map(|side| g.matchup_bonus(warrior, &g.units[&foe], side));
            let before = strength(&g);
            g.units
                .get_mut(&warrior)
                .unwrap()
                .promotions
                .insert(crate::name!("battlecry"));
            let after = strength(&g);
            assert_eq!(after, [before[0] + value, before[1]], "{ruleset:?} {kind}");
            g.units
                .get_mut(&warrior)
                .unwrap()
                .promotions
                .remove(&crate::name!("battlecry"));
            g.remove_unit(foe);
        }
    }
}

#[cfg(any())]
fn league_siege_strength_applies_to_districts_on_both_sides_of_a_shot() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        g.handicap_exempt.extend([0, 1]);
        let city = g.found_city_for(1, (8, 6), None);
        let enc = crate::game::install_test_district(&mut g, city, "encampment");
        let foe = g.spawn_unit("warrior", 1, (6, 8));
        for kind in [
            "catapult",
            "trebuchet",
            "domrey",
            "bombard",
            "artillery",
            "rocket_artillery",
            "onager",
            "crossbowman",
        ] {
            if kind == "onager" && ruleset != BaseRuleset::CplPractice {
                continue;
            }
            let id = g.spawn_unit(kind, 0, OURS);
            let u = &g.units[&id];
            let siege = kind != "crossbowman";
            let bonus = if ruleset.uses_bbg() && siege {
                5.0
            } else {
                0.0
            };
            assert_eq!(g.ability_facing_district(u), bonus, "{ruleset:?} {kind}");
            let base = g.unit_ranged_attack_strength(u);
            let vs_unit = if siege { base - 17.0 } else { base };
            assert_eq!(
                g.ranged_strike_strengths(id, foe, (6, 8)).unwrap().0,
                vs_unit,
                "{ruleset:?} {kind}"
            );
            if siege {
                assert_eq!(g.city_pair_bases(id, city).unwrap().1, base + bonus);
                assert_eq!(g.ranged_city_strengths(id, city).unwrap().0, base + bonus);
                assert_eq!(g.ranged_encampment_strengths(u, city, enc).0, base + bonus);
            }
            for center in [false, true] {
                assert_eq!(
                    g.strength_under_city_fire(u, 1, center),
                    g.unit_strength(u, true) + g.ranged_defense_bonus(u, center) + bonus,
                    "{ruleset:?} {kind}"
                );
            }
            g.remove_unit(id);
        }
    }
}

#[cfg(any())]
fn league_catapult_fires_at_the_strength_quoted_to_the_planner() {
    for ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = board(ruleset);
        g.at_war.insert((0, 1));
        g.handicap_exempt.extend([0, 1]);
        let target = (8, 6);
        let city = g.found_city_for(1, target, None);
        let c = g.cities.get_mut(&city).unwrap();
        c.buildings.push(crate::name!("walls"));
        c.wall_hp = 75;
        std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(city, 40.0);
        let id = g.spawn_unit("catapult", 0, OURS);
        assert_eq!(g.city_pair_bases(id, city).unwrap().1, 40.0);
        assert_eq!(g.ranged_city_strengths(id, city).unwrap(), (40.0, 40.0));
        g.do_ranged(0, id, target).unwrap();
        assert_eq!(g.cities[&city].wall_hp, 45);
    }
}

#[cfg(any())]
fn ottoman_siege_gains_against_units_without_counting_districts_twice() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        let foe = g.spawn_unit("archer", 1, THEIRS);
        for kind in ["bombard", "archer"] {
            let uid = g.spawn_unit(kind, 0, OURS);
            let strengths = |g: &Game| {
                let u = &g.units[&uid];
                [
                    g.ranged_strike_strengths(uid, foe, THEIRS).unwrap().0,
                    g.ranged_pair_bases(uid, foe).unwrap().0,
                    g.melee_exchange_strengths(foe, uid).unwrap().1,
                    g.unit_ranged_attack_strength(u) + g.siege_trait_bonus(u),
                    g.strength_under_city_fire(u, 1, true),
                ]
            };
            let before = strengths(&g);
            g.players[0].civ = "Ottomans".into();
            let after = strengths(&g);
            let expected = match (kind, ruleset) {
                ("archer", _) => [0.0; 5],
                (_, BaseRuleset::Civ6) => [0.0, 0.0, 0.0, 5.0, 5.0],
                _ => [3.0; 5],
            };
            for i in 0..5 {
                assert_eq!(
                    after[i] - before[i],
                    expected[i],
                    "{ruleset:?} {kind} case {i}"
                );
            }
            g.players[0].civ = "Rome".into();
            g.remove_unit(uid);
        }
    }
}

#[cfg(any())]
fn treasure_fleet_uses_two_separate_naval_civics_in_league_games() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        g.players[0].civ = "Spain".into();
        let galley = g.spawn_unit("galley", 0, OURS);
        let other = g.spawn_unit("galley", 0, THEIRS);
        for (civic, league, stock) in [
            ("mercenaries", [true, false], [false, false]),
            ("mercantilism", [false, false], [true, true]),
            ("nationalism", [true, true], [true, false]),
        ] {
            g.players[0].civics.clear();
            g.players[0].civics.insert(Name::new(civic));
            let expected = if ruleset.uses_bbg() { league } else { stock };
            assert_eq!(
                g.formations_unlocked(0, Some("sea")),
                expected,
                "{ruleset:?} {civic}"
            );
            assert_eq!(
                g.formations_unlocked(0, Some("land")),
                [civic == "nationalism", false]
            );
            for (level, unlocked) in expected.into_iter().enumerate() {
                g.units.get_mut(&galley).unwrap().formation = level as u8;
                assert_eq!(
                    g.can_combine_units(0, galley, other),
                    unlocked.then_some(level as u8 + 1)
                );
            }
        }
        g.players[0].civ = "Rome".into();
        assert_eq!(g.formations_unlocked(0, Some("sea")), [true, false]);
    }
}

#[cfg(any())]
fn zulu_keeps_early_formations_but_the_extra_strength_waits_for_mobilization() {
    for ruleset in RULESETS {
        let mut g = board(ruleset);
        g.players[0].civ = "Zulu".into();
        let warrior = g.spawn_unit("warrior", 0, OURS);
        let galley = g.spawn_unit("galley", 0, THEIRS);
        g.players[0].civics.insert(crate::name!("mercenaries"));
        assert!(g.formation_unlocked(0, "warrior", 1));
        g.players[0].civics.insert(crate::name!("nationalism"));
        assert!(g.formation_unlocked(0, "warrior", 2));
        for mobilized in [false, true] {
            if mobilized {
                g.players[0].civics.insert(crate::name!("mobilization"));
            }
            let bonus = if ruleset == BaseRuleset::Civ6 {
                5.0
            } else if mobilized {
                2.0
            } else {
                0.0
            };
            for (tier, base) in [(0, 0.0), (1, 10.0), (2, 17.0)] {
                g.units.get_mut(&warrior).unwrap().formation = tier;
                g.units.get_mut(&galley).unwrap().formation = tier;
                assert_eq!(
                    g.unit_formation_bonus(&g.units[&warrior]),
                    base + if tier == 0 { 0.0 } else { bonus },
                    "{ruleset:?} {tier} {mobilized}"
                );
                assert_eq!(g.unit_formation_bonus(&g.units[&galley]), base);
            }
        }
    }
}

#[cfg(any())]
fn only_the_league_tiger_replaces_crossbows_and_hits_adjacent_units_harder() {
    for rules in RULESETS {
        let mut g = board(rules);
        g.players[0].civ = "China".into();
        g.players[0].techs.insert(crate::name!("machinery"));
        let cid = g.found_city_for(0, (3, 6), None);
        let tiger = crate::name!("crouching_tiger");
        let crossbow = crate::name!("crossbowman");
        let league = rules.uses_bbg();
        assert!(g.can_produce(0, cid, &Item::Unit { unit: tiger }));
        assert_eq!(
            g.can_produce(0, cid, &Item::Unit { unit: crossbow }),
            !league
        );
        assert_eq!(
            g.unit_upgrade_target(0, crate::name!("archer")),
            Some(if league { tiger } else { crossbow })
        );

        g.at_war.insert((0, 1));
        let uid = g.spawn_unit("crouching_tiger", 0, OURS);
        let near = g.spawn_unit("warrior", 1, THEIRS);
        let far = g.spawn_unit("warrior", 1, (8, 6));
        let strength = |g: &Game, foe| {
            g.ranged_strike_strengths(uid, foe, g.units[&foe].pos)
                .unwrap()
                .0
        };
        let base = strength(&g, far);
        assert_eq!(strength(&g, near) - base, if league { 7.0 } else { 0.0 });
        assert_eq!(g.ranged_pair_bases(uid, near).unwrap().0, base);
        let defending = g.melee_exchange_strengths(near, uid).unwrap().1;
        g.remove_unit(near);
        assert_eq!(strength(&g, far), base);
        if league {
            let mut twin = g.clone();
            twin.remove_unit(uid);
            let standard = twin.spawn_unit("crossbowman", 0, OURS);
            let attacker = twin.spawn_unit("warrior", 1, THEIRS);
            assert_eq!(
                twin.melee_exchange_strengths(attacker, standard).unwrap().1,
                defending
            );
            twin.remove_unit(attacker);
            let enemy = g.found_city_for(1, THEIRS, None);
            let other = twin.found_city_for(1, THEIRS, None);
            assert_eq!(
                g.ranged_city_strengths(uid, enemy).unwrap().0,
                twin.ranged_city_strengths(standard, other).unwrap().0
            );
        }
    }
}
