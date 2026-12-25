use super::*;

/// Seat 0 holds one city with a Warrior in it and two Archers beside it,
/// knows Machinery (the Crossbowman), and earns 5 Gold a turn. The counters
/// read the units it was given: best melee 20, best ranged 25.
struct Fixture {
    g: Game,
    ai: AdvancedAi,
    archers: [u32; 2],
}

fn fixture(on: bool) -> Fixture {
    let mut g = Game::new_full(2, 24, 16, 366_400, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 60;
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 1_000.0;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].counters.remove("strongest_unit_built");
    g.players[0].counters.remove("strongest_ranged_built");
    g.spawn_test_unit("warrior", 0, (4, 4));
    let archers = [
        g.spawn_test_unit("archer", 0, (5, 4)),
        g.spawn_test_unit("archer", 0, (4, 5)),
    ];
    for uid in archers {
        assert_eq!(
            g.unit_gold_upgrade_detail(0, uid).map(|(to, _, _)| to),
            Ok(crate::name!("crossbowman")),
            "the fixture's Archer {uid} can upgrade"
        );
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if on {
        ai.enable_one_upgrade_lifts_every_city();
    }
    Fixture { g, ai, archers }
}

fn crossbow_price(g: &Game) -> f64 {
    g.unit_upgrade_price_in_formation(0, crate::name!("archer"), crate::name!("crossbowman"), 0)
        .unwrap()
        .0
}

fn counter(g: &Game, name: &str) -> i64 {
    g.players[0].counters.get(name).copied().unwrap_or(0)
}

fn crossbowmen(g: &Game) -> usize {
    g.player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == crate::name!("crossbowman"))
        .count()
}

#[cfg(any())]
fn the_first_crossbowman_lifts_every_city_and_the_second_waits() {
    let Fixture {
        mut g,
        mut ai,
        archers,
    } = fixture(true);
    let journal = crate::reasoning::Journal::recording();
    ai.base.journal = journal.handle();
    assert_eq!(AdvancedAi::city_lift_basis(&g, 0), (20.0, 25.0));
    let strike = g.city_ranged_strength(g.player_city_ids(0)[0]);
    let gold = g.players[0].gold;

    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);

    // One upgrade, the counters raised by 10 (defence) and 15 (strike), and
    // every city's strike with them; the second Archer is no longer a lift.
    assert_eq!(crossbowmen(&g), 1);
    assert_eq!(counter(&g, "strongest_unit_built"), 30);
    assert_eq!(counter(&g, "strongest_ranged_built"), 40);
    assert_eq!(
        g.city_ranged_strength(g.player_city_ids(0)[0]),
        strike + 15.0
    );
    assert!((g.players[0].gold - (gold - crossbow_price(&g))).abs() < 1e-6);
    assert!(archers
        .iter()
        .any(|uid| g.units[uid].kind == crate::name!("archer")));
    // The lower id goes first on a tie.
    assert_eq!(g.units[&archers[0]].kind, crate::name!("crossbowman"));
    let lines: Vec<String> = journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.headline == "One upgrade lifts every city")
        .map(|thought| thought.detail.clone())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("defence +10") && lines[0].contains("ranged strike +15"),
        "{}",
        lines[0]
    );

    // Asked again the same turn, nothing qualifies.
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 1);
}

/// The estimate and the engine's counters must give the same lift.
#[cfg(any())]
fn a_corps_lifts_every_city_by_its_bonus_as_well() {
    let Fixture {
        mut g, ai, archers, ..
    } = fixture(true);
    g.units.get_mut(&archers[1]).unwrap().formation = 1;
    g.players[0].gold = 5_000.0;
    let (melee, ranged) = AdvancedAi::city_lift_basis(&g, 0);
    let target = crate::name!("crossbowman");
    let lift = CityLift::of(&g, archers[1], target, melee, ranged);
    assert_eq!((lift.defence, lift.strike), (20.0, 25.0));

    let uid = archers[1];
    g.apply(0, &Action::UpgradeUnit { unit: uid }).unwrap();
    assert_eq!(counter(&g, "strongest_unit_built"), 40);
    assert_eq!(counter(&g, "strongest_ranged_built"), 50);
    // Nothing is left for the single Archer to add.
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
}

#[cfg(any())]
fn it_goes_ahead_of_the_ordinary_floor() {
    // 20 Gold above the bill: under both the peacetime (120) and the wartime
    // (30) floor of the ordinary pass.
    for on in [false, true] {
        let Fixture { mut g, ai, .. } = fixture(on);
        g.players[0].gold = crossbow_price(&g) + 20.0;
        ai.upgrade_units_preserving_air_wing(&mut g, 0);
        assert_eq!(crossbowmen(&g), usize::from(on), "gene on: {on}");
    }
}

#[cfg(any())]
fn the_treasury_may_reach_zero_and_no_lower() {
    let Fixture { mut g, ai, .. } = fixture(true);
    let price = crossbow_price(&g);
    g.players[0].gold = price;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);
    assert!(g.players[0].gold.abs() < 1e-6);

    let Fixture { mut g, ai, .. } = fixture(true);
    g.players[0].gold = price - 1.0;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 0);
}

#[cfg(any())]
fn a_negative_income_takes_nothing() {
    let Fixture { mut g, ai, .. } = fixture(true);
    g.players[0].gold_per_turn = -0.5;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    g.players[0].gold_per_turn = f64::NAN;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    g.players[0].gold_per_turn = 0.0;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);
}

#[cfg(any())]
fn off_it_takes_nothing() {
    let Fixture { mut g, ai, .. } = fixture(false);
    let gold = g.players[0].gold;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 0);
    assert_eq!(counter(&g, "strongest_ranged_built"), 25);
    assert_eq!(g.players[0].gold, gold);
}

#[cfg(any())]
fn a_tier_already_owned_lifts_nothing() {
    // Owned now, with the counters intact.
    let Fixture { mut g, ai, .. } = fixture(true);
    g.spawn_test_unit("crossbowman", 0, (3, 4));
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 1);

    // Owned now, the counters lost (a resumed live mirror).
    let Fixture { mut g, ai, .. } = fixture(true);
    g.spawn_test_unit("crossbowman", 0, (3, 4));
    g.players[0].counters.remove("strongest_unit_built");
    g.players[0].counters.remove("strongest_ranged_built");
    assert_eq!(AdvancedAi::city_lift_basis(&g, 0), (30.0, 40.0));
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);

    // Owned once and gone: the counters remember it.
    let Fixture { mut g, ai, .. } = fixture(true);
    let gone = g.spawn_test_unit("crossbowman", 0, (3, 4));
    g.remove_unit(gone);
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 0);
}

#[cfg(any())]
fn an_observed_strike_counts_as_owned() {
    // No counters and no Crossbowman, but a Swordsman holds the melee basis
    // above the Crossbowman's 30: only the strike half could lift.
    let Fixture { mut g, ai, .. } = fixture(true);
    g.spawn_test_unit("swordsman", 0, (3, 4));
    g.players[0].counters.remove("strongest_unit_built");
    g.players[0].counters.remove("strongest_ranged_built");
    assert_eq!(AdvancedAi::city_lift_basis(&g, 0), (35.0, 25.0));
    // The host reports the city striking at 40 (plus any card's bonus).
    let city = g.player_city_ids(0)[0];
    let card = g.policy_effect(0, "city_ranged");
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(city, 40.0 + card);
    assert_eq!(AdvancedAi::city_lift_basis(&g, 0), (35.0, 40.0));
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    // Without the observation the Crossbowman lifts the strike by 15.
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).clear();
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);
}

#[cfg(any())]
fn wartime_city_lift_reserves_gold_and_tolerates_mild_deficit() {
    let Fixture { mut g, ai, .. } = fixture(true);
    let price = crossbow_price(&g);
    assert!(price > 0.0);

    // At peace without threat, no upgrade Gold is held back from peacetime buys.
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 0.0);
    assert_eq!(ai.purchase_upkeep_floor(&g, 0, 0.0), 0.0);

    // At war with a major, the exact city-lifting upgrade cost is held in the
    // discretionary purchase floor so peacetime buys do not spend it first.
    g.at_war.insert((0, 1));
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), price);
    assert_eq!(ai.purchase_upkeep_floor(&g, 0, 0.0), price);

    // At war, a mild deficit (-3.0 GPT) still takes the city-lifting upgrade
    // when treasury covers the price, whereas a deep deficit (-6.0 GPT) waits.
    g.players[0].gold = price;
    g.players[0].gold_per_turn = -6.0;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    g.players[0].gold_per_turn = -3.0;
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);
    assert_eq!(crossbowmen(&g), 1);
}

fn front() -> Fixture {
    use crate::game::{HostPolicyWindow, HostUnitFacts, HostUnitUpgrade};
    use std::sync::Arc;
    let mut f = fixture(true);
    let g = &mut f.g;
    let city = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let reserve = g.spawn_test_unit("archer", 0, (3, 4));
    for id in [f.archers[1], reserve] {
        g.units.get_mut(&id).unwrap().acted = true;
    }
    g.at_war.insert((0, 1));
    g.players[0].gold = 105.0;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].government = Some("chiefdom".into());
    g.players[0]
        .civics
        .extend(["code_of_laws", "state_workforce"].map(Name::new));
    g.players[0].policies = ["discipline", "urban_planning"].map(Name::new).into();
    Arc::make_mut(&mut g.host_observed).insert((4, 4));
    Arc::make_mut(&mut g.host).host_policy_choices.insert(
        0,
        ["discipline", "urban_planning", "conscription"]
            .map(Name::new)
            .into(),
    );
    let turn = g.turn;
    g.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    Arc::make_mut(&mut g.host_unit_facts).insert(
        f.archers[0],
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("crossbowman")),
                cost: Some(125.0),
                resources: None,
                blocked: Some("Not enough [ICON_Gold] Gold in treasury.".into()),
            }),
            ..Default::default()
        },
    );
    f.ai.enable_war_economy();
    g.board_written();
    f
}

#[cfg(any())]
fn save_the_host_price_without_issuing_a_refused_upgrade() {
    let Fixture { mut g, ai, archers } = front();
    assert_eq!(
        g.unit_gold_upgrade_detail(0, archers[0]),
        Err("not enough gold")
    );
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 125.0);
    assert_eq!(ai.purchase_upkeep_floor(&g, 0, 0.0), 125.0);
    g.players[0].gold = 125.0;
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 0.0);
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
    assert_eq!(crossbowmen(&g), 0);
    assert_eq!(g.players[0].gold, 125.0);
}

#[cfg(any())]
fn use_a_free_policy_change_to_fund_the_first_stronger_strike() {
    let Fixture { mut g, ai, .. } = front();
    assert!(ai.city_strike_needs_income(&g, 0));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    let held = &g.players[0].policies;
    assert!(held.contains(&crate::name!("conscription")), "{held:?}");
    assert!(held.contains(&crate::name!("urban_planning")));
    assert_eq!(g.players[0].gold, 105.0);
}

#[cfg(any())]
fn the_cash_horizon_and_the_policy_window_are_separate() {
    let Fixture { mut g, ai, .. } = front();
    g.players[0].gold = 104.0;
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 0.0);
    assert!(ai.city_strike_needs_income(&g, 0));
    g.players[0].gold = 115.0;
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 125.0);
    assert!(!ai.city_strike_needs_income(&g, 0));
    g.players[0].gold = 105.0;
    g.host_policy_windows.clear();
    assert!(!ai.city_strike_needs_income(&g, 0));
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 125.0);
}

#[cfg(any())]
fn a_missing_or_unusable_quote_cannot_tie_up_gold_or_a_card() {
    use std::sync::Arc;
    for case in 0..11 {
        let Fixture {
            mut g,
            mut ai,
            archers,
        } = front();
        let uid = archers[0];
        let quote = Arc::make_mut(&mut g.host_unit_facts)
            .get_mut(&uid)
            .unwrap()
            .upgrade
            .as_mut()
            .unwrap();
        match case {
            0 => quote.blocked = Some("Requires friendly territory".into()),
            1 => quote.to = None,
            2 => quote.cost = None,
            3 => quote.to = Some(crate::name!("field_cannon")),
            4 => {
                quote.resources = Some(crate::game::HostUnitUpgradeResource {
                    resource: Some(crate::name!("iron")),
                    cost: 20.0,
                })
            }
            5 => g.at_war.clear(),
            6 => g.host_observed = Default::default(),
            7 => {
                let city = g.player_city_ids(0)[0];
                g.cities.get_mut(&city).unwrap().buildings.clear();
            }
            8 => {
                g.players[0]
                    .counters
                    .insert("strongest_ranged_built".into(), 40);
            }
            9 => g.units.get_mut(&uid).unwrap().acted = true,
            _ => ai.disable_one_upgrade_lifts_every_city(),
        }
        assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 0.0, "case {case}");
        assert!(!ai.city_strike_needs_income(&g, 0), "case {case}");
    }
}

#[cfg(any())]
fn the_first_strike_does_not_displace_front_line_cards_or_work_in_progress() {
    let Fixture { mut g, .. } = front();
    for card in [
        "bastions",
        "limes",
        "limitanei",
        "professional_army",
        "retainers",
        "urban_planning",
    ] {
        assert!(!AdvancedAi::may_fund_city_strike_with(&g, 0, card));
    }
    assert!(AdvancedAi::may_fund_city_strike_with(&g, 0, "discipline"));
    assert!(AdvancedAi::may_fund_city_strike_with(&g, 0, "agoge"));
    let city = g.player_city_ids(0)[0];
    g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("archer"),
    }];
    assert!(!AdvancedAi::may_fund_city_strike_with(&g, 0, "agoge"));
}

#[cfg(any())]
fn a_discount_that_already_pays_the_army_needs_no_second_card() {
    let Fixture { mut g, ai, .. } = front();
    std::sync::Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        crate::game::HostMaintenance {
            units: Some(0.0),
            ..Default::default()
        },
    );
    assert!(!ai.city_strike_needs_income(&g, 0));
    assert_eq!(ai.city_lift_upgrade_gold_held(&g, 0), 125.0);
}

#[cfg(any())]
fn a_breach_keeps_the_slot_for_bastions_before_it_is_played() {
    use std::sync::Arc;
    let Fixture { mut g, mut ai, .. } = front();
    ai.walls_for_the_war_front = true;
    let city = g.player_city_ids(0)[0];
    let target = g.cities.get_mut(&city).unwrap();
    target.hp = 39;
    target.wall_hp = 0;
    g.spawn_test_unit("swordsman", 1, (4, 3));
    Arc::make_mut(&mut g.host_observed).insert((4, 3));
    let player = &mut g.players[0];
    player
        .civics
        .extend(["craftsmanship", "defensive_tactics"].map(Name::new));
    player.policies = ["agoge", "urban_planning"].map(Name::new).into();
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .get_mut(&0)
        .unwrap()
        .extend(["bastions", "agoge"].map(Name::new));
    g.board_written();
    assert!(ai.city_strike_needs_income(&g, 0));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    let held = &g.players[0].policies;
    assert!(held.contains(&crate::name!("bastions")), "{held:?}");
    assert!(!held.contains(&crate::name!("conscription")));
}
