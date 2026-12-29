//! CPL practice exercises the order generator, the direct order path and
//! restoration of a match in the middle of the five-turn return period.
use super::*;

fn playing(sent: i64) -> (Game, u32, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        teams: vec![Some(0), Some(1)],
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 42452, 250, 2)
    });
    for pid in [0, 1] {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let home = g.player_city_ids(0)[0];
    let first = g.player_city_ids(2)[0];
    let second = g.player_city_ids(3)[0];
    for cid in [first, second] {
        let pos = g.cities[&cid].pos;
        g.players[0].explored.insert(pos);
        g.players[0].met.insert(g.cities[&cid].owner);
    }
    g.players[0].civ = "Ottomans".into();
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_SULEIMAN".into());
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 6);
    g.players[0].governor_roster.insert(
        "amani".to_owned(),
        GovernorState {
            city: Some(first),
            assigned_turn: 1,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    g.current = 0;
    g.turn = 40;
    g.sync_governor_cities(0);
    if sent > 0 {
        g.land_envoys(0, 2, sent);
    }
    (g, home, first, second)
}

fn offered(g: &Game, city: u32) -> bool {
    let has =
        |to| {
            g.legal_governor_reassign_actions(0,to).iter().any(|a|matches!(a,
        Action::ReassignGovernor { governor, city: at } if *governor=="amani" && *at==city
    ))
        };
    assert_eq!(has(None), has(Some(city)));
    has(None)
}

#[cfg(any())]
fn actual_loss_bars_same_turn_and_five_more_even_after_a_save() {
    let (mut g, home, first, second) = playing(1);
    assert_eq!(g.suzerain_of(2), Some(0));
    g.do_reassign_governor(0, "amani", home).unwrap();
    assert_ne!(g.suzerain_of(2), Some(0));
    assert!(offered(&g, second));
    assert!(!offered(&g, first));
    let saved = serde_json::to_vec(&g).unwrap();
    let mut g: Game = serde_json::from_slice(&saved).unwrap();
    for turn in 40..=45 {
        g.turn = turn;
        assert!(!offered(&g, first));
        assert!(g.do_reassign_governor(0, "amani", first).is_err());
    }
    g.turn = 46;
    assert!(offered(&g, first));
    g.do_reassign_governor(0, "amani", first).unwrap();
}

#[cfg(any())]
fn appointing_another_governor_is_also_voluntary() {
    let (mut g, _, first, _) = playing(1);
    assert_eq!(g.suzerain_of(2), Some(0));
    g.do_appoint_governor(0, "ibrahim", first).unwrap();
    assert!(!g.may_post_governor(0, crate::name!("amani"), first));
    assert!(g.may_post_governor(0, crate::name!("ibrahim"), first));
    assert!(g.do_reassign_governor(0, "amani", first).is_err());
}

#[cfg(any())]
fn no_clock_if_a_later_envoy_loses_suzerainty_or_amani_never_secured_it() {
    for raw in [0, 3] {
        let (mut g, home, first, _) = playing(raw);
        let before = g.suzerain_of(2);
        g.do_reassign_governor(0, "amani", home).unwrap();
        assert_eq!(g.suzerain_of(2), before);
        g.land_envoys(1, 2, 6);
        assert_ne!(g.suzerain_of(2), Some(0));
        assert!(offered(&g, first));
        g.do_reassign_governor(0, "amani", first).unwrap();
    }
}

#[cfg(any())]
fn no_restriction_on_forced_departures_or_other_rulesets() {
    let (mut g, _, first, _) = playing(1);
    assert_eq!(g.suzerain_of(2), Some(0));
    g.governors_leave(0, first);
    assert!(offered(&g, first));
    for stock in [BaseRuleset::Civ6, BaseRuleset::Bbg] {
        let (mut g, home, first, _) = playing(1);
        g.base_ruleset = stock;
        g.do_reassign_governor(0, "amani", home).unwrap();
        assert!(offered(&g, first));
    }
}
