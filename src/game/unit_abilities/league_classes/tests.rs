//! Same matchups across the two league rulesets and unmodified Gathering Storm.
use super::*;

const HOME: Pos = (4, 4);
const BESIDE: Pos = (5, 4);

fn board(base_ruleset: BaseRuleset) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 591106, 250, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
    }
    game
}

const SETS: [(BaseRuleset, bool); 3] = [
    (BaseRuleset::Civ6, false),
    (BaseRuleset::Bbg, true),
    (BaseRuleset::CplPractice, true),
];

#[test]
fn heavy_cavalry_answers_melee_monks_and_nihangs_on_either_side() {
    for (rules, league) in SETS {
        let mut g = board(rules);
        let mounted = g.spawn_test_unit("knight", 0, HOME);
        let foe = g.spawn_test_unit("warrior", 1, BESIDE);
        for our in ["knight", "winged_hussar", "war_cart", "horseman"] {
            g.units.get_mut(&mounted).unwrap().kind = Name::new(our);
            for other in ["warrior", "warrior_monk", "nihang", "pikeman", "archer"] {
                g.units.get_mut(&foe).unwrap().kind = Name::new(other);
                let receives = league
                    && matches!(our, "knight" | "winged_hussar")
                    && matches!(other, "warrior" | "warrior_monk" | "nihang");
                for attacking in [true, false] {
                    assert_eq!(
                        g.matchup_bonus(mounted, &g.units[&foe], attacking),
                        if receives { 3.0 } else { 0.0 },
                        "{rules:?} {our} vs {other} attacking={attacking}"
                    );
                }
            }
        }
    }
}

#[test]
fn only_tagged_ancients_lose_five_against_a_district_in_either_direction() {
    for (rules, league) in SETS {
        let mut g = board(rules);
        let soldier = g.spawn_test_unit("warrior", 0, HOME);
        let expected = if league { -5.0 } else { 0.0 };
        for (name, penalty) in [
            ("warrior", expected),
            ("bireme", expected),
            ("hulche", expected),
            ("archer", expected),
            ("slinger", 0.0),
            ("spearman", 0.0),
        ] {
            g.units.get_mut(&soldier).unwrap().kind = Name::new(name);
            let unit = &g.units[&soldier];
            assert_eq!(g.ability_against_district(unit), penalty, "{name}");
            assert_eq!(g.ability_facing_district(unit), penalty, "{name}");
        }
        g.units.get_mut(&soldier).unwrap().kind = crate::name!("gaesatae");
        assert_eq!(
            g.ability_facing_district(&g.units[&soldier]),
            5.0 + expected
        );
        g.players[1].techs.insert(crate::name!("iron_working"));
        assert_eq!(
            g.ability_facing_district(&g.units[&soldier]),
            5.0 + expected
        );
        g.players[0].techs.insert(crate::name!("iron_working"));
        assert_eq!(g.ability_facing_district(&g.units[&soldier]), 5.0);
    }
}

#[test]
fn ranged_siege_and_raider_classes_lose_base_support_only() {
    for (rules, league) in SETS {
        let mut g = board(rules);
        let id = g.spawn_test_unit("archer", 0, HOME);
        g.spawn_test_unit("warrior", 0, BESIDE);
        g.players[0]
            .civics
            .insert(crate::name!("military_tradition"));
        for kind in [
            "archer",
            "keshig",
            "ranger",
            "warakaq",
            "bombard",
            "privateer",
            "frigate",
        ] {
            g.units.get_mut(&id).unwrap().kind = Name::new(kind);
            assert_eq!(
                g.support_bonus(&g.units[&id]),
                if league { 0.0 } else { 2.0 },
                "{kind}"
            );
        }
        for kind in ["skirmisher", "spec_ops", "warrior", "aircraft_carrier"] {
            g.units.get_mut(&id).unwrap().kind = Name::new(kind);
            assert_eq!(g.support_bonus(&g.units[&id]), 2.0, "{kind}");
        }
    }
}

#[test]
fn a_naval_melee_defender_gets_two_per_neighboring_ship_after_military_tradition() {
    for (rules, league) in SETS {
        let mut g = board(rules);
        g.map.tiles.get_mut(&HOME).unwrap().terrain = crate::name!("coast");
        let ship = g.spawn_test_unit("bireme", 0, HOME);
        for (index, name) in [
            "warrior",
            "frigate",
            "frigate",
            "aircraft_carrier",
            "caravel",
        ]
        .into_iter()
        .enumerate()
        {
            let pos = g.nbrs(HOME).into_iter().nth(index).unwrap();
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            g.spawn_test_unit(name, usize::from(name == "caravel"), pos);
        }
        assert_eq!(g.support_bonus(&g.units[&ship]), 0.0);
        g.players[0]
            .civics
            .insert(crate::name!("military_tradition"));
        assert_eq!(
            g.support_bonus(&g.units[&ship]),
            if league { 6.0 } else { 8.0 }
        );
    }
}
