//! The strategic plan must respect the two halves of Rationalism on a real deck.

use super::*;
use crate::Pos;

fn research_city() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 132_009, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let city = &g.cities[&cid];
    let site = *city.owned_tiles.iter().find(|p| **p != city.pos).unwrap();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
    }
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("campus"), site);
    city.pop = 14;
    city.buildings.push(crate::name!("library"));
    g.players[0].government = Some("monarchy".into());
    g.players[0].civics.extend([
        crate::name!("guilds"),
        crate::name!("recorded_history"),
        crate::name!("the_enlightenment"),
    ]);
    // The Enlightenment retires Urban Planning. Use an Economic card
    // that can still occupy this slot while Rationalism is on the menu.
    g.players[0].policies = [
        "discipline",
        "limes",
        "merchant_confederation",
        "town_charters",
        "natural_philosophy",
        "liberalism",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("rationalism")]));
    g.board_written();
    (g, cid, site)
}

fn slots_rationalism(mut g: Game, target: VictoryTarget) -> bool {
    let mut ai = AdvancedAi::targeting(target);
    ai.research_economy = true;
    assert!(g
        .available_policies(0)
        .contains(&crate::name!("rationalism")));
    ai.strategic_policies(&mut g, 0, target.strategy());
    g.players[0].policies.contains(&crate::name!("rationalism"))
}

#[cfg(any())]
fn rationalism_needs_the_building_and_the_threshold_in_the_same_active_city() {
    let (mut g, cid, site) = research_city();
    for lane in [VictoryTarget::Science, VictoryTarget::Culture] {
        assert!(!slots_rationalism(g.clone(), lane));
    }
    g.cities.get_mut(&cid).unwrap().pop = 15;
    assert!(slots_rationalism(g.clone(), VictoryTarget::Science));
    // A raid takes the Library before the Campus, and the Campus is mended first.
    let library = crate::name!("library");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .pillaged_buildings
        .insert(library);
    g.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(!slots_rationalism(g.clone(), VictoryTarget::Science));
    g.map.tiles.get_mut(&site).unwrap().pillaged = false;
    assert!(!slots_rationalism(g.clone(), VictoryTarget::Science));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pillaged_buildings.clear();
    city.buildings.retain(|building| *building != library);
    assert!(!slots_rationalism(g, VictoryTarget::Science));
}

#[cfg(any())]
fn an_unpaid_rationalism_does_not_leave_a_vacancy_after_the_base_deck() {
    let (mut g, _, _) = research_city();
    let fallback = crate::name!("town_charters");
    let rationalism = crate::name!("rationalism");
    g.players[0].policies.remove(&fallback);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.research_economy = true;

    let mut choice = g.clone();
    std::sync::Arc::make_mut(&mut choice.host)
        .host_policy_choices
        .get_mut(&0)
        .unwrap()
        .insert(fallback);
    ai.strategic_policies(&mut choice, 0, VictoryTarget::Science.strategy());
    assert!(choice.players[0].policies.contains(&fallback));
    assert!(!choice.players[0].policies.contains(&rationalism));
    assert_eq!(choice.players[0].policies.len(), 6);

    ai.strategic_policies(&mut g, 0, VictoryTarget::Science.strategy());
    assert!(g.players[0].policies.contains(&rationalism));
    assert_eq!(g.players[0].policies.len(), 6);
}

#[cfg(any())]
fn repeated_strategic_passes_do_not_build_a_partial_deck_one_filler_at_a_time() {
    let (mut g, _, _) = research_city();
    g.players[0].policies.remove(&crate::name!("liberalism"));
    g.players[0].policies.remove(&crate::name!("discipline"));
    let before = g.players[0].policies.clone();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.research_economy = true;
    for _ in 0..2 {
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        assert_eq!(g.players[0].policies, before);
    }
}

#[cfg(any())]
fn a_dead_incumbent_gives_its_slot_to_natural_philosophy() {
    let (mut g, cid, site) = research_city();
    let mountain = g
        .nbrs(site)
        .into_iter()
        .find(|pos| g.map.get(*pos).is_some() && *pos != g.cities[&cid].pos)
        .unwrap();
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    let philosophy = crate::name!("natural_philosophy");
    let rationalism = crate::name!("rationalism");
    g.players[0].policies.remove(&philosophy);
    g.players[0].policies.insert(rationalism);
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([philosophy]));
    let mut expected = g.players[0].policies.clone();
    expected.remove(&rationalism);
    expected.insert(philosophy);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.research_economy = true;
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert_eq!(g.players[0].policies, expected);
}

#[cfg(any())]
fn a_seowon_can_pay_for_rationalism_before_fifteen_population() {
    let (mut g, cid, site) = research_city();
    g.players[0].civ = "Korea".to_string();
    let seowon = crate::name!("seowon");
    let center = g.cities[&cid].pos;
    let distant = g
        .wdisk(center, 2)
        .into_iter()
        .find(|pos| g.wdist(*pos, center) == 2)
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = None;
    let tile = g.map.tiles.get_mut(&distant).unwrap();
    tile.hills = true;
    tile.owner_city = Some(cid);
    tile.district = Some(seowon);
    let city = g.cities.get_mut(&cid).unwrap();
    city.owned_tiles.push(distant);
    city.districts.remove(crate::name!("campus"));
    city.districts.insert(seowon, distant);
    assert_eq!(
        g.building_policy_halves(&g.cities[&cid], crate::name!("campus")),
        1
    );
    assert!(slots_rationalism(g, VictoryTarget::Science));
}

#[cfg(any())]
fn dead_military_research_does_not_evict_craftsmen_on_science_seat() {
    let (mut g, cid, _) = research_city();
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    g.players[0].civics.insert(crate::name!("urbanization"));
    g.players[0].policies = [
        "conscription",
        "craftsmen",
        "merchant_confederation",
        "natural_philosophy",
        "gov_classical_republic",
        "town_charters",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("military_research")]));
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0].policies.contains(&crate::name!("craftsmen")),
        "Craftsmen must stay slotted for standing Industrial Zones"
    );
    assert!(
        !g.players[0]
            .policies
            .contains(&crate::name!("military_research")),
        "Military Research with zero Academies/Seaports/Renaissance Walls must wait"
    );
}

#[cfg(any())]
fn five_year_plan_and_rationalism_displace_lower_ranked_desired_cards_on_science() {
    let (mut g, cid, _) = research_city();
    g.cities.get_mut(&cid).unwrap().pop = 15;
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    g.players[0].government = Some("communism".into());
    g.players[0].civics.extend([
        crate::name!("ideology"),
        crate::name!("class_struggle"),
        crate::name!("suffrage"),
        crate::name!("globalization"),
    ]);
    // Communism: 3 military, 3 economic, 1 diplomatic, 1 wildcard.
    // Lower-ranked desired cards fill the Economic + Wildcard slots.
    g.players[0].policies = [
        "levee_en_masse",
        "after_action_reports",
        "national_identity",
        "merchant_confederation",
        "ecommerce",
        "new_deal",
        "market_economy",
        "gov_classical_republic",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(
            0,
            BTreeSet::from([crate::name!("five_year_plan"), crate::name!("rationalism")]),
        );
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("five_year_plan")),
        "Five-Year Plan must displace lower-ranked desired Economic filler: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("rationalism")),
        "paying Rationalism must displace lower-ranked desired Economic filler: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("new_deal")),
        "New Deal (Amenities/Housing) must be spared when ecommerce/market_economy can make way: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("gov_classical_republic")),
        "Republican Legacy wildcard must be spared when Economic filler can make way: {:?}",
        g.players[0].policies
    );
}

#[cfg(any())]
fn rationalism_replaces_economic_filler_without_evicting_natural_philosophy() {
    let (mut g, cid, _) = research_city();
    g.cities.get_mut(&cid).unwrap().pop = 15;
    g.players[0].government = Some("monarchy".into());
    g.players[0].civics.extend([
        crate::name!("recorded_history"),
        crate::name!("enlightenment"),
        crate::name!("mercantilism"),
    ]);
    // Monarchy: 3 military, 1 economic, 1 diplomatic, 1 wildcard.
    // Natural Philosophy is Classical era (oldest Economic card), while
    // Triangular Trade is Renaissance Economic filler occupying the wildcard.
    g.players[0].policies = [
        "conscription",
        "craftsmen",
        "retainers",
        "merchant_confederation",
        "natural_philosophy",
        "triangular_trade",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("rationalism")]));
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0].policies.contains(&crate::name!("rationalism")),
        "Rationalism should slot into Triangular Trade's seat: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("natural_philosophy")),
        "Rationalism must NEVER evict Classical-era Natural Philosophy: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("conscription")),
        "Conscription must stay slotted: {:?}",
        g.players[0].policies
    );

    // Even when Natural Philosophy is the ONLY Economic card and no filler
    // exists (e.g., Monarchy holding Conscription/Craftsmen/Retainers +
    // Merchant Confederation + Republican Legacy + Natural Philosophy),
    // Rationalism must NOT evict Natural Philosophy.
    g.players[0].policies = [
        "conscription",
        "craftsmen",
        "retainers",
        "merchant_confederation",
        "gov_classical_republic",
        "natural_philosophy",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("rationalism")]));
    g.board_written();
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("natural_philosophy")),
        "Rationalism must not evict Natural Philosophy when no filler card is open: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("conscription"))
            && g.players[0].policies.contains(&crate::name!("craftsmen")),
        "Military upkeep/IZ multipliers must stay slotted: {:?}",
        g.players[0].policies
    );
}

#[cfg(any())]
fn international_space_agency_and_integrated_space_cell_reclaim_filler_slots_on_science() {
    let (mut g, cid, _) = research_city();
    g.cities.get_mut(&cid).unwrap().pop = 15;
    g.players[0].government = Some("communism".into());
    g.players[0].civics.extend([
        crate::name!("ideology"),
        crate::name!("class_struggle"),
        crate::name!("cold_war"),
        crate::name!("space_race"),
        crate::name!("globalization"),
    ]);
    g.players[0].policies = [
        "levee_en_masse",
        "military_research",
        "after_action_reports",
        "five_year_plan",
        "rationalism",
        "ecommerce",
        "cryptography",
        "nobel_prize",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(
            0,
            BTreeSet::from([
                crate::name!("international_space_agency"),
                crate::name!("integrated_space_cell"),
            ]),
        );
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("international_space_agency")),
        "ISA must reclaim the Diplomatic slot from Cryptography: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("integrated_space_cell")),
        "Integrated Space Cell must reclaim a Military slot from Military Research: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("nobel_prize")),
        "Nobel Prize keeps the Wildcard slot: {:?}",
        g.players[0].policies
    );
}

#[cfg(any())]
fn force_modernization_does_not_evict_active_integrated_space_cell() {
    let (mut g, cid, _) = research_city();
    g.cities.get_mut(&cid).unwrap().pop = 15;
    crate::game::install_test_district(&mut g, cid, "spaceport");
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    g.players[0].government = Some("communism".into());
    g.players[0].civics.extend([
        crate::name!("ideology"),
        crate::name!("class_struggle"),
        crate::name!("cold_war"),
        crate::name!("space_race"),
        crate::name!("urbanization"),
        crate::name!("globalization"),
    ]);
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].gold = 600.0;
    g.players[0].gold_per_turn = 100.0;
    // All 3 Military slots in Communism are occupied by protected upkeep/loyalty
    // cards plus `integrated_space_cell`, leaving only `integrated_space_cell`
    // exposed to a `force_modernization` upgrade claim.
    g.players[0].policies = [
        "levee_en_masse",
        "limitanei",
        "integrated_space_cell",
        "five_year_plan",
        "rationalism",
        "ecommerce",
        "international_space_agency",
        "nobel_prize",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(
            0,
            BTreeSet::from([
                crate::name!("force_modernization"),
                crate::name!("integrated_space_cell"),
            ]),
        );
    g.board_written();

    let mut legacy_board = g.clone();
    let legacy = AdvancedAi::legacy();
    let legacy_now = legacy.policy_outlook(&legacy_board, 0, GrandStrategy::Science);
    let mut legacy_deck = legacy.wanted_cards(&legacy_board, &legacy_now);
    legacy_deck.cards = vec!["integrated_space_cell", "force_modernization"];
    legacy_deck.upgrade = Some("force_modernization");
    legacy.seat_the_wanted(&mut legacy_board, &legacy_now, &mut legacy_deck);
    assert!(
        !legacy_board.players[0]
            .policies
            .contains(&crate::name!("integrated_space_cell")),
        "frozen legacy chair keeps historical upgrade-card replacement: {:?}",
        legacy_board.players[0].policies
    );

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    deck.cards = vec!["integrated_space_cell", "force_modernization"];
    deck.upgrade = Some("force_modernization");
    ai.seat_the_wanted(&mut g, &now, &mut deck);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("integrated_space_cell")),
        "planning Science seat with an active Spaceport must keep Integrated Space Cell against Force Modernization: {:?}",
        g.players[0].policies
    );
}
