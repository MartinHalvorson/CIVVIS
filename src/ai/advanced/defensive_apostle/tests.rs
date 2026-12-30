use super::super::*;

fn fixture() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 30, 24, 365_600, 300, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let home = g.found_city_for(0, (4, 4), None);
    let second = g.found_city_for(0, (10, 4), None);
    g.found_city_for(1, (18, 12), None);
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].holy_city = Some(home);
    g.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into()];
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    for cid in [home, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.atheist_pressure = 0.0;
        city.pressure.clear();
        city.pressure.insert("Buddhism".into(), 1000.0);
    }
    crate::game::install_test_district(&mut g, home, "holy_site");
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    g.current = 0;
    g.turn = 95;
    g.players[0].faith = 1000.0;
    (g, AdvancedAi::targeting(VictoryTarget::Domination), home)
}

#[test]
fn saves_for_apostle_instead_of_affordable_repeat_missionary() {
    let (mut g, mut ai, home) = fixture();
    let missionary = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    let apostle = g.unit_purchase_cost(0, home, "apostle", "faith").unwrap();
    assert!(apostle > missionary);
    g.players[0].faith = missionary;
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(g.players[0].faith, missionary);
    assert!(!g.units.values().any(|u| u.owner == 0));
    g.players[0].faith = apostle;
    ai.religious_spending(&mut g, 0, false);
    assert!(g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "apostle"));
}

#[test]
fn prepares_inquisition_before_any_home_city_flips_then_funds_first_defender() {
    let (mut g, mut ai, _) = fixture();
    ai.religious_spending(&mut g, 0, false);
    let apostle = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "apostle")
        .unwrap()
        .id;
    g.units.get_mut(&apostle).unwrap().moves_left = 3.0;
    assert!(ai.advanced_religious_step(&mut g, 0, apostle, false));
    assert_eq!(g.players[0].counters.get("inquisition"), Some(&1));
    assert_eq!(g.players[0].religion_beliefs.len(), 2);
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "inquisitor")
            .count(),
        1
    );
    assert!(!ai.prepare_defensive_inquisition(&mut g, 0));
}

#[test]
fn temple_and_own_faith_source_are_required() {
    let (mut g, ai, home) = fixture();
    assert!(ai.defensive_inquisition_ready(&g, 0));
    g.cities
        .get_mut(&home)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("temple"));
    assert!(!ai.defensive_inquisition_ready(&g, 0));
    g.cities.get_mut(&home).unwrap().pillaged_buildings.clear();
    g.cities.get_mut(&home).unwrap().pressure.clear();
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Orthodoxy".into(), 1000.0);
    assert!(!ai.defensive_inquisition_ready(&g, 0));
}

#[test]
fn other_lanes_nonfounders_and_disabled_religion_keep_existing_spending() {
    let (mut g, ai, _) = fixture();
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).defensive_inquisition_ready(&g, 0));
    g.victory_conditions.religious = false;
    assert!(!ai.defensive_inquisition_ready(&g, 0));
    g.victory_conditions.religious = true;
    g.players[0].religion = None;
    assert!(!ai.defensive_inquisition_ready(&g, 0));
}

/// `inquisition-defends-the-diplomat`: a Diplomatic seat prepares the
/// Inquisition with the gene; every other lane but Domination never does.
#[test]
fn inquisition_defends_the_diplomat_opens_the_diplomatic_lane() {
    let (g, ai, _) = fixture();
    assert!(
        ai.defensive_inquisition_ready(&g, 0),
        "Domination, as before"
    );
    let mut diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assert!(!diplomat.defensive_inquisition_ready(&g, 0), "off");
    diplomat.enable_inquisition_defends_the_diplomat();
    assert!(diplomat.defensive_inquisition_ready(&g, 0), "on");
    for lane in [
        VictoryTarget::Culture,
        VictoryTarget::Science,
        VictoryTarget::Religion,
        VictoryTarget::Score,
    ] {
        let mut seat = AdvancedAi::targeting(lane);
        seat.enable_inquisition_defends_the_diplomat();
        assert!(!seat.defensive_inquisition_ready(&g, 0), "{lane:?}: never");
    }
    let mut untargeted = AdvancedAi::new();
    untargeted.enable_inquisition_defends_the_diplomat();
    assert!(
        !untargeted.defensive_inquisition_ready(&g, 0),
        "no target: never"
    );
}

/// `religion-seat-defends-its-faith`: a Religion seat prepares the
/// Inquisition once a rival faith comes, guards the Holy City and keeps the
/// founder's spreaders home with the gene; no other lane gains anything.
#[test]
fn religion_seat_defends_its_faith_opens_the_religion_lane() {
    let (mut g, _, _) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!seat.defensive_inquisition_ready(&g, 0), "off");
    assert!(!seat.religion_seat_or_domination(&g), "off");
    seat.enable_religion_seat_defends_its_faith();
    assert!(seat.defensive_inquisition_ready(&g, 0), "on");
    assert!(seat.religion_seat_or_domination(&g), "on");
    for lane in [
        VictoryTarget::Culture,
        VictoryTarget::Science,
        VictoryTarget::Diplomacy,
        VictoryTarget::Score,
    ] {
        let mut other = AdvancedAi::targeting(lane);
        other.enable_religion_seat_defends_its_faith();
        assert!(!other.religion_seat_or_domination(&g), "{lane:?}: never");
        if lane != VictoryTarget::Diplomacy {
            assert!(
                !other.defensive_inquisition_ready(&g, 0),
                "{lane:?}: no Inquisition"
            );
        }
    }
    assert!(
        AdvancedAi::targeting(VictoryTarget::Domination).religion_seat_or_domination(&g),
        "Domination, as before"
    );
}

/// The Apostles of a Religion seat are its offence: without a rival faith at
/// home or near it, none is bought for, or spent on, the Inquisition.
#[test]
fn a_religion_seat_prepares_no_inquisition_before_a_rival_faith_comes() {
    let (mut g, _, home) = fixture();
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_religion_seat_defends_its_faith();
    assert!(!seat.prepare_defensive_inquisition(&mut g, 0));
    assert!(!g.units.values().any(|u| u.owner == 0));

    let at_home = g.cities[&home].pos;
    let apostle = g.spawn_test_unit("apostle", 0, at_home);
    g.units.get_mut(&apostle).unwrap().religion = Some("Buddhism".into());
    // A new city that follows no faith yet is no loss to answer either.
    let founded = g.found_city_for(0, (4, 12), None);
    g.cities.get_mut(&founded).unwrap().pressure.clear();
    seat.advanced_religious_step(&mut g, 0, apostle, false);
    assert_eq!(g.players[0].counters.get("inquisition"), None);

    let (mut g, _, home) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    assert!(seat.prepare_defensive_inquisition(&mut g, 0));
    let bought = g.units.values().find(|u| u.owner == 0).unwrap();
    assert_eq!(bought.kind, "apostle");
    let apostle = bought.id;

    // Two spreads are too few to launch, so beside a rival city it stays there.
    let far = g.spawn_test_unit("apostle", 0, (17, 12));
    for (uid, charges) in [(far, 2), (apostle, 3)] {
        let unit = g.units.get_mut(&uid).unwrap();
        unit.religion = Some("Buddhism".into());
        unit.charges = charges;
        unit.moves_left = 4.0;
    }
    let holy_city = g.cities[&home].pos;
    let before = g.wdist(g.units[&far].pos, holy_city);
    seat.advanced_religious_step(&mut g, 0, far, false);
    assert!(g
        .units
        .get(&far)
        .is_none_or(|unit| g.wdist(unit.pos, holy_city) >= before));
    assert!(seat.advanced_religious_step(&mut g, 0, apostle, false));
    assert_eq!(g.players[0].counters.get("inquisition"), Some(&1));
}

#[test]
fn religion_seat_defends_its_faith_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "religion-seat-defends-its-faith",
        |ai| ai.religion_seat_defends_its_faith,
    );
}

#[test]
fn large_no_barbarians_board_arms_religion_seat_defends_its_faith_with_parity() {
    let g = Game::new_full(6, 74, 46, 82_101, 250, 0, false);
    assert!(g.barb_pid.is_none());

    let religion = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!religion.religion_seat_defends_its_faith);
    assert!(
        religion.religion_seat_or_domination(&g),
        "Religion seat auto-arms founder faith defences on large No-Barbarians board"
    );

    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!culture.religion_seat_or_domination(&g));

    let mut frozen = religion.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        !frozen.religion_seat_or_domination(&g),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        !religion.religion_seat_or_domination(&with_barbs),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}

#[test]
fn initial_spread_precedes_reserve_in_a_mostly_unconverted_empire() {
    let (mut g, ai, home) = fixture();
    g.found_city_for(0, (4, 12), None);
    for cid in g.player_city_ids(0) {
        if cid != home {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.atheist_pressure = 1000.0;
        }
    }
    assert!(!ai.defensive_inquisition_ready(&g, 0));
    let uid = g.spawn_test_unit("missionary", 0, (6, 4));
    g.units.get_mut(&uid).unwrap().religion = Some("Buddhism".into());
    assert!(ai.defensive_inquisition_ready(&g, 0));
}

/// `inquisition-answers-a-rival-majority`: a minority faith at home waits to
/// spread while the other cities are irreligious, but not once a rival faith
/// holds one of them.
#[test]
fn a_rival_held_city_ends_the_spread_first_wait() {
    let (mut g, ai, home) = fixture();
    g.found_city_for(0, (4, 12), None);
    for cid in g.player_city_ids(0) {
        if cid != home {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.atheist_pressure = 0.0;
            city.pressure.insert("Catholicism".into(), 1000.0);
        }
    }
    assert!(
        !ai.defensive_inquisition_ready(&g, 0),
        "off: the wait holds"
    );
    let mut answering = ai.clone();
    answering.enable_inquisition_answers_a_rival_majority();
    assert!(
        answering.defensive_inquisition_ready(&g, 0),
        "on: a rival holds our cities"
    );

    // Irreligious, not rival-held: the wait stands with the gene too.
    for cid in g.player_city_ids(0) {
        if cid != home {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.atheist_pressure = 1000.0;
        }
    }
    assert!(
        !answering.defensive_inquisition_ready(&g, 0),
        "unconverted: spread first"
    );

    // Another lane still never reads it.
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_inquisition_answers_a_rival_majority();
    assert!(!culture.defensive_inquisition_ready(&g, 0));
}

#[test]
fn existing_apostle_prevents_duplicate_purchase_and_banks_for_its_inquisitor() {
    let (mut g, mut ai, _) = fixture();
    ai.religious_spending(&mut g, 0, false);
    let faith = g.players[0].faith;
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(g.players[0].faith, faith);
    assert_eq!(
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "apostle")
            .count(),
        1
    );
}

#[test]
fn host_menu_without_an_affordable_apostle_does_not_release_the_reserve() {
    let (mut g, mut ai, home) = fixture();
    g.players[0].faith = 100.0;
    let missionary = Item::Unit {
        unit: crate::name!("missionary"),
    };
    let mut menu = BTreeMap::new();
    menu.insert(
        Game::production_block_key(&missionary),
        crate::game::HostPurchaseEntry {
            gold: None,
            faith: Some(80.0),
        },
    );
    Arc::make_mut(&mut g.host_purchasable).insert(home, menu);
    assert_eq!(
        g.unit_purchase_cost(0, home, "missionary", "faith"),
        Some(80.0)
    );
    assert_eq!(g.unit_purchase_cost(0, home, "apostle", "faith"), None);
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(g.players[0].faith, 100.0);
    assert!(!g.units.values().any(|u| u.owner == 0));
}

fn approaching_spreader(g: &mut Game, religion: &str, position: Pos) -> u32 {
    g.players[1].religion = Some("Orthodoxy".into());
    let uid = g.spawn_test_unit("missionary", 1, position);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(religion.into());
    unit.charges = 3;
    uid
}

#[test]
fn threatened_source_buys_affordable_cover_before_saving_for_apostle() {
    let (mut g, mut ai, home) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    g.players[0].faith = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    ai.religious_spending(&mut g, 0, false);
    assert!(g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "missionary"));
    g.players[0].faith = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    let bank = g.players[0].faith;
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(
        g.players[0].faith, bank,
        "one charged defender restores saving"
    );
    assert_eq!(g.units.values().filter(|u| u.owner == 0).count(), 1);
}

#[test]
fn funded_apostle_still_precedes_emergency_missionary() {
    let (mut g, mut ai, _) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    ai.religious_spending(&mut g, 0, false);
    assert!(g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "apostle"));
    assert!(!g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "missionary"));
}

#[test]
fn harmless_or_distant_spreader_does_not_break_apostle_reserve() {
    for (religion, position, charges) in [
        ("Buddhism", (5, 4), 3),
        ("Orthodoxy", (18, 12), 3),
        ("Orthodoxy", (5, 4), 0),
    ] {
        let (mut g, mut ai, home) = fixture();
        let uid = approaching_spreader(&mut g, religion, position);
        g.units.get_mut(&uid).unwrap().charges = charges;
        g.players[0].faith = g
            .unit_purchase_cost(0, home, "missionary", "faith")
            .unwrap();
        let bank = g.players[0].faith;
        ai.religious_spending(&mut g, 0, false);
        assert_eq!(g.players[0].faith, bank);
        assert!(!g.units.values().any(|u| u.owner == 0));
    }
}

#[test]
fn distant_charged_missionary_does_not_cover_a_threatened_source() {
    let (mut g, mut ai, home) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    let distant = g.spawn_test_unit("missionary", 0, (14, 4));
    g.units.get_mut(&distant).unwrap().religion = Some("Buddhism".into());
    g.units.get_mut(&distant).unwrap().charges = 2;
    g.players[0].faith = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "missionary")
            .count(),
        2
    );
    assert!(g.units.contains_key(&distant));
}

#[test]
fn nearby_reachable_spreader_keeps_the_apostle_reserve() {
    let (mut g, mut ai, home) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    let cover = g.spawn_test_unit("missionary", 0, (2, 4));
    g.units.get_mut(&cover).unwrap().religion = Some("Buddhism".into());
    g.units.get_mut(&cover).unwrap().charges = 2;
    assert!(g.route_distance(cover, g.cities[&home].pos, 1).is_some());
    g.players[0].faith = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    let bank = g.players[0].faith;
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(g.players[0].faith, bank);
    assert_eq!(g.units.values().filter(|u| u.owner == 0).count(), 1);
}

#[test]
fn nearby_trapped_spreader_does_not_cover_a_threatened_source() {
    let (mut g, mut ai, home) = fixture();
    approaching_spreader(&mut g, "Orthodoxy", (5, 4));
    let cover = g.spawn_test_unit("missionary", 0, (1, 4));
    g.units.get_mut(&cover).unwrap().religion = Some("Buddhism".into());
    g.units.get_mut(&cover).unwrap().charges = 2;
    for tile in g.map.tiles.values_mut() {
        if crate::hex::distance(tile.pos, (1, 4)) == 1 {
            tile.terrain = crate::name!("mountain");
        }
    }
    assert_eq!(g.route_distance(cover, g.cities[&home].pos, 1), None);
    g.players[0].faith = g
        .unit_purchase_cost(0, home, "missionary", "faith")
        .unwrap();
    ai.religious_spending(&mut g, 0, false);
    assert_eq!(
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "missionary")
            .count(),
        2
    );
}

/// `apostle-transit-keeps-the-cover`: while the Apostle travels, a threatened
/// source buys its cover Missionary when the Faith left still covers the
/// first Inquisitor; with less it holds, and with the gene off it always
/// holds, as before.
#[test]
fn a_threatened_source_is_covered_while_the_apostle_travels() {
    let run = |gene: bool, spare: f64| {
        let (mut g, mut ai, home) = fixture();
        if gene {
            ai.enable_apostle_transit_keeps_the_cover();
        }
        ai.religious_spending(&mut g, 0, false);
        assert_eq!(
            g.units
                .values()
                .filter(|u| u.owner == 0 && u.kind == "apostle")
                .count(),
            1,
            "fixture: the Apostle is in the field"
        );
        // The Apostle walks off to launch the Inquisition: out of the
        // source's watch, so it is no cover there.
        let apostle = g
            .units
            .values()
            .find(|u| u.owner == 0 && u.kind == "apostle")
            .map(|u| u.id)
            .unwrap();
        g.units.get_mut(&apostle).unwrap().pos = (24, 20);
        approaching_spreader(&mut g, "Orthodoxy", (5, 4));
        let price = g
            .unit_purchase_cost(0, home, "missionary", "faith")
            .unwrap();
        let ratio = g.rules.units["inquisitor"].cost / g.rules.units["missionary"].cost;
        g.players[0].faith = price + price * ratio + spare;
        ai.religious_spending(&mut g, 0, false);
        let covered = g
            .units
            .values()
            .any(|u| u.owner == 0 && u.kind == "missionary");
        covered
    };
    assert!(
        !run(false, 1.0),
        "off: the Apostle's walk holds every purchase"
    );
    assert!(run(true, 1.0), "on: the source is covered");
    assert!(
        !run(true, -2.0),
        "on, but the Missionary would eat the Inquisitor: it holds"
    );
}

#[test]
fn apostle_transit_keeps_the_cover_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "apostle-transit-keeps-the-cover",
        |ai| ai.apostle_transit_keeps_the_cover,
    );
}

#[test]
fn unseen_spreader_in_fog_does_not_trigger_source_cover() {
    let (mut g, _, home) = fixture();
    // City at (4, 4); (4, 8) is 4 tiles away (within RELIGIOUS_HOME_WATCH) and
    // outside city vision when no friendly unit spots it.
    let fog_pos = (4, 8);
    assert!(g.wdist(g.cities[&home].pos, fog_pos) <= RELIGIOUS_HOME_WATCH);
    let visible = g.player_vision_frame(0);
    assert!(!g.sees(&visible, fog_pos));
    approaching_spreader(&mut g, "Orthodoxy", fog_pos);
    assert!(
        !AdvancedAi::source_needs_cover(&g, 0, home, "Buddhism"),
        "spreader hidden in fog must not trigger emergency cover"
    );

    // Once a friendly scout spots the tile, cover triggers normally.
    g.spawn_test_unit("scout", 0, (4, 7));
    assert!(AdvancedAi::source_needs_cover(&g, 0, home, "Buddhism"));
}
