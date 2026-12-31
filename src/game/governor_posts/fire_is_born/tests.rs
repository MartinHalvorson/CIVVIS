//! Check the actual title, assignment and city rules with both foreign offices occupied.
use super::*;

const FIRE: &str = "fire_is_born";

fn board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        randomize_civs: true,
        civs: vec!["LEADER_LIME_TEO_OWL".into(), "LEADER_TRAJAN".into()],
        barbarians: false,
        ..GameOptions::new(2, 48, 24, 42452, 250, 2)
    });
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let mut place = |owner, col| g.place_city(owner, hex::offset_to_axial(col, 12), None);
    let home = place(0, 20);
    place(1, 32);
    let first = place(2, 5);
    let second = place(3, 12);
    for pid in [0, 1] {
        g.players[pid].met.extend([2, 3]);
        g.players[pid].envoys.clear();
        g.players[pid]
            .counters
            .insert("district_governor_titles".into(), 12);
        for city in [first, second] {
            g.players[pid].explored.insert(g.cities[&city].pos);
        }
    }
    g.players[2].civ = "Auckland".into();
    g.players[3].civ = "Cardiff".into();
    g.turn = 40;
    g.current = 0;
    (g, home, first, second)
}

fn promote(g: &mut Game, titles: &[&str]) {
    for title in titles {
        g.do_promote_governor(0, FIRE, title).unwrap();
    }
}

#[test]
fn the_emissary_is_an_additional_governor_only_for_spearthrower_owl() {
    for rules in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        assert!(!crate::rules::Rules::base(rules)
            .governors
            .contains_key(FIRE));
    }
    let (mut g, home, post, _) = board();
    let name = crate::name!("fire_is_born");
    assert!(g.may_have_governor(0, name));
    assert!(!g.may_have_governor(0, crate::name!("ibrahim")));
    assert!(g.legal_actions(0).iter().any(|act| matches!(act,
        Action::AppointGovernor{governor,city} if *governor==name && *city==post)));
    g.players[1].civ = "Ottomans".into();
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(1, "LEADER_SULEIMAN".into());
    assert!(g.may_have_governor(1, crate::name!("ibrahim")));
    assert!(g.do_appoint_governor(1, FIRE, post).is_err());
    assert!(!g.may_post_governor(0, name, g.player_city_ids(1)[0]));
    let pos = g.cities[&post].pos;
    g.players[0].explored.remove(&pos);
    assert!(g.do_appoint_governor(0, FIRE, post).is_err());
    g.players[0].explored.insert(pos);
    g.at_war.insert((0, 2));
    assert!(g.do_appoint_governor(0, FIRE, post).is_err());
    g.at_war.remove(&(0, 2));
    g.do_appoint_governor(0, FIRE, home).unwrap();
    assert!(g
        .do_promote_governor(0, FIRE, "assault_on_uaxactun")
        .is_err());
    promote(
        &mut g,
        &[
            "peten_expedition",
            "assault_on_uaxactun",
            "overseer_of_kings",
        ],
    );
    assert_eq!(g.players[0].governor_titles_spent, 4);
    g.turn += 3;
    assert_eq!(g.governor_effect(0, home, "loyalty"), 8.0);
    assert_eq!(g.governor_effect(0, home, "garrison_strength"), 5.0);
    assert_eq!(g.emissary_minor(0), None);
}

#[test]
fn two_separate_delegations_affect_counts_yields_and_suzerainty_until_recall() {
    let (mut g, home, post, other) = board();
    g.do_appoint_governor(0, FIRE, post).unwrap();
    g.do_appoint_governor(0, "amani", other).unwrap();
    g.land_envoys(0, 2, 1);
    g.turn += 2;
    assert_eq!(g.envoys_at(0, 2), 1);
    assert_eq!(g.suzerain_of(2), None);
    g.turn += 1;
    assert_eq!(g.envoys_at(0, 2), 3);
    assert_eq!(g.suzerain_of(2), Some(0));
    assert_eq!(g.suzerain_of_uncached(2), Some(0));
    assert!(g.may_be_a_suzerain(0));
    assert!(g.player_can_have_cs_bonus(0));
    assert!(g.grants_city_state_unique_bonus(0, "Auckland"));
    let mut resources = g.clone();
    resources.players[2].civ = "Hattusa".into();
    resources.players[0].techs = resources.rules.techs.keys().copied().collect();
    // Two from Hattusa and the one the league gives every player.
    assert_eq!(resources.strategic_resource_rate(0, "niter"), 3.0);
    let batch = resources
        .modeled_strategic_resource_rates_batch(0, &[crate::name!("niter"), crate::name!("iron")]);
    assert_eq!(batch[0].1, 3.0);
    g.turn += 5;
    g.land_envoys(0, 3, 1);
    assert_eq!(g.suzerain_of(3), Some(0));
    let bytes = serde_json::to_vec(&g).unwrap();
    let mut g: Game = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(g.suzerain_of(2), Some(0));
    assert_eq!(g.suzerain_of(3), Some(0));
    let expected = g.envoy_yields_reading_every_type(0, &g.cities[&home]);
    assert_eq!(g.envoy_yields(0, &g.cities[&home]), expected);
    g.do_reassign_governor(0, FIRE, home).unwrap();
    assert_eq!(g.envoys_at(0, 2), 1);
    assert_eq!(g.suzerain_of(2), None);
    assert_eq!(g.suzerain_of(3), Some(0));
    assert!(!g.grants_city_state_unique_bonus(0, "Auckland"));
}

/// Of a Suzerain whose Envoys the Emissary brings, as of one who sent three by hand. Game 453
/// of 20261231000 stopped on turn 11: with two of its own and two of his at Nan Madol, one
/// reading of an Entertainment Complex by the sea had the Culture and the other had not.
#[test]
fn cities_are_paid_the_suzerain_bonuses_that_the_emissary_brings() {
    use crate::game::city::*;
    let (mut g, home, post, _) = board();
    let mut by_hand = g.clone();
    by_hand.land_envoys(0, 2, 3);
    g.do_appoint_governor(0, FIRE, post).unwrap();
    g.land_envoys(0, 2, 1);
    g.turn += 3;
    for sent in [&g, &by_hand] {
        assert_eq!((sent.envoys_at(0, 2), sent.suzerain_of(2)), (3, Some(0)));
    }
    for (name, bonus) in [
        ("Nan Madol", CS_BONUS_NAN_MADOL),
        ("Anshan", CS_BONUS_ANSHAN),
        ("Kandy", CS_BONUS_KANDY),
        ("Johannesburg", CS_BONUS_JOHANNESBURG),
        ("Singapore", CS_BONUS_SINGAPORE),
        ("Chinguetti", CS_BONUS_CHINGUETTI),
        ("Hunza", CS_BONUS_HUNZA),
        ("Kumasi", CS_BONUS_KUMASI),
        ("Venice", CS_BONUS_VENICE),
        ("Stockholm", CS_BONUS_STOCKHOLM),
        ("Bologna", CS_BONUS_BOLOGNA),
        ("Auckland", CS_BONUS_AUCKLAND),
        ("Geneva", CS_BONUS_GENEVA),
        ("Taruga", CS_BONUS_TARUGA),
        ("Jerusalem", CS_BONUS_JERUSALEM),
        ("Mogadishu", CS_BONUS_MOGADISHU),
    ] {
        g.players[2].civ = name.into();
        by_hand.players[2].civ = name.into();
        let paid = |game: &Game| game.city_yield_cs_bonus_mask(0, bonus);
        assert_eq!(paid(&g), paid(&by_hand), "{name}");
    }

    let campus = crate::name!("campus");
    let center = g.cities[&home].pos;
    let site = g.nbrs(center)[0];
    let inland = |at: &Pos| *at != center && !g.nbrs(center).contains(at);
    let sea = g.nbrs(site).into_iter().find(inland).unwrap();
    g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.owner_city = Some(home);
    tile.district = Some(campus);
    let city = g.cities.get_mut(&home).unwrap();
    city.districts.insert(campus, site);
    let mut culture = |state: &str| {
        g.players[2].civ = state.into();
        g.city_yields(home).culture
    };
    // Kumasi pays for Trade Routes, and there are none.
    assert!(culture("Nan Madol") > culture("Kumasi"));
}

#[test]
fn outpost_counts_a_trade_connection_once_and_pays_its_exact_radius() {
    let (mut g, home, post, other) = board();
    let far = g.place_city(0, hex::offset_to_axial(21, 12), None);
    g.do_appoint_governor(0, FIRE, post).unwrap();
    g.turn += 3;
    let baseline = g.clone();
    promote(
        &mut g,
        &["waka_outpost", "fall_of_jaguar_paw", "overseer_of_kings"],
    );
    for (item, bonus) in [
        (
            Item::District {
                district: crate::name!("commercial_hub"),
                pos: g.cities[&home].pos,
            },
            0.25,
        ),
        (
            Item::District {
                district: crate::name!("harbor"),
                pos: g.cities[&home].pos,
            },
            0.25,
        ),
        (
            Item::Building {
                building: crate::name!("monument"),
            },
            0.25,
        ),
        (
            Item::Building {
                building: crate::name!("market"),
            },
            0.25,
        ),
        (
            Item::Building {
                building: crate::name!("lighthouse"),
            },
            0.25,
        ),
        (
            Item::Building {
                building: crate::name!("library"),
            },
            0.0,
        ),
    ] {
        for (cid, expected) in [(home, bonus), (far, 0.0)] {
            let speed = |x: &Game| x.item_prod_mult(0, cid, Some(&item));
            assert!(
                (speed(&g) - speed(&baseline) - expected).abs() < 1e-8,
                "{cid} {item:?}"
            );
        }
    }
    g.players[0].envoys_free = 2;
    g.land_envoys(0, 3, 1);
    assert_eq!(g.envoys_at(0, 3), 1);
    for _ in 0..2 {
        g.routes.push(TradeRoute {
            owner: 0,
            origin: home,
            dest: other,
            ends: 80,
        });
    }
    let options = g.envoy_investment_options_within(0, 3, 1);
    assert!(!options.is_empty());
    g.do_send_envoy(0, 3).unwrap();
    assert_eq!(g.raw_envoys_at(0, 3), 3);
    g.routes.clear();
    g.do_send_envoy(0, 3).unwrap();
    assert_eq!(g.raw_envoys_at(0, 3), 4);
}

#[test]
fn combat_measures_the_post_city_and_the_actual_levied_unit() {
    let (mut g, home, post, _) = board();
    g.do_appoint_governor(0, FIRE, post).unwrap();
    g.turn += 3;
    let ground = g.cities[&post].pos;
    let home_ground = g.cities[&home].pos;
    assert_eq!(g.governor_unit_bonus(0, ground), 5.0);
    assert_eq!(g.governor_unit_bonus(1, ground), 0.0);
    assert_eq!(g.governor_unit_bonus(0, home_ground), 0.0);
    let before = g.city_strength(post);
    promote(&mut g, &["peten_expedition", "assault_on_uaxactun"]);
    assert_eq!(g.city_strength(post), before + 5.0);
    let id = g.spawn_unit("warrior", 0, hex::offset_to_axial(15, 12));
    let mut unit = g.units[&id].clone();
    assert_eq!(g.levied_unit_combat_strength(&unit), 0.0);
    unit.levied_from = Some(3);
    assert_eq!(g.levied_unit_combat_strength(&unit), 5.0);
    unit.pos = hex::offset_to_axial(16, 12);
    assert_eq!(g.levied_unit_combat_strength(&unit), 0.0);
}

#[test]
fn overseer_uses_the_active_all_players_attachment_and_requires_a_suzerain() {
    let (mut g, home, _, _) = board();
    g.do_appoint_governor(0, FIRE, home).unwrap();
    g.turn += 3;
    g.land_envoys(0, 2, 3);
    g.land_envoys(1, 3, 3);
    let before = [0, 1].map(|pid| g.favor_per_turn(pid));
    promote(
        &mut g,
        &["waka_outpost", "fall_of_jaguar_paw", "overseer_of_kings"],
    );
    for pid in [0, 1] {
        assert_eq!(g.favor_per_turn(pid), before[pid] + 2.0);
    }
    g.land_envoys(1, 2, 3);
    assert_eq!(g.emissary_favor(0), 0.0);
    g.players[0]
        .governor_roster
        .get_mut(FIRE)
        .unwrap()
        .disabled_until = g.turn + 1;
    assert_eq!(g.emissary_favor(1), 0.0);
}
