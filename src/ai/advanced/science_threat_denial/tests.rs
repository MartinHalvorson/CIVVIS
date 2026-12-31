use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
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
        // A treasury counts toward military power
        // (`MILITARY_TREASURY_SHARE`): enough for the deal, under the
        // powers each test pins.
        g.players[pid].gold = 300.0;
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
    }
}

/// Rungs 1 and 2: `science-threat-denial` alone.
fn denier() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_threat_denial();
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

// ---- the threat model ----------------------------------------------------

#[test]
fn a_pad_or_a_landed_project_makes_a_rival_a_threat_and_the_guards_hold() {
    let mut g = board();
    let ai = denier();
    // The ranking that does not name the pad to aim at is the same ranking.
    let ranked_alike = |g: &Game| {
        let told = |threats: Vec<ScienceThreat>| -> Vec<(usize, usize, bool)> {
            (threats.iter())
                .map(|threat| (threat.rival, threat.stages, threat.pad.is_some()))
                .collect()
        };
        assert_eq!(
            told(ai.science_threats_ranked(g, 0)),
            told(ai.science_threats(g, 0))
        );
    };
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
    ranked_alike(&g);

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
    ranked_alike(&g);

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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
#[test]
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

#[test]
fn science_denounce_names_the_leader_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "science-denounce-names-the-leader",
        |ai| ai.science_denounce_names_the_leader,
    );
}

/// `science-denounce-waits-for-the-race`: a technology lead alone admits a
/// threat but no denunciation; a pad we have seen does.
#[test]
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

#[test]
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

#[test]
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

#[test]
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
#[test]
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
#[test]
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

// ---- rung 4: the war -----------------------------------------------------

// ---- the off path --------------------------------------------------------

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

#[test]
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

#[test]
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

/// Whether there is a pad, and who threatens us with one, is told without naming the best:
/// it must be the answer the best pad gives.
fn assert_any_pad_tells_what_the_best_does(ai: &AdvancedAi, g: &Game) {
    let mut threats: Vec<usize> = (ai.science_threats(g, 0).iter())
        .map(|threat| threat.rival)
        .collect();
    threats.sort_unstable();
    assert_eq!(
        ai.science_threat_seats(g, 0)
            .into_iter()
            .collect::<Vec<_>>(),
        threats
    );
    let stands = |pad: Pos| g.map.get(pad).is_some_and(|tile| !tile.pillaged);
    for rival in 1..g.players.len() {
        let best = AdvancedAi::science_denial_pad(g, 0, rival);
        let known: Vec<_> = AdvancedAi::known_pads(g, 0, rival).collect();
        assert_eq!(best.is_some(), !known.is_empty(), "rival {rival}");
        assert_eq!(
            best.is_some_and(|(_, pad)| stands(pad)),
            known.iter().any(|(_, pad)| stands(*pad)),
            "rival {rival}"
        );
    }
}

#[test]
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
    assert_eq!(AdvancedAi::known_pads(&g, 0, 1).count(), 2);
    assert_any_pad_tells_what_the_best_does(&ai, &g);

    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(backup));
    assert_any_pad_tells_what_the_best_does(&ai, &g);
    let home = g.player_city_ids(0)[0];
    let spy = idle_spy(&mut g, home);
    ai.advanced_spies(&mut g, 0, &conquest_on(2));
    assert_eq!(g.spies[&spy].city, Some(backup));

    g.players[0].explored.remove(&spare);
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(other));
    assert_any_pad_tells_what_the_best_does(&ai, &g);
    g.players[0].explored.insert(spare);
    g.map.tiles.get_mut(&spare).unwrap().pillaged = true;
    assert_eq!(ai.science_denial_leading_pad_city(&g, 0), Some(other));
    assert_any_pad_tells_what_the_best_does(&ai, &g);
    assert_eq!(
        ai.science_threats(&g, 0)[0].rival,
        1,
        "still a science threat"
    );
}

/// Live Emperor 2026-10-06: with the eventual winner's pad on the board, the
/// spy went to the pad of the rival we were fighting. Off, the base bonus
/// sits on both pads and the war plan's +180 decides; on, the leader's pad.
#[test]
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
#[test]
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
#[test]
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
