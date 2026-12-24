use super::*;
use crate::game::{HostMenuEntry, HostPolicyWindow};

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

fn board(card: &str, turns: Option<f64>) -> (Game, u32, AdvancedAi) {
    let mut g = Game::new_full(2, 24, 16, 132_009, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].government = Some("chiefdom".into());
    g.players[0]
        .civics
        .extend(["code_of_laws", "craftsmanship", "early_empire"].map(Name::new));
    if matches!(card, "serfdom" | "public_works") {
        g.players[0].civics.insert(crate::name!("feudalism"));
    }
    if card == "public_works" {
        g.players[0]
            .civics
            .insert(crate::name!("civil_engineering"));
    }
    g.players[0].policies = ["discipline", "colonization"].map(Name::new).into();
    Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, [Name::new(card)].into());
    let turn = g.turn;
    g.host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    let builder = unit("builder");
    let key = Game::production_block_key(&builder);
    g.cities.get_mut(&cid).unwrap().queue = vec![builder];
    Arc::make_mut(&mut g.host_buildable).insert(
        cid,
        [(
            key,
            HostMenuEntry {
                cost: Some(32.0),
                turns,
            },
        )]
        .into(),
    );
    g.board_written();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.colonization_earns_its_slot_2 = true;
    (g, cid, ai)
}

fn review(g: &mut Game, ai: &AdvancedAi) {
    let review = ai.host_builder_review(g, 0, 0).unwrap();
    ai.finish_host_builder_review(g, 0, review);
}

#[cfg(any())]
fn a_new_builder_uses_the_idle_slot_and_leaves_the_other_cards_alone() {
    let (mut g, cid, ai) = board("ilkum", Some(4.0));
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let review = ai.host_builder_review(&g, 0, 0).unwrap();
    let builder = unit("builder");
    g.cities.get_mut(&cid).unwrap().queue.push(builder.clone());
    g.board_written();
    let before = g.item_prod_mult(0, cid, Some(&builder));
    ai.finish_host_builder_review(&mut g, 0, review);
    assert_eq!(
        g.players[0].policies,
        ["discipline", "ilkum"].map(Name::new).into()
    );
    assert_eq!(g.cities[&cid].queue, [builder.clone()]);
    assert!((g.item_prod_mult(0, cid, Some(&builder)) - before - 0.30).abs() < 1e-9);
}

#[cfg(any())]
fn charge_cards_help_on_the_last_turn_while_ilkum_is_too_late() {
    for (card, turns, want) in [
        ("ilkum", 1.0, false),
        ("serfdom", 1.0, true),
        ("serfdom", 2.0, true),
        ("serfdom", 3.0, false),
        ("public_works", 1.0, true),
        ("public_works", 4.0, true),
    ] {
        let (mut g, _, ai) = board(card, Some(turns));
        let charges = g.builder_charges(0);
        review(&mut g, &ai);
        assert_eq!(g.has_policy(0, card), want, "{card} at {turns}");
        assert_eq!(g.builder_charges(0) - charges, if want { 2 } else { 0 });
    }
}

#[cfg(any())]
fn either_queue_can_keep_colonization_even_for_a_later_settler() {
    let (mut g, cid, ai) = board("serfdom", Some(1.0));
    let start = ai.host_builder_review(&g, 0, 0).unwrap();
    g.cities.get_mut(&cid).unwrap().queue.push(unit("settler"));
    g.board_written();
    assert!(ai.host_builder_review(&g, 0, 0).is_none());
    ai.finish_host_builder_review(&mut g, 0, start);
    assert!(g.has_policy(0, "colonization"));
}

#[cfg(any())]
fn pausing_a_host_settler_cannot_free_the_slot_on_the_clone() {
    let (mut g, cid, mut ai) = board("serfdom", Some(1.0));
    ai.observe_native_builder_queue(&g, 0, 0);
    assert!(ai.native_builder_review.is_some());
    g.cities.get_mut(&cid).unwrap().queue = vec![unit("settler")];
    g.board_written();
    ai.observe_native_builder_queue(&g, 0, 1);
    assert!(g.pause_city_production(cid));
    g.cities.get_mut(&cid).unwrap().queue.push(unit("builder"));
    g.board_written();
    assert!(ai.native_builder_review.is_none());
}

#[cfg(any())]
fn repeated_plans_need_a_confirmed_builder_in_that_city() {
    let (g, cid, mut ai) = board("serfdom", Some(1.0));
    for (frame, confirmed, want) in [(0, false, true), (1, false, false), (1, true, true)] {
        let mut g = g.clone();
        if !confirmed {
            g.cities.get_mut(&cid).unwrap().queue.clear();
            g.board_written();
        }
        ai.observe_native_builder_queue(&g, 0, frame);
        let review = ai.native_builder_review.take().unwrap();
        g.cities.get_mut(&cid).unwrap().queue = vec![unit("builder")];
        g.board_written();
        ai.finish_host_builder_review(&mut g, 0, review);
        assert_eq!(g.has_policy(0, "serfdom"), want);
    }
}

#[cfg(any())]
fn an_unconfirmed_or_cancelled_build_does_not_displace_a_card() {
    for turns in [
        None,
        Some(0.0),
        Some(-1.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        let (mut g, _, ai) = board("ilkum", turns);
        review(&mut g, &ai);
        assert!(g.has_policy(0, "colonization"));
    }
    let (mut g, cid, ai) = board("ilkum", Some(3.0));
    let start = ai.host_builder_review(&g, 0, 0).unwrap();
    g.cities.get_mut(&cid).unwrap().queue = vec![unit("warrior"), unit("builder")];
    g.board_written();
    ai.finish_host_builder_review(&mut g, 0, start);
    assert!(g.has_policy(0, "colonization"));
}

#[cfg(any())]
fn the_free_window_and_government_must_still_match() {
    let (g, _, mut ai) = board("ilkum", Some(4.0));
    for kind in 0..7 {
        let mut g = g.clone();
        let start = ai.host_builder_review(&g, 0, 0).unwrap();
        match kind {
            0 => g.host_policy_windows.get_mut(&0).unwrap().open = false,
            1 => g.host_policy_windows.get_mut(&0).unwrap().turn += 1,
            2 => g.players[0].government = Some("autocracy".to_owned()),
            3 => g.players[0].pending_government = Some("autocracy".to_owned()),
            4 => Arc::make_mut(&mut g.host).host_policy_choices.clear(),
            5 => {
                g.players[0].civics.remove(&crate::name!("craftsmanship"));
            }
            _ => {
                g.players[0].policies.remove(&crate::name!("discipline"));
            }
        }
        g.board_written();
        let before = g.players[0].policies.clone();
        ai.finish_host_builder_review(&mut g, 0, start);
        assert_eq!(g.players[0].policies, before);
    }
    ai.colonization_earns_its_slot_2 = false;
    assert!(ai.host_builder_review(&g, 0, 0).is_none());
}

#[cfg(any())]
fn expropriation_and_productive_economic_slots_are_untouched() {
    for card in ["expropriation", "natural_philosophy", "urban_planning"] {
        let (mut g, _, ai) = board("serfdom", Some(1.0));
        g.players[0].policies = ["discipline", card].map(Name::new).into();
        let before = g.players[0].policies.clone();
        review(&mut g, &ai);
        assert_eq!(g.players[0].policies, before);
    }
}

fn science_window(production: f64) -> (Game, u32, AdvancedAi) {
    let (mut g, cid, ai) = board("serfdom", Some(2.0));
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,domination,score").unwrap();
    g.players[0].policies = ["discipline", "urban_planning"].map(Name::new).into();
    g.board_written();
    let initial = g.city_yields(cid).production;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: production - initial,
            ..Default::default()
        },
    );
    g.board_written();
    (g, cid, ai)
}

#[cfg(any())]
fn a_new_two_turn_builder_keeps_its_finish_without_urban_planning() {
    let (mut g, cid, ai) = science_window(17.0);
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let start = ai.host_builder_review(&g, 0, 0).unwrap();
    g.cities.get_mut(&cid).unwrap().queue.push(unit("builder"));
    g.board_written();
    let before = g.builder_charges(0);
    ai.finish_host_builder_review(&mut g, 0, start);
    assert!(g.has_policy(0, "serfdom"));
    assert_eq!(g.builder_charges(0), before + 2);
    assert!(g.has_policy(0, "discipline"));
}

#[cfg(any())]
fn keep_urban_planning_if_the_builder_slips_the_war_starts_or_the_quote_fails() {
    for which in 0..7 {
        let (mut g, cid, ai) = science_window(if which == 0 { 16.0 } else { 28.0 });
        let key = Game::production_block_key(&unit("builder"));
        let quote = Arc::make_mut(&mut g.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .get_mut(&key)
            .unwrap();
        match which {
            0 => (),
            1 => quote.cost = None,
            2 => quote.cost = Some(6.0),
            3 => quote.turns = Some(3.0),
            4 => g.victory_conditions.diplomatic = true,
            5 => g.victory_conditions.religious = true,
            _ => {
                g.at_war.insert((0, 1));
            }
        }
        g.board_written();
        review(&mut g, &ai);
        assert!(g.has_policy(0, "urban_planning"), "case {which}");
    }
}
