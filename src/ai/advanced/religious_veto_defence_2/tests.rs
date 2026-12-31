use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::sync::Arc;

fn make_inquisitor_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(3, 36, 26, 374_800, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let cap = g.found_city_for(0, (8, 8), None);
    let second = g.found_city_for(0, (14, 8), None);
    g.found_city_for(1, (26, 8), None);
    g.found_city_for(2, (26, 18), None);
    g.victory_conditions.religious = true;
    g.players[0].religion = Some("Home Faith".into());
    g.players[0].holy_city = Some(cap);
    g.players[0].counters.insert("inquisition".into(), 1);
    g.players[1].religion = Some("Foreign Faith".into());
    for cid in [cap, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Home Faith".into(), 1000.0);
        // Give both cities Holy Sites + Shrines so neither is a sole purchase source.
        let hs = (city.pos.0 - 1, city.pos.1);
        city.districts.insert(crate::name!("holy_site"), hs);
        city.buildings.push(crate::name!("shrine"));
        let tile = g.map.tiles.get_mut(&hs).unwrap();
        tile.owner_city = Some(cid);
        tile.district = Some(crate::name!("holy_site"));
        tile.pillaged = false;
    }
    let inq = g.spawn_test_unit("inquisitor", 0, (8, 8));
    g.units.get_mut(&inq).unwrap().religion = Some("Home Faith".into());
    g.units.get_mut(&inq).unwrap().charges = 3;
    // Place the invader inside our home borders so the Inquisitor receives its
    // +35 Friendly Territory theological combat bonus (110 vs 100 CS).
    g.map.tiles.get_mut(&(10, 8)).unwrap().owner_city = Some(cap);
    let invader = g.spawn_test_unit("missionary", 1, (10, 8));
    g.units.get_mut(&invader).unwrap().religion = Some("Foreign Faith".into());
    g.units.get_mut(&invader).unwrap().charges = 3;
    g.current = 0;
    (g, inq, invader)
}

#[test]
fn off_by_default_and_exact_noop() {
    opt_in_off_in_both_controllers("religious-veto-defence-2", |ai| ai.religious_veto_defence_2);
    let (mut g, inq, invader) = make_inquisitor_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence();
    // Under v1 alone, idle inquisitor freezes in place when no city has >= 0.3 heresy.
    assert!(!ai.inquisitor_home_intercept_step(&mut g, 0, inq));
    assert_eq!(g.units[&inq].pos, (8, 8));
    assert!(g.units.contains_key(&invader));
}

#[test]
fn v2_idle_inquisitor_intercepts_and_strikes_home_invader() {
    let (mut g, inq, invader) = make_inquisitor_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence_2();
    let start_hp = g.units[&invader].hp;
    let acted = ai.advanced_religious_step(&mut g, 0, inq, false);
    assert!(acted, "v2 idle inquisitor must intercept nearby invader");
    assert_ne!(
        g.units[&inq].pos,
        (8, 8),
        "inquisitor must step out to intercept"
    );
    let damaged_or_killed = g.units.get(&invader).is_none_or(|unit| unit.hp < start_hp);
    assert!(
        damaged_or_killed,
        "inquisitor should strike the missionary on arrival"
    );
}

#[test]
fn v2_opens_source_guard_and_counterweight_to_science_lane() {
    let (mut g, inq, _) = make_inquisitor_board();
    // Remove the second city's Holy Site so cap is the sole purchase source.
    let second = g.player_city_ids(0)[1];
    g.cities.get_mut(&second).unwrap().districts.clear();
    g.cities.get_mut(&second).unwrap().buildings.clear();
    let cap = g.player_city_ids(0)[0];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence_2();
    assert_eq!(
        ai.inquisitor_purchase_source_guard(&g, 0, inq, "Home Faith"),
        Some(g.cities[&cap].pos),
        "v2 must guard sole purchase source on Science lane"
    );

    // Clear our own faith from all cities and give rival 1/1 other major (stake >= 0.5).
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Foreign Faith".into(), 500.0);
    }
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Foreign Faith".into());
    assert!(
        ai.counterweight_lane_for(&g, 0),
        "v2 opens counterweight_lane_for on Science when stake >= 0.5"
    );
    assert!(
        ai.counterweight_faithless(&g, 0),
        "v2 treats wiped-out founder on Science as counterweight_faithless"
    );
}

const LEADER: &str = "Orthodoxy";
const ALTERNATIVE: &str = "Buddhism";

// Three civilizations follow the leader. Half of the last civilization's
// cities do too. Its first city is the only source of a different faith.
fn last_holdout(lane: VictoryTarget) -> (Game, AdvancedAi, [u32; 4]) {
    let mut g = Game::new_full(4, 36, 26, 374_801, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let home = [4, 10, 16, 22].map(|x| g.found_city_for(0, (x, 6), None));
    for pid in 1..4 {
        g.found_city_for(pid, (pid as i32 * 7, 16), None);
    }
    g.players[1].religion = Some(LEADER.into());
    g.players[2].religion = Some(ALTERNATIVE.into());
    for city in g.cities.values_mut() {
        city.pop = 4;
        city.atheist_pressure = 0.0;
        city.pressure.clear();
        if city.id != home[3] {
            let faith = if city.id == home[0] {
                ALTERNATIVE
            } else {
                LEADER
            };
            city.pressure.insert(faith.into(), 50.0);
        }
    }
    crate::game::install_test_district(&mut g, home[0], "holy_site");
    g.cities
        .get_mut(&home[0])
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].faith = 1000.0;
    g.current = 0;
    g.turn = 100;
    g.victory_conditions.religious = true;
    let mut ai = AdvancedAi::targeting(lane);
    ai.enable_religious_veto_defence_2();
    ai.enable_founder_spreads_only_its_faith();
    ai.enable_counterfaith_leaves_two_holdouts();
    assert!(!g.civ_follows_religion(0, LEADER));
    assert_eq!(ai.religious_conversion_tally(&g, 1), (3, 4));
    (g, ai, home)
}

fn missionary(g: &mut Game, pid: usize, city: u32, faith: &str) -> u32 {
    let uid = g.spawn_test_unit("missionary", pid, g.cities[&city].pos);
    g.units.get_mut(&uid).unwrap().religion = Some(faith.into());
    uid
}

#[test]
fn the_first_shrine_is_the_defense_even_when_its_faith_triggers_the_first_warning() {
    for lane in [
        VictoryTarget::Science,
        VictoryTarget::Diplomacy,
        VictoryTarget::Culture,
    ] {
        let (mut g, mut ai, _) = last_holdout(lane);
        let warning = ai.home_conversion_threat(&g, 0);
        assert_eq!(warning.as_deref(), Some(ALTERNATIVE));
        let threat = ai.religious_veto_threat(&g, 0, warning).unwrap();
        assert_eq!(threat, LEADER);
        ai.religious_defense(&mut g, 0, &threat);
        let units = g.player_unit_ids(0);
        assert_eq!(units.len(), 1);
        assert_eq!(g.units[&units[0]].religion.as_deref(), Some(ALTERNATIVE));
    }
}

#[test]
fn missionaries_of_the_leading_religion_neither_convert_the_last_city_nor_fill_the_cap() {
    let (mut g, mut ai, home) = last_holdout(VictoryTarget::Science);
    let uid = missionary(&mut g, 0, home[3], LEADER);
    let mut unguarded = g.clone();
    ai.disable_religious_veto_defence_2();
    assert!(ai.advanced_missionary_step(&mut unguarded, 0, uid, false));
    assert_eq!(unguarded.winner, Some(1));
    assert_eq!(unguarded.victory_type.as_deref(), Some("religious"));

    ai.enable_religious_veto_defence_2();
    assert!(!ai.advanced_missionary_step(&mut g, 0, uid, false));
    assert_eq!(g.units[&uid].charges, 3);
    assert_eq!(g.winner, None);
    for x in [6, 12, 18] {
        let other = g.spawn_test_unit("missionary", 0, (x, 8));
        g.units.get_mut(&other).unwrap().religion = Some(LEADER.into());
    }
    assert_eq!(ai.religious_defense_missionary_count(&g, 0, LEADER), 0);
    ai.religious_defense(&mut g, 0, LEADER);
    assert_eq!(ai.religious_defense_missionary_count(&g, 0, LEADER), 1);
}

#[test]
fn an_extinct_founders_defender_breaks_the_winning_majority_at_home() {
    let (mut g, mut ai, home) = last_holdout(VictoryTarget::Diplomacy);
    g.players[0].religion = Some("Taoism".into());
    ai.record_turn_start_faith(&g, 0);
    ai.religious_defense(&mut g, 0, LEADER);
    let defender = g.player_unit_ids(0)[0];
    assert_eq!(g.units[&defender].religion.as_deref(), Some(ALTERNATIVE));
    // Refresh movement until the defender reaches the nearest converted
    // town. Give the rival the same finishing charge on both boards.
    for _ in 0..8 {
        g.turn += 1;
        let unit = g.units.get_mut(&defender).unwrap();
        unit.moves_left = 4.0;
        unit.acted = false;
        if g.wdist(g.units[&defender].pos, g.cities[&home[1]].pos) <= 1 {
            break;
        }
        assert!(ai.advanced_missionary_step(&mut g, 0, defender, false));
    }
    let rival = missionary(&mut g, 1, home[3], LEADER);
    let mut unguarded = g.clone();
    unguarded.current = 1;
    unguarded.apply(1, &Action::Spread { unit: rival }).unwrap();
    assert_eq!(unguarded.winner, Some(1));

    assert!(ai.advanced_missionary_step(&mut g, 0, defender, false));
    assert_eq!(g.city_religion(&g.cities[&home[1]]), Some(ALTERNATIVE));
    g.current = 1;
    g.apply(1, &Action::Spread { unit: rival }).unwrap();
    assert_eq!(g.winner, None);
    assert!(!g.civ_follows_religion(0, LEADER));
}

#[test]
fn public_conversions_count_even_when_the_converted_civilizations_are_unseen() {
    let (mut g, ai, home) = last_holdout(VictoryTarget::Culture);
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, LEADER.into());
    for pid in [2, 3] {
        let cid = g.player_city_ids(pid)[0];
        g.cities.get_mut(&cid).unwrap().pressure.clear();
    }
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .religious_conversion = Some([3, 4]);
    let stakes = ai.religious_veto_engaged(&g, 0).unwrap();
    assert_eq!((stakes.dominated, stakes.others), (2, 2));
    assert_eq!(stakes.religion, LEADER);

    let uid = missionary(&mut g, 0, home[1], ALTERNATIVE);
    // The alternative has since recovered its founder and converted one
    // more civilization. The live two-holdout rule now rules it out.
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, ALTERNATIVE.into());
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .religious_conversion = Some([1, 4]);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .religious_conversion = Some([2, 4]);
    assert!(!ai.counterfaith_is_safe(&g, 0, ALTERNATIVE));
    assert!(!ai.advanced_missionary_step(&mut g, 0, uid, false));
}

#[test]
fn a_founder_with_a_remaining_charge_can_still_recover_its_own_faith() {
    let (mut g, mut ai, home) = last_holdout(VictoryTarget::Science);
    g.players[0].religion = Some("Taoism".into());
    let own = missionary(&mut g, 0, home[1], "Taoism");
    let adopted = missionary(&mut g, 0, home[2], ALTERNATIVE);
    assert!(!ai.counterweight_faithless(&g, 0));
    let before = g.players[0].faith;
    ai.religious_defense(&mut g, 0, LEADER);
    assert_eq!(g.players[0].faith, before);
    assert!(!ai.advanced_missionary_step(&mut g, 0, adopted, false));
    assert!(ai.advanced_missionary_step(&mut g, 0, own, false));
    assert_eq!(g.city_religion(&g.cities[&home[1]]), Some("Taoism"));
}

#[test]
fn the_local_warning_stands_outside_the_adopted_defense() {
    for mode in ["v1", "disabled", "religion", "below threshold"] {
        let (mut g, mut ai, _) = last_holdout(VictoryTarget::Science);
        match mode {
            "v1" => {
                ai.disable_religious_veto_defence_2();
                ai.enable_religious_veto_defence();
            }
            "disabled" => g.victory_conditions.religious = false,
            "religion" => ai.victory_target = Some(VictoryTarget::Religion),
            _ => {
                for pid in [2, 3] {
                    let cid = g.player_city_ids(pid)[0];
                    g.cities.get_mut(&cid).unwrap().pressure.clear();
                }
            }
        }
        let warning = ai.home_conversion_threat(&g, 0);
        assert_eq!(
            ai.religious_veto_threat(&g, 0, warning).as_deref(),
            Some(ALTERNATIVE),
            "{mode}"
        );
    }
}

#[test]
fn public_tally_removes_the_home_majority_and_only_a_converted_founder() {
    let (mut g, ai, _) = last_holdout(VictoryTarget::Science);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .religious_conversion = Some([2, 4]);
    Arc::make_mut(&mut g.observed_majority_religion).insert(0, LEADER.into());
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, LEADER.into());
    assert_eq!(
        ai.public_conversions_elsewhere(&g, 0, 1, LEADER),
        Some((0, 2))
    );
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, ALTERNATIVE.into());
    assert_eq!(
        ai.public_conversions_elsewhere(&g, 0, 1, LEADER),
        Some((1, 2))
    );
}
