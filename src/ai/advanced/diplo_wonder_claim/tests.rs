use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};
use crate::game::CongressEffect;

/// The Mahabodhi Temple (two points) a Diplomatic seat can finish, with
/// most of its cost already in so the 30-turn bar is about the claim, not
/// the fixture's Production.
fn mahabodhi_board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the Mahabodhi Temple is producible");
    let cost = game.item_cost_for_city(0, city, &item);
    let key = Game::item_progress_key(&item);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, cost * 0.95);
    (game, city, item)
}

#[test]
fn a_diplomatic_seat_claims_a_diplomatic_point_wonder() {
    let (game, city, mahabodhi) = mahabodhi_board();
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assert!(
        seat.diplo_wonder_item(&game, 0, city, &plan).is_none(),
        "off: nothing"
    );
    seat.enable_diplo_seat_wonder_claim();
    let (item, points, turns) = seat
        .diplo_wonder_item(&game, 0, city, &plan)
        .expect("the Diplomatic seat wants the Mahabodhi Temple");
    assert_eq!(item, mahabodhi);
    assert_eq!(points, 2.0);
    assert!(turns <= DIPLO_WONDER_MAX_TURNS);

    let mut claimed = game.clone();
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert_eq!(claimed.cities[&city].queue.first(), Some(&mahabodhi));
    assert!(seat.diplo_wonder_holds(&claimed, 0, city, &plan, &mahabodhi));
    // One lane: with a Diplomatic-point wonder at a head, nothing more.
    let before = claimed.clone();
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    for cid in claimed.player_city_ids(0) {
        assert_eq!(
            claimed.cities[&cid].queue.first(),
            before.cities[&cid].queue.first()
        );
    }

    // Another lane: nothing, and nothing held.
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_diplo_seat_wonder_claim();
    assert!(culture.diplo_wonder_item(&game, 0, city, &plan).is_none());
    assert!(!culture.diplo_wonder_holds(&claimed, 0, city, &plan, &mahabodhi));

    // A threatened city does not claim.
    let threatened = StrategicPlan {
        threatened_city: Some(city),
        ..plan.clone()
    };
    assert!(seat
        .diplo_wonder_item(&game, 0, city, &threatened)
        .is_none());

    // A lost lane releases it.
    let mut lost = seat.clone();
    lost.lane_lost = true;
    assert!(lost.diplo_wonder_item(&game, 0, city, &plan).is_none());
}

/// A wonder that pays no Diplomatic points is not this gene's.
/// `science-seat-builds-the-statue`: a Science seat under the tag passes over
/// a lesser wonder, and its claim survives a lost Science race. The Statue's
/// four points clear the bar; two do not.
#[test]
fn a_science_seat_claims_only_the_four_point_wonder() {
    let (game, city, _) = mahabodhi_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_diplo_seat_wonder_claim();
    assert!(!seat.diplo_wonder_claim_on(&game), "off without the tag");
    seat.enable_science_seat_builds_the_statue();
    seat.lane_lost = true;
    assert!(
        seat.diplo_wonder_claim_on(&game),
        "a lost race keeps the claim"
    );
    assert!(
        seat.diplo_wonder_item(&game, 0, city, &plan).is_none(),
        "the Mahabodhi Temple's two points stay with the science race"
    );
    assert!(seat.diplo_wonder_worth_it(&game, SCIENCE_SEAT_WONDER_POINTS));
    assert!(!seat.diplo_wonder_worth_it(&game, SCIENCE_SEAT_WONDER_POINTS - 1.0));

    let mut diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplomat.enable_diplo_seat_wonder_claim();
    assert!(
        diplomat.diplo_wonder_worth_it(&game, 1.0),
        "a Diplomacy seat still takes the Potala"
    );
    diplomat.lane_lost = true;
    assert!(
        !diplomat.diplo_wonder_claim_on(&game),
        "a Diplomacy seat's lost lane still stops it"
    );
}

/// Close to twenty points a Science, Culture or Religious seat takes a wonder
/// worth one or two of them, if it can finish it soon.
#[test]
fn a_seat_near_twenty_points_claims_a_lesser_wonder() {
    let (mut game, city, mahabodhi) = mahabodhi_board();
    game.turn = game.standard_duration(200);
    for (target, strategy) in [
        (VictoryTarget::Science, GrandStrategy::Science),
        (VictoryTarget::Culture, GrandStrategy::Culture),
        (VictoryTarget::Religion, GrandStrategy::Religion),
    ] {
        let plan = wonder_plan(strategy, game.turn);
        let mut seat = AdvancedAi::targeting(target);
        seat.enable_diplo_seat_wonder_claim();
        seat.enable_diplo_seat_statue_harbor_2();
        game.players[0].dvp = LESSER_WONDER_FROM_POINTS - 1;
        assert!(seat.diplo_wonder_item(&game, 0, city, &plan).is_none());

        game.players[0].dvp = LESSER_WONDER_FROM_POINTS;
        let mut claimed = game.clone();
        seat.claim_diplo_wonder(&mut claimed, 0, &plan);
        assert_eq!(claimed.cities[&city].queue.first(), Some(&mahabodhi));
        assert!(seat.diplo_wonder_holds(&claimed, 0, city, &plan, &mahabodhi));

        // A slow one is left, and so is any with the victory switched off.
        let mut slow = game.clone();
        let cost = slow.item_cost_for_city(0, city, &mahabodhi);
        let production = slow.city_yields(city).production.max(0.5);
        let key = Game::item_progress_key(&mahabodhi);
        let left = production * (LESSER_WONDER_MAX_TURNS + 1.0);
        assert!(left < cost, "fixture: the cost covers sixteen turns");
        let progress = &mut slow.cities.get_mut(&city).unwrap().production_progress;
        progress.insert(key, cost - left);
        assert!(seat.diplo_wonder_item(&slow, 0, city, &plan).is_none());
        let mut off = game.clone();
        off.victory_conditions.diplomatic = false;
        assert!(!seat.lesser_wonder_counts(&off, 0, 1.0));
    }
}

/// A lesser wonder at the head of one city's queue does not keep the Statue of
/// Liberty waiting; the Statue itself, or a second lesser wonder, still does.
#[test]
fn a_lesser_wonder_does_not_keep_the_statue_waiting() {
    let (mut game, city, statue, _, _) = rear_statue();
    game.at_war.clear();
    let other = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != city)
        .expect("fixture: a second city");
    let pos = game.cities[&other].pos;
    let potala = Item::Wonder {
        wonder: crate::name!("potala_palace"),
        pos,
    };
    game.cities.get_mut(&other).unwrap().queue = vec![potala.clone()];
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_harbor_2();
    game.players[0].dvp = LESSER_WONDER_FROM_POINTS;
    seat.claim_diplo_wonder(&mut game, 0, &plan);
    assert!(game.cities[&city]
        .queue
        .first()
        .is_some_and(|head| same_wonder(head, &statue)));
    assert_eq!(game.cities[&other].queue.first(), Some(&potala));
}

/// `religion-seat-claims-the-mahabodhi`: a Religious seat's claim takes the
/// Mahabodhi Temple, with the Statue's gene or without it, and nothing else
/// changes: off, another target, or no base claim, and it is not claimed.
#[test]
fn a_religious_seat_claims_the_mahabodhi_for_its_apostles() {
    let (game, city, mahabodhi) = mahabodhi_board();
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_diplo_seat_wonder_claim();
    assert!(
        seat.diplo_wonder_item(&game, 0, city, &plan).is_none(),
        "off: nothing"
    );
    seat.enable_culture_and_religion_build_the_statue();
    assert!(
        seat.diplo_wonder_item(&game, 0, city, &plan).is_none(),
        "the Statue's gene alone passes over the two points"
    );
    seat.enable_religion_seat_claims_the_mahabodhi();
    let (item, points, turns) = seat
        .diplo_wonder_item(&game, 0, city, &plan)
        .expect("the Religious seat wants the Mahabodhi Temple");
    assert_eq!(item, mahabodhi);
    assert_eq!(points, 2.0);
    assert!(turns <= DIPLO_WONDER_MAX_TURNS);

    // The gene alone arms the claim, for the Mahabodhi Temple.
    let mut alone = AdvancedAi::targeting(VictoryTarget::Religion);
    alone.enable_diplo_seat_wonder_claim();
    alone.enable_religion_seat_claims_the_mahabodhi();
    assert!(alone.diplo_wonder_claim_on(&game));
    let mut claimed = game.clone();
    alone.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert_eq!(claimed.cities[&city].queue.first(), Some(&mahabodhi));
    assert!(alone.diplo_wonder_holds(&claimed, 0, city, &plan, &mahabodhi));

    // Another target, or no base claim: nothing.
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_diplo_seat_wonder_claim();
    science.enable_science_seat_builds_the_statue();
    science.enable_religion_seat_claims_the_mahabodhi();
    assert!(science.diplo_wonder_item(&game, 0, city, &plan).is_none());
    let mut bare = AdvancedAi::targeting(VictoryTarget::Religion);
    bare.enable_religion_seat_claims_the_mahabodhi();
    assert!(!bare.diplo_wonder_claim_on(&game));
    assert!(bare.diplo_wonder_item(&game, 0, city, &plan).is_none());
}

#[test]
fn a_wonder_without_points_is_not_claimed() {
    let (game, city) = strategic_wonder_fixture(6_404, "pyramids");
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_wonder_claim();
    if let Some((item, points, _)) = seat.diplo_wonder_item(&game, 0, city, &plan) {
        assert!(points > 0.0, "{item:?}");
        assert!(!matches!(&item, Item::Wonder { wonder, .. } if *wonder == "pyramids"));
    }
}

/// The soonest finish ranks ahead of the most Production: a city with the
/// wonder half built finishes first even with less Production.
#[test]
fn the_soonest_finish_claims_ahead_of_the_strongest_city() {
    // (points, turns, production, city)
    let strong_fresh = (4.0, 25.0, 50.0, 7);
    let weaker_sooner = (4.0, 14.0, 30.0, 9);
    assert!(diplo_wonder_ranks_before(weaker_sooner, strong_fresh));
    assert!(!diplo_wonder_ranks_before(strong_fresh, weaker_sooner));
    // Points still come first: a two-point wonder sooner loses to four later.
    let mahabodhi_sooner = (2.0, 5.0, 60.0, 3);
    assert!(diplo_wonder_ranks_before(strong_fresh, mahabodhi_sooner));
    // Equal finish: the stronger city, then the lower id.
    assert!(diplo_wonder_ranks_before(
        (4.0, 14.0, 40.0, 9),
        (4.0, 14.0, 30.0, 2)
    ));
    assert!(diplo_wonder_ranks_before(
        (4.0, 14.0, 30.0, 2),
        (4.0, 14.0, 30.0, 9)
    ));
}

#[test]
fn four_points_cannot_take_a_queue_in_a_game_without_diplomatic_victory() {
    let (mut game, city, wonder) = finisher_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
    ] {
        let mut seat = AdvancedAi::targeting(target);
        seat.enable_diplo_seat_wonder_claim();
        seat.enable_science_seat_builds_the_statue();
        seat.enable_culture_and_religion_build_the_statue();
        game.victory_conditions.diplomatic = true;
        assert!(seat.diplo_wonder_claim_on(&game), "{target:?}");
        assert!(seat.diplo_wonder_worth_it(&game, 4.0));
        game.victory_conditions.diplomatic = false;
        assert!(!seat.diplo_wonder_claim_on(&game), "{target:?}");
        assert!(!seat.diplo_wonder_holds(&game, 0, city, &plan, &wonder));
        assert!(seat.diplo_wonder_item(&game, 0, city, &plan).is_none());
        let mut untouched = game.clone();
        seat.claim_diplo_wonder(&mut untouched, 0, &plan);
        assert_eq!(untouched.cities[&city].queue, game.cities[&city].queue);
    }
}

#[test]
fn the_apostles_still_matter_without_a_diplomatic_victory() {
    let (mut game, city, temple) = mahabodhi_board();
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_religion_seat_claims_the_mahabodhi();
    seat.enable_culture_and_religion_build_the_statue();
    seat.enable_diplo_seat_statue_is_the_finisher();
    game.victory_conditions.diplomatic = false;
    assert!(seat.diplo_wonder_claim_on(&game));
    assert!(!seat.diplo_wonder_wanted(&game, &crate::name!("statue_of_liberty"), 4.0));
    assert!(!seat.diplo_finisher_on(&game));
    seat.claim_diplo_wonder(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&temple));
    assert!(seat.diplo_wonder_holds(&game, 0, city, &plan, &temple));
}

/// The host offers the Statue in one of three cities while another is
/// threatened. Johannesburg's first quote on 171031Z was 23 turns at 18.
fn rear_statue() -> (Game, u32, Item, AdvancedAi, StrategicPlan) {
    let (mut g, city) = strategic_wonder_fixture(6_401, STATUE_OF_LIBERTY);
    let pos = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != g.cities[&city].pos && g.map.tiles[p].district.is_none())
        .unwrap();
    let wonder = crate::name!("statue_of_liberty");
    let item = Item::Wonder { wonder, pos };
    std::sync::Arc::make_mut(&mut g.host_wonder_sites)
        .entry(city)
        .or_default()
        .entry(wonder)
        .or_default()
        .insert(pos);
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: Some(620.0),
                turns: Some(23.0),
            },
        );
    g.turn = 176;
    g.players[0].dvp = 18;
    g.at_war.insert((0, 1));
    let mut plan = wonder_plan(GrandStrategy::Diplomacy, g.turn);
    plan.threatened_city = g.player_city_ids(0).into_iter().find(|cid| *cid != city);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_statue_claim_counts_to_twenty();
    (g, city, item, ai, plan)
}

/// A Religious seat on the Statue's road (`diplo-seat-statue-harbor-2`) claims
/// and holds the Statue beside the Mahabodhi Temple. Until 2026-12-17 the
/// temple's rule dropped it: the seat built the Harbor and took Civil
/// Engineering, then left the Statue to a rival (ours in 17 of 200 Deity
/// games, a rival's in 120).
#[test]
fn a_religious_seat_on_the_statues_road_claims_the_statue_beside_the_temple() {
    let (mut game, city, statue, _, _) = rear_statue();
    game.at_war.clear();
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_religion_seat_claims_the_mahabodhi();
    assert!(
        !seat.diplo_wonder_wanted(&game, &crate::name!("statue_of_liberty"), 4.0),
        "the temple's gene alone leaves the Statue"
    );
    assert!(!seat.diplo_wonder_holds(&game, 0, city, &plan, &statue));
    seat.enable_diplo_seat_statue_harbor_2();
    assert!(seat.diplo_wonder_wanted(&game, &crate::name!("statue_of_liberty"), 4.0));
    assert!(seat.diplo_wonder_wanted(&game, &crate::name!("mahabodhi_temple"), 2.0));
    assert!(seat.diplo_wonder_holds(&game, 0, city, &plan, &statue));
    seat.claim_diplo_wonder(&mut game, 0, &plan);
    assert!(matches!(
        game.cities[&city].queue.first(),
        Some(Item::Wonder { wonder, .. }) if wonder == "statue_of_liberty"
    ));
    game.turn = 1;
    assert!(
        !seat.diplo_wonder_wanted(&game, &crate::name!("statue_of_liberty"), 4.0),
        "before its turn the Statue stays with the other lanes"
    );
}

/// The Mahabodhi board with the wonder raised to the Statue of Liberty's four
/// points and all but a sliver of its cost in: a finisher at its last turn.
fn finisher_board() -> (Game, u32, Item) {
    let (mut game, city, item) = mahabodhi_board();
    game.edit_rules()
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    let cost = game.item_cost_for_city(0, city, &item);
    let key = Game::item_progress_key(&item);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, cost - 0.25);
    (game, city, item)
}

fn finisher_seat() -> AdvancedAi {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_is_the_finisher();
    seat
}

#[test]
fn diplo_seat_statue_is_the_finisher_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "diplo-seat-statue-is-the-finisher",
        |ai| ai.diplo_seat_statue_is_the_finisher,
    );
}

/// `diplo-seat-statue-is-the-finisher`: at twelve points a four-point wonder
/// one turn from done is held: not offered by the claim, not kept at a head, and
/// replaced there by the last writer. At sixteen it is the win: nothing is
/// held, and the last writer puts it back at the head. Without the tag the
/// claim takes it and keeps it, as before.
#[test]
fn a_finisher_at_its_last_turn_waits_for_the_points_that_win() {
    let (mut game, city, statue) = finisher_board();
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    game.players[0].dvp = 12;

    // Without the tag: claimed and kept.
    let mut plain = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    plain.enable_diplo_seat_wonder_claim();
    assert_eq!(plain.diplo_finisher_held(&game, 0, city), None);
    let mut claimed = game.clone();
    plain.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert_eq!(claimed.cities[&city].queue.first(), Some(&statue));
    assert!(plain.diplo_wonder_holds(&claimed, 0, city, &plan, &statue));
    plain.hold_the_diplo_finisher(&mut claimed, 0);
    assert_eq!(claimed.cities[&city].queue.first(), Some(&statue));

    // With it, at twelve points: held.
    let mut seat = finisher_seat();
    assert_eq!(
        seat.diplo_finisher_held(&game, 0, city),
        Some(statue.clone())
    );
    assert!(
        !seat.diplo_wonder_holds(&claimed, 0, city, &plan, &statue),
        "a held finisher at a head is not kept there"
    );
    let mut held = game.clone();
    assert!(
        !matches!(seat.diplo_wonder_item(&held, 0, city, &plan), Some((item, _, _)) if item == statue),
        "the claim does not offer a held finisher"
    );
    seat.claim_diplo_wonder(&mut held, 0, &plan);
    assert_ne!(held.cities[&city].queue.first(), Some(&statue));
    // Already at the head (the host was building it): the last writer of the
    // turn builds something else there, and the wonder keeps its progress.
    let mut at_head = claimed.clone();
    seat.hold_the_diplo_finisher(&mut at_head, 0);
    let head = at_head.cities[&city].queue.first().cloned();
    assert!(head.is_some(), "the city is not left idle");
    assert_ne!(head.as_ref(), Some(&statue));
    assert!(!matches!(head, Some(Item::Wonder { .. })));
    assert_eq!(
        seat.diplo_finisher_held(&at_head, 0, city),
        Some(statue.clone()),
        "still one turn from done"
    );

    // Sixteen points: the four make twenty. Nothing is held, and the last
    // writer puts the wonder at the head over whatever stands there.
    at_head.players[0].dvp = 16;
    assert_eq!(seat.diplo_finisher_held(&at_head, 0, city), None);
    seat.hold_the_diplo_finisher(&mut at_head, 0);
    assert_eq!(at_head.cities[&city].queue.first(), Some(&statue));
    assert!(seat.diplo_wonder_holds(&at_head, 0, city, &plan, &statue));
}

#[test]
fn a_threatened_finisher_cash_in_leaves_a_one_turn_defender_in_place() {
    let (mut g, city, finisher) = finisher_board();
    // Test what the queue writer may release after the military assessment
    // names this city. The shared wonder fixture has three close cities, so
    // a nearby tank column does not uniquely identify the one in danger.
    let defender = Item::Unit {
        unit: crate::name!("warrior"),
    };
    g.apply(
        0,
        &Action::Produce {
            city,
            item: defender.clone(),
        },
    )
    .expect("the fixture may train its defender");
    let cost = g.item_cost_for_city(0, city, &defender);
    g.cities.get_mut(&city).unwrap().production = cost - 0.25;
    assert!(!AdvancedAi::diplo_finisher_release_at_risk(
        &g,
        0,
        city,
        &finisher,
        Some(city)
    ));
    assert_eq!(g.cities[&city].queue.first(), Some(&defender));

    // A fresh military queue cannot complete before the banked wonder.
    g.cities.get_mut(&city).unwrap().production = 0.0;
    assert!(AdvancedAi::diplo_finisher_release_at_risk(
        &g,
        0,
        city,
        &finisher,
        Some(city)
    ));
    assert!(!AdvancedAi::diplo_finisher_release_at_risk(
        &g, 0, city, &finisher, None
    ));
}

#[test]
fn a_second_siege_can_cost_the_banked_statue_even_when_the_first_is_worse() {
    let (mut g, city, finisher) = finisher_board_with_a_session_in(3);
    let mut seat = finisher_seat();
    g.players[0].dvp = 12;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let home = g.cities[&city].pos;
    let other = g
        .player_city_ids(0)
        .into_iter()
        .map(|cid| g.cities[&cid].pos)
        .max_by_key(|pos| g.wdist(home, *pos))
        .unwrap();
    let besiege = |g: &mut Game, target, count| {
        let positions: Vec<_> = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| g.wdist(*pos, target) == 1)
            .take(count)
            .collect();
        for pos in positions {
            g.spawn_unit("modern_armor", 1, pos);
        }
    };
    assert!(g.wdist(home, other) >= 8);
    besiege(&mut g, other, 3);
    assert!(seat.threatened_city(&g, 0).is_some());
    seat.hold_the_diplo_finisher(&mut g, 0);
    assert_ne!(g.cities[&city].queue.first(), Some(&finisher));

    besiege(&mut g, home, 1);
    assert_ne!(seat.threatened_city(&g, 0), Some(city));
    assert_eq!(
        seat.ranked_threatened_city(&g, 0, |cid| cid == city),
        Some(city)
    );
    seat.hold_the_diplo_finisher(&mut g, 0);
    assert_eq!(g.cities[&city].queue.first(), Some(&finisher));
}

#[test]
fn a_native_threatened_finisher_uses_the_hosts_paused_wonder_quote() {
    let (mut g, city, finisher) = finisher_board();
    let center = g.cities[&city].pos;
    g.host_observed = std::sync::Arc::new([center].into_iter().collect());
    g.cities.get_mut(&city).unwrap().production_progress.clear();
    let menu = |turns| crate::game::HostMenuEntry {
        cost: Some(620.0),
        turns: Some(turns),
    };
    let key = Game::production_block_key(&finisher);
    for (turns, expected) in [(0.0, false), (2.0, false), (1.0, true)] {
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(city)
            .or_default()
            .insert(key.clone(), menu(turns));
        assert_eq!(
            AdvancedAi::diplo_finisher_release_at_risk(&g, 0, city, &finisher, Some(city)),
            expected
        );
    }
    assert!(!AdvancedAi::diplo_finisher_release_at_risk(
        &g, 0, city, &finisher, None
    ));
}

/// A finisher many turns from done is built as before, and only a seat whose
/// ballot races waits: a Science seat that builds the Statue without
/// `science-seat-races-the-congress` lands it as soon as it can.
#[test]
fn only_a_racing_seat_holds_and_only_at_the_last_turn() {
    let (mut near, city, statue) = finisher_board();
    near.players[0].dvp = 12;
    let key = Game::item_progress_key(&statue);
    let mut far = near.clone();
    far.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .remove(&key);
    let seat = finisher_seat();
    assert!(seat.diplo_finisher_held(&near, 0, city).is_some());
    assert_eq!(
        seat.diplo_finisher_held(&far, 0, city),
        None,
        "nothing in, many turns from done: not held"
    );

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_diplo_seat_wonder_claim();
    science.enable_science_seat_builds_the_statue();
    science.enable_diplo_seat_statue_is_the_finisher();
    assert_eq!(science.diplo_finisher_held(&near, 0, city), None);
    science.enable_science_seat_races_the_congress();
    assert_eq!(science.diplo_finisher_held(&near, 0, city), Some(statue));

    let mut lost = finisher_seat();
    lost.lane_lost = true;
    assert_eq!(lost.diplo_finisher_held(&near, 0, city), None);
}

/// `diplo-seat-statue-is-the-finisher`: a finisher is claimed whatever its
/// build time. Live Deity 2026-11-18 the host offered the Statue at 57 turns
/// (Gaul) and 33 (Hungary) and the 30-turn bar left it unstarted for 23 and
/// 12 turns. A lesser wonder still waits for the bar, and nothing is started
/// that the game's own clock leaves no room for.
#[test]
fn a_finisher_is_started_past_the_thirty_turn_bar() {
    let (mut far, city, statue) = finisher_board();
    let plan = wonder_plan(GrandStrategy::Diplomacy, far.turn);
    far.players[0].dvp = 8;
    let key = Game::item_progress_key(&statue);
    far.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .remove(&key);

    let mut plain = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    plain.enable_diplo_seat_wonder_claim();
    assert!(
        plain.diplo_wonder_item(&far, 0, city, &plan).is_none(),
        "fixture: with nothing in, the wonder is over the 30-turn bar"
    );

    let seat = finisher_seat();
    let (item, points, turns) = seat
        .diplo_wonder_item(&far, 0, city, &plan)
        .expect("a finisher is claimed whatever its build time");
    assert_eq!(item, statue);
    assert_eq!(points, 4.0);
    assert!(turns > DIPLO_WONDER_MAX_TURNS);
    let mut claimed = far.clone();
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert!(
        claimed.player_city_ids(0).into_iter().any(|cid| matches!(
            claimed.cities[&cid].queue.first(),
            Some(Item::Wonder { wonder, .. }) if *wonder == "mahabodhi_temple"
        )),
        "the finisher is started past the bar"
    );
    let mut unclaimed = far.clone();
    plain.claim_diplo_wonder(&mut unclaimed, 0, &plan);
    assert!(
        !unclaimed.player_city_ids(0).into_iter().any(|cid| matches!(
            unclaimed.cities[&cid].queue.first(),
            Some(Item::Wonder { wonder, .. }) if *wonder == "mahabodhi_temple"
        )),
        "without the tag the bar leaves it unstarted"
    );

    // Past the bar it is started only where it finishes soonest, or nearly:
    // live Gaul, replayed at t181, placed the Statue in a 50-turn city on the
    // turn its 32-turn city was finishing a Shipyard.
    assert!(diplo_finisher_starts_here(46.0, Some(46.0)));
    assert!(diplo_finisher_starts_here(40.0, Some(32.0)));
    assert!(!diplo_finisher_starts_here(50.0, Some(32.0)));
    assert!(
        diplo_finisher_starts_here(24.0, Some(12.0)),
        "under the bar"
    );
    assert!(diplo_finisher_starts_here(57.0, None));

    // Two points are not a finisher: the bar stands.
    let mut lesser = far.clone();
    lesser
        .edit_rules()
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 2.0);
    assert!(seat.diplo_wonder_item(&lesser, 0, city, &plan).is_none());

    // Five turns to the limit: nothing that slow is started.
    let mut late = far.clone();
    late.max_turns = late.turn + 5;
    assert!(seat.diplo_wonder_item(&late, 0, city, &plan).is_none());
}

/// `diplo-seat-statue-is-the-finisher`: a held finisher is completed when
/// the game is about to end anyway, on the turn limit or on a rival's
/// expedition by its own trip, and not before: an expedition twenty turns
/// out leaves a session in which the points on the board are voted away.
#[test]
fn a_held_finisher_is_finished_when_the_game_is_ending() {
    let (mut game, city, statue) = finisher_board();
    game.players[0].dvp = 12;
    let mut seat = finisher_seat();
    assert_eq!(seat.diplo_finisher_release(&game, 0, 4.0), None);
    assert_eq!(
        seat.diplo_finisher_held(&game, 0, city),
        Some(statue.clone())
    );
    assert!(seat.diplo_finisher_release(&game, 0, 8.0).is_some());

    // The turn limit.
    let mut clock = game.clone();
    clock.max_turns = clock.turn + DIPLO_FINISHER_LAST_TURNS as u32;
    assert!(seat.diplo_finisher_release(&clock, 0, 4.0).is_some());
    assert_eq!(seat.diplo_finisher_held(&clock, 0, city), None);
    clock.max_turns += 1;
    assert_eq!(seat.diplo_finisher_release(&clock, 0, 4.0), None);

    // A rival's expedition, by its trip.
    let mut race = game.clone();
    race.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    race.players[1].exoplanet_distance = race.exoplanet_destination() - 20.0;
    assert_eq!(
        seat.diplo_finisher_release(&race, 0, 4.0),
        None,
        "twenty turns out: still held"
    );
    assert_eq!(
        seat.diplo_finisher_held(&race, 0, city),
        Some(statue.clone())
    );
    race.players[1].exoplanet_distance = race.exoplanet_destination() - DIPLO_FINISHER_LAST_TURNS;
    assert!(seat.diplo_finisher_release(&race, 0, 4.0).is_some());
    assert_eq!(seat.diplo_finisher_held(&race, 0, city), None);
    // The last writer puts it at the head over whatever stands there.
    let other = race
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Unit { .. }))
        .expect("fixture: the city can train a unit");
    race.apply(
        0,
        &Action::Produce {
            city,
            item: other.clone(),
        },
    )
    .expect("fixture: the unit is queued");
    assert_eq!(race.cities[&city].queue.first(), Some(&other));
    seat.hold_the_diplo_finisher(&mut race, 0);
    assert_eq!(race.cities[&city].queue.first(), Some(&statue));
}

/// A finisher held in one city is not offered to another city of ours: the
/// claim would start a second copy of the wonder that is waiting.
#[test]
fn a_held_finisher_is_not_offered_anywhere() {
    let (mut game, city, statue) = finisher_board();
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    game.players[0].dvp = 12;
    let seat = finisher_seat();
    assert_eq!(seat.diplo_finisher_held(&game, 0, city), Some(statue));
    for cid in game.player_city_ids(0) {
        assert!(
            !matches!(
                seat.diplo_wonder_item(&game, 0, cid, &plan),
                Some((Item::Wonder { wonder, .. }, _, _)) if wonder == "mahabodhi_temple"
            ),
            "city {cid} is offered the held finisher"
        );
    }
}

#[test]
fn culture_and_religion_build_the_statue_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "culture-and-religion-build-the-statue",
        |ai| ai.culture_and_religion_build_the_statue,
    );
}

/// `culture-and-religion-build-the-statue`: a Culture or Religious seat claims
/// the Statue's four points and nothing less, and with the finisher holds it
/// at its last turn while the points would not win. Without the tag neither
/// target claims anything; a Domination seat stays out with it.
#[test]
fn a_culture_or_religious_seat_claims_and_holds_only_the_statue() {
    let (game, city, _) = mahabodhi_board();
    for target in [VictoryTarget::Culture, VictoryTarget::Religion] {
        let plan = wonder_plan(GrandStrategy::Culture, game.turn);
        let mut seat = AdvancedAi::targeting(target);
        seat.enable_diplo_seat_wonder_claim();
        assert!(
            !seat.diplo_wonder_claim_on(&game),
            "{target:?}: off without the tag"
        );
        seat.enable_culture_and_religion_build_the_statue();
        assert!(
            seat.diplo_wonder_claim_on(&game),
            "{target:?}: on with the tag"
        );
        assert!(
            seat.diplo_wonder_item(&game, 0, city, &plan).is_none(),
            "{target:?}: the Mahabodhi Temple's two points stay with the lane"
        );
        assert!(seat.diplo_wonder_worth_it(&game, SCIENCE_SEAT_WONDER_POINTS));
        assert!(!seat.diplo_wonder_worth_it(&game, SCIENCE_SEAT_WONDER_POINTS - 1.0));

        let (mut near, fcity, statue) = finisher_board();
        near.players[0].dvp = 12;
        let mut finisher = AdvancedAi::targeting(target);
        finisher.enable_diplo_seat_wonder_claim();
        finisher.enable_diplo_seat_statue_is_the_finisher();
        assert_eq!(
            finisher.diplo_finisher_held(&near, 0, fcity),
            None,
            "{target:?}: no tag, no hold"
        );
        finisher.enable_culture_and_religion_build_the_statue();
        assert_eq!(
            finisher.diplo_finisher_held(&near, 0, fcity),
            Some(statue),
            "{target:?}: twelve points plus four do not win, so the Statue waits"
        );
    }
    let mut warlord = AdvancedAi::targeting(VictoryTarget::Domination);
    warlord.enable_diplo_seat_wonder_claim();
    warlord.enable_culture_and_religion_build_the_statue();
    assert!(!warlord.diplo_wonder_claim_on(&game));
}

/// `gene_screen --rivals firaxis-faithful`: a calibrated rival chair's city
/// with the Statue of Liberty at its head builds something else instead, as
/// the live Deity field leaves the Statue alone; every other seat keeps it.
#[test]
fn a_faithful_rival_chair_leaves_the_statue_of_liberty() {
    let (mut game, city, _) = mahabodhi_board();
    let statue = Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: game.cities[&city].pos,
    };
    game.cities
        .get_mut(&city)
        .unwrap()
        .queue
        .insert(0, statue.clone());
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    let mut kept = game.clone();
    seat.rival_leaves_the_statue(&mut kept, 0);
    assert_eq!(
        kept.cities[&city].queue.first(),
        Some(&statue),
        "a seat that is not a calibrated rival chair keeps it"
    );
    seat.set_rival_leaves_the_statue();
    // Once `GameOptions::ai_statue_opens` has passed, the chair keeps it too.
    let mut opened = game.clone();
    opened.ai_statue_opens = Some(opened.turn);
    seat.rival_leaves_the_statue(&mut opened, 0);
    assert_eq!(opened.cities[&city].queue.first(), Some(&statue));
    seat.rival_leaves_the_statue(&mut game, 0);
    let head = game.cities[&city].queue.first().cloned();
    assert!(head.is_some(), "the city is not left idle");
    assert_ne!(head, Some(statue));
}

/// `GameOptions::ai_leaves_the_statue` (`gene_screen --rivals
/// firaxis-faithful`): a handicapped AI major is offered no site for the
/// Statue of Liberty, so nothing of its own can go into it; the measured seat
/// and every seat of a game without the option keep it.
#[test]
fn a_calibrated_rival_seat_is_offered_no_statue_site() {
    let statue = crate::name!("statue_of_liberty");
    let (mut game, city) = strategic_wonder_fixture(6_417, "statue_of_liberty");
    // The fixture's terrain sheet makes land; the Statue stands on Coast
    // beside land and the Harbor.
    let center = game.cities[&city].pos;
    let harbor = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| game.map.tiles[pos].district == Some(crate::name!("harbor")))
        .expect("fixture: the Harbor stands");
    let site = game
        .nbrs(harbor)
        .iter()
        .copied()
        .find(|pos| {
            *pos != center
                && game.wdist(center, *pos) <= 3
                && game.cities[&city].owned_tiles.contains(pos)
                && game
                    .map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| tile.district.is_none() && tile.wonder.is_none())
                && game.nbrs(*pos).iter().any(|next| {
                    *next != harbor
                        && game
                            .map
                            .tiles
                            .get(next)
                            .is_some_and(|tile| !game.rules.is_water(tile))
                })
        })
        .expect("fixture: a plot beside the Harbor and land");
    {
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    let offered = |g: &Game| {
        g.producible_items(0, city)
            .into_iter()
            .any(|item| matches!(item, Item::Wonder { wonder, .. } if wonder == statue))
    };
    let sites = game.wonder_sites(city, "statue_of_liberty");
    assert!(!sites.is_empty(), "fixture: the Statue has a site");
    assert!(offered(&game));
    assert!(!game.wonder_left_to_others(0, statue));

    // The setting is fixed at game start; set by hand here, a clone drops
    // the menu memo of the game it came from.
    game.ai_leaves_the_statue = true;
    let mut game = game.clone();
    assert!(game.wonder_left_to_others(0, statue));
    assert!(!game.wonder_left_to_others(0, crate::name!("mahabodhi_temple")));
    assert!(game.wonder_sites(city, "statue_of_liberty").is_empty());
    assert!(!offered(&game), "the menu offers it nowhere");
    let item = Item::Wonder {
        wonder: statue,
        pos: sites[0],
    };
    assert!(!game.can_produce(0, city, &item));
    assert!(game
        .apply(
            0,
            &Action::Produce {
                city,
                item: item.clone()
            }
        )
        .is_err());

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(restored.ai_leaves_the_statue, "the setting survives a save");

    // `GameOptions::ai_statue_opens` (`gene_screen --rival-statue`): from its
    // turn the same seat may build it, and still sends no Aid Request gift.
    game.ai_statue_opens = Some(game.turn + 1);
    let mut game = game.clone();
    assert!(!offered(&game), "the turn before, it is still left alone");
    game.turn += 1;
    let mut game = game.clone();
    assert!(!game.wonder_left_to_others(0, statue));
    assert!(offered(&game));
    assert!(game.can_produce(0, city, &item));
    assert!(game.sends_no_aid_gift(0));
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.ai_statue_opens, game.ai_statue_opens);
    game.ai_statue_opens = None;
    let mut game = game.clone();
    assert!(!offered(&game));

    // `GameOptions::ai_contests_diplomacy` (`--rival-contests-diplomacy`): once
    // another major holds eight points, and more than it does.
    game.ai_contests_diplomacy = true;
    game.players[1].dvp = 7;
    let mut game = game.clone();
    assert!(!offered(&game), "seven points are not contested");
    game.players[1].dvp = 8;
    let mut game = game.clone();
    assert!(offered(&game));
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(
        restored.ai_contests_diplomacy,
        "the setting survives a save"
    );
    game.players[0].dvp = 8;
    let mut game = game.clone();
    assert!(!offered(&game), "a leader does not contest itself");
    game.players[0].dvp = 0;
    game.ai_contests_diplomacy = false;
    let mut game = game.clone();
    assert!(!offered(&game));

    // The measured seat is exempt from the handicap and keeps the Statue.
    game.handicap_exempt.insert(0);
    let mut game = game.clone();
    assert!(!game.wonder_left_to_others(0, statue));
    assert!(game.can_produce(0, city, &item));
    assert!(offered(&game));

    game.handicap_exempt.remove(&0);
    game.ai_leaves_the_statue = false;
    let game = game.clone();
    assert!(game.can_produce(0, city, &item));
    assert!(!serde_json::to_string(&game)
        .unwrap()
        .contains("ai_leaves_the_statue"));
}

/// The board of a held finisher with a law of the last session in force for
/// `turns` more turns.
fn finisher_board_with_a_session_in(turns: u32) -> (Game, u32, Item) {
    let (mut game, city, statue) = finisher_board();
    game.active_congress_effects = vec![CongressEffect {
        resolution: "trade_policy".to_string(),
        outcome: "A".to_string(),
        target: "0".to_string(),
        expires: game.turn + turns + 1,
    }];
    (game, city, statue)
}

/// `diplo-seat-statue-is-the-finisher`: Game 4 of the third filmed series held
/// its Statue from ten points and lost it to a rival. Fourteen points draw no
/// vote, so there is nothing to hide; fifteen do.
#[test]
fn a_finisher_that_leaves_the_seat_under_fifteen_lands_at_once() {
    let (mut game, city, statue) = finisher_board_with_a_session_in(3);
    let seat = finisher_seat();
    game.players[0].dvp = 10;
    assert!(seat.diplo_finisher_release(&game, 0, 4.0).is_some());
    assert_eq!(seat.diplo_finisher_held(&game, 0, city), None);
    game.players[0].dvp = 11;
    assert_eq!(seat.diplo_finisher_release(&game, 0, 4.0), None);
    assert_eq!(seat.diplo_finisher_held(&game, 0, city), Some(statue));
}

/// `civvis-t11-20261231T134622Z` landed its Statue on eleven points with the
/// next session seventeen turns off, entered it on fifteen and lost the game on
/// nineteen. From eleven to fourteen points it waits for any session, and for
/// one the board does not name; once the session has paid it makes twenty.
#[test]
fn a_finisher_waits_for_a_session_however_far_off() {
    let seat = finisher_seat();
    for have in 11..=14 {
        for turns in [0, 5, 17, 20] {
            let (mut game, city, statue) = finisher_board_with_a_session_in(turns);
            game.players[0].dvp = have;
            assert_eq!(
                seat.diplo_finisher_held(&game, 0, city),
                Some(statue.clone()),
                "on {have} points, {turns} turns before a session"
            );
            game.players[0].dvp = have + 5;
            assert_eq!(seat.diplo_finisher_held(&game, 0, city), None);
        }
        let (mut unknown, city, statue) = finisher_board();
        unknown.players[0].dvp = have;
        assert_eq!(seat.diplo_finisher_held(&unknown, 0, city), Some(statue));
    }
}

/// On fifteen points rivals vote against the seat whether its Statue stands or
/// not, so waiting only leaves it for a rival to complete.
#[test]
fn a_finisher_hides_nothing_from_fifteen_points_on() {
    let seat = finisher_seat();
    for turns in [0, 17] {
        let (mut game, city, _) = finisher_board_with_a_session_in(turns);
        game.players[0].dvp = LESSER_WONDER_FROM_POINTS;
        assert!(seat.diplo_finisher_release(&game, 0, 4.0).is_some());
        assert_eq!(seat.diplo_finisher_held(&game, 0, city), None);
    }
}
