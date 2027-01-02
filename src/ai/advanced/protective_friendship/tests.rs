use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::AdvancedAi;
use crate::game::{Action, Game};

#[test]
fn befriend_the_strongest_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("befriend-the-strongest", |ai| ai.befriend_the_strongest);
}

/// Three majors in contact, each with a capital; major 2 fields an army
/// so it is the strongest. The turn is one on which seat 0 asks.
fn three_majors() -> Game {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    let capital = game.cities[&game.player_city_ids(2)[0]].pos;
    for _ in 0..4 {
        game.spawn_test_unit("warrior", 2, capital);
    }
    game.turn = 30;
    game
}

#[test]
fn the_strongest_neighbour_is_offered_a_friendship_and_nothing_else() {
    let mut game = three_majors();
    assert!(game.military_power(2) > game.military_power(1));
    let mut ai = AdvancedAi::new();
    ai.propose_protective_friendship(&mut game, 0);
    assert!(game.pending_deals.is_empty(), "off, the seat asks nobody");

    ai.enable_befriend_the_strongest();
    ai.propose_protective_friendship(&mut game, 0);
    let deal = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0)
        .expect("the seat offers a friendship");
    assert_eq!(deal.to, 2, "the strongest neighbour is asked first");
    assert!(deal.friendship);
    assert!(!deal.open_borders && !deal.peace && deal.alliance.is_none());
    assert_eq!((deal.give_gold, deal.request_gold), (0.0, 0.0));

    // A deal is pending with major 2, so the next ask goes to major 1.
    game.turn += 3;
    ai.propose_protective_friendship(&mut game, 0);
    assert!(game
        .pending_deals
        .iter()
        .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship));
}

/// On a live board the host's reading of each leader decides who is
/// asked: the strongest rival, Neutral toward us, is passed over for a
/// Friendly one, and nobody is asked while nobody is Friendly.
#[test]
fn a_live_seat_asks_only_a_rival_the_host_reads_as_friendly() {
    let mut game = three_majors();
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    let attitude = |game: &mut Game, pid: usize, state: &str| {
        game.players[pid]
            .observed_diplomatic_state
            .insert(0, state.to_string());
    };
    attitude(&mut game, 2, "NEUTRAL");
    attitude(&mut game, 1, "UNFRIENDLY");
    ai.propose_protective_friendship(&mut game, 0);
    assert!(game.pending_deals.is_empty(), "no rival is Friendly");

    attitude(&mut game, 1, "FRIENDLY");
    ai.propose_protective_friendship(&mut game, 0);
    let deal = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0)
        .expect("the Friendly rival is asked");
    assert_eq!(deal.to, 1, "the Neutral strongest rival is passed over");
}

/// `friendship-ends-at-the-race`: the strongest rival, racing to a
/// Diplomatic Victory at half the points, is passed over for the next.
#[test]
fn a_rival_racing_to_win_is_not_befriended() {
    let mut game = three_majors();
    game.players[2].dvp = 10;
    let mut v1 = game.clone();
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.propose_protective_friendship(&mut v1, 0);
    assert!(
        v1.pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 2),
        "without the gene the racer is asked"
    );

    ai.enable_friendship_ends_at_the_race();
    ai.propose_protective_friendship(&mut game, 0);
    let deal = game
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0)
        .expect("another rival is asked");
    assert_eq!(deal.to, 1, "the racer is passed over");
}

/// `friendship-only-with-the-stronger`: a rival weaker than us is not
/// asked, so once the stronger one has an offer pending nobody else is.
#[test]
fn only_a_rival_at_least_as_strong_as_us_is_befriended() {
    let mut game = three_majors();
    let capital = game.cities[&game.player_city_ids(0)[0]].pos;
    for _ in 0..2 {
        game.spawn_test_unit("warrior", 0, capital);
    }
    assert!(game.military_power(0) > game.military_power(1));
    assert!(game.military_power(0) < game.military_power(2));
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_friendship_only_with_the_stronger();
    ai.propose_protective_friendship(&mut game, 0);
    assert!(game
        .pending_deals
        .iter()
        .any(|deal| deal.from == 0 && deal.to == 2 && deal.friendship));

    game.turn += 3;
    ai.propose_protective_friendship(&mut game, 0);
    assert!(
        !game.pending_deals.iter().any(|deal| deal.to == 1),
        "the weaker rival is left to the conquest"
    );
}

/// Found `faith` for `founder` and have the capitals of `followers`
/// follow it.
fn found_faith(game: &mut Game, founder: usize, faith: &str, followers: &[usize]) {
    game.players[founder].religion = Some(faith.to_string());
    for &pid in followers {
        let capital = game.player_city_ids(pid)[0];
        game.cities
            .get_mut(&capital)
            .expect("the capital stands")
            .pressure
            .insert(faith.to_string(), 100.0);
    }
}

/// The first rival seat 0 offers a friendship to this turn, if any.
fn first_offer(ai: &AdvancedAi, game: &Game) -> Option<usize> {
    let mut game = game.clone();
    ai.propose_protective_friendship(&mut game, 0);
    game.pending_deals
        .iter()
        .find(|deal| deal.from == 0 && deal.friendship)
        .map(|deal| deal.to)
}

/// `friendship-spares-the-converter`: the strongest rival founded the
/// faith most cities follow, so it is passed over for the next, whose
/// faith nobody follows yet.
#[test]
fn the_founder_whose_faith_leads_the_race_is_not_befriended() {
    let mut game = three_majors();
    found_faith(&mut game, 2, "Christianity", &[2]);
    found_faith(&mut game, 1, "Islam", &[]);
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    assert_eq!(
        first_offer(&ai, &game),
        Some(2),
        "off, the strongest is asked"
    );

    ai.enable_friendship_spares_the_converter();
    assert_eq!(
        first_offer(&ai, &game),
        Some(1),
        "the race leader is passed over for a founder nobody follows"
    );

    // Without a Religious Victory there is no faith to fight.
    game.victory_conditions.religious = false;
    assert_eq!(first_offer(&ai, &game), Some(2));
}

/// `friendship-spares-the-converter`: told its table, a rival may befriend the
/// founder that plays for Religion beside it, and still not the person.
#[test]
fn the_founder_our_own_table_plays_for_is_befriended() {
    // Default independent seats pass over the leading founder symmetrically;
    // explicit `table_has_one_faith` opts into cooperative team play.
    for (opt_in, person, asked) in [(false, 1, 1), (false, 2, 1), (true, 1, 2), (true, 2, 1)] {
        let mut game = three_majors();
        found_faith(&mut game, 2, "Christianity", &[2]);
        game.human_seats = [person].into();
        let mut ai = AdvancedAi::new();
        ai.enable_adaptive_early_victory();
        ai.enable_befriend_the_strongest();
        ai.enable_friendship_spares_the_converter();
        crate::strategies::sit_at(&mut ai, "jack:me,holy").unwrap();
        ai.choose_early_victory(&game, 0);
        if opt_in {
            ai.table_has_one_faith = true;
        }
        assert_eq!(
            first_offer(&ai, &game),
            Some(asked),
            "{opt_in} person {person}"
        );
    }
}

/// `friendship-spares-the-converter`: a trailing faith that already holds
/// a city of ours is passed over too, so with the leader also passed over
/// nobody is asked.
#[test]
fn a_founder_whose_faith_holds_our_city_is_not_befriended() {
    let mut game = three_majors();
    found_faith(&mut game, 2, "Christianity", &[1, 2]);
    found_faith(&mut game, 1, "Islam", &[0]);
    assert!(
        game.cities_following_religion(1) < game.cities_following_religion(2),
        "fixture: Islam trails"
    );
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_friendship_spares_the_converter();
    assert_eq!(first_offer(&ai, &game), None);

    // Our own founded faith is no faith to fight.
    game.players[0].religion = Some("Islam".to_string());
    game.players[1].religion = None;
    assert_eq!(first_offer(&ai, &game), Some(1));
}

#[test]
fn an_accepted_friendship_forbids_the_war_until_it_lapses() {
    let mut game = three_majors();
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.propose_protective_friendship(&mut game, 0);
    let deal = game.pending_deals[0].id;
    game.current = 2;
    game.apply(2, &Action::AcceptDeal { deal })
        .expect("the partner accepts");
    assert!(game.are_friends(0, 2));
    assert!(game.apply(2, &Action::DeclareWar { player: 0 }).is_err());

    // Nobody else to ask while the only other major is also a friend.
    game.players[0].friends_until.insert(1, game.turn + 30);
    game.players[1].friends_until.insert(0, game.turn + 30);
    game.pending_deals.clear();
    game.current = 0;
    game.turn += 3;
    ai.propose_protective_friendship(&mut game, 0);
    assert!(game.pending_deals.is_empty());
}

/// `friendship-keeps-the-peace`: a weaker rival's friendship stands at
/// turn 30 and lapses at 31, an off-cadence turn; a Science seat renews
/// it at once despite `friendship-only-with-the-stronger`, and neither a
/// seat without the gene nor a Domination seat does.
#[test]
fn a_lapsed_friendship_is_renewed_at_once_off_domination() {
    use crate::ai::advanced::VictoryTarget;
    let run = |target: VictoryTarget, gene: bool| {
        let mut game = three_majors();
        assert!(game.military_power(1) < game.military_power(2));
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_befriend_the_strongest();
        ai.enable_friendship_only_with_the_stronger();
        if gene {
            ai.enable_friendship_keeps_the_peace();
        }
        // Turn 30: the friendship with seat 1 stands until 31.
        game.players[0].friends_until.insert(1, 31);
        game.players[1].friends_until.insert(0, 31);
        ai.propose_protective_friendship(&mut game, 0);
        game.pending_deals.clear();
        // Turn 31: it lapsed, and the live mirror drops it.
        game.turn = 31;
        game.players[0].friends_until.remove(&1);
        game.players[1].friends_until.remove(&0);
        ai.propose_protective_friendship(&mut game, 0);
        game.pending_deals
            .iter()
            .find(|deal| deal.from == 0 && deal.friendship)
            .map(|deal| deal.to)
    };
    assert_eq!(
        run(VictoryTarget::Science, true),
        Some(1),
        "renewed at once"
    );
    assert_eq!(
        run(VictoryTarget::Science, false),
        None,
        "off: the cadence waits"
    );
    assert_eq!(
        run(VictoryTarget::Domination, true),
        None,
        "a Domination seat keeps the Domination filters and the cadence"
    );
}

/// `friendship-keeps-the-peace`: a lapsed friend that is held back is
/// journalled with the gate that holds it. Seat 1's friendship lapses at
/// 31 while the host reads its attitude toward us as NEUTRAL: it is not
/// renewed, and the line names the attitude; off the gene, nothing is
/// written. A host that still reads DECLARED_FRIEND is named as standing.
#[test]
fn a_lapsed_friend_held_back_is_journalled_with_its_gate() {
    use crate::ai::advanced::VictoryTarget;
    use crate::ai::Ai;
    use crate::reasoning::Journal;
    let run = |gene: bool, state: &str| {
        let mut game = three_majors();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        let journal = Journal::recording();
        ai.attach_journal(journal.handle());
        ai.enable_befriend_the_strongest();
        if gene {
            ai.enable_friendship_keeps_the_peace();
        }
        game.players[0].friends_until.insert(1, 31);
        game.players[1].friends_until.insert(0, 31);
        ai.propose_protective_friendship(&mut game, 0);
        game.pending_deals.clear();
        game.turn = 31;
        game.players[0].friends_until.remove(&1);
        game.players[1].friends_until.remove(&0);
        game.players[1]
            .observed_diplomatic_state
            .insert(0, state.to_string());
        ai.propose_protective_friendship(&mut game, 0);
        let renewed = game
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship);
        let held: Vec<String> = journal
            .since(0)
            .thoughts
            .iter()
            .filter(|thought| thought.headline.starts_with("Not renewing the friendship"))
            .map(|thought| thought.detail.clone())
            .collect();
        (renewed, held)
    };
    let (renewed, held) = run(true, "NEUTRAL");
    assert!(!renewed, "a NEUTRAL leader is not asked");
    assert_eq!(
        held.len(),
        1,
        "one line for the one lapsed friend: {held:?}"
    );
    assert!(
        held[0].contains("colder than FRIENDLY"),
        "the line names the gate: {}",
        held[0]
    );
    let (renewed, held) = run(false, "NEUTRAL");
    assert!(!renewed);
    assert!(held.is_empty(), "off, nothing is written: {held:?}");
    // The turn before the host ends the friendship it still reads
    // DECLARED_FRIEND: named as standing, not as cold.
    let (renewed, held) = run(true, "DECLARED_FRIEND");
    assert!(!renewed);
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(
        held[0].contains("still counts the friendship as standing"),
        "{}",
        held[0]
    );
}

#[test]
fn friendship_keeps_the_peace_is_opt_in() {
    opt_in_off_in_both_controllers("friendship-keeps-the-peace", |ai| {
        ai.friendship_keeps_the_peace
    });
}

/// `friendship-keeps-the-peace`: our own pending alliance proposal to the
/// lapsed friend does not hold back its renewal; a pending deal the friend
/// proposed, or one without an alliance, still does.
#[test]
fn a_pending_alliance_proposal_does_not_block_the_renewal() {
    use crate::ai::advanced::VictoryTarget;
    use crate::game::DiplomaticDeal;
    let run = |pending: Option<(usize, usize, bool)>| {
        let mut game = three_majors();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
        ai.enable_befriend_the_strongest();
        ai.enable_friendship_keeps_the_peace();
        game.players[0].friends_until.insert(1, 31);
        game.players[1].friends_until.insert(0, 31);
        ai.propose_protective_friendship(&mut game, 0);
        game.pending_deals.clear();
        game.turn = 31;
        game.players[0].friends_until.remove(&1);
        game.players[1].friends_until.remove(&0);
        if let Some((from, to, alliance)) = pending {
            let id = game.next_id;
            game.next_id += 1;
            game.pending_deals.push(DiplomaticDeal {
                id,
                from,
                to,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                // An alliance proposal bundles the friendship, as the
                // alliance desk's does; the other pending deal is a
                // passage sale, which carries neither.
                open_borders: !alliance,
                friendship: alliance,
                peace: false,
                alliance: alliance.then(|| "research".to_string()),
                joint_war_target: None,
                promise: None,
                demand: false,
                trade: None,
                expires: game.turn + 10,
            });
        }
        ai.propose_protective_friendship(&mut game, 0);
        game.pending_deals.iter().any(|deal| {
            deal.from == 0 && deal.to == 1 && deal.friendship && deal.alliance.is_none()
        })
    };
    assert!(run(None), "the renewal, as before");
    assert!(
        run(Some((0, 1, true))),
        "our own pending alliance proposal does not hold it back"
    );
    assert!(
        !run(Some((1, 0, true))),
        "a deal the friend proposed still does"
    );
    assert!(
        !run(Some((0, 1, false))),
        "nor does a pending deal without an alliance (a passage sale)"
    );
}

/// An active `city_campaign` plan bars both offering and accepting a
/// friendship or alliance with that campaign's target, while leaving other
/// rivals untouched.
#[test]
fn an_active_city_campaign_bars_friendship_offers_and_accepts() {
    use crate::ai::advanced::city_campaign::CampaignPlan;
    use crate::ai::advanced::{GrandStrategy, StrategicPlan};
    use crate::game::DiplomaticDeal;

    let mut game = three_majors();
    let target_city = game.player_city_ids(2)[0];
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_city_campaign_3();
    ai.campaign = Some(CampaignPlan {
        target: 2,
        cities: vec![target_city],
        requirement: 40.0,
        bodies: 3,
        planned: game.turn,
        declared: None,
        taken: 0,
    });

    // Outgoing: strongest rival (2) is skipped in favour of rival 1.
    ai.propose_protective_friendship(&mut game, 0);
    assert!(
        !game
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 2 && deal.friendship),
        "never offer friendship to the active campaign target"
    );
    assert!(
        game.pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship),
        "other rivals stay eligible"
    );

    // Incoming: refuse a friendship from the active campaign target even
    // when the strategic plan is still Expansion.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    let incoming = DiplomaticDeal {
        id: 1,
        from: 2,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: game.turn + 5,
    };
    assert_eq!(ai.incoming_deal_value(&game, 0, &incoming, &plan), -1_000.0);
}

/// Where taking every capital is the only victory, a friendship keeps us from
/// it: neither offered nor accepted, and no alliance either.
#[test]
fn nobody_is_befriended_where_only_conquest_wins() {
    use crate::ai::advanced::{GrandStrategy, StrategicPlan};
    use crate::game::{DiplomaticDeal, VictoryConditions};

    let mut open = three_majors();
    open.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    let mut conquest = open.clone();
    conquest.victory_conditions = VictoryConditions::parse("domination").unwrap();
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_adaptive_early_victory();
    assert_eq!(first_offer(&ai, &open), Some(2));
    assert_eq!(first_offer(&ai, &conquest), None);

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: open.turn,
    };
    for alliance in [None, Some("military".to_string())] {
        let offer = DiplomaticDeal {
            id: 0,
            from: 1,
            to: 0,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance,
            joint_war_target: None,
            promise: None,
            demand: false,
            trade: None,
            expires: open.turn + 10,
        };
        assert!(ai.incoming_deal_value(&open, 0, &offer, &plan) > 0.0);
        assert!(ai.incoming_deal_value(&conquest, 0, &offer, &plan) < 0.0);
    }
}

/// Signing with just one member of the opposing team would bind both
/// armies, including the one at the other end of the front.
#[test]
fn a_friendship_must_leave_the_team_a_front_to_fight_on() {
    let mut g = three_majors();
    g.players[0].team = Some(7);
    g.players[1].team = Some(7);
    g.players[2].team = Some(9);
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    assert_eq!(first_offer(&ai, &g), Some(2));

    let mut bound = g.clone();
    ai.propose_protective_friendship(&mut bound, 0);
    let deal = bound.pending_deals[0].id;
    bound.current = 2;
    bound.apply(2, &Action::AcceptDeal { deal }).unwrap();
    bound.current = 1;
    assert!(bound.apply(1, &Action::DeclareWar { player: 2 }).is_err());

    ai.enable_adaptive_early_victory();
    assert_eq!(first_offer(&ai, &g.player_decision_view(0)), None);
    assert!(!ai.only_opposing_team(&g, 0, 1));
    let mut war = g.clone();
    war.current = 1;
    war.apply(1, &Action::DeclareWar { player: 2 }).unwrap();
    assert!(war.is_at_war(0, 2));

    g.victory_conditions.domination = false;
    assert_eq!(first_offer(&ai, &g), Some(2));
    g.victory_conditions.domination = true;
    g.players[1].team = Some(8);
    assert_eq!(first_offer(&ai, &g), Some(2));
}

#[test]
fn the_other_team_cannot_buy_a_pact_but_can_still_trade() {
    use crate::ai::advanced::{GrandStrategy, StrategicPlan};
    use crate::game::DiplomaticDeal;

    let mut g = Game::new_full(5, 44, 26, 7_931, 250, 0, false);
    for (pid, team) in [3, 3, 6, 6, 9].into_iter().enumerate() {
        g.players[pid].team = Some(team);
    }
    for other in [1, 2, 3] {
        g.record_contact(0, other);
    }
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let mut offer = DiplomaticDeal {
        id: 0,
        from: 2,
        to: 0,
        give_gold: 50.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 10,
    };
    let value = |game: &Game, deal: &DiplomaticDeal| ai.incoming_deal_value(game, 0, deal, &plan);
    assert!(value(&g, &offer) > 0.0);
    offer.friendship = true;
    assert!(value(&g, &offer) < 0.0);
    offer.alliance = Some("military".into());
    assert!(value(&g, &offer) < 0.0);
    offer.from = 1;
    assert!(value(&g, &offer) > 0.0);

    offer.from = 3;
    assert!(value(&g, &offer) < 0.0);
    g.record_contact(0, 4);
    assert!(value(&g, &offer) > 0.0, "a second front is possible");
}

#[test]
fn large_nobarb_peaceful_seats_befriend_weaker_rivals_despite_stronger_only_gene_with_parity() {
    use crate::ai::advanced::VictoryTarget;

    let mut g = Game::new_full(6, 74, 46, 7_935, 250, 0, false);
    g.barb_pid = None;
    g.units.clear();
    g.record_contact(0, 1);
    g.spawn_test_unit("knight", 0, (10, 10));
    g.spawn_test_unit("knight", 0, (11, 10));
    g.spawn_test_unit("warrior", 1, (20, 10));
    assert!(g.military_power(1) < g.military_power(0));
    g.turn = 30;
    g.current = 0;

    // Peaceful Culture seat on large No-Barbarians board offers friendship
    // to a weaker neighbor even with `friendship-only-with-the-stronger` ON.
    let mut cul = AdvancedAi::targeting(VictoryTarget::Culture);
    cul.enable_befriend_the_strongest();
    cul.enable_friendship_only_with_the_stronger();
    let mut live_g = g.clone();
    cul.propose_protective_friendship(&mut live_g, 0);
    assert!(
        live_g
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship),
        "large No-Barbarians Culture seat befriends peaceful weaker rival"
    );

    // Domination seat still blocks weaker rivals.
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_befriend_the_strongest();
    dom.enable_friendship_only_with_the_stronger();
    let mut dom_g = g.clone();
    dom.propose_protective_friendship(&mut dom_g, 0);
    assert!(dom_g.pending_deals.is_empty());

    // Frozen rival and Barbarian-on board keep the stronger-only block.
    let mut frozen = cul.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g.clone();
    frozen.propose_protective_friendship(&mut frozen_g, 0);
    assert!(frozen_g.pending_deals.is_empty());

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    cul.propose_protective_friendship(&mut with_barbs, 0);
    assert!(with_barbs.pending_deals.is_empty());

    // Without explicit opt-in flags, large No-Barbarians planning seats
    // auto-arm protective friendships, and a Domination seat in Recovery or
    // answering Science can also befriend a weaker neighbor.
    let plain_sci = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!plain_sci.befriend_the_strongest);
    let mut plain_g = g.clone();
    plain_sci.propose_protective_friendship(&mut plain_g, 0);
    assert!(
        plain_g
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship),
        "large No-Barbarians Science seat auto-arms protective friendships"
    );

    let mut dom_rec = AdvancedAi::targeting(VictoryTarget::Domination);
    dom_rec.enable_friendship_only_with_the_stronger();
    dom_rec.plan = Some(crate::ai::StrategicPlan {
        strategy: crate::ai::GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    });
    let mut dom_rec_g = g.clone();
    dom_rec.propose_protective_friendship(&mut dom_rec_g, 0);
    assert!(
        dom_rec_g
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship),
        "Domination seat in Recovery befriends a weaker neighbor on large No-Barbarians board"
    );

    let mut frozen_plain = plain_sci;
    frozen_plain.set_rival_rules_frozen();
    let mut frozen_plain_g = g.clone();
    frozen_plain.propose_protective_friendship(&mut frozen_plain_g, 0);
    assert!(frozen_plain_g.pending_deals.is_empty());
}

#[test]
fn large_nobarb_peaceful_seats_use_every_turn_cadence_and_befriend_unactionable_non_culture_racers()
{
    use crate::ai::advanced::VictoryTarget;

    let mut g = Game::new_full(6, 74, 46, 7_936, 250, 0, false);
    g.barb_pid = None;
    g.units.clear();
    g.record_contact(0, 1);
    // Rival 1 is stronger than seat 0 (cannot clear 1.2x launcher bar) and has
    // crossed the 45% race ceiling without being an urgent victory threat
    // (10/20 DVP -> 50% Diplomacy progress, non-Culture, not yet urgent).
    g.spawn_test_unit("warrior", 0, (10, 10));
    g.spawn_test_unit("knight", 1, (20, 10));
    g.spawn_test_unit("knight", 1, (21, 10));
    g.players[1].dvp = 10;
    // Off the 3-turn cadence (`31 % 3 != 0`).
    g.turn = 31;
    g.current = 0;

    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_befriend_the_strongest();
    sci.enable_friendship_ends_at_the_race();
    assert!(sci.friend_is_racing(&g, 1));
    assert!(!sci.urgent_victory_threat(&g, 1));

    let mut live_g = g.clone();
    sci.propose_protective_friendship(&mut live_g, 0);
    assert!(
        live_g
            .pending_deals
            .iter()
            .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship),
        "large No-Barbarians peaceful seat asks off-cadence and befriends stronger non-urgent Science racer"
    );

    // Frozen rival and Barbarian-active board keep both the 3-turn cadence and
    // the 45% race ceiling block.
    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g.clone();
    frozen_g.turn = 30;
    frozen.propose_protective_friendship(&mut frozen_g, 0);
    assert!(frozen_g.pending_deals.is_empty());

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    with_barbs.turn = 30;
    sci.propose_protective_friendship(&mut with_barbs, 0);
    assert!(with_barbs.pending_deals.is_empty());

    // Domination seat still withholds friendship from a racing rival.
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_befriend_the_strongest();
    dom.enable_friendship_ends_at_the_race();
    let mut dom_g = g.clone();
    dom_g.turn = 30;
    dom.propose_protective_friendship(&mut dom_g, 0);
    assert!(dom_g.pending_deals.is_empty());
}
