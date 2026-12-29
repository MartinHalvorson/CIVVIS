//! Caesar's active grants, their timing and ordinary Rome controls.

use super::*;

const CAESAR: &str = "LEADER_JULIUS_CAESAR";
const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

fn rome(base_ruleset: BaseRuleset, leader: &str) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 51733, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g.handicap_exempt.extend([0, 1]);
    g.players[0].civ = "Rome".into();
    g.players[0].civics.clear();
    g.players[0].techs.clear();
    g.players[0].policies.clear();
    g.players[0].government = Some("chiefdom".into());
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types).insert(0, leader.into());
    g
}

#[cfg(any())]
fn only_stock_pays_the_gold_and_barbarian_strength_both_keep_the_xp_exemption() {
    for rules in RULES {
        let mut g = rome(rules, CAESAR);
        let stock = rules == BaseRuleset::Civ6;
        assert_eq!(
            g.caesar_strength_against_barbarians(0),
            if stock { 5.0 } else { 0.0 }
        );
        assert!(g.learns_from_barbarians(0));
        g.players[0].techs.insert(crate::name!("steel"));
        assert_eq!(g.caesar_spoils(0), if stock { 700.0 } else { 0.0 });
        let gold = g.players[0].gold;
        let foreign = g.place_city(1, (14, 4), None);
        g.pay_caesar_for_a_city(0, foreign);
        let paid = if stock { g.one_time_yield(700.0) } else { 0.0 };
        assert_eq!(g.players[0].gold, gold + paid);
    }
}

#[cfg(any())]
fn xp_changes_at_the_owners_medieval_unlock_and_does_not_stack() {
    for rules in RULES {
        let mut g = rome(rules, CAESAR);
        g.players[1].techs.insert(crate::name!("machinery"));
        for late in [false, true] {
            if late {
                g.players[0].techs.insert(crate::name!("machinery"));
            }
            for (kind, early) in [
                ("warrior", true),
                ("heavy_chariot", true),
                ("catapult", true),
                ("nihang", true),
                ("war_cart", false),
                ("warrior_monk", false),
                ("archer", false),
                ("galley", false),
                ("scout", false),
                ("onager", true),
                ("macana", true),
            ] {
                if matches!(kind, "macana" | "onager") && rules != BaseRuleset::CplPractice {
                    continue;
                }
                let uid = g.spawn_unit(kind, 0, (6, 6));
                let expected = if rules == BaseRuleset::Civ6 {
                    4
                } else if late {
                    8
                } else if early {
                    6
                } else {
                    4
                };
                assert_eq!(
                    g.award_initiated_combat_xp(uid, 1, 4.0),
                    expected,
                    "{rules:?} late={late} {kind}"
                );
                g.remove_unit(uid);
            }
        }
        assert_eq!(g.caesar_experience(0, crate::name!("builder")), 0.0);
    }
}

#[cfg(any())]
fn strength_follows_the_promotions_not_the_era_or_the_number_on_the_unit() {
    for rules in RULES {
        let mut g = rome(rules, CAESAR);
        for (kind, promotions, count) in [
            ("warrior", ["battlecry", "commando"], 2),
            ("catapult", ["shells", "expert_crew"], 2),
            ("archer", ["garrison", "arrow_storm"], 2),
            ("heavy_chariot", ["charge", "barding"], 2),
            ("scout", ["ranger", "alpine"], 0),
            ("spearman", ["echelon", "thrust"], 0),
        ] {
            let uid = g.spawn_unit(kind, 0, (6, 6));
            let strength = |g: &Game| g.leader_unit_strength(&g.units[&uid]);
            let before = strength(&g);
            let unit = g.units.get_mut(&uid).unwrap();
            unit.promotions.extend(promotions.map(Name::new));
            unit.promotions.insert(crate::name!("spear_of_fionn"));
            assert_eq!(
                strength(&g) - before,
                if rules.uses_bbg() {
                    f64::from(count)
                } else {
                    0.0
                },
                "{rules:?} {kind}"
            );
            g.remove_unit(uid);
        }
    }
}

#[cfg(any())]
fn the_onagers_two_promotions_strengthen_attack_and_defense_under_caesar_only() {
    let mut g = rome(BaseRuleset::CplPractice, CAESAR);
    let uid = g.spawn_unit("onager", 0, (6, 6));
    let target = g.place_city(1, (8, 6), None);
    g.units
        .get_mut(&uid)
        .unwrap()
        .promotions
        .extend([crate::name!("grape_shot"), crate::name!("shells")]);
    let strength = |g: &Game| {
        [
            g.city_pair_bases(uid, target).unwrap().1,
            g.ranged_city_strengths(uid, target).unwrap().0,
            g.strength_under_city_fire(&g.units[&uid], 1, true),
        ]
    };
    let empowered = strength(&g);
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(0, "LEADER_TRAJAN".into());
    assert_eq!(empowered, strength(&g).map(|value| value + 2.0));
}

#[cfg(any())]
fn the_first_civic_also_equips_the_capital_and_later_settlements_use_current_unlocks() {
    for (rules, leader, enabled) in [
        (BaseRuleset::Bbg, CAESAR, true),
        (BaseRuleset::CplPractice, CAESAR, true),
        (BaseRuleset::Civ6, CAESAR, false),
        (BaseRuleset::Bbg, "LEADER_TRAJAN", false),
    ] {
        let mut g = rome(rules, leader);
        let found = |g: &mut Game, pos| {
            let settler = g.spawn_unit("settler", 0, pos);
            g.do_found_city(0, settler).unwrap();
        };
        found(&mut g, (5, 6));
        assert!(g.player_unit_ids(0).is_empty());
        let foreign = g.place_city(1, (15, 12), None);
        g.transfer_city(foreign, 0, false);
        g.players[0].civic = Some("code_of_laws".into());
        g.players[0].civic_progress = g.civic_cost("code_of_laws");
        if enabled {
            let mut mirrored = g.clone();
            Arc::make_mut(&mut mirrored.host_observed).insert((5, 6));
            assert!(mirrored.finish_paid_civic(0));
            assert!(mirrored.player_unit_ids(0).is_empty());
        }
        assert!(g.finish_paid_civic(0));
        assert_eq!(g.player_unit_ids(0).len(), usize::from(enabled));
        if enabled {
            let warrior = &g.units[&g.player_unit_ids(0)[0]];
            assert_eq!(warrior.kind, "warrior");
            assert_eq!(warrior.pos, (5, 6));
        }
        g.players[0].techs.insert(crate::name!("iron_working"));
        found(&mut g, (11, 6));
        assert_eq!(g.player_unit_ids(0).len(), 2 * usize::from(enabled));
        if enabled {
            assert!(g
                .units
                .values()
                .any(|u| u.kind == "legion" && u.pos == (11, 6)));
        }
    }
}

#[cfg(any())]
fn one_slot_while_holding_any_foreign_major_city_and_its_card_leaves_with_it() {
    for rules in RULES {
        let mut g = rome(rules, CAESAR);
        g.place_city(0, (3, 4), None);
        g.place_city(1, (17, 5), None);
        let first = g.place_city(1, (10, 4), None);
        let second = g.place_city(1, (10, 10), None);
        let before = g.gov_slots(0).wildcard;
        let extra = i64::from(rules.uses_bbg());
        g.transfer_city(first, 0, true);
        assert_eq!(g.gov_slots(0).wildcard, before + extra);
        if extra > 0 {
            g.players[0]
                .policies
                .extend([crate::name!("discipline"), crate::name!("survey")]);
            assert!(g.policies_fit(0, &g.players[0].policies));
            let mut razed = g.clone();
            razed.do_raze_city(0, first).unwrap();
            assert_eq!(razed.gov_slots(0).wildcard, before);
            assert_eq!(razed.players[0].policies.len(), 1);
        }
        g.transfer_city(second, 0, false);
        assert_eq!(g.gov_slots(0).wildcard, before + extra);
        g.transfer_city(first, 1, false);
        assert_eq!(g.gov_slots(0).wildcard, before + extra);
        g.transfer_city(second, 1, false);
        assert_eq!(g.gov_slots(0).wildcard, before);
        assert_eq!(g.players[0].policies.len(), extra as usize);
        g.players[1].is_minor = true;
        g.transfer_city(first, 0, true);
        assert_eq!(g.gov_slots(0).wildcard, before);
    }
}
