use super::*;
use crate::game::TradeRoute;

/// Two majors on grassland, our city at (4, 4) with two Archers (one its
/// garrison), a Domination plan on the rival's city, Machinery researched so
/// each Archer can become a Crossbowman (+2 upkeep each).
fn fixture() -> (Game, StrategicPlan, Vec<u32>) {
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
    g.turn = 125;
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 1000.0;
    g.players[0].gold_per_turn = 18.0;
    let units = [(4, 4), (4, 5)]
        .into_iter()
        .map(|pos| g.spawn_test_unit("archer", 0, pos))
        .collect();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, plan, units)
}

fn crossbows(g: &Game, units: &[u32]) -> usize {
    units
        .iter()
        .filter(|uid| g.units[*uid].kind == "crossbowman")
        .count()
}

/// Income +3 carries one +2 upgrade and not a second; income 0 carries none;
/// off, both are bought.
#[test]
fn the_modernizer_holds_upgrades_the_income_cannot_carry() {
    let (mut g, plan, units) = fixture();
    g.players[0].gold_per_turn = 3.0;
    let target = g.unit_gold_upgrade_offer(0, units[0]).unwrap().0;
    assert_eq!(AdvancedAi::upgrade_upkeep_delta(&g, units[0], target), 2.0);

    let stock = AdvancedAi::targeting(VictoryTarget::Domination);
    let mut off = g.clone();
    stock.fund_domination_upgrades(&mut off, 0, &plan);
    assert_eq!(crossbows(&off, &units), 2, "off: both upgraded");

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_solvent_or_hold();
    ai.base.journal = crate::reasoning::Journal::recording();
    let mut on = g.clone();
    ai.fund_domination_upgrades(&mut on, 0, &plan);
    assert_eq!(
        crossbows(&on, &units),
        1,
        "+3 a turn carries one +2 upgrade"
    );
    assert!(
        ai.journal()
            .since(0)
            .thoughts
            .iter()
            .any(|thought| thought.detail.contains("solvent-or-hold")),
        "the hold is journalled"
    );

    let mut broke = g.clone();
    broke.players[0].gold_per_turn = 0.0;
    ai.fund_domination_upgrades(&mut broke, 0, &plan);
    assert_eq!(crossbows(&broke, &units), 0, "no income, no added upkeep");
}

/// While income is not positive an amenity or upkeep card gives its slot only
/// to a card of the same kind.
#[test]
fn the_guard_keeps_amenity_and_upkeep_cards_while_income_is_not_positive() {
    let (mut g, _, _) = fixture();
    assert_eq!(
        AdvancedAi::solvency_card_kind(&g, "liberalism"),
        Some("amenity")
    );
    assert_eq!(
        AdvancedAi::solvency_card_kind(&g, "retainers"),
        Some("amenity")
    );
    assert_eq!(
        AdvancedAi::solvency_card_kind(&g, "conscription"),
        Some("upkeep")
    );
    assert_eq!(
        AdvancedAi::solvency_card_kind(&g, "levee_en_masse"),
        Some("upkeep")
    );
    assert_eq!(AdvancedAi::solvency_card_kind(&g, "caravansaries"), None);

    g.players[0].gold_per_turn = -4.0;
    let mut ai = AdvancedAi::new();
    assert!(
        !ai.solvency_keeps_card(&g, 0, "liberalism", "caravansaries"),
        "off"
    );
    ai.enable_solvent_or_hold();
    assert!(ai.solvency_keeps_card(&g, 0, "liberalism", "caravansaries"));
    assert!(ai.solvency_keeps_card(&g, 0, "conscription", "professional_army"));
    assert!(
        !ai.solvency_keeps_card(&g, 0, "liberalism", "new_deal"),
        "an amenity card may give way to an amenity card"
    );
    assert!(
        !ai.solvency_keeps_card(&g, 0, "conscription", "levee_en_masse"),
        "an upkeep card may give way to an upkeep card"
    );
    assert!(!ai.solvency_keeps_card(&g, 0, "caravansaries", "liberalism"));
    g.players[0].gold_per_turn = 5.0;
    assert!(
        !ai.solvency_keeps_card(&g, 0, "liberalism", "caravansaries"),
        "positive income: the ordinary pass"
    );
}

/// A wounded unit rates cheapest of all, and it is the one unit the host will
/// not disband, so the drain has to pass over it to leave the deficit.
#[test]
fn the_drain_passes_over_the_wounded() {
    let (mut g, _, _) = fixture();
    let wounded = g.spawn_test_unit("knight", 0, (6, 6));
    g.spawn_test_unit("spearman", 0, (6, 8));
    g.units.get_mut(&wounded).unwrap().hp = 30;
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -1.0;
    assert!(g.apply(0, &Action::DisbandUnit { unit: wounded }).is_err());

    let before = g.player_unit_ids(0).len();
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain();
    ai.exit_the_drain(&mut g, 0);
    assert!(g.units.contains_key(&wounded), "the host would refuse this");
    assert_eq!(
        g.player_unit_ids(0).len(),
        before - 1,
        "a healthy unit goes instead"
    );
}

/// Drained: the unit with the least strength per Gold of upkeep goes first
/// until income stops running negative, at most three a turn; the garrison
/// and the siege gun stay; off, or with the deficit covered, nothing moves.
#[test]
fn the_drain_disbands_the_cheapest_strength_and_spares_garrisons_and_guns() {
    let (mut g, _, units) = fixture();
    let knight = g.spawn_test_unit("knight", 0, (6, 6));
    let spear = g.spawn_test_unit("spearman", 0, (6, 8));
    let gun = g.spawn_test_unit("catapult", 0, (8, 6));
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -2.0;
    let ours = |g: &Game| g.player_unit_ids(0).len();
    let before = ours(&g);

    let mut off = g.clone();
    AdvancedAi::new().exit_the_drain(&mut off, 0);
    assert_eq!(ours(&off), before, "off: nothing disbanded");

    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain();
    ai.base.journal = crate::reasoning::Journal::recording();
    let mut small = g.clone();
    ai.exit_the_drain(&mut small, 0);
    assert!(
        !small.units.contains_key(&knight),
        "the knight is 12.5 strength a Gold of upkeep, the least"
    );
    assert_eq!(
        ours(&small),
        before - 1,
        "its 4 upkeep covers the 2 deficit"
    );
    assert!(ai
        .journal()
        .since(0)
        .thoughts
        .iter()
        .any(|thought| thought.detail.contains("bankruptcy-exits-the-drain")));

    let mut deep = g.clone();
    deep.players[0].gold_per_turn = -40.0;
    ai.exit_the_drain(&mut deep, 0);
    assert_eq!(ours(&deep), before - 3, "three a turn at most");
    assert!(deep.units.contains_key(&units[0]), "the garrison stays");
    assert!(deep.units.contains_key(&gun), "the siege gun stays");
    assert!(!deep.units.contains_key(&spear) && !deep.units.contains_key(&units[1]));

    let mut covered = g.clone();
    covered.players[0].gold = 50.0;
    ai.exit_the_drain(&mut covered, 0);
    assert_eq!(ours(&covered), before, "the treasury covers the deficit");
}

/// Native Indonesia 221304Z, 162/0: a Quadrireme's exported bill was 2,
/// exactly covered by Levee en Masse. Deleting it and a 4-Gold Musketman
/// reduced the native unit total by only 2, not the journal's claimed 6.
#[test]
fn the_drain_keeps_the_free_ship_and_uses_a_paying_unit() {
    for version_two in [false, true] {
        let (mut g, _, archers) = fixture();
        let ship = g.spawn_test_unit("quadrireme", 0, (6, 6));
        let musket = g.spawn_test_unit("musketman", 0, (6, 8));
        g.players[0].policies = [crate::name!("levee_en_masse")].into_iter().collect();
        g.players[0].gold = 0.0;
        g.players[0].gold_per_turn = -1.0;
        for (uid, bill) in [(ship, 2.0), (musket, 4.0)] {
            std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
                uid,
                crate::game::HostUnitFacts {
                    maintenance: Some(bill),
                    ..Default::default()
                },
            );
        }
        let mut ai = AdvancedAi::new();
        if version_two {
            ai.enable_bankruptcy_exits_the_drain_2();
        } else {
            ai.enable_bankruptcy_exits_the_drain();
        }
        let before = g.unit_gold_maintenance(0);
        ai.exit_the_drain(&mut g, 0);
        assert!(
            g.units.contains_key(&ship),
            "the discounted ship costs nothing"
        );
        assert!(
            !g.units.contains_key(&musket),
            "the Musketman can relieve the deficit"
        );
        assert!(archers.iter().all(|uid| g.units.contains_key(uid)));
        assert_eq!(before - g.unit_gold_maintenance(0), 2.0);
    }
}

/// The number disbanded must cover the deficit with what the economy really
/// stops charging. Check native bills (already formed), modeled formation
/// bills, discounts, and Elite Forces' per-unit surcharge against the actual
/// before/after treasury-maintenance calculation.
#[test]
fn the_drain_counts_effective_savings_until_the_deficit_is_covered() {
    for formation in [0, 1, 2] {
        for card in [None, Some("conscription"), Some("levee_en_masse")] {
            for observed in [None, Some(2.0), Some(6.0)] {
                for surcharge in [false, true] {
                    let (mut g, _, _) = fixture();
                    g.units.clear();
                    g.players[0].policies = card.into_iter().map(Name::new).collect();
                    if surcharge {
                        g.players[0].policies.insert(crate::name!("elite_forces"));
                    }
                    for pos in [(6, 6), (6, 8), (8, 8)] {
                        let uid = g.spawn_test_unit("musketman", 0, pos);
                        g.units.get_mut(&uid).unwrap().formation = formation;
                        if let Some(bill) = observed {
                            std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
                                uid,
                                crate::game::HostUnitFacts {
                                    maintenance: Some(bill),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                    let before = g.unit_gold_maintenance(0);
                    let cost = before / 3.0;
                    let deficit = if cost > 0.0 { cost * 1.5 } else { 1.0 };
                    g.players[0].gold = 0.0;
                    g.players[0].gold_per_turn = -deficit;
                    let mut ai = AdvancedAi::new();
                    ai.enable_bankruptcy_exits_the_drain_2();
                    ai.exit_the_drain(&mut g, 0);
                    let after = g.unit_gold_maintenance(0);
                    let remaining = g.player_unit_ids(0).len();
                    if cost > 0.0 {
                        assert_eq!(
                            remaining, 1,
                            "{formation:?}/{card:?}/{observed:?}/{surcharge}"
                        );
                        assert!(before - after >= deficit);
                        assert!(cost < deficit, "one unit would not suffice");
                    } else {
                        assert_eq!(remaining, 3, "free units cannot cover a deficit");
                        assert_eq!(before, after);
                    }
                }
            }
        }
    }
}

/// Drained, Caravansaries is worth 2 Gold a route; with the deficit covered
/// or the gene off, no card is pushed.
#[test]
fn drained_gold_cards_are_priced_by_our_routes() {
    let (mut g, _, _) = fixture();
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let origin = g.player_city_ids(0)[0];
    let dest = g.player_city_ids(1)[0];
    for _ in 0..3 {
        g.routes.push(TradeRoute {
            origin,
            dest,
            owner: 0,
            ends: g.turn + 20,
        });
    }
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -5.0;
    let mut ai = AdvancedAi::new();
    assert!(ai.drain_gold_cards(&g, 0).is_empty(), "off");
    ai.enable_bankruptcy_exits_the_drain();
    let cards = ai.drain_gold_cards(&g, 0);
    assert!(
        cards
            .iter()
            .any(|(card, gold)| *card == "caravansaries" && (*gold - 6.0).abs() < 1e-9),
        "{cards:?}"
    );
    g.players[0].gold = 100.0;
    assert!(ai.drain_gold_cards(&g, 0).is_empty(), "covered");
}

/// The action removes our own unit and refuses a rival's.
#[test]
fn disband_removes_only_our_own_unit() {
    let (mut g, _, units) = fixture();
    let theirs = g.spawn_test_unit("archer", 1, (17, 10));
    assert!(g.apply(0, &Action::DisbandUnit { unit: theirs }).is_err());
    assert!(g.units.contains_key(&theirs));
    g.apply(0, &Action::DisbandUnit { unit: units[1] }).unwrap();
    assert!(!g.units.contains_key(&units[1]));
}

/// A unit an invested siege needs stays even when it is the cheapest
/// strength to lose; the next candidate off the ring goes instead.
#[test]
fn the_drain_spares_a_unit_the_siege_needs() {
    let (mut g, _, units) = fixture();
    let rival = g.player_city_ids(1)[0];
    let ringed = g.spawn_test_unit("knight", 0, (16, 10));
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -1.0;
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain();
    let mut free = g.clone();
    ai.exit_the_drain(&mut free, 0);
    assert!(
        !free.units.contains_key(&ringed),
        "fixture: with no siege the knight is the cheapest strength to lose"
    );
    ai.sieges.insert(
        rival,
        super::super::siege_train::Siege {
            stage: super::super::siege_train::SiegeStage::Invest,
            taker: None,
            entered: g.turn,
            assessed: g.turn,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    // The 24-wide test map wraps, so the second Archer stands 10 tiles from
    // the rival city and the siege keeps it too; a Spearman beyond the muster
    // radius is the one off the ring.
    let away = g.spawn_test_unit("spearman", 0, (6, 1));
    ai.exit_the_drain(&mut g, 0);
    assert!(g.units.contains_key(&ringed), "the siege needs it");
    assert!(
        g.units.contains_key(&units[1]),
        "within the muster radius too"
    );
    assert!(
        !g.units.contains_key(&away),
        "the unit off the ring goes instead"
    );
    assert!(g.units.contains_key(&units[0]), "the garrison stays");
}

/// A gold card that covers the deficit may take an amenity card's slot; one
/// that does not, may not.
#[test]
fn a_gold_card_that_covers_the_deficit_may_take_an_amenity_slot() {
    let (mut g, _, _) = fixture();
    let origin = g.player_city_ids(0)[0];
    let dest = g.player_city_ids(1)[0];
    for _ in 0..3 {
        g.routes.push(TradeRoute {
            origin,
            dest,
            owner: 0,
            ends: g.turn + 20,
        });
    }
    assert_eq!(AdvancedAi::card_gold_estimate(&g, 0, "caravansaries"), 6.0);
    let mut ai = AdvancedAi::new();
    ai.enable_solvent_or_hold();
    g.players[0].gold_per_turn = -4.0;
    assert!(
        !ai.solvency_keeps_card(&g, 0, "liberalism", "caravansaries"),
        "6 Gold covers a 4 deficit"
    );
    g.players[0].gold_per_turn = -10.0;
    assert!(
        ai.solvency_keeps_card(&g, 0, "liberalism", "caravansaries"),
        "6 Gold does not cover a 10 deficit"
    );
}

/// The turn a gold card is slotted for the drain, nothing is disbanded.
#[test]
fn the_drain_waits_a_turn_for_a_slotted_gold_card() {
    let (mut g, _, _) = fixture();
    g.spawn_test_unit("knight", 0, (6, 6));
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -2.0;
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain();
    ai.drain_card_turn.set(Some(g.turn));
    let before = g.player_unit_ids(0).len();
    ai.exit_the_drain(&mut g, 0);
    assert_eq!(g.player_unit_ids(0).len(), before);
}

/// A caller-priced card (Economic Union's wartime marginal) is judged by that
/// price: it takes an amenity card's slot when it covers the deficit.
#[test]
fn a_caller_priced_gold_card_is_judged_by_its_price() {
    let (mut g, _, _) = fixture();
    g.players[0].gold_per_turn = -9.0;
    let mut ai = AdvancedAi::new();
    ai.enable_solvent_or_hold();
    assert!(
        ai.solvency_keeps_card(&g, 0, "civil_prestige", "economic_union"),
        "unpriced, its adjacency Gold reads zero"
    );
    assert!(!ai.solvency_keeps_card_priced(&g, 0, "civil_prestige", "economic_union", Some(12.0)));
    assert!(ai.solvency_keeps_card_priced(&g, 0, "civil_prestige", "economic_union", Some(5.0)));
}

/// Compare the forecast with the bill charged by an actual upgrade, including
/// the zero-cost clamp before subtracting the old and new per-unit bills.
#[test]
fn upgrade_upkeep_forecast_matches_the_charged_policy_and_formation_delta() {
    let mut mismatches = Vec::new();
    for card in [None, Some("conscription"), Some("levee_en_masse")] {
        for formation in [0, 1, 2] {
            let (mut g, _, units) = fixture();
            g.players[0].policies = card.into_iter().map(Name::new).collect();
            g.units.get_mut(&units[0]).unwrap().formation = formation;
            let target = g.unit_gold_upgrade_offer(0, units[0]).unwrap().0;
            let forecast = AdvancedAi::upgrade_upkeep_delta(&g, units[0], target);
            let before = g.unit_gold_maintenance(0);
            g.apply(0, &Action::UpgradeUnit { unit: units[0] }).unwrap();
            let charged = g.unit_gold_maintenance(0) - before;
            if (forecast - charged).abs() > 1e-9 {
                mismatches.push((card, formation, forecast, charged));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "forecast/charged mismatches: {mismatches:?}"
    );
}

#[test]
fn discounted_upgrade_uses_only_the_income_it_will_actually_add() {
    let (mut g, plan, units) = fixture();
    g.players[0].policies = ["levee_en_masse", "professional_army"]
        .into_iter()
        .map(Name::new)
        .collect();
    g.players[0].gold_per_turn = 1.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_solvent_or_hold();
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(
        crossbows(&g, &units),
        1,
        "one Gold of income carries exactly one discounted Crossbowman"
    );
}

#[test]
fn discounted_upgrade_still_preserves_zero_income_and_cash_floor() {
    let (mut g, plan, units) = fixture();
    g.players[0].policies = ["levee_en_masse", "professional_army"]
        .into_iter()
        .map(Name::new)
        .collect();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_solvent_or_hold();
    g.players[0].gold_per_turn = 0.0;
    let mut no_income = g.clone();
    ai.fund_domination_upgrades(&mut no_income, 0, &plan);
    assert_eq!(crossbows(&no_income, &units), 0);
    g.players[0].gold_per_turn = 1.0;
    let price = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    g.players[0].gold = price + 29.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(crossbows(&g, &units), 0, "the cash floor still applies");
}

#[test]
fn upgrade_upkeep_uses_the_observed_current_formation_bill_once() {
    let (mut g, _, units) = fixture();
    let uid = units[0];
    g.units.get_mut(&uid).unwrap().formation = 1;
    g.players[0].policies = [crate::name!("levee_en_masse")].into_iter().collect();
    std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
        uid,
        crate::game::HostUnitFacts {
            maintenance: Some(2.0),
            ..Default::default()
        },
    );
    let before = g.unit_gold_maintenance(0);
    let forecast = AdvancedAi::upgrade_upkeep_delta(&g, uid, crate::name!("crossbowman"));
    // A successor observation must not reuse the predecessor's native quote.
    g.units.get_mut(&uid).unwrap().kind = crate::name!("crossbowman");
    std::sync::Arc::make_mut(&mut g.host_unit_facts).remove(&uid);
    let after = g.unit_gold_maintenance(0);
    assert_eq!(
        forecast,
        after - before,
        "native maintenance already includes formation; the target is modeled"
    );
}

#[test]
fn upgrade_upkeep_is_zero_in_an_arena() {
    let (mut g, _, units) = fixture();
    g.map_script = crate::setup::MapScript::Battlefield;
    assert!(g.is_arena());
    assert_eq!(
        AdvancedAi::upgrade_upkeep_delta(&g, units[0], crate::name!("crossbowman")),
        0.0
    );
}

/// `bankruptcy-exits-the-drain-2` is a family version: opt-in, and enabling
/// it turns version one off.
#[test]
fn bankruptcy_exits_the_drain_2_is_opt_in_and_replaces_version_one() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "bankruptcy-exits-the-drain-2",
        |ai| ai.bankruptcy_exits_the_drain_2,
    );
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain();
    ai.enable_bankruptcy_exits_the_drain_2();
    assert!(ai.bankruptcy_exits_the_drain_2 && !ai.bankruptcy_exits_the_drain);
}

/// 111305Z t194: 243 Gold at -76.6 a turn is 3.2 turns of runway. Version
/// one waits for under one turn; version two enters the drain below five.
#[test]
fn version_two_enters_the_drain_at_five_turns_of_runway() {
    let (mut g, _, _) = fixture();
    g.players[0].gold = 243.0;
    g.players[0].gold_per_turn = -76.6;
    let mut one = AdvancedAi::new();
    one.enable_bankruptcy_exits_the_drain();
    assert!(!one.drained(&g, 0));
    let mut two = AdvancedAi::new();
    two.enable_bankruptcy_exits_the_drain_2();
    assert!(two.drained(&g, 0));
    g.players[0].gold = 400.0;
    assert!(!two.drained(&g, 0), "5.2 turns: the drain stands down");
}

/// Under version two the cheapest unit beside an enemy soldier stays, and the
/// interior one goes in its place; version one takes the cheapest wherever it
/// stands.
#[test]
fn version_two_spares_the_unit_holding_the_front() {
    let (mut g, _, _) = fixture();
    g.at_war.insert((0, 1));
    let front_knight = g.spawn_test_unit("knight", 0, (14, 10));
    let interior_knight = g.spawn_test_unit("knight", 0, (2, 12));
    g.spawn_test_unit("warrior", 1, (16, 10));
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -2.0;

    let mut two = AdvancedAi::new();
    two.enable_bankruptcy_exits_the_drain_2();
    assert!(two.drain_spares_the_front(&g, 0, front_knight));
    assert!(!two.drain_spares_the_front(&g, 0, interior_knight));
    let mut drained = g.clone();
    two.exit_the_drain(&mut drained, 0);
    assert!(drained.units.contains_key(&front_knight), "the front stays");
    assert!(
        !drained.units.contains_key(&interior_knight),
        "the interior goes"
    );

    let mut one = AdvancedAi::new();
    one.enable_bankruptcy_exits_the_drain();
    assert!(!one.drain_spares_the_front(&g, 0, front_knight));
}

#[test]
fn large_nobarb_board_auto_arms_bankruptcy_exits_the_drain_2() {
    let make_board = |barb: bool| {
        let mut g = Game::new_full(6, 74, 46, 366_401, 250, 0, barb);
        for pid in 0..6 {
            let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
            g.found_city_for(pid, pos, None);
        }
        g.at_war.insert((0, 1));
        g.players[0].gold = 240.0;
        g.players[0].gold_per_turn = -76.0;
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        let front = g
            .nbrs(home)
            .into_iter()
            .find(|pos| g.unit_ids_at(*pos).is_empty())
            .unwrap();
        let enemy_pos = g
            .nbrs(front)
            .into_iter()
            .find(|pos| *pos != home && g.unit_ids_at(*pos).is_empty())
            .unwrap();
        let front_knight = g.spawn_test_unit("knight", 0, front);
        g.spawn_test_unit("warrior", 1, enemy_pos);
        (g, front_knight)
    };

    let ai = AdvancedAi::new();
    let (g, front_knight) = make_board(false);
    assert!(
        ai.drained(&g, 0),
        "large No-Barbarians planning board auto-arms drain-2 at 3.2-turn runway"
    );
    assert!(
        ai.drain_spares_the_front(&g, 0, front_knight),
        "large No-Barbarians planning board spares units near a visible enemy soldier"
    );

    let (barb_g, barb_knight) = make_board(true);
    assert!(
        !ai.drained(&barb_g, 0),
        "Barbarian board keeps bankruptcy-exits-the-drain-2 opt-in"
    );
    assert!(!ai.drain_spares_the_front(&barb_g, 0, barb_knight));

    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.drained(&g, 0),
        "frozen rival keeps bankruptcy-exits-the-drain-2 opt-in"
    );
}

#[test]
fn military_strategic_deal_blocks_uranium_and_duel_or_target_modern_fuel() {
    use crate::game::{DealItems, QuickDeal};

    let make_deal = |partner: usize, category: &str, item: &str, direction: &str| QuickDeal {
        partner,
        category: category.to_string(),
        item: item.to_string(),
        direction: direction.to_string(),
        offer: DealItems::default(),
        request: DealItems::default(),
        my_value: 20.0,
        partner_value: 20.0,
    };

    // 2P duel: Uranium, Oil, and Aluminum sales to the sole rival are all blocked;
    // early Iron, luxuries, and buying Uranium remain allowed.
    let (mut duel, _, _) = fixture();
    duel.victory_conditions.domination = true;
    let ai_neutral = AdvancedAi::new();
    assert!(!ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "strategic", "uranium", "sell")
    ));
    assert!(!ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "strategic", "oil", "sell")
    ));
    assert!(!ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "strategic", "aluminum", "sell")
    ));
    assert!(ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "strategic", "iron", "sell")
    ));
    assert!(ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "luxury", "wine", "sell")
    ));
    assert!(ai_neutral.military_strategic_deal_allowed(
        &duel,
        0,
        &make_deal(1, "strategic", "uranium", "buy")
    ));

    // Multi-player game (3 majors): Uranium is still blocked whenever Domination
    // is enabled, Oil/Aluminum are allowed to non-targets on a Science seat,
    // and blocked on a Domination seat or to an active Conquest target.
    let mut multi = Game::new(3, 28, 18, 42, 250, 0);
    multi.victory_conditions.domination = true;
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!science.military_strategic_deal_allowed(
        &multi,
        0,
        &make_deal(1, "strategic", "uranium", "sell")
    ));
    assert!(science.military_strategic_deal_allowed(
        &multi,
        0,
        &make_deal(1, "strategic", "oil", "sell")
    ));
    let domination = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!domination.military_strategic_deal_allowed(
        &multi,
        0,
        &make_deal(1, "strategic", "oil", "sell")
    ));
    let mut targeting_one = AdvancedAi::targeting(VictoryTarget::Science);
    targeting_one.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: multi.turn,
    });
    assert!(!targeting_one.military_strategic_deal_allowed(
        &multi,
        0,
        &make_deal(1, "strategic", "aluminum", "sell")
    ));
    assert!(targeting_one.military_strategic_deal_allowed(
        &multi,
        0,
        &make_deal(2, "strategic", "aluminum", "sell")
    ));

    // Planning seats keep Coal when holding a Factory/unpowered city, and keep
    // Aluminum once Rocketry or a rival Space Race project is underway; frozen
    // rival chairs preserve historical sales.
    let mut powered_world = Game::new(3, 28, 18, 42, 250, 0);
    powered_world.victory_conditions.science = true;
    let settler = powered_world
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| powered_world.units[uid].kind == "settler")
        .unwrap();
    let pos = powered_world.units[&settler].pos;
    let cap = powered_world.found_city_for(0, pos, None);
    crate::game::install_test_district(&mut powered_world, cap, "industrial_zone");
    powered_world
        .cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let live_sci = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        !live_sci.military_strategic_deal_allowed(
            &powered_world,
            0,
            &make_deal(2, "strategic", "coal", "sell")
        ),
        "planning seat does not sell Coal while holding a Factory"
    );
    powered_world.players[0]
        .techs
        .insert(crate::name!("rocketry"));
    assert!(
        !live_sci.military_strategic_deal_allowed(
            &powered_world,
            0,
            &make_deal(2, "strategic", "aluminum", "sell")
        ),
        "planning seat does not sell Aluminum after Rocketry"
    );
    let mut frozen_sci = live_sci;
    frozen_sci.set_rival_rules_frozen();
    assert!(
        frozen_sci.military_strategic_deal_allowed(
            &powered_world,
            0,
            &make_deal(2, "strategic", "coal", "sell")
        ),
        "frozen rival chair preserves legacy Coal sales"
    );
    assert!(
        frozen_sci.military_strategic_deal_allowed(
            &powered_world,
            0,
            &make_deal(2, "strategic", "aluminum", "sell")
        ),
        "frozen rival chair preserves legacy Aluminum sales"
    );
}

/// Conscription is worth what the host would take off each unit's own bill,
/// and nothing for a unit that costs nothing or a levy.
#[test]
fn an_upkeep_card_is_priced_unit_by_unit() {
    let (mut g, _, units) = fixture();
    let saving = |g: &Game| AdvancedAi::upkeep_card_saving(g, 0, "conscription");
    assert_eq!(
        g.modeled_unit_maintenance(0),
        2.0,
        "two Archers at one each"
    );
    assert_eq!(saving(&g), 2.0);
    g.spawn_test_unit("warrior", 0, (6, 6));
    assert_eq!(saving(&g), 2.0, "a free Warrior saves nothing");
    let knight = g.spawn_test_unit("knight", 0, (6, 7));
    assert_eq!(saving(&g), 3.0);
    assert_eq!(AdvancedAi::upkeep_card_saving(&g, 0, "levee_en_masse"), 4.0);
    std::sync::Arc::make_mut(&mut g.host_unit_facts)
        .entry(units[0])
        .or_default()
        .maintenance = Some(0.0);
    assert_eq!(saving(&g), 2.0, "the host's own bill rules");
    g.units.get_mut(&knight).unwrap().levied_from = Some(1);
    assert_eq!(saving(&g), 1.0);
    assert_eq!(AdvancedAi::upkeep_card_saving(&g, 0, "caravansaries"), 0.0);

    let before = g.modeled_unit_maintenance(0);
    let priced = saving(&g);
    g.players[0].policies.insert(crate::name!("conscription"));
    assert_eq!(before - g.modeled_unit_maintenance(0), priced);
    assert_eq!(saving(&g), priced, "slotted, what giving it up would cost");
}

/// Live Immortal `civvis-t12-20261222T173518Z` t77: a Classical Republic with
/// Urban Planning in its wildcard seat, 11 Gold at -3.4 a turn and a dozen
/// units. Conscription covers the deficit alone and takes the seat.
#[test]
fn a_drained_seat_slots_conscription_over_urban_planning() {
    let (mut g, _, _) = fixture();
    for pos in [(6, 6), (6, 7), (7, 6), (7, 7)] {
        g.spawn_test_unit("archer", 0, pos);
    }
    for civic in ["foreign_trade", "state_workforce", "political_philosophy"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    g.players[0].government = Some("classical_republic".to_string());
    for card in [
        "caravansaries",
        "god_king",
        "urban_planning",
        "charismatic_leader",
    ] {
        g.players[0].policies.insert(Name::new(card));
    }
    g.players[0].gold = 11.0;
    g.players[0].gold_per_turn = -3.4;
    // At peace and at war alike: the wartime maintenance emergency on its own
    // gives the card a military seat only, and this government has none.
    for (war, hysteresis) in [(false, false), (true, false), (true, true)] {
        let mut g = g.clone();
        if war {
            g.at_war.insert((0, 1));
        }
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_bankruptcy_exits_the_drain_2();
        ai.policy_deck_hysteresis_2 = hysteresis;
        let cards = ai.drain_gold_cards(&g, 0);
        assert_eq!(cards.first(), Some(&("conscription", 6.0)), "{cards:?}");
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        let deck = &g.players[0].policies;
        assert!(
            deck.contains(&crate::name!("conscription")),
            "war {war}, hysteresis {hysteresis}: {deck:?}"
        );
        assert_eq!(
            ai.drain_card_turn.get(),
            Some(g.turn),
            "nothing is disbanded"
        );
    }
}

#[test]
fn a_new_native_board_cannot_spend_the_same_disband_allowance_twice() {
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain_2();
    for (prior, expected) in [(0, 3), (1, 2), (2, 1), (3, 0), (9, 0)] {
        let (mut g, _, units) = fixture();
        g.players[0].gold = 39.0;
        g.players[0].gold_per_turn = -20.0;
        for pos in [(5, 6), (6, 7), (7, 8), (8, 9)] {
            g.spawn_test_unit("crossbowman", 0, pos);
        }
        g.players[0]
            .counters
            .insert("host_military_disband_turn".into(), i64::from(g.turn));
        g.players[0]
            .counters
            .insert("host_military_disbands".into(), prior);
        let before = g.units.len();
        ai.exit_the_drain(&mut g, 0);
        assert_eq!(before - g.units.len(), expected);
        assert!(g.units.contains_key(&units[0]), "the garrison stays");
        if prior == 3 {
            g.turn += 1;
            ai.exit_the_drain(&mut g, 0);
            assert_eq!(before - g.units.len(), 3, "a new turn has a new allowance");
        }
    }
}

#[test]
fn version_two_stops_as_soon_as_the_projected_bill_fits_five_turns() {
    let mut ai = AdvancedAi::new();
    ai.enable_bankruptcy_exits_the_drain_2();
    for (cash, income, expected) in [
        (12.0, -4.0, 2),
        (15.0, -4.0, 1),
        (14.0, -4.0, 2),
        (0.0, -4.0, 3),
        (0.0, -0.1, 1),
    ] {
        let (mut g, _, units) = fixture();
        g.players[0].gold = cash;
        g.players[0].gold_per_turn = income;
        for pos in [(5, 6), (6, 7), (7, 8)] {
            g.spawn_test_unit("archer", 0, pos);
        }
        let before = g.units.len();
        ai.exit_the_drain(&mut g, 0);
        assert_eq!(before - g.units.len(), expected, "{cash} at {income}/turn");
        assert!(g.units.contains_key(&units[0]));
    }
}
