use super::*;

/// Two capitals and a Research Alliance signed on turn 40.
fn allies(level: i32, points: f64) -> Game {
    let mut g = Game::new_full(2, 40, 26, 88_103, 300, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    g.turn = 40;
    let alliance = AllianceState {
        kind: "research".to_string(),
        points,
        level,
        ends: g.agreement_end(),
    };
    g.players[0].alliances.insert(1, alliance.clone());
    g.players[1].alliances.insert(0, alliance);
    g
}

fn give(g: &mut Game, pid: usize, techs: &[&str]) {
    for tech in techs {
        g.players[pid].techs.insert(Name::new(tech));
    }
}

#[cfg(any())]
fn the_order_names_every_technology_but_future_tech() {
    let g = allies(2, 80.0);
    let named: BTreeSet<Name> = SHARED_EUREKA_ORDER.iter().map(|t| Name::new(t)).collect();
    assert_eq!(named.len(), SHARED_EUREKA_ORDER.len());
    let all: BTreeSet<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.repeatable)
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(named, all);
}

#[cfg(any())]
fn a_shared_eureka_comes_on_the_alliances_last_turn() {
    let mut g = allies(2, 80.0);
    give(&mut g, 1, &["writing"]);
    let writing = crate::name!("writing");
    let span = g.standard_duration(30);
    let ends = g.players[0].alliances[&1].ends;
    assert_eq!(ends, 40 + span + 1);
    for age in 1..span {
        g.turn = 40 + age;
        g.process_diplomacy(0);
        assert!(!g.players[0].boosted_techs.contains(&writing), "{age}");
    }
    g.turn = 40 + span;
    assert!(g.alliance_partner(0, "research", 2).is_some());
    g.process_diplomacy(0);
    assert!(g.players[0].boosted_techs.contains(&writing));
}

#[cfg(any())]
fn the_first_level_shares_no_eureka() {
    let mut g = allies(1, 0.0);
    give(&mut g, 1, &["writing"]);
    g.turn = 40 + g.standard_duration(30);
    g.process_diplomacy(0);
    assert_eq!(g.players[0].alliances[&1].level, 1);
    assert!(g.players[0].boosted_techs.is_empty());
}

#[cfg(any())]
fn a_critical_technology_is_shared_first_and_then_the_last_row() {
    let mut g = allies(2, 80.0);
    let pick = |g: &Game| g.research_alliance_boost_candidate(0, 1);
    assert_eq!(pick(&g), None);
    // Buttress and Refining are rows of Gathering Storm, behind the rest.
    give(&mut g, 1, &["pottery", "computers", "nanotechnology"]);
    assert_eq!(pick(&g), Some(crate::name!("nanotechnology")));
    give(&mut g, 1, &["buttress"]);
    assert_eq!(pick(&g), Some(crate::name!("buttress")));
    // Rocketry is Critical; an ally's Eureka counts like the technology.
    g.players[1].boosted_techs.insert(crate::name!("rocketry"));
    assert_eq!(pick(&g), Some(crate::name!("rocketry")));
    // Neither what one knows nor what one has a Eureka for.
    give(&mut g, 0, &["rocketry"]);
    g.players[0].boosted_techs.insert(crate::name!("buttress"));
    assert_eq!(pick(&g), Some(crate::name!("nanotechnology")));
    // Future Tech is never shared.
    give(&mut g, 1, &["future_tech"]);
    assert_eq!(pick(&g), Some(crate::name!("nanotechnology")));
}

#[cfg(any())]
fn a_shared_eureka_pays_like_any_other() {
    let mut g = allies(2, 80.0);
    give(&mut g, 1, &["writing"]);
    let mut plain = g.clone();
    plain.share_research_alliance_boosts(0, 1);
    let banked = plain.players[0]
        .banked_eurekas
        .get(&crate::name!("writing"));
    assert!(banked.is_some_and(|science| *science > 0.0));
    g.players[0].civ = "Babylon".to_string();
    g.share_research_alliance_boosts(0, 1);
    assert!(
        g.players[0].techs.contains(&crate::name!("writing")),
        "Enuma Anu Enlil"
    );
}

#[cfg(any())]
fn an_allys_culture_is_shared_over_ones_own_percentages() {
    let mut g = allies(2, 80.0);
    assert_eq!(g.culture_shared_by_an_ally(0, 6.0), 6.0);
    let state = g.players.len();
    g.players.push(Player::new(state, "Antananarivo", true));
    g.players[0].envoys.push((state, 3));
    // Five of them, at 2% each.
    let five: Vec<_> = g.rules.great_people.keys().take(5).copied().collect();
    g.players[0]
        .great_people
        .extend(five.into_iter().map(Into::into));
    g.board_written();
    assert!((g.culture_shared_by_an_ally(0, 11.0) - 10.0).abs() < 1e-9);
}
