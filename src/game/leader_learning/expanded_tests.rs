//! Each returning civilization has two host leaders. Exercise the actual
//! league draft in both seats, keeping the civilization's grants in both.
use super::*;

const HOME: Pos = (4, 4);
const NEXT: Pos = (5, 4);

fn board(leader: &str) -> (Game, u32) {
    board_in(leader, BaseRuleset::CplPractice)
}

fn board_in(leader: &str, base_ruleset: BaseRuleset) -> (Game, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        randomize_civs: true,
        civs: vec![leader.to_string(), "LEADER_TRAJAN".to_string()],
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 594207, 250, 0)
    });
    let civ = &game.players[0].civ;
    assert!(
        game.expanded_leader_is(0, leader)
            || (game.led_by_default(0, civ, leader)
                && crate::leaders::who_plays(civ).is_some_and(|row| row.host == leader))
    );
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let home = game.found_city_for(0, HOME, None);
    (game, home)
}

#[cfg(any())]
fn only_ambiorix_gains_culture_for_training_and_strength_for_neighbors() {
    for (leader, bonus) in [
        ("LEADER_AMBIORIX", 1.0),
        ("LEADER_SUK_VERCINGETORIX_DLC", 0.0),
    ] {
        let (mut g, home) = board(leader);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        let unit = g.spawn_test_unit("warrior", 0, (9, 4));
        g.spawn_test_unit("warrior", 1, (10, 4));
        assert_eq!(g.leader_unit_strength(&g.units[&unit]), bonus, "{leader}");
        let order = Item::Unit {
            unit: crate::name!("archer"),
        };
        let expected = g.item_cost(&order) * bonus * 20.0 / 100.0;
        let before = g.players[0].civic_overflow;
        assert!(g.complete_item(0, home, &order));
        assert_eq!(g.players[0].civic_overflow - before, expected, "{leader}");
    }
}

#[cfg(any())]
fn both_macedonian_leaders_learn_from_campuses_only_alexander_heals() {
    for (leader, hp, reduction) in [
        ("LEADER_ALEXANDER", 100, 100.0),
        ("LEADER_JFD_OLYMPIAS", 30, 0.0),
    ] {
        let (mut g, _) = board(leader);
        let city = g.found_city_for(1, (12, 4), None);
        let target = g.cities.get_mut(&city).unwrap();
        target.wonders.insert(crate::name!("pyramids"), (13, 4));
        target.districts.insert(crate::name!("campus"), (11, 4));
        g.map.tiles.get_mut(&(11, 4)).unwrap().district = Some(crate::name!("campus"));
        let id = g.spawn_test_unit("warrior", 0, NEXT);
        g.units.get_mut(&id).unwrap().hp = 30;
        let before = g.players[0].boosted_techs.len();
        g.transfer_city(city, 0, true);
        assert_eq!(g.players[0].boosted_techs.len(), before + 1, "{leader}");
        assert_eq!(g.units[&id].hp, hp, "{leader}");
        assert_eq!(
            g.worlds_end_weariness_reduction_pct(0),
            reduction,
            "{leader}"
        );
    }
}

#[cfg(any())]
fn only_dido_grants_embarked_settler_movement_sight_and_free_shores() {
    for (leader, bonus) in [("LEADER_DIDO", 2.0), ("LEADER_LIME_PHOE_AHIRAM", 0.0)] {
        let (mut g, _) = board(leader);
        assert!(g.players[0]
            .boosted_techs
            .contains(&crate::name!("writing")));
        // Disembarking from owned water would waive both settlers' surcharge.
        let coast = g.map.tiles.get_mut(&NEXT).unwrap();
        coast.terrain = crate::name!("coast");
        coast.owner_city = None;
        let id = g.spawn_test_unit("settler", 0, NEXT);
        let u = &g.units[&id];
        assert!(g.is_embarked(u));
        assert_eq!(g.unit_base_max_moves_at(id, NEXT), 2.0 + bonus, "{leader}");
        // The City Center itself grants free landing to either settler.
        assert_eq!(g.unit_step_cost(id, NEXT, HOME), 1.0, "{leader}");
        let shore = (6, 4);
        assert_eq!(g.unit_step_cost(id, NEXT, shore), 3.0 - bonus, "{leader}");
        assert_eq!(g.unit_step_cost(id, shore, NEXT), 3.0 - bonus, "{leader}");
        assert_eq!(g.unit_conditional_sight(u), bonus as i32, "{leader}");
        if bonus == 0.0 {
            g.attach_modifier_to_player(0, "mediterranean_colonies_extra_sight")
                .unwrap();
            assert_eq!(g.unit_conditional_sight(&g.units[&id]), 2);
            assert_eq!(g.unit_step_cost(id, NEXT, shore), 3.0);
        }
    }
}

#[cfg(any())]
fn only_jadwiga_gets_relic_income_and_district_faith_on_both_ledgers() {
    let mut ledger = adjacency::PlotAdjacencies::default();
    for (leader, bonus) in [("LEADER_JADWIGA", 1.0), ("LEADER_JFD_STANISLAW", 0.0)] {
        let (g, home) = board(leader);
        assert!(g.leader_claims_land_around(0, "fort"));
        let relic = BTreeMap::from([("relic".to_string(), 1)]);
        let pays = g.leader_great_work_yields(0, home, &relic);
        assert_eq!(pays.gold, 4.0 * bonus, "{leader}");
        assert_eq!(
            g.district_adjacency(crate::name!("holy_site"), NEXT, None)
                .faith,
            bonus,
            "{leader}"
        );
        let plan =
            g.settlement_adjacency_summary_from_positions(0, (12, 4), &[(13, 4)], &mut ledger);
        assert_eq!(plan.faith, bonus, "{leader}");
    }
}

#[cfg(any())]
fn only_lady_six_sky_pays_for_settling_far_from_home() {
    for (leader, loses) in [
        ("LEADER_LADY_SIX_SKY", true),
        ("LEADER_LL_TEKINICH_II", false),
    ] {
        let (g, _) = board(leader);
        assert!(g.has_ability(0, "mayab"));
        assert_eq!(g.may_lose_food(0, (12, 4)), loses, "{leader}");
    }
}

#[cfg(any())]
fn a_macedonian_conquest_restarts_one_ten_turn_production_bonus_for_the_empire() {
    for (rules, leader, speed) in [
        (
            BaseRuleset::CplPractice,
            "LEADER_JFD_OLYMPIAS",
            GameSpeed::Online,
        ),
        (
            BaseRuleset::CplPractice,
            "LEADER_ALEXANDER",
            GameSpeed::Online,
        ),
        (BaseRuleset::Bbg, "LEADER_ALEXANDER", GameSpeed::Standard),
        (BaseRuleset::Civ6, "LEADER_ALEXANDER", GameSpeed::Standard),
        (
            BaseRuleset::CplPractice,
            "LEADER_JADWIGA",
            GameSpeed::Online,
        ),
    ] {
        let (mut g, home) = board_in(leader, rules);
        g.game_speed = speed;
        let next = g.found_city_for(0, (5, 13), None);
        let first = g.found_city_for(1, (12, 4), None);
        let second = g.found_city_for(1, (12, 13), None);
        let gift = g.found_city_for(1, (18, 13), None);
        let eligible = rules.uses_bbg() && leader != "LEADER_JADWIGA";
        let check = |g: &Game, active| {
            assert_eq!(g.macedon_conquest_active(0), active, "{leader}");
            assert!(!g.macedon_conquest_active(1));
            let mut baseline = g.clone();
            baseline.players[0]
                .counters
                .remove("macedon_conquest_until");
            for id in [home, next] {
                // Vary only the input. Production from the Palace and
                // other flat sources receives the same percentage.
                let output = |g: &Game, production| {
                    let input = Yields {
                        production,
                        ..Yields::default()
                    };
                    g.city_yields_from_palace(id, input, false).production
                };
                let gain = |g: &Game| output(g, 200.0) - output(g, 100.0);
                let actual = gain(g) - gain(&baseline);
                let expected = if active { 20.0 } else { 0.0 };
                assert!(
                    (actual - expected).abs() < 0.01,
                    "{leader} turn {}: {actual}",
                    g.turn
                );
            }
        };
        g.turn = 29;
        g.transfer_city(gift, 0, false);
        check(&g, false);
        g.turn = 30;
        g.transfer_city(first, 0, true);
        check(&g, eligible);
        g.turn = 37;
        g.transfer_city(second, 0, true);
        check(&g, eligible);
        let mut reloaded: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        reloaded.turn = 46;
        check(&reloaded, eligible);
        reloaded.turn = 47;
        check(&reloaded, false);
    }
}
