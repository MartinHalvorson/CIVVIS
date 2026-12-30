//! `praetorium-holds-until-loyal`: a held Praetorium keeps its seat while a
//! governed city is short of Loyal.

use super::praetorium_holds_until_loyal::PRAETORIUM_HOLD_LOYALTY;
use super::*;
use crate::game::GovernorState;

/// A Monarchy deck with every slot full, Magnus established in our one city,
/// a policy window open, and the city bleeding nine Loyalty a turn from 80:
/// the shape in which the rate alarm slots Praetorium over Merchant
/// Confederation (`loyalty_policy_tests::emergency`).
fn bleeding() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new(2, 24, 16, 132_009, 200, 0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.turn = 132;
    g.players[0].government = Some("monarchy".into());
    g.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("early_empire"),
        crate::name!("political_philosophy"),
        crate::name!("recorded_history"),
        crate::name!("theology"),
        crate::name!("feudalism"),
        crate::name!("divine_right"),
        crate::name!("medieval_faires"),
    ]);
    g.players[0].policies.extend([
        crate::name!("discipline"),
        crate::name!("feudal_contract"),
        crate::name!("scripture"),
        crate::name!("natural_philosophy"),
        crate::name!("urban_planning"),
        crate::name!("merchant_confederation"),
    ]);
    g.players[0].envoys = vec![(5, 15)];
    g.players[0].gold = 155.0;
    g.players[0].gold_per_turn = 18.0;
    g.players[0].governors = vec![cid];
    g.players[0].governor_roster.insert(
        "magnus".into(),
        GovernorState {
            city: Some(cid),
            assigned_turn: 100,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    let city = g.cities.get_mut(&cid).unwrap();
    city.loyalty = 80.1875;
    city.districts.insert(crate::name!("campus"), city.pos);
    set_rate(&mut g, cid, -9.125);
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_windows
        .insert(
            0,
            crate::game::HostPolicyWindow {
                turn: g.turn,
                open: true,
            },
        );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.research_economy = true;
    ai.merchant_confederation_earns_its_slot_2 = true;
    ai.urban_planning_fills_the_slot = true;
    (g, ai, cid)
}

fn set_rate(g: &mut Game, cid: u32, rate: f64) {
    std::sync::Arc::make_mut(
        &mut std::sync::Arc::make_mut(&mut g.host).observed_city_loyalty_per_turn,
    )
    .insert(cid, rate);
}

fn has(g: &Game, card: &str) -> bool {
    g.players[0].policies.contains(&Name::new(card))
}

/// The bleeding board once Praetorium has taken Merchant Confederation's
/// seat, and the city now reads `loyalty` at `rate` a turn with the card.
fn held_at(loyalty: f64, rate: f64) -> (Game, AdvancedAi, u32) {
    let (mut g, ai, cid) = bleeding();
    let policies = &mut g.players[0].policies;
    policies.remove(&crate::name!("merchant_confederation"));
    policies.insert(crate::name!("praetorium"));
    g.cities.get_mut(&cid).unwrap().loyalty = loyalty;
    set_rate(&mut g, cid, rate);
    (g, ai, cid)
}

fn hold_lines(journal: &crate::reasoning::Journal) -> Vec<String> {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.detail.starts_with("praetorium-holds-until-loyal:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// Live Antioch t113: 41.6 Loyalty, +1.7 a turn with the card. Off, the
/// window reads no need and Merchant Confederation takes the seat back; on,
/// the card stays and the journal names the city.
#[test]
fn the_card_its_own_bonus_rescued_keeps_its_seat() {
    let (mut off, ai, _) = held_at(41.6, 1.7);
    assert!(
        !ai.loyalty_policy_needed(&off, 0),
        "the trigger reads no need"
    );
    ai.strategic_policies(&mut off, 0, GrandStrategy::Religion);
    assert!(!has(&off, "praetorium"), "off: the card leaves");
    assert!(has(&off, "merchant_confederation"));

    let (mut on, mut ai, cid) = held_at(41.6, 1.7);
    ai.praetorium_holds_until_loyal = true;
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    assert_eq!(ai.praetorium_hold_city(&on, 0), Some(cid));
    let before = on.players[0].policies.clone();
    ai.strategic_policies(&mut on, 0, GrandStrategy::Religion);
    assert_eq!(
        on.players[0].policies, before,
        "on: the deck keeps the card"
    );
    let lines = hold_lines(&journal);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("41.6 Loyalty"), "{lines:?}");
    assert!(lines[0].contains("+1.7 a turn"), "{lines:?}");
}

/// The turn's order: the base governor's deck pass runs first and unslots
/// Praetorium, which it does not price, before the advanced pass reads the
/// deck. The deck the turn began with still holds the card, so on, the
/// advanced pass puts it back; off, the slot goes to the portfolio.
#[test]
fn the_card_the_base_pass_unslotted_comes_back() {
    let unslotted = |gene: bool| {
        let (mut g, mut ai, _) = held_at(41.6, 1.7);
        ai.praetorium_holds_until_loyal = gene;
        ai.turn_start_policies = g.players[0].policies.clone();
        g.apply(
            0,
            &Action::UnslotPolicy {
                policy: crate::name!("praetorium"),
            },
        )
        .unwrap();
        assert!(!has(&g, "praetorium"), "fixture: the base pass took it out");
        let journal = crate::reasoning::Journal::recording();
        ai.attach_journal(journal.handle());
        ai.strategic_policies(&mut g, 0, GrandStrategy::Religion);
        (g, journal)
    };
    let (off, journal) = unslotted(false);
    assert!(
        !has(&off, "praetorium"),
        "off: the slot goes to the portfolio"
    );
    assert!(hold_lines(&journal).is_empty());
    let (on, journal) = unslotted(true);
    assert!(has(&on, "praetorium"), "on: the card comes back");
    assert!(!has(&on, "merchant_confederation"));
    assert!(!hold_lines(&journal).is_empty());
}

/// The hold ends at the Loyal band: at 75 the card stays, above it the
/// ordinary portfolio takes the seat back.
#[test]
fn a_loyal_city_releases_the_card() {
    let (mut wavering, mut ai, _) = held_at(PRAETORIUM_HOLD_LOYALTY, 3.0);
    ai.praetorium_holds_until_loyal = true;
    ai.strategic_policies(&mut wavering, 0, GrandStrategy::Religion);
    assert!(has(&wavering, "praetorium"), "at 75 the city still wavers");

    let (mut loyal, mut ai, _) = held_at(PRAETORIUM_HOLD_LOYALTY + 0.5, 3.0);
    ai.praetorium_holds_until_loyal = true;
    assert_eq!(ai.praetorium_hold_city(&loyal, 0), None);
    ai.strategic_policies(&mut loyal, 0, GrandStrategy::Religion);
    assert!(!has(&loyal, "praetorium"), "a Loyal city releases it");
    assert!(has(&loyal, "merchant_confederation"));
}

/// Only an established Governor's city holds the card: the card does nothing
/// for a city without one, and a Governor still on the road gives it nothing
/// to work with yet.
#[test]
fn only_an_established_governor_holds_it() {
    let (mut g, mut ai, cid) = held_at(41.6, 1.7);
    ai.praetorium_holds_until_loyal = true;
    g.players[0]
        .governor_roster
        .get_mut("magnus")
        .unwrap()
        .assigned_turn = g.turn - 1;
    assert_eq!(
        g.governor_effect(0, cid, "loyalty"),
        0.0,
        "fixture: not yet established"
    );
    assert_eq!(ai.praetorium_hold_city(&g, 0), None);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Religion);
    assert!(!has(&g, "praetorium"));
}

/// The gene keeps a held card; it never puts one in. With Merchant
/// Confederation in the seat and the city at 41.6 recovering, nothing
/// changes.
#[test]
fn the_hold_never_slots_the_card() {
    let (mut g, mut ai, cid) = bleeding();
    ai.praetorium_holds_until_loyal = true;
    g.cities.get_mut(&cid).unwrap().loyalty = 41.6;
    set_rate(&mut g, cid, 1.7);
    assert!(!ai.loyalty_policy_needed(&g, 0));
    assert_eq!(ai.praetorium_hold_city(&g, 0), None);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Religion);
    assert!(!has(&g, "praetorium"));
    assert!(has(&g, "merchant_confederation"));
}

#[test]
fn the_gene_is_an_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.praetorium_holds_until_loyal);
    assert!(!AdvancedAi::legacy().praetorium_holds_until_loyal);
    ai.enable_praetorium_holds_until_loyal();
    assert!(ai.praetorium_holds_until_loyal);
    ai.disable_praetorium_holds_until_loyal();
    assert!(!ai.praetorium_holds_until_loyal);
}

#[test]
fn large_nobarb_board_auto_arms_praetorium_holds_until_loyal() {
    let make_board = |barb: bool| {
        let mut g = Game::new_full(6, 74, 46, 515_120, 250, 0, barb);
        for pid in 0..6 {
            let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
            g.found_city_for(pid, pos, None);
        }
        g.turn = 80;
        let cid = g.player_city_ids(0)[0];
        g.players[0].governor_roster.insert(
            "magnus".to_string(),
            crate::game::GovernorState {
                city: Some(cid),
                promotions: Default::default(),
                assigned_turn: 40,
                disabled_until: 0,
            },
        );
        g.cities.get_mut(&cid).unwrap().loyalty = 50.0;
        g.players[0].policies.insert(crate::name!("praetorium"));
        (g, cid)
    };

    let ai = AdvancedAi::new();
    assert!(!ai.praetorium_holds_until_loyal);
    let (nobarb, cid) = make_board(false);
    assert_eq!(
        ai.praetorium_hold_city(&nobarb, 0),
        Some(cid),
        "large No-Barbarians planning board auto-arms praetorium-holds-until-loyal"
    );

    let (barb_g, _) = make_board(true);
    assert_eq!(
        ai.praetorium_hold_city(&barb_g, 0),
        None,
        "Barbarian board keeps praetorium-holds-until-loyal opt-in"
    );

    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.praetorium_hold_city(&nobarb, 0),
        None,
        "frozen rival keeps praetorium-holds-until-loyal opt-in"
    );
}
