//! Tests for `disrupt-from-the-first-landing`; see
//! `advanced/disrupt_from_the_first_landing.rs`.

use super::disrupt_before_the_sources::DISRUPT_FROM_STAGES;
use super::disrupt_waits_for_the_match_point::MATCH_POINT_STAGES;
use super::*;
use std::collections::BTreeSet;

/// `disrupt-before-the-sources`' own fixture: seat 1, the space racer, has
/// landed its Earth Satellite and stands a seen Spaceport; a green Spy of
/// seat 0 stands in its capital offered Gain Sources and Disrupt Rocketry.
fn racer_with_a_pad() -> (Game, u32, u32) {
    racer_with_a_pad_count(2, 30, 20)
}

fn racer_with_a_pad_count(majors: usize, width: i32, height: i32) -> (Game, u32, u32) {
    let mut g = Game::new_full(majors, width, height, 41_830, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    let capital = g.player_city_ids(1)[0];
    let centre = g.cities[&capital].pos;
    g.players[0].explored.insert(centre);
    g.players[1].techs.insert(crate::name!("rocketry"));
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let pad = g
        .wdisk(centre, 1)
        .into_iter()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city has a free land neighbour");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(capital);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        crate::game::Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(capital),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    (g, capital, spy)
}

fn conquest_on(target: usize) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(target),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

/// The live arming the gene joins: the Rocketry-trigger network and the
/// racer's Spies.
fn live() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_space_denial_spies_from_rocketry();
    ai.enable_racer_keeps_the_spies();
    ai
}

fn mission(g: &Game, spy: u32) -> Option<String> {
    g.spies[&spy]
        .mission
        .as_ref()
        .map(|mission| mission.kind.clone())
}

fn land(g: &mut Game, projects: &[&str]) {
    for project in projects {
        g.players[1].science_projects.insert(project.to_string());
    }
}

fn disrupts(legal: &[Action]) -> bool {
    legal
        .iter()
        .any(|action| matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry"))
}

fn release_lines(journal: &crate::reasoning::Journal) -> Vec<String> {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| {
            thought
                .detail
                .starts_with("disrupt-from-the-first-landing:")
        })
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// The match point and this gene, as the trial would arm them.
fn both() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_disrupt_waits_for_the_match_point();
    ai.enable_disrupt_from_the_first_landing();
    ai
}

#[test]
fn disrupt_from_the_first_landing_is_opt_in() {
    let ai = AdvancedAi::new();
    assert!(!ai.disrupt_from_the_first_landing);
    assert_eq!(ai.match_point_stages(), MATCH_POINT_STAGES);
    assert_eq!(both().match_point_stages(), DISRUPT_FROM_STAGES);
}

/// Before the first landing the hold stands with the gene too.
#[test]
fn no_landing_keeps_the_hold() {
    let (mut g, _, spy) = racer_with_a_pad();
    g.players[1].science_projects.clear();
    assert_eq!(AdvancedAi::science_denial_stages(&g, 1), 0);
    assert!(both().disrupt_held_for_the_match_point(&g, spy));
}

/// Without `disrupt-waits-for-the-match-point` the gene changes nothing:
/// no hold to end, and the recruit's own floor.
#[test]
fn without_the_match_point_nothing_changes() {
    let (g, _, spy) = racer_with_a_pad();
    let mut gene = AdvancedAi::new();
    gene.enable_disrupt_from_the_first_landing();
    let off = AdvancedAi::new();
    assert!(!gene.disrupt_held_for_the_match_point(&g, spy));
    assert_eq!(gene.disrupt_from_stages(), off.disrupt_from_stages());
    let legal = g.legal_spy_actions(0, spy);
    assert_eq!(
        disrupts(&gene.withhold_early_disrupts(&g, spy, legal.clone())),
        disrupts(&off.withhold_early_disrupts(&g, spy, legal))
    );
}

/// The live spy pass: the green Spy `disrupt-before-the-sources` sends gains
/// sources under the match point alone, and disrupts the Satellite racer's
/// pad with this gene, which journals the release.
#[test]
fn the_green_spy_disrupts_after_the_first_landing() {
    let (g, _, spy) = racer_with_a_pad();
    let mut held = live();
    held.enable_disrupt_before_the_sources();
    held.enable_disrupt_waits_for_the_match_point();
    let mut early = g.clone();
    held.advanced_spies(&mut early, 0, &conquest_on(1));
    assert_ne!(mission(&early, spy).as_deref(), Some("disrupt_rocketry"));

    let mut on = held.clone();
    on.enable_disrupt_from_the_first_landing();
    let journal = crate::reasoning::Journal::recording();
    on.attach_journal(journal.handle());
    let mut released = g.clone();
    on.advanced_spies(&mut released, 0, &conquest_on(1));
    assert_eq!(mission(&released, spy).as_deref(), Some("disrupt_rocketry"));
    let lines = release_lines(&journal);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("has landed 1 space project"), "{lines:?}");
}

/// From the third project the match point has already released: the gene
/// journals nothing there.
#[test]
fn past_the_match_point_the_gene_is_silent() {
    let (mut g, _, spy) = racer_with_a_pad();
    land(&mut g, &["launch_moon_landing", "launch_mars_colony"]);
    let mut on = both();
    let journal = crate::reasoning::Journal::recording();
    on.attach_journal(journal.handle());
    let legal = g.legal_spy_actions(0, spy);
    on.journal_first_landing_release(&g, spy, &legal);
    assert!(release_lines(&journal).is_empty());
}

#[test]
fn large_nobarb_board_auto_arms_disrupt_from_the_first_landing() {
    let (nobarb, _, spy) = racer_with_a_pad_count(6, 74, 46);
    let mut barb_g = nobarb.clone();
    barb_g.barb_pid = Some(6);

    let mut ai = AdvancedAi::new();
    ai.enable_disrupt_waits_for_the_match_point();
    assert!(!ai.disrupt_from_the_first_landing);

    assert_eq!(ai.match_point_stages_on(&nobarb), DISRUPT_FROM_STAGES);
    assert_eq!(ai.disrupt_from_stages_on(&nobarb), DISRUPT_FROM_STAGES);
    assert!(
        !ai.disrupt_held_for_the_match_point(&nobarb, spy),
        "large No-Barbarians planning board releases Disrupt Rocketry after 1st landing"
    );

    assert_eq!(ai.match_point_stages_on(&barb_g), MATCH_POINT_STAGES);
    assert!(
        ai.disrupt_held_for_the_match_point(&barb_g, spy),
        "Barbarian board keeps match-point hold opt-in"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.match_point_stages_on(&nobarb), MATCH_POINT_STAGES);
    assert!(
        frozen.disrupt_held_for_the_match_point(&nobarb, spy),
        "frozen rival keeps match-point hold opt-in"
    );
}
