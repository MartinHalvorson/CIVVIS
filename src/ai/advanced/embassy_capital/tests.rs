use super::*;
use crate::game::{DiplomaticMission, Game};
use crate::{name, Pos};

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Three empires on a flat board, met and at peace, at turn 120. We know
/// Diplomatic Service and hold 300 Gold. Each rival's original capital is
/// taken off the board — what the live mirror shows of a capital the seat
/// has never seen — leaving one known city of each, and both rivals read
/// Neutral toward us.
fn board() -> Game {
    let mut g = Game::new_full(3, 48, 24, 7_204_119, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, at(6, 11), None);
    for (rival, capital_col, other_col) in [(1, 28, 24), (2, 42, 38)] {
        let capital = g.found_city_for(rival, at(capital_col, 11), None);
        assert!(
            g.cities[&capital].is_capital,
            "fixture: the rival's first city is its capital"
        );
        g.found_city_for(rival, at(other_col, 11), None);
        g.record_contact(0, rival);
        g.cities.remove(&capital);
        for tile in g.map.tiles.values_mut() {
            if tile.owner_city == Some(capital) {
                tile.owner_city = None;
            }
        }
        attitude(&mut g, rival, "NEUTRAL");
    }
    g.at_war.clear();
    g.players[0].civics.insert(name!("diplomatic_service"));
    g.players[0].gold = 300.0;
    g.turn = 120;
    g.current = 0;
    g
}

fn attitude(g: &mut Game, rival: usize, state: &str) {
    g.players[rival]
        .observed_diplomatic_state
        .insert(0, state.to_string());
}

fn embassy(g: &Game, rival: usize) -> bool {
    g.diplomatic_mission_to(0, rival)
        .is_some_and(|mission| mission.kind == "embassy")
}

fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_embassy_finds_the_capital();
    ai
}

fn religion_founder() -> Game {
    let mut g = board();
    g.players[0].religion = Some("Buddhism".to_string());
    g.players[0].explored.clear();
    g
}

fn religion_on() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_reveals_the_capitals();
    ai
}

fn knows_rival(g: &mut Game, rival: usize) {
    let city = g
        .cities
        .values()
        .find(|city| city.owner == rival)
        .unwrap()
        .pos;
    g.players[0].explored.insert(city);
}

#[cfg(any())]
fn religion_embassy_is_opt_in_and_registered() {
    assert!(!AdvancedAi::new().religion_seat_reveals_the_capitals);
    let gene = super::super::genes::GENES
        .iter()
        .find(|gene| gene.tag == "religion-seat-reveals-the-capitals")
        .unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    (gene.enable)(&mut ai);
    assert!(ai.religion_seat_reveals_the_capitals);
    (gene.disable)(&mut ai);
    assert!(!ai.religion_seat_reveals_the_capitals);
}

#[cfg(any())]
fn religion_embassy_locates_the_native_shaped_missing_partner() {
    let mut g = religion_founder();
    knows_rival(&mut g, 1);
    attitude(&mut g, 2, "DECLARED_FRIEND");
    g.players[0].gold = 179.0;
    let mut off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!off.embassy_finds_the_capital_step(&mut g, 0, Some(1)));
    let mut ai = religion_on();
    assert_eq!(ai.embassy_capital_candidates(&g, 0, Some(1)), vec![2]);
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, Some(1)));
    assert!(embassy(&g, 2) && !embassy(&g, 1));
    assert_eq!(g.players[0].gold, 154.0);
}

#[cfg(any())]
fn religion_embassy_waits_for_founding_and_diplomatic_service() {
    for missing_founder in [true, false] {
        let mut g = religion_founder();
        if missing_founder {
            g.players[0].religion = None;
        } else {
            g.players[0].civics.remove(&name!("diplomatic_service"));
        }
        assert!(religion_on()
            .embassy_capital_candidates(&g, 0, None)
            .is_empty());
    }
}

#[cfg(any())]
fn religion_embassy_leaves_already_located_rivals_to_the_cadence() {
    let mut g = religion_founder();
    knows_rival(&mut g, 1);
    knows_rival(&mut g, 2);
    let mut ai = religion_on();
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert_eq!(g.players[0].gold, 300.0);
}

#[cfg(any())]
fn religion_embassy_keeps_the_standing_and_peace_guards() {
    for state in ["UNFRIENDLY", "DENOUNCED", "FRIENDLY"] {
        let mut g = religion_founder();
        knows_rival(&mut g, 1);
        attitude(&mut g, 2, state);
        if state == "FRIENDLY" {
            g.at_war.insert((0, 2));
        }
        assert!(religion_on()
            .embassy_capital_candidates(&g, 0, None)
            .is_empty());
    }
}

#[cfg(any())]
fn religion_embassy_keeps_the_treasury_and_retry_guards() {
    let mut g = religion_founder();
    knows_rival(&mut g, 1);
    let mut ai = religion_on();
    g.players[0].gold = 0.0;
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(!embassy(&g, 2));
    g.players[0].gold = 300.0;
    ai.embassy_capital_asks.insert(2, g.turn);
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
    g.turn += EMBASSY_CAPITAL_ASK_TURNS;
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
}

#[cfg(any())]
fn religion_embassy_preserves_other_victory_targets() {
    for target in [
        VictoryTarget::Domination,
        VictoryTarget::Science,
        VictoryTarget::Culture,
    ] {
        let g = religion_founder();
        let mut ai = AdvancedAi::targeting(target);
        ai.disable_embassy_finds_the_capital();
        ai.disable_embassy_finds_the_capital_2();
        ai.enable_religion_seat_reveals_the_capitals();
        assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
    }
    for target in [VictoryTarget::Domination, VictoryTarget::Science] {
        let g = religion_founder();
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_embassy_finds_the_capital();
        ai.enable_embassy_finds_the_capital_2();
        let before = ai.embassy_capital_candidates(&g, 0, None);
        assert!(!before.is_empty());
        ai.enable_religion_seat_reveals_the_capitals();
        assert_eq!(ai.embassy_capital_candidates(&g, 0, None), before);
    }
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    assert!(!AdvancedAi::new().embassy_finds_the_capital);
    let gene = super::super::genes::GENES
        .iter()
        .find(|gene| gene.tag == "embassy-finds-the-capital")
        .expect("registered");
    let mut ai = AdvancedAi::new();
    (gene.enable)(&mut ai);
    assert!(ai.embassy_finds_the_capital);
    (gene.disable)(&mut ai);
    assert!(!ai.embassy_finds_the_capital);
}

#[cfg(any())]
fn off_nothing_is_sent() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let gold = g.players[0].gold;
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(!embassy(&g, 1) && !embassy(&g, 2));
    assert_eq!(g.players[0].gold, gold);
}

#[cfg(any())]
fn a_neutral_rival_whose_capital_is_unseen_is_sent_an_embassy() {
    let mut g = board();
    let mut ai = on();
    assert_eq!(ai.embassy_capital_candidates(&g, 0, None), vec![1, 2]);
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(embassy(&g, 1), "the first unseen capital's owner is asked");
    assert!(!embassy(&g, 2), "one Embassy a turn");
    assert_eq!(ai.embassy_capital_asks.get(&1), Some(&120));
}

#[cfg(any())]
fn an_unfriendly_or_denouncing_rival_is_not_asked() {
    let mut g = board();
    let mut ai = on();
    attitude(&mut g, 1, "UNFRIENDLY");
    attitude(&mut g, 2, "DENOUNCED");
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));

    attitude(&mut g, 2, "FRIENDLY");
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(embassy(&g, 2) && !embassy(&g, 1));
}

#[cfg(any())]
fn the_plans_target_is_asked_first() {
    let mut g = board();
    let mut ai = on();
    assert_eq!(ai.embassy_capital_candidates(&g, 0, Some(2)), vec![2, 1]);
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, Some(2)));
    assert!(
        embassy(&g, 2),
        "the stock cadence's denied partner is asked here"
    );
}

#[cfg(any())]
fn a_favourite_holding_an_embassy_does_not_hold_back_the_next_rival() {
    let mut g = board();
    let mut ai = on();
    g.players[0].diplomatic_missions.insert(
        1,
        DiplomaticMission {
            kind: "embassy".to_string(),
            sent: 104,
        },
    );
    assert_eq!(ai.embassy_capital_candidates(&g, 0, None), vec![2]);
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(embassy(&g, 2));
}

#[cfg(any())]
fn a_refused_ask_waits_out_the_bridge_retry_and_the_next_rival_goes_first() {
    let mut g = board();
    let mut ai = on();
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(embassy(&g, 1));
    // The host refused it: the next export carries no Embassy.
    g.players[0].diplomatic_missions.remove(&1);
    g.turn = 121;
    assert_eq!(
        ai.embassy_capital_candidates(&g, 0, None),
        vec![2],
        "rival 1 waits out the retry window"
    );
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(embassy(&g, 2));
    g.players[0].diplomatic_missions.remove(&2);
    for turn in 122..120 + EMBASSY_CAPITAL_ASK_TURNS {
        g.turn = turn;
        assert!(
            ai.embassy_capital_candidates(&g, 0, None).is_empty(),
            "turn {turn}: both rivals are inside the retry window"
        );
    }
    g.turn = 120 + EMBASSY_CAPITAL_ASK_TURNS;
    assert_eq!(ai.embassy_capital_candidates(&g, 0, None), vec![1]);
}

#[cfg(any())]
fn a_known_capital_asks_for_nothing() {
    let mut g = board();
    let mut ai = on();
    for (rival, col) in [(1, 26), (2, 40)] {
        let id = g.found_city_for(rival, at(col, 16), None);
        let city = g.cities.get_mut(&id).unwrap();
        city.is_capital = true;
        city.original_owner = rival;
    }
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
}

#[cfg(any())]
fn war_no_diplomatic_service_or_another_lane_asks_for_nothing() {
    let mut g = board();
    let ai = on();
    g.at_war.insert((0, 1));
    assert_eq!(ai.embassy_capital_candidates(&g, 0, None), vec![2]);
    g.at_war.insert((0, 2));
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());

    let g = board();
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_embassy_finds_the_capital();
    assert!(science.embassy_capital_candidates(&g, 0, None).is_empty());

    let mut g = board();
    g.players[0].civics.remove(&name!("diplomatic_service"));
    assert!(ai.embassy_capital_candidates(&g, 0, None).is_empty());
}

#[cfg(any())]
fn the_treasury_floor_holds_the_ask() {
    let mut g = board();
    let mut ai = on();
    g.players[0].gold = 20.0;
    assert!(!ai.embassy_finds_the_capital_step(&mut g, 0, None));
    assert!(!embassy(&g, 1));
    assert!(
        ai.embassy_capital_asks.is_empty(),
        "an unsent ask starts no retry window"
    );
}

#[cfg(any())]
fn a_board_without_the_hosts_reading_asks_any_rival_not_denouncing() {
    let mut g = board();
    let ai = on();
    for rival in [1, 2] {
        g.players[rival].observed_diplomatic_state.clear();
    }
    g.players[2].denounced_until.insert(0, g.turn + 10);
    assert_eq!(ai.embassy_capital_candidates(&g, 0, None), vec![1]);
}

/// `embassy-finds-the-capital-2`: a Science aim sends the Embassy too, the
/// rival knowing the most technologies first; version one alone does not.
#[cfg(any())]
fn a_science_aim_sends_the_embassy_to_the_leading_researcher_first() {
    let mut g = board();
    for tech in ["pottery", "mining", "writing"] {
        g.players[2].techs.insert(crate::name::Name::new(tech));
    }
    assert!(g.players[2].techs.len() > g.players[1].techs.len());

    let mut v1 = AdvancedAi::targeting(VictoryTarget::Science);
    v1.enable_embassy_finds_the_capital();
    assert!(
        v1.embassy_capital_candidates(&g, 0, None).is_empty(),
        "version one is Domination-only"
    );

    let mut v2 = AdvancedAi::targeting(VictoryTarget::Science);
    v2.enable_embassy_finds_the_capital_2();
    assert_eq!(v2.embassy_capital_candidates(&g, 0, None), vec![2, 1]);
    let mut sent = g.clone();
    assert!(v2.embassy_finds_the_capital_step(&mut sent, 0, None));
    assert!(embassy(&sent, 2));
    assert!(!embassy(&sent, 1));

    // Version two keeps version one's Domination path.
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_embassy_finds_the_capital_2();
    assert_eq!(
        domination.embassy_capital_candidates(&g, 0, Some(1)),
        vec![1, 2]
    );
}

/// Under the Science aim the bridge's rule still holds: a denouncing rival is
/// not asked.
#[cfg(any())]
fn a_science_aim_still_skips_a_denouncing_rival() {
    let mut g = board();
    attitude(&mut g, 1, "DENOUNCED");
    let mut v2 = AdvancedAi::targeting(VictoryTarget::Science);
    v2.enable_embassy_finds_the_capital_2();
    assert_eq!(v2.embassy_capital_candidates(&g, 0, None), vec![2]);
}

fn uncharted_racer_with_spy() -> Game {
    let mut g = board();
    g.turn = 116;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.players[0].explored.clear();
    knows_rival(&mut g, 1);
    g.spies.insert(
        317,
        crate::game::Spy {
            id: 317,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: None,
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(1).or_default().techs = Some(49);
    stats.entry(2).or_default().techs = Some(48);
    g
}

fn science_v1_with_charting(charting: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_embassy_finds_the_capital();
    if charting {
        ai.enable_denial_charts_the_racer();
    }
    ai
}

#[cfg(any())]
fn a_neutral_unlocated_science_threat_gets_the_first_spy_destination() {
    let mut g = uncharted_racer_with_spy();
    let mut ai = science_v1_with_charting(true);
    assert_eq!(ai.embassy_capital_candidates(&g, 0, Some(1)), vec![2]);
    assert!(science_v1_with_charting(false)
        .embassy_capital_candidates(&g, 0, Some(1))
        .is_empty());
    assert!(ai.embassy_finds_the_capital_step(&mut g, 0, Some(1)));
    assert!(embassy(&g, 2));
    assert!(!embassy(&g, 1));
}

#[cfg(any())]
fn the_science_early_embassy_needs_an_agent_pace_and_permission() {
    let g = uncharted_racer_with_spy();
    let ai = science_v1_with_charting(true);
    let mut seen = g.clone();
    knows_rival(&mut seen, 2);
    let mut denounced = g.clone();
    attitude(&mut denounced, 2, "DENOUNCED");
    let mut without_spy = g.clone();
    without_spy.spies.clear();
    let mut low_pace = g.clone();
    std::sync::Arc::make_mut(&mut low_pace.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .techs = Some(EARLY_SPY_EMBASSY_LEAD - 1);
    let mut off_the_pace = g.clone();
    std::sync::Arc::make_mut(&mut off_the_pace.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .techs = Some(48 + EARLY_SPY_EMBASSY_CHASE_GAP + 1);
    let mut at_war_elsewhere = g.clone();
    at_war_elsewhere.at_war.insert((0, 1));
    let mut disabled = g;
    disabled.victory_conditions.science = false;
    for control in [
        seen,
        denounced,
        without_spy,
        low_pace,
        off_the_pace,
        at_war_elsewhere,
        disabled,
    ] {
        assert!(ai.embassy_capital_candidates(&control, 0, None).is_empty());
    }
}
