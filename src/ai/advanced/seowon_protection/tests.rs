use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};
use crate::rules::Yields;
use crate::world::DistrictFoundation;

fn fixture() -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 28, 18, 91779, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.owner_city = None;
        tile.river_edges = [false; 6];
    }
    g.players[0].civ = "Korea".to_string();
    let center = (8, 8);
    let cid = g.found_city_for(0, center, None);
    let positions = g.wdisk(center, 3);
    for pos in &positions {
        g.map.tiles.get_mut(pos).unwrap().owner_city = Some(cid);
    }
    let city = g.cities.get_mut(&cid).unwrap();
    city.owned_tiles = positions;
    city.pop = 10;
    let seowon = (10, 8);
    let site = (10, 7);
    let tile = g.map.tiles.get_mut(&seowon).unwrap();
    tile.hills = true;
    tile.district = Some(crate::name!("seowon"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("seowon"), seowon);
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    (g, cid, seowon, site)
}

fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_districts_protect_seowon_science();
    ai
}

fn loss(ai: &AdvancedAi, g: &Game, site: Pos, district: &str) -> f64 {
    ai.seowon_site_loss_value(g, 0, Name::new(district), site, GrandStrategy::Science)
}

#[test]
fn seowon_protection_uses_the_engine_loss_and_policy_multiplier() {
    let (mut g, _, seowon, site) = fixture();
    let ai = on();
    let one = ai.yield_value(
        Yields {
            science: 1.0,
            ..Yields::default()
        },
        GrandStrategy::Science,
    );
    assert!((loss(&ai, &g, site, "theater_square") - one).abs() < 1e-9);
    g.players[0]
        .policies
        .insert(crate::name!("natural_philosophy"));
    let quoted = loss(&ai, &g, site, "theater_square");
    assert!((quoted - 2.0 * one).abs() < 1e-9);
    let before = g.district_yields(crate::name!("seowon"), seowon).science;
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("theater_square"));
    let after = g.district_yields(crate::name!("seowon"), seowon).science;
    assert_eq!(
        before - after,
        2.0,
        "the projected loss equals actual engine output"
    );
}

#[test]
fn seowon_protection_leaves_plazas_distant_sites_and_control_unchanged() {
    let (g, _, _, site) = fixture();
    let ai = on();
    assert_eq!(loss(&ai, &g, site, "government_plaza"), 0.0);
    assert_eq!(loss(&ai, &g, (6, 8), "theater_square"), 0.0);
    let control = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(loss(&control, &g, site, "theater_square"), 0.0);
}

#[test]
fn seowon_protection_prices_started_seowons_without_recharging_placed_districts() {
    let (mut g, cid, seowon, site) = fixture();
    let ai = on();
    let before = loss(&ai, &g, site, "theater_square");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .remove(crate::name!("seowon"));
    let tile = g.map.tiles.get_mut(&seowon).unwrap();
    tile.district = None;
    tile.district_foundation = Some(DistrictFoundation {
        district: crate::name!("seowon"),
        cost: 27.0,
    });
    assert_eq!(loss(&ai, &g, site, "theater_square"), before);
    g.map.tiles.get_mut(&site).unwrap().district_foundation = Some(DistrictFoundation {
        district: crate::name!("theater_square"),
        cost: 54.0,
    });
    assert_eq!(loss(&ai, &g, site, "theater_square"), 0.0);
}

#[test]
fn seowon_protection_counts_multiple_owned_neighbors_but_not_rivals() {
    let (mut g, cid, _, site) = fixture();
    let ai = on();
    let one = loss(&ai, &g, site, "theater_square");
    let second = (11, 7);
    let tile = g.map.tiles.get_mut(&second).unwrap();
    tile.district_foundation = Some(DistrictFoundation {
        district: crate::name!("seowon"),
        cost: 27.0,
    });
    assert!(
        (loss(&ai, &g, site, "theater_square") - 2.0 * one).abs() < 1e-9,
        "two owned Seowons each pay the same one-point adjacency loss"
    );
    g.cities.get_mut(&cid).unwrap().owner = 1;
    assert_eq!(loss(&ai, &g, site, "theater_square"), 0.0);
}

#[test]
fn seowon_protection_changes_production_site_preference_and_exposes_alternatives() {
    let (g, cid, _, site) = fixture();
    let ai = on();
    let control = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let counts = ai.counts(&g, 0);
    let crowded = Item::District {
        district: crate::name!("theater_square"),
        pos: site,
    };
    let clean = Item::District {
        district: crate::name!("theater_square"),
        pos: (6, 8),
    };
    let a = control.production_value(&g, 0, cid, &crowded, &plan, &counts);
    let b = ai.production_value(&g, 0, cid, &crowded, &plan, &counts);
    assert!(
        b < a,
        "the production scorer actually charges the externality"
    );
    assert_eq!(
        control.production_value(&g, 0, cid, &clean, &plan, &counts),
        ai.production_value(&g, 0, cid, &clean, &plan, &counts)
    );
    assert!(
        ai.production_value(&g, 0, cid, &clean, &plan, &counts) > b,
        "the clean district site must beat the crowded site in the Science lane"
    );
    let mut menu = vec![crowded.clone()];
    control.seowon_protection_expand_menu(&g, 0, cid, &mut menu);
    assert_eq!(menu, vec![crowded], "the control retains its exact menu");
    ai.seowon_protection_expand_menu(&g, 0, cid, &mut menu);
    assert!(
        menu.contains(&clean),
        "a clean legal site survives the two-site shortlist"
    );
    assert!(menu.iter().all(|item| g.can_produce(0, cid, item)));
}

fn actual_placement_science_loss(g: &Game, cid: u32, site: Pos) -> f64 {
    let mut placed = g.clone();
    placed.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("theater_square"));
    placed
        .cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), site);
    g.city_yields(cid).science - placed.city_yields(cid).science
}

#[test]
fn rationalism_threshold_loss_matches_powered_and_scientist_building_yields() {
    for pop in [10, 15] {
        for powered in [false, true] {
            for pillaged_lab in [false, true] {
                let (mut g, cid, _, site) = fixture();
                let ai = on();
                g.cities.get_mut(&cid).unwrap().pop = pop;
                g.cities.get_mut(&cid).unwrap().buildings = vec![
                    crate::name!("library"),
                    crate::name!("university"),
                    crate::name!("research_lab"),
                ];
                if pillaged_lab {
                    g.cities
                        .get_mut(&cid)
                        .unwrap()
                        .pillaged_buildings
                        .insert(crate::name!("research_lab"));
                }
                // A synthetic zero-demand laboratory isolates the powered
                // branch without introducing a power plant's regional yields.
                g.edit_rules()
                    .buildings
                    .get_mut("research_lab")
                    .unwrap()
                    .power = if powered { 0.0 } else { 3.0 };
                g.edit_rules()
                    .districts
                    .get_mut("seowon")
                    .unwrap()
                    .effects
                    .insert("building_science".to_string(), 2.0);
                for (counter, amount) in [
                    ("great_person:library_science", 1),
                    ("great_person:university_science", 2),
                    ("great_person:research_lab_science", 3),
                ] {
                    g.players[0].counters.insert(counter.to_string(), amount);
                }
                g.players[0]
                    .policies
                    .insert(crate::name!("natural_philosophy"));
                let unmultiplied = actual_placement_science_loss(&g, cid, site);
                assert!(unmultiplied > 0.0);
                // Normalize only the city's final amenity/empire multiplier;
                // the production scorer prices raw yield, as it did before.
                let city_multiplier = unmultiplied / 2.0;
                g.players[0].policies.insert(crate::name!("rationalism"));
                let expected = actual_placement_science_loss(&g, cid, site) / city_multiplier;
                let one = ai.yield_value(
                    Yields {
                        science: 1.0,
                        ..Yields::default()
                    },
                    GrandStrategy::Science,
                );
                assert!(
                    (loss(&ai, &g, site, "theater_square") / one - expected).abs() < 1e-8,
                    "pop={pop} powered={powered} pillaged_lab={pillaged_lab}, expected {expected}"
                );
                assert!(
                    expected > 2.0,
                    "the card loses more than just doubled adjacency"
                );
                assert_eq!(loss(&AdvancedAi::new(), &g, site, "theater_square"), 0.0);
            }
        }
    }
}

#[test]
fn rationalism_population_half_and_doubled_subthreshold_adjacency_are_not_lost() {
    let (mut g, cid, seowon, site) = fixture();
    g.cities.get_mut(&cid).unwrap().pop = 15;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.players[0]
        .policies
        .insert(crate::name!("natural_philosophy"));
    g.players[0].policies.insert(crate::name!("rationalism"));
    let neighbor = g.nbrs(seowon).into_iter().find(|p| *p != site).unwrap();
    g.map.tiles.get_mut(&neighbor).unwrap().district = Some(crate::name!("aqueduct"));
    let ai = on();
    let one = ai.yield_value(
        Yields {
            science: 1.0,
            ..Yields::default()
        },
        GrandStrategy::Science,
    );
    assert!(
        (loss(&ai, &g, site, "theater_square") / one - 2.0).abs() < 1e-9,
        "raw3->2 is doubled6->4; the adjacency half is absent and population's half remains"
    );
}

#[test]
fn seowon_protection_auto_arms_on_live_seats_and_keeps_frozen_rival_parity() {
    let (mut g, _, _, site) = fixture();
    let mut live = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!live.districts_protect_seowon_science);
    assert_eq!(loss(&live, &g, site, "theater_square"), 0.0);

    live.set_keeps_its_assignment();
    assert!(
        loss(&live, &g, site, "theater_square") > 0.0,
        "live assigned planning seat auto-protects Seowon adjacency without opt-in flag"
    );
    let mut frozen = live.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        loss(&frozen, &g, site, "theater_square"),
        0.0,
        "frozen rival baseline stays unchanged"
    );

    // Host-observed mirror seat also auto-protects Seowon adjacency.
    std::sync::Arc::make_mut(&mut g.host_observed).insert(site);
    let plain = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(loss(&plain, &g, site, "theater_square") > 0.0);
}

#[test]
fn asymmetric_civ_district_bonuses_reward_babylon_korea_maya_and_gaul_kits() {
    let (mut g, cid, _, site) = fixture();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    // 1. Korea Three Kingdoms: Seowon surrounded by Hills/flat Plains scores positive bonus.
    for adj in g.nbrs(site) {
        let tile = g.map.tiles.get_mut(&adj).unwrap();
        tile.district = None;
        tile.hills = true;
    }
    let korea_bonus = ai.asymmetric_civ_district_bonus(
        &g,
        0,
        cid,
        crate::name!("seowon"),
        crate::name!("campus"),
        site,
        GrandStrategy::Science,
    );
    assert!(korea_bonus > 0.0, "Korea Seowon ring bonus: {korea_bonus}");
    assert_eq!(
        frozen.asymmetric_civ_district_bonus(
            &g,
            0,
            cid,
            crate::name!("seowon"),
            crate::name!("campus"),
            site,
            GrandStrategy::Science,
        ),
        0.0
    );

    // 2. Babylon Ninu Ilu Sirum: first Industrial Zone family earns +125, zero once built.
    g.players[0].civ = "Babylon".to_string();
    assert_eq!(
        ai.asymmetric_civ_district_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            crate::name!("industrial_zone"),
            site,
            GrandStrategy::Science,
        ),
        125.0
    );
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), (9, 8));
    assert_eq!(
        ai.asymmetric_civ_district_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            crate::name!("industrial_zone"),
            site,
            GrandStrategy::Science,
        ),
        0.0
    );

    // 3. Maya Mayab: Observatory surrounded by flat farmable tiles earns farm synergy.
    g.players[0].civ = "Maya".to_string();
    for adj in g.nbrs(site) {
        let tile = g.map.tiles.get_mut(&adj).unwrap();
        tile.hills = false;
        tile.terrain = crate::name!("grassland");
        tile.improvement = Some(crate::name!("farm"));
    }
    let maya_bonus = ai.asymmetric_civ_district_bonus(
        &g,
        0,
        cid,
        crate::name!("observatory"),
        crate::name!("campus"),
        site,
        GrandStrategy::Science,
    );
    assert!(
        maya_bonus > 0.0,
        "Maya Observatory farm bonus: {maya_bonus}"
    );

    // 4. Gaul Hallstatt Culture: unmined adjacent Hills reward future Mine adjacency.
    g.players[0].civ = "Gaul".to_string();
    for adj in g.nbrs(site) {
        let tile = g.map.tiles.get_mut(&adj).unwrap();
        tile.hills = true;
        tile.improvement = None;
    }
    let gaul_bonus = ai.asymmetric_civ_district_bonus(
        &g,
        0,
        cid,
        crate::name!("campus"),
        crate::name!("campus"),
        site,
        GrandStrategy::Science,
    );
    assert!(gaul_bonus > 0.0, "Gaul unmined Hill bonus: {gaul_bonus}");
}
