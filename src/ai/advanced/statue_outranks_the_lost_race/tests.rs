use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// A two-player board whose first city can build a four-point Diplomatic
/// wonder (the Mahabodhi Temple raised to the Statue of Liberty's four),
/// nearly paid so the claim's 30-turn bar reads the claim and not the
/// fixture's Production, with the Earth Satellite at the head of that city's queue. The
/// rival is met and knows every tech we know and one more, with no project
/// landed on either side: our space race trails.
fn race_board() -> (Game, u32, Item, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_451, "mahabodhi_temple");
    std::sync::Arc::make_mut(&mut game.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    game.victory_conditions.diplomatic = true;
    let statue = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the four-point wonder is producible");
    let cost = game.item_cost_for_city(0, city, &statue);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&statue), cost * 0.95);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    // Two techs of ours (the wonder needs none), so a rival can trail us.
    let known: Vec<Name> = game
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !game.players[0].techs.contains(tech))
        .take(2)
        .collect();
    game.players[0].techs.extend(known);
    let ours = game.players[0].techs.clone();
    game.players[1].techs = ours.clone();
    let extra = *game
        .rules
        .techs
        .keys()
        .find(|tech| !ours.contains(*tech))
        .expect("fixture: a tech we do not know");
    game.players[1].techs.insert(extra);
    let satellite = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    game.cities
        .get_mut(&city)
        .unwrap()
        .queue
        .insert(0, satellite.clone());
    (game, city, statue, satellite)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_science_seat_builds_the_statue();
    if gene {
        ai.enable_statue_outranks_the_lost_race();
    }
    ai
}

#[cfg(any())]
fn statue_outranks_the_lost_race_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "statue-outranks-the-lost-race",
        |ai| ai.statue_outranks_the_lost_race,
    );
}

/// The Maya case: the space project at the head gives way to the Statue
/// with the gene on (its banked progress stays with it for when the space
/// writers put it back); off, nothing moves.
#[cfg(any())]
fn a_trailing_race_puts_the_statue_ahead_of_the_space_project() {
    let (game, city, statue, satellite) = race_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    assert!(AdvancedAi::our_space_race_trails(&game, 0));
    assert!(AdvancedAi::space_race_item(&game, &satellite));

    let mut off = game.clone();
    seat(false).statue_outranks_the_lost_race(&mut off, 0, &plan);
    assert_eq!(
        off.cities[&city].queue.first(),
        Some(&satellite),
        "off: nothing moves"
    );

    let mut on = game.clone();
    seat(true).statue_outranks_the_lost_race(&mut on, 0, &plan);
    assert_eq!(on.cities[&city].queue.first(), Some(&statue));

    // A Statue already at a head is the claim's: a second pass moves nothing.
    let before = on.cities[&city].queue.clone();
    seat(true).statue_outranks_the_lost_race(&mut on, 0, &plan);
    assert_eq!(on.cities[&city].queue, before);
}

/// A seat ahead of the field's space race keeps its project: equal projects
/// and more techs of ours. A rival with more projects landed is ahead
/// whatever the techs.
#[cfg(any())]
fn only_a_trailing_race_yields() {
    let (mut game, city, statue, satellite) = race_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let ours = game.players[0].techs.clone();
    let one = *ours.iter().next().expect("fixture: a tech of ours");
    game.players[1].techs = ours;
    game.players[1].techs.remove(&one);
    assert!(!AdvancedAi::our_space_race_trails(&game, 0));
    let mut lead = game.clone();
    seat(true).statue_outranks_the_lost_race(&mut lead, 0, &plan);
    assert_eq!(lead.cities[&city].queue.first(), Some(&satellite));

    game.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(AdvancedAi::our_space_race_trails(&game, 0));
    seat(true).statue_outranks_the_lost_race(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&statue));

    // An unmet rival is not read.
    let (mut unmet, ..) = race_board();
    unmet.players[0].met.remove(&1);
    unmet.players[1].met.remove(&0);
    assert!(!AdvancedAi::our_space_race_trails(&unmet, 0));
}

/// The writer leaves alone a threatened city, a world without the
/// Diplomatic victory, and a head outside the space race (the claim's own
/// business).
#[cfg(any())]
fn the_writer_keeps_out_of_the_defence_and_the_other_queues() {
    let (game, city, _, satellite) = race_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);

    let threatened = StrategicPlan {
        threatened_city: Some(city),
        ..plan.clone()
    };
    let mut kept = game.clone();
    seat(true).statue_outranks_the_lost_race(&mut kept, 0, &threatened);
    assert_eq!(kept.cities[&city].queue.first(), Some(&satellite));

    let mut no_diplo = game.clone();
    no_diplo.victory_conditions.diplomatic = false;
    seat(true).statue_outranks_the_lost_race(&mut no_diplo, 0, &plan);
    assert_eq!(no_diplo.cities[&city].queue.first(), Some(&satellite));

    let mut other = game.clone();
    other.cities.get_mut(&city).unwrap().queue.remove(0);
    let head = other.cities[&city].queue.first().cloned();
    assert!(head
        .as_ref()
        .is_none_or(|item| !AdvancedAi::space_race_item(&other, item)));
    seat(true).statue_outranks_the_lost_race(&mut other, 0, &plan);
    assert_eq!(other.cities[&city].queue.first().cloned(), head);

    // A Domination seat has no Statue claim, so nothing is offered.
    let mut warlord = AdvancedAi::targeting(VictoryTarget::Domination);
    warlord.enable_diplo_seat_wonder_claim();
    warlord.enable_statue_outranks_the_lost_race();
    let mut war = game.clone();
    warlord.statue_outranks_the_lost_race(&mut war, 0, &plan);
    assert_eq!(war.cities[&city].queue.first(), Some(&satellite));
}
