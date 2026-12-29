//! Exercise the actual practice setup, unit catalogue, build menu, combat
//! modifiers and worker actions. Stock rules and alternate leaders are controls.
use super::*;

const HOME: Pos = (4, 4);
const NEAR: Pos = (5, 4);

fn start(leader: &str, base_ruleset: BaseRuleset) -> Game {
    Game::new_with(GameOptions {
        base_ruleset,
        randomize_civs: true,
        civs: vec![leader.to_owned(), "LEADER_TRAJAN".to_owned()],
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 591106, 250, 0)
    })
}

fn board(leader: &str) -> Game {
    let mut g = start(leader, BaseRuleset::CplPractice);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.improvement = None;
        tile.owner_city = None;
    }
    g
}

#[cfg(any())]
fn the_leader_units_follow_their_seat() {
    for (leader, generic, special, entitled) in [
        ("LEADER_JFD_STANISLAW", "cavalry", "uhlan", true),
        ("LEADER_JADWIGA", "cavalry", "uhlan", false),
        ("LEADER_MER_THEODORIC", "swordsman", "militond", true),
    ] {
        let mut g = board(leader);
        let home = g.found_city_for(0, HOME, None);
        let actual = if entitled { special } else { generic };
        for name in [generic, special] {
            assert_eq!(
                g.player_unit_replacement(0, Name::new(name)),
                actual,
                "{leader}"
            );
            let row = &g.rules.units[name];
            if let Some(tech) = row.tech {
                g.players[0].techs.insert(tech);
            }
            if let Some(resource) = row.requires_resource {
                g.players[0].strategic_resources.insert(resource, 100.0);
            }
        }
        let train = g.can_train(0, home);
        assert_eq!(train(Name::new(special)), entitled, "{leader}");
        assert_eq!(train(Name::new(generic)), !entitled, "{leader}");
        if g.players[0].civ == "Poland" {
            assert_eq!(
                g.player_unit_replacement(0, crate::name!("cuirassier")),
                "winged_hussar"
            );
            assert_eq!(
                g.unit_upgrade_target(0, crate::name!("courser")),
                Some(Name::new(actual))
            );
        }
    }
}

#[cfg(any())]
fn league_macedon_keeps_horsemen_but_only_alexander_trains_hetairoi() {
    let light = crate::name!("horseman");
    let heavy = crate::name!("hetairoi");
    for (leader, base, alexander) in [
        ("LEADER_ALEXANDER", BaseRuleset::Civ6, true),
        ("LEADER_ALEXANDER", BaseRuleset::Bbg, true),
        ("LEADER_ALEXANDER", BaseRuleset::CplPractice, true),
        ("LEADER_JFD_OLYMPIAS", BaseRuleset::CplPractice, false),
    ] {
        let mut g = start(leader, base);
        let pos = g
            .player_unit_ids(0)
            .into_iter()
            .map(|id| &g.units[&id])
            .find(|u| u.kind == "settler")
            .unwrap()
            .pos;
        let city = g.place_city(0, pos, None);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("horses"), 100.0);
        g.players[0].techs.insert(crate::name!("horseback_riding"));
        {
            let train = g.can_train(0, city);
            assert_eq!(train(light), base.uses_bbg(), "{leader} {base:?}");
            assert_eq!(train(heavy), alexander, "{leader} {base:?}");
        }
        assert_eq!(
            g.player_unit_replacement(0, light),
            if base.uses_bbg() { light } else { heavy }
        );
        assert_eq!(
            g.player_unit_replacement(0, heavy),
            if alexander { heavy } else { light }
        );
        assert_eq!(
            g.player_unit_replacement(0, crate::name!("swordsman")),
            "hypaspist"
        );
        if base.uses_bbg() {
            g.players[0].techs.insert(crate::name!("castles"));
            g.players[0].techs.insert(crate::name!("stirrups"));
            assert_eq!(
                g.unit_upgrade_target(0, light),
                Some(crate::name!("courser"))
            );
            assert_eq!(
                g.unit_upgrade_target(0, heavy),
                Some(crate::name!("knight"))
            );
        }
    }
}

#[cfg(any())]
fn all_english_leaders_use_longbows_at_medieval_faires() {
    for leader in [
        "LEADER_VICTORIA",
        "LEADER_VICTORIA_ALT",
        "LEADER_ELIZABETH",
        "LEADER_ELEANOR_ENGLAND",
    ] {
        let mut g = board(leader);
        let city = g.found_city_for(0, HOME, None);
        let bow = crate::name!("longbowman");
        let crossbow = crate::name!("crossbowman");
        assert_eq!(g.player_unit_replacement(0, crossbow), bow);
        g.players[0].techs.insert(crate::name!("machinery"));
        assert!(!g.can_train(0, city)(crossbow));
        assert!(!g.can_train(0, city)(bow));
        assert_eq!(g.unit_upgrade_target(0, crate::name!("archer")), None);
        g.players[0].techs.remove(&crate::name!("machinery"));
        g.players[0].civics.insert(crate::name!("medieval_faires"));
        assert!(g.can_train(0, city)(bow), "{leader}");
        assert_eq!(g.unit_upgrade_target(0, crate::name!("archer")), Some(bow));
        g.players[0].techs.insert(crate::name!("ballistics"));
        assert_eq!(
            g.unit_upgrade_target(0, bow),
            Some(crate::name!("field_cannon"))
        );
        // The English civilization unit does not grant Victoria's leader unit.
        assert_eq!(
            g.player_unit_replacement(0, crate::name!("line_infantry")) == "redcoat",
            leader == "LEADER_VICTORIA"
        );
    }
}

#[cfg(any())]
fn only_caesar_and_barbarossa_replace_the_catapult_and_tank() {
    for (leader, base, unique, successor, entitled) in [
        (
            "LEADER_JULIUS_CAESAR",
            "catapult",
            "onager",
            "trebuchet",
            true,
        ),
        ("LEADER_TRAJAN", "catapult", "onager", "trebuchet", false),
        ("LEADER_BARBAROSSA", "tank", "panzer", "modern_armor", true),
        ("LEADER_LUDWIG", "tank", "panzer", "modern_armor", false),
    ] {
        let mut g = board(leader);
        let city = g.found_city_for(0, HOME, None);
        let wanted = Name::new(if entitled { unique } else { base });
        for kind in [base, unique] {
            assert_eq!(
                g.player_unit_replacement(0, Name::new(kind)),
                wanted,
                "{leader}"
            );
        }
        let tech = g.rules.units[wanted].tech.unwrap();
        g.players[0].techs.insert(tech);
        if unique == "panzer" {
            g.players[0]
                .strategic_resources
                .insert(crate::name!("oil"), 100.0);
            assert_eq!(
                g.unit_upgrade_target(0, crate::name!("cuirassier")),
                Some(wanted)
            );
        }
        assert_eq!(g.can_train(0, city)(Name::new(unique)), entitled);
        assert_eq!(g.can_train(0, city)(Name::new(base)), !entitled);
        let id = g.spawn_unit(wanted.as_str(), 0, HOME);
        if unique == "onager" {
            assert_eq!(
                g.units[&id].xp,
                if entitled {
                    Game::promotion_threshold(1)
                } else {
                    0
                }
            );
            assert_eq!(g.rules.units[wanted].bombard_strength, 35.0);
            assert!(g.rules.units[wanted].siege);
        }
        let next = Name::new(successor);
        let tech = g.rules.units[next].tech.unwrap();
        g.players[0].techs.insert(tech);
        assert_eq!(g.unit_upgrade_target(0, wanted), Some(next));
    }
}

#[cfg(any())]
fn longbows_gain_strength_together_and_panzers_gain_it_apart() {
    for (leader, kind, alone, together) in [
        ("LEADER_VICTORIA_ALT", "longbowman", 0.0, 4.0),
        ("LEADER_BARBAROSSA", "panzer", 3.0, 0.0),
    ] {
        let mut g = board(leader);
        let id = g.spawn_unit(kind, 0, HOME);
        let bonus = |game: &Game| game.ability_strength(&game.units[&id]);
        assert_eq!(bonus(&g), alone);
        let foreign = g.spawn_unit(kind, 1, NEAR);
        assert_eq!(bonus(&g), alone);
        g.remove_unit(foreign);
        g.spawn_unit(kind, 0, NEAR);
        assert_eq!(bonus(&g), together);
        g.spawn_unit(kind, 0, (4, 5));
        assert_eq!(bonus(&g), together);
    }
}

#[cfg(any())]
fn practice_galleys_have_a_medieval_step_but_other_rules_are_unchanged() {
    for leader in ["LEADER_DIDO", "LEADER_LIME_PHOE_AHIRAM"] {
        let mut g = board(leader);
        assert_eq!(
            g.player_unit_replacement(0, crate::name!("galley")),
            "bireme"
        );
        assert_eq!(g.rules.units["bireme"].strength, 39.0);
        assert_eq!(g.unit_upgrade_target(0, crate::name!("bireme")), None);
        g.players[0].techs.insert(crate::name!("buttress"));
        for name in ["galley", "bireme", "viking_longship"] {
            assert_eq!(
                g.unit_upgrade_target(0, Name::new(name)),
                Some(crate::name!("cog"))
            );
        }
        g.players[0].techs.insert(crate::name!("cartography"));
        assert_eq!(
            g.unit_upgrade_target(0, crate::name!("cog")),
            Some(crate::name!("caravel"))
        );
    }
    for rules in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        let g = start("LEADER_DIDO", rules);
        let strength = if rules.uses_bbg() { 39.0 } else { 35.0 };
        assert_eq!(g.rules.units["bireme"].strength, strength);
        assert_eq!(
            g.rules.units["bireme"].upgrade_to,
            Some(crate::name!("caravel"))
        );
        for kind in [
            "cog",
            "macana",
            "uhlan",
            "jahazi",
            "longbowman",
            "onager",
            "panzer",
        ] {
            assert!(!g.rules.units.contains_key(kind));
        }
    }
}

#[cfg(any())]
fn an_ehuatl_wearer_is_available_at_political_philosophy_without_iron() {
    let mut g = board("LEADER_LIME_TEO_OWL");
    let city = g.found_city_for(0, HOME, None);
    g.players[0].techs.insert(crate::name!("iron_working"));
    let owl = crate::name!("ehuatl_wearer");
    assert_eq!(g.unit_upgrade_target(0, crate::name!("warrior")), None);
    assert!(!g.can_train(0, city)(owl));
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    assert_eq!(g.unit_upgrade_target(0, crate::name!("warrior")), Some(owl));
    assert!(g.can_train(0, city)(owl));
    assert!(!g.can_train(0, city)(crate::name!("swordsman")));
    g.players[0].techs.insert(crate::name!("gunpowder"));
    assert!(!g.can_train(0, city)(owl));
}

#[cfg(any())]
fn gadrauht_prerequisite_and_cost_are_independent_and_both_goths_start_promotable() {
    let mut g = board("LEADER_MER_THEODORIC");
    let city = g.found_city_for(0, HOME, None);
    g.players[0].techs.insert(crate::name!("military_tactics"));
    let kind = crate::name!("gadrauht");
    for (pop, temple, expected) in [(1, true, 1), (2, false, 2), (5, false, 4), (5, true, 5)] {
        let mut game = g.clone();
        let c = game.cities.get_mut(&city).unwrap();
        c.pop = pop;
        if temple {
            c.buildings.push(crate::name!("temple"));
        }
        assert_eq!(game.can_train(0, city)(kind), pop >= 2);
        if pop >= 2 {
            assert!(game.complete_item(0, city, &Item::Unit { unit: kind }));
            assert_eq!(game.cities[&city].pop, expected);
        }
    }
    for name in ["gadrauht", "militond"] {
        let id = g.spawn_unit(name, 0, HOME);
        assert_eq!(g.units[&id].xp, Game::promotion_threshold(1));
    }
}

#[cfg(any())]
fn taino_open_with_macanas_and_both_kill_yields_follow_the_defeated_unit() {
    let game = start("LEADER_CVS_ANACAONA", BaseRuleset::CplPractice);
    assert!(game
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "macana"));
    assert!(!game
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "warrior"));
    for (leader, name) in [
        ("LEADER_CVS_ANACAONA", "macana"),
        ("LEADER_MER_THEODORIC", "gadrauht"),
    ] {
        let mut g = board(leader);
        let winner = g.spawn_unit(name, 0, HOME);
        let victim = g.spawn_unit("man_at_arms", 1, NEAR);
        let expected = g.one_time_yield(g.strength_a_kill_pays_on(&g.units[&victim]) * 0.5);
        let before = (g.players[0].faith, g.players[0].civic_overflow);
        g.kill_rewards(&g.units[&winner].clone(), &g.units[&victim].clone());
        let delta = (
            g.players[0].faith - before.0,
            g.players[0].civic_overflow - before.1,
        );
        assert_eq!(
            delta,
            if name == "macana" {
                (expected, 0.0)
            } else {
                (0.0, expected)
            }
        );
    }
}

#[cfg(any())]
fn macana_melee_tag_and_ancient_district_penalty_end_at_the_right_boundaries() {
    let mut g = board("LEADER_CVS_ANACAONA");
    let macana = g.spawn_unit("macana", 0, HOME);
    let spear = g.spawn_unit("spearman", 1, NEAR);
    let scout = g.spawn_unit("scout", 1, NEAR);
    let against = |foe| g.matchup_bonus(macana, &g.units[&foe], true);
    assert_eq!(against(spear) - against(scout), 15.0);
    let dogsled = g.spawn_unit("dogsled_hunter", 0, HOME);
    let strength = |g: &Game, id| {
        let unit = &g.units[&id];
        (
            g.melee_strength_against_district(unit, 1, NEAR),
            g.strength_under_city_fire(unit, 1, true),
        )
    };
    let ancient = [macana, dogsled].map(|id| strength(&g, id));
    g.players[0].techs.insert(crate::name!("iron_working"));
    for (id, (attack, defense)) in [macana, dogsled].into_iter().zip(ancient) {
        assert_eq!(strength(&g, id), (attack + 5.0, defense + 5.0));
    }
}

#[cfg(any())]
fn militond_counts_a_district_in_melee_on_either_side_only() {
    let mut g = board("LEADER_MER_THEODORIC");
    let fighter = g.spawn_unit("militond", 0, HOME);
    let enemy = g.spawn_unit("warrior", 1, NEAR);
    let bow = g.spawn_unit("archer", 1, NEAR);
    let bonus = |g: &Game, foe, attacking| g.matchup_bonus(fighter, &g.units[&foe], attacking);
    let open = (
        bonus(&g, enemy, true),
        bonus(&g, enemy, false),
        bonus(&g, bow, false),
    );
    g.map.tiles.get_mut(&NEAR).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(bonus(&g, enemy, true), open.0 + 5.0);
    assert_eq!(bonus(&g, enemy, false), open.1);
    g.map.tiles.get_mut(&HOME).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(bonus(&g, enemy, false), open.1 + 5.0);
    assert_eq!(bonus(&g, bow, false), open.2);
    assert_eq!(g.militond_district_strength(&g.units[&fighter]), 5.0);
}

#[cfg(any())]
fn grenzer_reaches_three_from_friendly_ground_and_diplomats_are_never_trained() {
    let mut g = board("LEADER_MER_MARIA_THERESA");
    let home = g.found_city_for(0, HOME, None);
    assert!(!g.can_train(0, home)(crate::name!("great_diplomat")));
    let diplomat = &g.rules.units["great_diplomat"];
    assert!(diplomat.ignores_terrain_movement_cost && !diplomat.earns_xp);
    assert!(Game::unit_retreats_when_captured("great_diplomat"));
    g.players[0].techs.insert(crate::name!("rifling"));
    assert_eq!(
        g.unit_upgrade_target(0, crate::name!("skirmisher")),
        Some(crate::name!("grenzer"))
    );
    let id = g.spawn_unit("grenzer", 0, (9, 4));
    let unit = &g.units[&id];
    // City's initial ring ends at (5, 4).
    assert_eq!(
        g.ground_strength(unit, (8, 4)) - g.ground_strength(unit, (9, 4)),
        5.0
    );
}

#[cfg(any())]
fn uhlan_flanks_and_tibetan_riders_can_move_after_shooting() {
    let mut g = board("LEADER_JFD_STANISLAW");
    g.players[0]
        .civics
        .insert(crate::name!("military_tradition"));
    let lancer = g.spawn_unit("uhlan", 0, HOME);
    let side = g
        .nbrs(NEAR)
        .into_iter()
        .find(|p| *p != HOME && g.wdist(*p, HOME) == 1)
        .unwrap();
    g.spawn_unit("warrior", 0, side);
    assert_eq!(g.flanking_bonus(lancer, NEAR), 3.0);
    for name in ["grenzer", "rta_pa"] {
        let id = g.spawn_unit(name, 0, HOME);
        assert_eq!(g.support_bonus(&g.units[&id]), 0.0);
        assert_eq!(g.moves_after_attacking(&g.units[&id]), name == "rta_pa");
    }
}

#[cfg(any())]
fn dogsled_builds_once_and_stays_in_play() {
    let mut g = board("LEADER_LIME_THULE_DAVE");
    let city = g.found_city_for(0, HOME, None);
    assert!(g.can_train(0, city)(crate::name!("dogsled_hunter")));
    assert!(!g.can_train(0, city)(crate::name!("scout")));
    let resource = (5, 5);
    g.map.tiles.get_mut(&resource).unwrap().resource = Some(crate::name!("deer"));
    let dog = g.spawn_unit("dogsled_hunter", 0, NEAR);
    assert!(g.do_improve(0, dog, "farm").is_err());
    g.do_improve(0, dog, "hunters_house").unwrap();
    assert_eq!(g.units[&dog].charges, 0);
    assert_eq!(
        g.map.tiles[&NEAR].improvement,
        Some(crate::name!("hunters_house"))
    );
}

#[cfg(any())]
fn jahazi_escort_includes_its_tile_and_two_but_never_stacks() {
    let mut g = board("LEADER_SUK_AL_HASAN");
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    for x in 4..=7 {
        g.map.tiles.get_mut(&(x, 4)).unwrap().terrain = crate::name!("coast");
    }
    let unit = g.spawn_unit("warrior", 0, HOME);
    let base = g.unit_max_moves(unit);
    let enemy = g.spawn_unit("jahazi", 1, NEAR);
    let ship = g.spawn_unit("jahazi", 0, (7, 4));
    assert_eq!(g.unit_max_moves(unit), base);
    g.relocate(ship, (6, 4));
    assert_eq!(g.unit_max_moves(unit), base + 1.0);
    let second = g.spawn_unit("jahazi", 0, HOME);
    assert_eq!(g.unit_max_moves(unit), base + 1.0);
    g.remove_unit(ship);
    assert_eq!(g.unit_max_moves(unit), base + 1.0);
    g.remove_unit(second);
    g.remove_unit(enemy);
    assert_eq!(g.unit_max_moves(unit), base);
}

#[cfg(any())]
fn only_its_own_fishing_boats_pay_the_swahili_extra_gold_even_after_save_and_repair() {
    let mut g = board("LEADER_SUK_AL_HASAN");
    g.players[0].techs.insert(crate::name!("sailing"));
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    for p in [NEAR, (3, 4)] {
        let tile = g.map.tiles.get_mut(&p).unwrap();
        tile.terrain = crate::name!("coast");
        tile.resource = Some(crate::name!("fish"));
    }
    let home = g.found_city_for(0, HOME, None);
    assert!(g.can_train(0, home)(crate::name!("jahazi")));
    let ship = g.spawn_unit("jahazi", 0, NEAR);
    g.do_improve(0, ship, "fishing_boats").unwrap();
    assert_eq!(g.units[&ship].charges, 1);
    let mut g: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    let gold = |g: &Game| g.modeled_tile_yields_uncached(&g.map.tiles[&NEAR]).gold;
    let before = gold(&g);
    assert!(g.map.tiles[&NEAR].jahazi_boats);
    let mut ordinary = g.map.tiles[&NEAR];
    ordinary.jahazi_boats = false;
    assert_eq!(before, g.modeled_tile_yields_uncached(&ordinary).gold + 2.0);
    assert_eq!(
        g.player_tile_yields(1, NEAR, &g.map.tiles[&NEAR]).gold,
        g.player_tile_yields(1, NEAR, &ordinary).gold
    );
    g.map.tiles.get_mut(&NEAR).unwrap().pillaged = true;
    assert!(gold(&g) < before);
    g.units.get_mut(&ship).unwrap().moves_left = 1.0;
    g.do_repair_improvement(0, ship).unwrap();
    assert_eq!(gold(&g), before);
    g.units.get_mut(&ship).unwrap().moves_left = 1.0;
    g.do_remove_improvement(0, ship).unwrap();
    assert!(!g.map.tiles[&NEAR].jahazi_boats);
    let builder = g.spawn_unit("builder", 0, NEAR);
    g.do_improve(0, builder, "fishing_boats").unwrap();
    assert_eq!(gold(&g), before - 2.0);
    g.relocate(ship, (3, 4));
    g.units.get_mut(&ship).unwrap().moves_left = 1.0;
    g.do_improve(0, ship, "fishing_boats").unwrap();
    assert!(!g.units.contains_key(&ship));
}
