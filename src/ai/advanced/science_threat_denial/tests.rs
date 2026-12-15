use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use crate::game::DealItems;

/// Three majors, one city each, all at peace and mutually known. Seat 0 is
/// the denier; seat 1 is the rival that will race; seat 2 is the bystander.
fn board() -> Game {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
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
        g.players[pid].gold = 1_000.0;
        g.players[pid].gold_per_turn = 10.0;
    }
    g.current = 0;
    g.turn = 60;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g
}

/// The neutral plan the unit ladder passes down: no threatened city, so the
/// raid's home-defence guard is not the thing under test.
fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

/// Put seats `a` and `b` at war, the way the fixtures in `advanced/tests.rs`
/// do.
fn declare_war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a, b));
    g.at_war.insert((b, a));
}

/// Rungs 1 and 2: `science-threat-denial` alone.
fn denier() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_threat_denial();
    ai
}

/// Rungs 1 to 4: `science-denial-war`, which arms the base.
fn warrior() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_denial_war();
    ai
}

/// Give `owner` a Spaceport on an owned tile of its first city and let seat 0
/// see the tile. Returns the city and the pad.
fn give_pad(g: &mut Game, owner: usize) -> (u32, Pos) {
    let cid = g.player_city_ids(owner)[0];
    (cid, give_pad_at(g, cid))
}

fn give_pad_at(g: &mut Game, cid: u32) -> Pos {
    let centre = g.cities[&cid].pos;
    let pad = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city owns a free land tile");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    pad
}

/// Hand `owner` `count` technologies seat 0 does not have.
fn give_tech_lead(g: &mut Game, owner: usize, count: usize) {
    let ours = g.players[0].techs.clone();
    let extra: Vec<crate::name::Name> = g
        .rules
        .techs
        .keys()
        .map(|tech| crate::name::Name::new(tech.as_str()))
        .filter(|tech| !ours.contains(tech))
        .take(count)
        .collect();
    assert_eq!(extra.len(), count, "the ruleset has enough technologies");
    for tech in extra {
        g.players[owner].techs.insert(tech);
    }
}

/// A passage sale to `partner`, the archetypal deal the veto refuses.
fn passage_sale(partner: usize) -> QuickDeal {
    QuickDeal {
        partner,
        category: "diplomatic".into(),
        item: "open_borders".into(),
        direction: "sell".into(),
        offer: DealItems::default(),
        request: DealItems::default(),
        my_value: 100.0,
        partner_value: 100.0,
    }
}

#[cfg(any())]
fn the_gene_is_opt_in_and_ships_off_in_both_controllers() {
    opt_in_off_in_both_controllers("science-threat-denial", |ai| ai.science_threat_denial);
    opt_in_off_in_both_controllers("science-denial-war", |ai| ai.science_denial_war);
}

/// The war tag requires the base and arms it, so a seat that drew the war
/// without the base plays the whole ladder; turning the war off leaves the
/// base as it was, and turning the base off leaves the war inert.
#[cfg(any())]
fn the_war_tag_arms_the_base_and_is_inert_without_it() {
    let mut ai = AdvancedAi::new();
    ai.enable_science_denial_war();
    assert!(ai.science_threat_denial && ai.science_denial_war);
    assert!(ai.science_denial_war_active());
    ai.disable_science_denial_war();
    assert!(ai.science_threat_denial, "the base stays on");
    assert!(!ai.science_denial_war_active());

    ai.enable_science_denial_war();
    ai.disable_science_threat_denial();
    assert!(ai.science_denial_war, "the war flag is left as it was");
    assert!(
        !ai.science_denial_war_active(),
        "the war rung is inert without the base"
    );
}

// ---- the threat model ----------------------------------------------------

#[cfg(any())]
fn a_pad_or_a_landed_project_makes_a_rival_a_threat_and_the_guards_hold() {
    let mut g = board();
    let ai = denier();
    assert!(
        ai.science_threats(&g, 0).is_empty(),
        "an ordinary rival racing nothing is not a threat"
    );

    // A pad we have seen is the race made physical.
    let (pad_city, pad) = give_pad(&mut g, 1);
    let threats = ai.science_threats(&g, 0);
    assert_eq!(threats.len(), 1);
    assert_eq!(threats[0].rival, 1);
    assert_eq!(threats[0].stages, 0);
    assert_eq!(threats[0].pad, Some((pad_city, pad)));

    // A pad we have never explored is not a target: the raid cannot walk to
    // it and the spy cannot be posted to it.
    g.players[0].explored.remove(&pad);
    assert!(ai.science_threats(&g, 0).is_empty());
    g.players[0].explored.insert(pad);

    // A landed project is a threat with or without a pad in view.
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let threats = ai.science_threats(&g, 0);
    assert_eq!(
        threats.iter().map(|t| t.rival).collect::<Vec<_>>(),
        vec![2, 1],
        "a landed stage outranks a bare pad"
    );
    assert_eq!(threats[0].stages, 1);

    // Non-space projects in the same set are not stages.
    g.players[1]
        .science_projects
        .insert("manhattan_project".to_string());
    assert_eq!(ai.science_threats(&g, 0)[1].stages, 0);

    // The stock guards: unmet, dead, a minor, a teammate, our own seat.
    g.players[0].met.remove(&1);
    assert_eq!(ai.science_threats(&g, 0).len(), 1);
    g.record_contact(0, 1);
    g.players[1].alive = false;
    assert_eq!(ai.science_threats(&g, 0).len(), 1);
    g.players[1].alive = true;
    g.players[1].is_minor = true;
    assert_eq!(ai.science_threats(&g, 0).len(), 1);
    g.players[1].is_minor = false;
    g.players[0].team = Some(7);
    g.players[1].team = Some(7);
    assert_eq!(ai.science_threats(&g, 0).len(), 1);
    g.players[0].team = None;
    g.players[1].team = None;
    assert_eq!(ai.science_threats(&g, 0).len(), 2);

    // The layer needs the victory to be winnable and the seat to plan for it.
    g.victory_conditions.science = false;
    assert!(ai.science_threats(&g, 0).is_empty());
    g.victory_conditions.science = true;
    assert!(AdvancedAi::legacy().science_threats(&g, 0).is_empty());
    assert!(
        AdvancedAi::new().science_threats(&g, 0).is_empty(),
        "off, the threat model reads nothing"
    );
}

#[cfg(any())]
fn a_technology_lead_is_a_threat_only_after_the_pace_turn() {
    let mut g = board();
    let ai = denier();
    let opens = g.standard_duration(SCIENCE_THREAT_TECH_LEAD_TURN);

    give_tech_lead(&mut g, 1, SCIENCE_THREAT_TECH_LEAD);
    g.turn = opens - 1;
    assert!(
        ai.science_threats(&g, 0).is_empty(),
        "an early lead is a scouting result, not a race"
    );
    g.turn = opens;
    let threats = ai.science_threats(&g, 0);
    assert_eq!(threats.len(), 1);
    assert_eq!(threats[0].rival, 1);
    assert_eq!(threats[0].tech_lead, SCIENCE_THREAT_TECH_LEAD);
    assert_eq!(threats[0].pad, None, "a pace threat need not own a pad");

    // One technology short of the bar is nobody's threat, at any turn.
    let caught_up = *g.players[1]
        .techs
        .difference(&g.players[0].techs)
        .next()
        .expect("the rival leads by at least one");
    g.players[0].techs.insert(caught_up);
    assert!(ai.science_threats(&g, 0).is_empty());
}

#[cfg(any())]
fn threats_rank_by_stages_then_by_the_technology_lead() {
    let mut g = board();
    let ai = denier();
    g.turn = g.standard_duration(SCIENCE_THREAT_TECH_LEAD_TURN);
    give_pad(&mut g, 1);
    give_pad(&mut g, 2);
    give_tech_lead(&mut g, 1, SCIENCE_THREAT_TECH_LEAD);
    assert_eq!(
        ai.science_threats(&g, 0)
            .iter()
            .map(|t| t.rival)
            .collect::<Vec<_>>(),
        vec![1, 2],
        "level on stages, the larger technology lead is more pressing"
    );
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert_eq!(
        ai.science_threats(&g, 0)
            .iter()
            .map(|t| t.rival)
            .collect::<Vec<_>>(),
        vec![2, 1],
        "a landed stage outranks any technology lead"
    );
}

// ---- rung 1: diplomacy ---------------------------------------------------

#[cfg(any())]
fn passage_and_great_works_are_not_sold_to_a_threat_and_nothing_else_changes() {
    let ai = denier();
    let threats = BTreeSet::from([1]);
    let mut deal = passage_sale(1);
    assert!(!ai.science_denial_deal_allowed(&deal, &threats));
    assert!(
        AdvancedAi::new().science_denial_deal_allowed(&deal, &threats),
        "off, every deal is allowed"
    );
    assert!(
        ai.science_denial_deal_allowed(&deal, &BTreeSet::new()),
        "no threat, no veto"
    );

    deal.direction = "buy".into();
    assert!(
        ai.science_denial_deal_allowed(&deal, &threats),
        "buying their passage does not pay their race"
    );

    deal.direction = "sell".into();
    deal.partner = 2;
    assert!(
        ai.science_denial_deal_allowed(&deal, &threats),
        "a bystander may still buy passage"
    );

    deal.partner = 1;
    deal.item = "silk".into();
    deal.category = "luxury".into();
    assert!(
        ai.science_denial_deal_allowed(&deal, &threats),
        "starving our own treasury does not slow their launch"
    );
    deal.category = "great_work".into();
    assert!(!ai.science_denial_deal_allowed(&deal, &threats));
}

#[cfg(any())]
fn no_alliance_and_no_research_agreement_with_a_threat() {
    let ai = denier();
    let threats = BTreeSet::from([1]);
    assert!(ai.science_denial_refuses_alliance(&threats, 1));
    assert!(!ai.science_denial_refuses_alliance(&threats, 2));
    assert!(!ai.science_denial_refuses_alliance(&BTreeSet::new(), 1));
    assert!(
        !AdvancedAi::new().science_denial_refuses_alliance(&threats, 1),
        "off, the partner filter is untouched"
    );
}

#[cfg(any())]
fn the_most_pressing_threat_is_denounced_once_a_turn() {
    let mut g = board();
    let ai = denier();
    give_pad(&mut g, 1);
    give_pad(&mut g, 2);
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());

    assert_eq!(
        AdvancedAi::new().science_threat_denunciation(&mut g.clone(), 0),
        None,
        "off, nobody is denounced"
    );
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        Some(2),
        "the rival with a stage landed is the more pressing"
    );
    assert!(g.players[0].denounced_until.get(&2).copied().unwrap_or(0) > g.turn);
    assert_eq!(
        g.players[0].counters.get("denial_denunciations"),
        Some(&1),
        "the rung records that it reached the board, so a screen row can see it"
    );
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        Some(1),
        "an active denouncement is not repeated; the next threat is taken"
    );
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        None,
        "both stand denounced"
    );
}

/// `science-denounce-names-the-leader`: only the most pressing threat is
/// denounced; once it stands denounced, the next threat is not taken.
#[cfg(any())]
fn only_the_leading_racer_is_denounced_under_the_gene() {
    let mut g = board();
    let mut ai = denier();
    ai.enable_science_denounce_names_the_leader();
    give_pad(&mut g, 1);
    give_pad(&mut g, 2);
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        Some(2),
        "the leading racer, as before"
    );
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        None,
        "the other threat is left alone"
    );
    assert!(
        g.players[0].denounced_until.get(&1).copied().unwrap_or(0) <= g.turn,
        "seat 1 was never denounced"
    );
}

#[cfg(any())]
fn science_denounce_names_the_leader_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "science-denounce-names-the-leader",
        |ai| ai.science_denounce_names_the_leader,
    );
}

/// `science-denounce-waits-for-the-race`: a technology lead alone admits a
/// threat but no denunciation; a pad we have seen does.
#[cfg(any())]
fn a_technology_lead_alone_is_not_denounced_under_the_gene() {
    let mut g = board();
    g.turn = g.standard_duration(SCIENCE_THREAT_TECH_LEAD_TURN);
    give_tech_lead(&mut g, 1, SCIENCE_THREAT_TECH_LEAD);
    let mut ai = denier();
    assert_eq!(
        ai.science_threats(&g, 0).len(),
        1,
        "the pace admits the threat"
    );
    assert_eq!(
        ai.science_threat_denunciation(&mut g.clone(), 0),
        Some(1),
        "the gene off, the lead alone is denounced"
    );
    ai.enable_science_denounce_waits_for_the_race();
    assert_eq!(
        ai.science_threat_denunciation(&mut g.clone(), 0),
        None,
        "under the gene a lead without a launch is not"
    );
    assert_eq!(
        ai.science_threats(&g, 0).len(),
        1,
        "the other rungs still read it"
    );
    give_pad(&mut g, 1);
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        Some(1),
        "a pad we have seen is the race itself"
    );
}

#[cfg(any())]
fn an_ally_is_never_denounced_and_the_next_threat_is_taken_instead() {
    let mut g = board();
    let ai = denier();
    give_pad(&mut g, 1);
    give_pad(&mut g, 2);
    // Seat 1 is the more pressing threat and our ally.
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let alliance = crate::game::AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: g.turn + 30,
    };
    g.players[0].alliances.insert(1, alliance.clone());
    g.players[1].alliances.insert(0, alliance);
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        Some(2),
        "the ally is left out of the ranking; the next threat is denounced"
    );
    assert!(
        g.alliance_with(0, 1).is_some(),
        "an existing alliance is never broken by rung 1"
    );
    assert!(!g.players[0].denounced_until.contains_key(&1));
}

#[cfg(any())]
fn a_friend_is_never_denounced() {
    let mut g = board();
    let ai = denier();
    give_pad(&mut g, 1);
    g.players[0].friends_until.insert(1, g.turn + 30);
    g.players[1].friends_until.insert(0, g.turn + 30);
    assert_eq!(
        ai.science_threat_denunciation(&mut g, 0),
        None,
        "the engine's own legality refuses it and nothing else is denounced"
    );
}

// ---- rung 2: espionage ---------------------------------------------------

#[cfg(any())]
fn the_threats_pad_is_the_spy_posting_and_the_disruption_outranks_the_boost() {
    let mut g = board();
    let ai = denier();
    let (pad_city, _) = give_pad(&mut g, 1);
    let bystander = g.player_city_ids(2)[0];

    let pads = ai.science_denial_pad_cities(&g, 0);
    let seats = ai.science_threat_seats(&g, 0);
    assert_eq!(pads, BTreeSet::from([pad_city]));
    assert_eq!(seats, BTreeSet::from([1]));
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 1, &pads, pad_city),
        DENIAL_SPY_ASSIGN_PRIORITY
    );
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 1, &pads, bystander),
        0
    );
    assert_eq!(
        AdvancedAi::new().science_denial_pad_cities(&g, 0),
        BTreeSet::new(),
        "off, the stock assignment table decides"
    );

    assert_eq!(
        AdvancedAi::science_denial_spy_mission_bonus(&seats, 1, "disrupt_rocketry"),
        DENIAL_SPY_MISSION_PRIORITY
    );
    assert_eq!(
        AdvancedAi::science_denial_spy_mission_bonus(&seats, 1, "steal_tech_boost"),
        0.0,
        "only the launch sabotage is promoted"
    );
    assert_eq!(
        AdvancedAi::science_denial_spy_mission_bonus(&seats, 2, "disrupt_rocketry"),
        0.0,
        "a Spaceport that is not racing is an ordinary target"
    );
    assert_eq!(
        AdvancedAi::science_denial_spy_mission_bonus(&BTreeSet::new(), 1, "disrupt_rocketry"),
        0.0,
        "off, the threat set is empty and the bonus is nothing"
    );
}

/// One pad takes one spy. A second spy of ours already in, or ordered to,
/// the threat's launch city withholds the posting bonus from every other
/// spy, so the rest of the network keeps the stock table; the spy that holds
/// the posting still reads its own bonus.
#[cfg(any())]
fn one_spy_per_pad_and_the_rest_keep_the_stock_table() {
    let mut g = board();
    let ai = denier();
    let (pad_city, _) = give_pad(&mut g, 1);
    let pads = ai.science_denial_pad_cities(&g, 0);
    let spy = |id: u32, city: Option<u32>| crate::game::Spy {
        id,
        owner: 0,
        level: 1,
        promotions: BTreeSet::new(),
        city,
        ready_turn: g.turn + 3,
        mission: None,
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    };
    g.spies.insert(1, spy(1, None));
    g.spies.insert(2, spy(2, None));
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 2, &pads, pad_city),
        DENIAL_SPY_ASSIGN_PRIORITY,
        "nobody is bound to the pad yet"
    );
    // Spy 1 is ordered there: on its way, not yet arrived.
    g.spies.get_mut(&1).unwrap().city = Some(pad_city);
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 2, &pads, pad_city),
        0,
        "a spy already on its way withholds the posting from the rest"
    );
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 1, &pads, pad_city),
        DENIAL_SPY_ASSIGN_PRIORITY,
        "the spy that holds the posting still reads its own bonus"
    );
    // Somebody else's spy in that city binds nothing of ours.
    g.spies.get_mut(&1).unwrap().owner = 2;
    assert_eq!(
        AdvancedAi::science_denial_spy_assignment_bonus(&g, 0, 2, &pads, pad_city),
        DENIAL_SPY_ASSIGN_PRIORITY
    );
}

/// The bonus has to survive the success-chance multiplication the spy pass
/// applies, or promoting it changes nothing. The chances come from the engine
/// (`spy_success_chance`), not from this test; the two stock values are the
/// Science rows of the table in `advanced_spies`.
#[cfg(any())]
fn the_disruption_bonus_clears_the_success_chance_gap() {
    /// `(GrandStrategy::Science, "disrupt_rocketry")` in `advanced_spies`.
    const STOCK_DISRUPT: f64 = 290.0;
    /// `(GrandStrategy::Science, "steal_tech_boost")` in `advanced_spies`.
    const STOCK_BOOST: f64 = 320.0;

    let mut g = board();
    let (pad_city, pad) = give_pad(&mut g, 1);
    g.spies.insert(
        1,
        crate::game::Spy {
            id: 1,
            owner: 0,
            level: 1,
            promotions: BTreeSet::new(),
            city: Some(pad_city),
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let chance = |kind: &str| {
        g.spy_success_chance(
            1,
            &crate::game::SpyMission {
                kind: kind.to_string(),
                city: pad_city,
                target: pad,
                started: g.turn,
                ends: g.turn,
            },
        )
    };
    let disrupt = chance("disrupt_rocketry");
    let boost = chance("steal_tech_boost");
    assert!(
        disrupt > 0.0 && disrupt < boost,
        "the launch sabotage is the harder mission ({disrupt} against {boost})"
    );
    assert!(
        STOCK_DISRUPT * disrupt < STOCK_BOOST * boost,
        "the stock table never selects the disruption"
    );
    assert!(
        (STOCK_DISRUPT + DENIAL_SPY_MISSION_PRIORITY) * disrupt > STOCK_BOOST * boost,
        "the denial bonus has to outweigh the lower success chance"
    );
}

// ---- rung 3: the raid ----------------------------------------------------

/// Seat 0 at war with a racing seat 1, with soldiers around its pad.
fn raid_board() -> (Game, Pos) {
    let mut g = board();
    let (_, pad) = give_pad(&mut g, 1);
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        g.players[0].explored.insert(pos);
    }
    declare_war(&mut g, 0, 1);
    (g, pad)
}

#[cfg(any())]
fn the_raid_party_is_two_soldiers_and_never_a_lone_garrison() {
    let (mut g, pad) = raid_board();
    let ai = warrior();
    let ring: Vec<Pos> = g
        .wdisk(pad, 2)
        .into_iter()
        .filter(|pos| {
            *pos != pad
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| !g.rules.is_water(tile) && tile.pos == *pos)
                && g.city_at(*pos).is_none()
        })
        .take(3)
        .collect();
    assert_eq!(ring.len(), 3, "the fixture has three staging tiles");
    let soldiers: Vec<u32> = ring
        .iter()
        .map(|pos| g.spawn_test_unit("warrior", 0, *pos))
        .collect();
    let party = ai.science_denial_raid_party(&g, 0, pad);
    assert_eq!(party.len(), DENIAL_RAID_SIZE);
    assert!(party.iter().all(|uid| soldiers.contains(uid)));

    // The lone garrison of one of our cities is never taken.
    for uid in soldiers {
        g.remove_unit(uid);
    }
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    g.spawn_test_unit("warrior", 0, home);
    assert!(
        ai.science_denial_raid_party(&g, 0, home).is_empty(),
        "an empty city is the answer to a raid"
    );
}

#[cfg(any())]
fn the_raid_pillages_the_pad_it_stands_on_and_marches_to_it_otherwise() {
    let (mut g, pad) = raid_board();
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    let mut ai = warrior();
    let plan = plan();

    let stander = g.spawn_test_unit("warrior", 0, pad);
    assert_eq!(
        ai.science_denial_raid_step(&mut g, 0, stander, &plan),
        None,
        "an underfunded pillage leaves the soldier available for other orders"
    );
    g.units.get_mut(&stander).unwrap().moves_left = 3.0;
    assert_eq!(
        ai.science_denial_raid_step(&mut g, 0, stander, &plan),
        Some(true),
        "a soldier on the pad pillages it"
    );
    assert!(g.map.get(pad).unwrap().pillaged);
    assert_eq!(
        g.players[0].counters.get("denial_pillages"),
        Some(&1),
        "the rung records that it reached a pad, so a screen row can see it"
    );

    // A pillaged pad is finished work: the raid stands down.
    assert_eq!(ai.science_denial_raid_step(&mut g, 0, stander, &plan), None);

    // Repaired, a soldier off the pad marches on it.
    g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    g.remove_unit(stander);
    let away = g
        .wdisk(pad, 3)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, pad) == 3
                && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .expect("the fixture has a tile three steps from the pad");
    let marcher = g.spawn_test_unit("warrior", 0, away);
    assert_eq!(
        ai.science_denial_raid_step(&mut g, 0, marcher, &plan),
        Some(true)
    );
    assert!(
        g.wdist(g.units[&marcher].pos, pad) < 3,
        "the step closes on the pad"
    );
}

#[cfg(any())]
fn the_raid_needs_the_war_and_the_war_tag() {
    let (mut g, pad) = raid_board();
    let plan = plan();
    let uid = g.spawn_test_unit("warrior", 0, pad);

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        off.science_denial_raid_step(&mut g, 0, uid, &plan),
        None,
        "off, the ladder is untouched"
    );
    assert!(!g.map.get(pad).unwrap().pillaged);

    let mut base = denier();
    assert_eq!(
        base.science_denial_raid_step(&mut g, 0, uid, &plan),
        None,
        "the base tag alone never raids: rung 3 is `science-denial-war`"
    );
    assert!(!g.map.get(pad).unwrap().pillaged);

    let mut ai = warrior();
    g.at_war.clear();
    assert_eq!(
        ai.science_denial_raid_step(&mut g, 0, uid, &plan),
        None,
        "at peace there is no raid"
    );
    assert!(!g.map.get(pad).unwrap().pillaged);
}

// ---- rung 4: the war -----------------------------------------------------

/// Bank `fraction` of every space project's cost in `cid`, so the projected
/// turns to finish can be steered from the test.
fn bank_space_progress(g: &mut Game, pid: usize, cid: u32, fraction: f64) {
    for project in SPACE_PROJECTS {
        let item = Item::Project {
            project: Name::new(project),
        };
        let cost = g.item_cost_for_city(pid, cid, &item);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .production_progress
            .insert(format!("project:{project}"), cost * fraction);
    }
}

#[cfg(any())]
fn the_projection_reads_the_launch_city_and_shortens_as_the_race_is_banked() {
    let mut g = board();
    let cid = g.player_city_ids(1)[0];
    let cold = AdvancedAi::science_denial_turns_to_finish(&g, 1, cid)
        .expect("a seat with a launch city can be projected");
    assert_eq!(
        AdvancedAi::science_denial_turns_to_finish(&g, 1, g.player_city_ids(0)[0]),
        None,
        "a city that is not theirs projects nothing"
    );
    bank_space_progress(&mut g, 1, cid, 0.9);
    let warm = AdvancedAi::science_denial_turns_to_finish(&g, 1, cid).unwrap();
    assert!(
        warm < cold && warm >= 0.0,
        "banked production shortens the projection ({warm} vs {cold})"
    );
    bank_space_progress(&mut g, 1, cid, 1.0);
    assert_eq!(
        AdvancedAi::science_denial_turns_to_finish(&g, 1, cid),
        Some(0.0),
        "every project paid for is a finish this turn"
    );
}

#[cfg(any())]
fn the_denial_war_opens_only_inside_the_horizon_and_behind_our_own_finish() {
    let mut g = board();
    let ai = warrior();
    give_pad(&mut g, 1);
    let theirs = g.player_city_ids(1)[0];
    let ours = g.player_city_ids(0)[0];

    // A rival that has paid for nothing is decades out: no war.
    let threat = ai.science_threats(&g, 0).remove(0);
    assert!(
        !ai.science_denial_war_admissible(&g, 0, &threat),
        "a race that has not started is outside the horizon"
    );

    // Nearly paid up, they are inside it, and we are further out.
    bank_space_progress(&mut g, 1, theirs, 0.99);
    assert!(ai.science_denial_war_admissible(&g, 0, &threat));

    // Our own finish first: a war we would win the game before fighting.
    bank_space_progress(&mut g, 0, ours, 1.0);
    assert!(
        !ai.science_denial_war_admissible(&g, 0, &threat),
        "we finish no later than they do; the production is worth more than the war"
    );

    // Our own finish near: inside the horizon ourselves, even behind them,
    // the last project keeps its production.
    bank_space_progress(&mut g, 1, theirs, 1.0);
    bank_space_progress(&mut g, 0, ours, 0.0);
    let horizon = g.standard_duration(DENIAL_WAR_LAUNCH_HORIZON) as f64;
    let far = AdvancedAi::science_denial_turns_to_finish(&g, 0, ours).unwrap();
    assert!(far > horizon, "the fixture seat is decades out ({far})");
    assert!(ai.science_denial_war_admissible(&g, 0, &threat));
    bank_space_progress(&mut g, 0, ours, 0.995);
    let near = AdvancedAi::science_denial_turns_to_finish(&g, 0, ours).unwrap();
    assert!(
        near <= horizon && near > 0.0,
        "the fixture seat is now inside the horizon ({near})"
    );
    assert!(
        !ai.science_denial_war_admissible(&g, 0, &threat),
        "inside DENIAL_WAR_LAUNCH_HORIZON of our own launch, no war"
    );
    bank_space_progress(&mut g, 1, theirs, 0.99);

    // A threat whose pad we cannot see is not a war target — the raid the
    // war is declared for has nowhere to go.
    bank_space_progress(&mut g, 0, ours, 0.0);
    assert!(ai.science_denial_war_admissible(&g, 0, &threat));
    let padless = ScienceThreat {
        pad: None,
        ..threat
    };
    assert!(!ai.science_denial_war_admissible(&g, 0, &padless));

    // Already at war is rung 3's business, not rung 4's.
    declare_war(&mut g, 0, 1);
    assert!(!ai.science_denial_war_admissible(&g, 0, &threat));
}

#[cfg(any())]
fn the_declaration_waits_for_the_formal_war_clock_and_then_opens() {
    let mut g = board();
    let mut ai = warrior();
    let (_, pad) = give_pad(&mut g, 1);
    let launch = g.player_city_ids(1)[0];
    bank_space_progress(&mut g, 1, launch, 1.0);
    // The war exists for the raid, so it needs a soldier that can walk to
    // the pad. See `science_denial_raid_can_reach`.
    let staging = g
        .wdisk(pad, 2)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, pad) == 2
                && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .expect("the fixture has a staging tile beside the pad");
    g.spawn_test_unit("warrior", 0, staging);

    // With no casus belli and no standing denouncement, `preferred_war_opening`
    // answers with the denouncement. That is rung 1's action, not a
    // declaration, so the turn's one war is not spent on it.
    assert!(
        !ai.science_denial_war_diplomacy(&mut g, 0),
        "a denouncement is not a declaration"
    );
    assert!(!g.is_at_war(0, 1));
    assert_eq!(ai.denial_war, None);
    assert!(g.players[0].denounced_until.get(&1).copied().unwrap_or(0) > g.turn);

    // Once the clock has run — and while the denouncement is still active,
    // which is the window `preferred_war_opening` reads — the cheapest legal
    // war opens and the pad is recorded as its objective.
    g.turn += g.standard_duration(20);
    assert!(g.players[0].denounced_until[&1] > g.turn);
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(g.is_at_war(0, 1));
    let war = ai.denial_war.expect("the war is recorded");
    assert_eq!(war.target, 1);
    assert_eq!(war.pad, pad);
    assert_eq!(war.declared, g.turn);
    assert_eq!(g.players[0].counters.get("denial_wars"), Some(&1));

    // A second call while it runs opens nothing more.
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
}

/// A board where seat 1 is a threat about to finish and the Formal War clock
/// against it has already run, so `preferred_war_opening` answers with a
/// declaration rather than a denouncement. Returns the pad.
fn war_ready_board(ai: &mut AdvancedAi) -> (Game, Pos) {
    let mut g = board();
    let (_, pad) = give_pad(&mut g, 1);
    let launch = g.player_city_ids(1)[0];
    bank_space_progress(&mut g, 1, launch, 1.0);
    // The first pass denounces; the clock runs; the declaration is then legal.
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    g.turn += g.standard_duration(20);
    assert!(g.players[0].denounced_until[&1] > g.turn);
    (g, pad)
}

/// The base tag alone never declares: a threat about to finish, the clock
/// run, an army beside the pad — and `science-threat-denial` on its own
/// spends nothing but the denunciation.
#[cfg(any())]
fn the_base_tag_alone_never_declares_a_war() {
    let mut ai = warrior();
    let (mut g, pad) = war_ready_board(&mut ai);
    let staging = g
        .wdisk(pad, 2)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, pad) == 2
                && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .expect("the fixture has a staging tile beside the pad");
    g.spawn_test_unit("warrior", 0, staging);
    g.spawn_test_unit("warrior", 0, staging);
    let mut base = denier();
    assert!(!base.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    assert_eq!(base.denial_war, None);
    assert_eq!(g.players[0].counters.get("denial_wars"), None);
    // The same board and the war tag: the declaration opens.
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(g.is_at_war(0, 1));
}

#[cfg(any())]
fn no_war_is_declared_for_a_pad_no_soldier_can_walk_to() {
    let mut ai = warrior();
    let (mut g, pad) = war_ready_board(&mut ai);

    // No army at all: the declaration would buy grievances and no denial.
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    assert_eq!(ai.denial_war, None);

    // The lone garrison of our own city does not count as the march either.
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let garrison = g.spawn_test_unit("warrior", 0, home);
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));

    // A second soldier frees the first, and the war opens.
    g.spawn_test_unit("warrior", 0, home);
    let _ = garrison;
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(g.is_at_war(0, 1));
    assert_eq!(ai.denial_war.map(|war| war.pad), Some(pad));
}

#[cfg(any())]
fn the_denial_war_is_refused_by_the_existing_war_gates() {
    let mut ai = warrior();
    let (mut g, _) = war_ready_board(&mut ai);
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    g.spawn_test_unit("warrior", 0, home);
    g.spawn_test_unit("warrior", 0, home);
    ai.enable_war_needs_a_treasury();
    // A treasury already running dry refuses every war, this one included.
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -50.0;
    assert!(
        !ai.science_denial_war_diplomacy(&mut g, 0),
        "war-needs-a-treasury holds the declaration"
    );
    assert!(!g.is_at_war(0, 1));

    // And one-war-at-a-time holds it while another major war burns.
    g.players[0].gold = 5_000.0;
    g.players[0].gold_per_turn = 100.0;
    ai.enable_one_war_at_a_time();
    declare_war(&mut g, 0, 2);
    ai.one_war_observe(&g, 0);
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
}

#[cfg(any())]
fn the_denial_war_closes_when_the_pad_is_pillaged() {
    let mut g = board();
    let mut ai = warrior();
    let (_, pad) = give_pad(&mut g, 1);
    declare_war(&mut g, 0, 1);
    ai.denial_war = Some(DenialWar {
        target: 1,
        declared: g.turn,
        pad,
    });

    // Before the engine's minimum war length nothing is proposed.
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(ai.peace_offers.is_empty());

    g.turn += g.standard_duration(RAID_PEACE_EARLIEST);
    assert!(
        !ai.science_denial_war_diplomacy(&mut g, 0),
        "a standing pad is unfinished work"
    );
    assert!(ai.peace_offers.is_empty());

    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(
        ai.peace_offers.contains(&1),
        "the pad is pillaged; the war is over"
    );
}

#[cfg(any())]
fn the_denial_war_closes_when_it_has_run_its_course() {
    let mut g = board();
    let mut ai = warrior();
    let (_, pad) = give_pad(&mut g, 1);
    declare_war(&mut g, 0, 1);
    ai.denial_war = Some(DenialWar {
        target: 1,
        declared: g.turn,
        pad,
    });
    g.turn += g.standard_duration(DENIAL_WAR_MAX_TURNS);
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(ai.peace_offers.contains(&1));
}

#[cfg(any())]
fn a_concluded_denial_war_is_forgotten_and_the_gene_off_clears_it() {
    let mut g = board();
    let mut ai = warrior();
    let (_, pad) = give_pad(&mut g, 1);
    ai.denial_war = Some(DenialWar {
        target: 1,
        declared: g.turn,
        pad,
    });
    // Never declared, or peace already made: not at war, so it is dropped.
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert_eq!(ai.denial_war, None);

    ai.denial_war = Some(DenialWar {
        target: 1,
        declared: g.turn,
        pad,
    });
    ai.disable_science_denial_war();
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert_eq!(
        ai.denial_war, None,
        "the war tag off, the layer holds no state"
    );

    ai.enable_science_denial_war();
    ai.denial_war = Some(DenialWar {
        target: 1,
        declared: g.turn,
        pad,
    });
    ai.disable_science_threat_denial();
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert_eq!(
        ai.denial_war, None,
        "the base off, the war rung is inert too"
    );
}

// ---- the off path --------------------------------------------------------

#[cfg(any())]
fn off_no_entry_point_reads_the_board() {
    let mut g = board();
    give_pad(&mut g, 1);
    g.players[1]
        .science_projects
        .insert("launch_mars_colony".to_string());
    declare_war(&mut g, 0, 1);
    let pad = g.cities[&g.player_city_ids(1)[0]]
        .districts
        .get(crate::name!("spaceport"))
        .copied()
        .unwrap();
    let uid = g.spawn_test_unit("warrior", 0, pad);
    let plan = plan();

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(off.science_threats(&g, 0).is_empty());
    assert!(off.science_threat_seats(&g, 0).is_empty());
    assert!(off.science_denial_deal_allowed(&passage_sale(1), &BTreeSet::from([1])));
    assert!(!off.science_denial_refuses_alliance(&BTreeSet::from([1]), 1));
    assert!(off.science_denial_pad_cities(&g, 0).is_empty());
    assert_eq!(off.science_denial_raid_step(&mut g, 0, uid, &plan), None);
    assert!(!off.science_denial_war_diplomacy(&mut g, 0));
    assert_eq!(off.science_threat_denunciation(&mut g, 0), None);
    assert!(!g.map.get(pad).unwrap().pillaged);
    assert!(off.peace_offers.is_empty());
    assert_eq!(GrandStrategy::Science, GrandStrategy::Science);
}

// ---- science-denial-spy-reads-the-leader ---------------------------------

/// The leader tag: `science-denial-spy-reads-the-leader`, which arms the base.
fn leader_reader() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_denial_spy_reads_the_leader();
    ai
}

/// A level-0 spy of seat 0 standing in `city`, free to act this turn.
fn idle_spy(g: &mut Game, city: u32) -> u32 {
    let id = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        id,
        crate::game::Spy {
            id,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(city),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    id
}

/// Seat 1 leads the race (a launch landed and a pad), seat 2 has a pad and
/// nothing landed, and both cities are on seat 0's map, so a posting to
/// either is legal.
fn two_racers() -> (Game, u32, u32) {
    let mut g = board();
    let (leader, _) = give_pad(&mut g, 1);
    let (other, _) = give_pad(&mut g, 2);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    for cid in [leader, other] {
        let centre = g.cities[&cid].pos;
        g.players[0].explored.insert(centre);
    }
    (g, leader, other)
}

/// The war plan's Conquest target: the rival we are fighting.
fn conquest_on(target: usize) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(target),
        ..plan()
    }
}

#[cfg(any())]
fn the_leader_spy_gene_is_opt_in_and_arms_the_base() {
    opt_in_off_in_both_controllers("science-denial-spy-reads-the-leader", |ai| {
        ai.science_denial_spy_reads_the_leader
    });
    let mut ai = leader_reader();
    assert!(ai.science_threat_denial, "the tag arms the denial it reads");
    ai.disable_science_denial_spy_reads_the_leader();
    assert!(!ai.science_denial_spy_reads_the_leader);
    assert!(
        ai.science_threat_denial,
        "turning it off leaves the base as it was"
    );
}

#[cfg(any())]
fn the_leading_pad_is_the_most_pressing_threats_standing_pad() {
    let (mut g, leader, other) = two_racers();
    assert_eq!(
        leader_reader().science_denial_leading_pad_city(&g, 0),
        Some(leader)
    );
    assert_eq!(
        denier().science_denial_leading_pad_city(&g, 0),
        None,
        "off, nothing is the leader"
    );
    // The leader's pad is pillaged: it cannot launch, so the next one is read.
    let pad = g.cities[&leader]
        .districts
        .get(crate::name!("spaceport"))
        .copied()
        .unwrap();
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert_eq!(
        leader_reader().science_denial_leading_pad_city(&g, 0),
        Some(other)
    );
}

#[cfg(any())]
fn the_cree_flights_deadline_beats_babylons_extra_technology() {
    // T8 civvis-t8-20261126T162529Z t179. Both flight counters show
    // 13/25, but the Cree advance at 3/turn instead of Babylon's 1/turn.
    let (mut g, slow, fast) = two_racers();
    give_tech_lead(&mut g, 1, 7);
    give_tech_lead(&mut g, 2, 6);
    for (seat, speed) in [(1, 1.0), (2, 3.0)] {
        g.players[seat].science_projects = SPACE_PROJECTS.iter().map(ToString::to_string).collect();
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(seat)
            .or_default();
        stats.science_victory_points = Some(13.0);
        stats.science_victory_points_needed = Some(25.0);
        stats.science_victory_points_per_turn = Some(speed);
    }
    let ai = leader_reader();
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(fast));
    declare_war(&mut g, 0, 1);
    declare_war(&mut g, 0, 2);
    assert_eq!(
        ai.science_denial_raid_pad(&g, 0).map(|(rival, _)| rival),
        Some(2)
    );

    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .science_victory_points_per_turn = Some(0.0);
    assert_eq!(AdvancedAi::science_expedition_clock(&g, 2), None);
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(slow));
}

#[cfg(any())]
fn a_pillaged_primary_does_not_hide_the_same_rivals_standing_backup() {
    let (mut g, primary, other) = two_racers();
    let site = g
        .map
        .tiles
        .values()
        .map(|tile| tile.pos)
        .filter(|&pos| g.map.get(pos).is_some_and(|tile| !g.rules.is_water(tile)))
        .find(|&pos| g.cities.values().all(|city| g.wdist(city.pos, pos) >= 5))
        .expect("a second city site clear of the fixture's capitals");
    let backup = g.found_city_for(1, site, None);
    let spare = give_pad_at(&mut g, backup);
    g.players[0].explored.insert(site);
    let pad = *g.cities[&primary]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        primary,
        crate::rules::Yields {
            production: 30.0,
            ..Default::default()
        },
    );
    assert!(g.city_yields(primary).production > g.city_yields(backup).production);
    let mut ai = leader_reader();
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(primary));

    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(backup));
    let home = g.player_city_ids(0)[0];
    let spy = idle_spy(&mut g, home);
    ai.advanced_spies(&mut g, 0, &conquest_on(2));
    assert_eq!(g.spies[&spy].city, Some(backup));

    g.players[0].explored.remove(&spare);
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(other));
    g.players[0].explored.insert(spare);
    g.map.tiles.get_mut(&spare).unwrap().pillaged = true;
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(other));
    assert_eq!(
        ai.science_threats(&g, 0)[0].rival,
        1,
        "still a science threat"
    );
}

/// Live Emperor 2026-10-06: with the eventual winner's pad on the board, the
/// spy went to the pad of the rival we were fighting. Off, the base bonus
/// sits on both pads and the war plan's +180 decides; on, the leader's pad.
#[cfg(any())]
fn the_new_posting_goes_to_the_leaders_pad_not_the_war_targets() {
    let posting = |mut ai: AdvancedAi| {
        let (mut g, leader, other) = two_racers();
        let home = g.player_city_ids(0)[0];
        let spy = idle_spy(&mut g, home);
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        (g.spies[&spy].city, leader, other)
    };
    let (city, _, other) = posting(denier());
    assert_eq!(city, Some(other), "stock: the war target's pad");
    let (city, leader, _) = posting(leader_reader());
    assert_eq!(city, Some(leader), "the gene: the leader's pad");
}

/// One pad still takes one spy: with ours already bound to the leader's pad,
/// the next spy reads the stock table and the base bonus.
#[cfg(any())]
fn a_held_leader_pad_leaves_the_next_spy_to_the_stock_table() {
    let (mut g, leader, other) = two_racers();
    let home = g.player_city_ids(0)[0];
    let holder = idle_spy(&mut g, leader);
    g.spies.get_mut(&holder).unwrap().ready_turn = g.turn + 5;
    assert_eq!(
        AdvancedAi::science_denial_leader_spy_assignment_bonus(&g, 0, holder, Some(leader), leader),
        DENIAL_LEADER_SPY_ASSIGN_PRIORITY,
        "the spy that holds the posting reads its own bonus"
    );
    let spy = idle_spy(&mut g, home);
    assert_eq!(
        AdvancedAi::science_denial_leader_spy_assignment_bonus(&g, 0, spy, Some(leader), leader),
        0
    );
    assert_eq!(
        AdvancedAi::science_denial_leader_spy_assignment_bonus(&g, 0, spy, Some(leader), other),
        0,
        "no other city earns the leader's bonus"
    );
    assert_eq!(
        AdvancedAi::science_denial_leader_spy_assignment_bonus(&g, 0, spy, None, leader),
        0,
        "off, no leader and no bonus"
    );
    leader_reader().advanced_spies(&mut g, 0, &conquest_on(2));
    assert_eq!(g.spies[&spy].city, Some(other));
}

/// An idle spy in a city that is no threat's (a third seat's city with no
/// pad) leaves for the leader's free pad under the gene; off, it works where
/// it stands. A spy in a threat's city stays, since it can disrupt there.
#[cfg(any())]
fn an_idle_spy_outside_every_threat_moves_to_the_leaders_pad() {
    let stays_or_moves = |mut ai: AdvancedAi, other_races: bool| {
        let mut g = board();
        let (leader, _) = give_pad(&mut g, 1);
        let other = g.player_city_ids(2)[0];
        if other_races {
            give_pad(&mut g, 2);
        }
        for cid in [leader, other] {
            let centre = g.cities[&cid].pos;
            g.players[0].explored.insert(centre);
        }
        let spy = idle_spy(&mut g, other);
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        (
            g.spies[&spy].city,
            g.spies[&spy].mission.is_some(),
            leader,
            other,
        )
    };
    let (city, working, _, other) = stays_or_moves(denier(), false);
    assert_eq!(city, Some(other), "stock: the spy stays");
    assert!(working, "stock: and runs an operation where it stands");
    let (city, _, leader, _) = stays_or_moves(leader_reader(), false);
    assert_eq!(
        city,
        Some(leader),
        "the gene: re-posted to the leader's pad"
    );
    let (city, _, _, other) = stays_or_moves(leader_reader(), true);
    assert_eq!(city, Some(other), "a spy in a threat's city stays");
}

/// A real declaration is otherwise legal, affordable and able to reach its pad.
fn religion_denial_fixture(target: VictoryTarget) -> (Game, AdvancedAi, Pos) {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_science_denial_war();
    let (mut g, pad) = war_ready_board(&mut ai);
    let staging = g
        .wdisk(pad, 2)
        .into_iter()
        .find(|pos| {
            g.wdist(*pos, pad) == 2
                && g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
        })
        .expect("fixture has a reachable staging tile");
    g.spawn_test_unit("warrior", 0, staging);
    g.spawn_test_unit("warrior", 0, staging);
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 454.0), (1, 1236.0)]);
    (g, ai, pad)
}

#[cfg(any())]
fn spares_the_launcher_is_opt_in_in_both_controllers() {
    opt_in_off_in_both_controllers("religion-seat-spares-the-launcher", |ai| {
        ai.religion_seat_spares_the_launcher
    });
}

#[cfg(any())]
fn a_religion_seat_with_a_religion_opens_no_denial_war() {
    let (mut g, mut off, _) = religion_denial_fixture(VictoryTarget::Religion);
    g.players[0].religion = Some("Home Faith".to_string());
    let mut control = g.clone();
    assert!(off.science_denial_war_diplomacy(&mut control, 0));
    assert!(control.is_at_war(0, 1), "control opens the war");
    let (_, mut on, _) = religion_denial_fixture(VictoryTarget::Religion);
    on.enable_religion_seat_spares_the_launcher();
    assert!(!on.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    assert_eq!(on.denial_war, None);
}

#[cfg(any())]
fn a_launcher_that_already_follows_us_is_not_spared() {
    let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
    g.players[0].religion = Some("Home Faith".to_string());
    ai.enable_religion_seat_spares_the_launcher();
    assert!(ai.launcher_is_spared(&g, 0, 1), "unconverted: spared");
    std::sync::Arc::make_mut(&mut g.observed_majority_religion)
        .insert(1, "Other Faith".to_string());
    assert!(ai.launcher_is_spared(&g, 0, 1), "another faith: spared");
    std::sync::Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Home Faith".to_string());
    assert!(!ai.launcher_is_spared(&g, 0, 1), "its majority is won");
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(g.is_at_war(0, 1));
}

#[cfg(any())]
fn the_launcher_is_spared_only_by_a_religion_seat_that_owns_a_religion() {
    // No religion yet: the war opens as before.
    let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
    g.players[0].religion = None;
    ai.enable_religion_seat_spares_the_launcher();
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    // Every other target keeps its declaration.
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
    ] {
        let (mut g, mut ai, _) = religion_denial_fixture(target);
        g.players[0].religion = Some("Home Faith".to_string());
        ai.enable_religion_seat_spares_the_launcher();
        assert!(
            ai.science_denial_war_diplomacy(&mut g, 0),
            "target {target:?}"
        );
        assert!(g.is_at_war(0, 1));
    }
}

#[cfg(any())]
fn religion_denial_edge_is_opt_in_in_both_controllers() {
    opt_in_off_in_both_controllers("religion-denial-needs-the-edge", |ai| {
        ai.religion_denial_needs_the_edge
    });
}

#[cfg(any())]
fn religion_denial_edge_holds_the_weak_native_case_at_the_actual_declaration() {
    let (mut g, mut off, _) = religion_denial_fixture(VictoryTarget::Religion);
    let mut control = g.clone();
    assert!(off.science_denial_war_diplomacy(&mut control, 0));
    assert!(
        control.is_at_war(0, 1),
        "control opens the otherwise legal war"
    );
    let mut on = AdvancedAi::targeting(VictoryTarget::Religion);
    on.enable_science_denial_war();
    on.enable_religion_denial_needs_the_edge();
    assert!(!on.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    assert_eq!(on.denial_war, None);
    assert_eq!(g.players[0].counters.get("denial_wars"), None);
}

#[cfg(any())]
fn religion_denial_edge_opens_at_the_existing_launcher_threshold() {
    for (ours, opens) in [(119.99, false), (120.0, true), (120.01, true)] {
        let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
        std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, ours), (1, 100.0)]);
        ai.enable_religion_denial_needs_the_edge();
        assert_eq!(
            ai.science_denial_war_diplomacy(&mut g, 0),
            opens,
            "power {ours}"
        );
        assert_eq!(g.is_at_war(0, 1), opens);
    }
}

#[cfg(any())]
fn religion_denial_edge_leaves_the_other_targets_declarations_alone() {
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
    ] {
        let (mut g, mut ai, _) = religion_denial_fixture(target);
        ai.enable_religion_denial_needs_the_edge();
        assert!(
            ai.science_denial_war_diplomacy(&mut g, 0),
            "target {target:?}"
        );
        assert!(g.is_at_war(0, 1));
    }
}

#[cfg(any())]
fn religion_denial_edge_reads_recent_steady_power_until_it_expires() {
    let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 100.0);
    ai.enable_religion_denial_needs_the_edge();
    ai.enable_prey_reads_a_steady_power();
    ai.rival_power_seen.insert(1, vec![(g.turn - 1, 1236.0)]);
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    g.turn += super::super::one_war::PREY_POWER_MEMORY_TURNS;
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
}

#[cfg(any())]
fn religion_denial_edge_keeps_affordability_and_pad_reach_guards() {
    let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 2000.0);
    ai.enable_religion_denial_needs_the_edge();
    ai.enable_war_needs_a_treasury();
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -50.0;
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    g.players[0].gold = 5000.0;
    g.players[0].gold_per_turn = 100.0;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    assert!(
        !ai.science_denial_war_diplomacy(&mut g, 0),
        "power on the ribbon is no raider at the pad"
    );
    assert!(!g.is_at_war(0, 1));
}

#[cfg(any())]
fn religion_denial_edge_keeps_the_finish_horizon_and_own_finish_guards() {
    let (mut g, mut ai, _) = religion_denial_fixture(VictoryTarget::Religion);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 2000.0);
    ai.enable_religion_denial_needs_the_edge();
    let theirs = g.player_city_ids(1)[0];
    bank_space_progress(&mut g, 1, theirs, 0.0);
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0), "far finish");
    bank_space_progress(&mut g, 1, theirs, 1.0);
    let ours = g.player_city_ids(0)[0];
    bank_space_progress(&mut g, 0, ours, 1.0);
    assert!(
        !ai.science_denial_war_diplomacy(&mut g, 0),
        "our finish is already paid"
    );
    assert!(!g.is_at_war(0, 1));
}

#[cfg(any())]
fn religion_denial_edge_keeps_existing_war_maintenance() {
    let (mut g, mut ai, pad) = religion_denial_fixture(VictoryTarget::Religion);
    assert!(ai.science_denial_war_diplomacy(&mut g, 0));
    let war = ai.denial_war;
    ai.enable_religion_denial_needs_the_edge();
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert_eq!(
        ai.denial_war, war,
        "a weak army does not erase the running war"
    );
    assert!(g.is_at_war(0, 1));
    g.turn += g.standard_duration(RAID_PEACE_EARLIEST);
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(!ai.science_denial_war_diplomacy(&mut g, 0));
    assert!(ai.peace_offers.contains(&1), "paid raid still offers peace");
}

/// The cheap test the raid step asks first is a superset of the party: every
/// soldier the party takes passes it, a land soldier passes exactly when it
/// stands within reach of the at-war rival's explored pad, and a pad of a
/// seat we are at peace with puts no one in reach.
#[cfg(any())]
fn only_a_soldier_in_reach_of_an_enemy_pad_is_asked_for_the_raid() {
    let (mut g, pad) = raid_board();
    let ai = warrior();
    let land: Vec<Pos> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
                && g.unit_ids_at(*pos).is_empty()
        })
        .collect();
    let near = land
        .iter()
        .copied()
        .filter(|pos| g.wdist(*pos, pad) <= DENIAL_RAID_REACH)
        .take(3)
        .collect::<Vec<_>>();
    let far = land
        .iter()
        .copied()
        .filter(|pos| g.wdist(*pos, pad) > DENIAL_RAID_REACH)
        .take(3)
        .collect::<Vec<_>>();
    let mut soldiers: Vec<(u32, bool)> = Vec::new();
    for pos in near {
        soldiers.push((g.spawn_test_unit("warrior", 0, pos), true));
    }
    for pos in far {
        soldiers.push((g.spawn_test_unit("warrior", 0, pos), false));
    }
    assert!(soldiers.iter().any(|(_, near)| *near) && soldiers.iter().any(|(_, near)| !*near));
    for (uid, near) in &soldiers {
        assert_eq!(
            AdvancedAi::could_join_a_denial_raid(&g, 0, *uid),
            *near,
            "unit {uid}"
        );
    }
    for uid in ai.science_denial_raid_party(&g, 0, pad) {
        assert!(AdvancedAi::could_join_a_denial_raid(&g, 0, uid));
    }

    // At peace with the pad's owner, nobody is in reach of it.
    g.at_war.clear();
    for (uid, _) in &soldiers {
        assert!(!AdvancedAi::could_join_a_denial_raid(&g, 0, *uid));
    }
}
