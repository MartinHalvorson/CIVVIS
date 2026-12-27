//! A first tour trades a side benefit for movement only after pricing concert quality.

use super::{tests::world_with_theaters, *};
use crate::name;

fn touring_seat(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.base.band_plays_its_stage = true;
    ai.base.band_plays_at_level_three = true;
    ai.base.band_plays_what_it_can_reach = true;
    ai
}

#[cfg(any())]
fn the_first_tour_takes_movement_ahead_of_off_lane_benefits() {
    let (game, band) = world_with_theaters();
    let ai = touring_seat(VictoryTarget::Culture);
    for other in ["indie", "pop_star", "religious_rock"] {
        let offered = [Name::new(other), name!("roadies"), name!("arena_rock")];
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(name!("roadies")),
            "{other}"
        );
    }
}

#[cfg(any())]
fn a_better_concert_or_a_wider_audience_still_wins() {
    let (game, band) = world_with_theaters();
    let ai = touring_seat(VictoryTarget::Culture);
    for best in [name!("glam_rock"), name!("goes_to_11")] {
        let offered = [name!("roadies"), best, name!("indie")];
        assert_eq!(
            ai.band_stage_promotion(&game, 0, band, &offered),
            Some(best)
        );
    }
    assert_eq!(
        ai.band_stage_promotion(&game, 0, band, &[name!("pop_star")]),
        Some(name!("pop_star"))
    );
}

#[cfg(any())]
fn a_different_lane_a_later_promotion_and_the_original_scorer_stay_unchanged() {
    let (mut game, band) = world_with_theaters();
    let offered = [name!("roadies"), name!("indie")];
    let original = |ai: &AdvancedAi, g: &Game| {
        assert_eq!(
            ai.band_stage_promotion(g, 0, band, &offered),
            Some(name!("indie"))
        );
    };
    original(&touring_seat(VictoryTarget::Science), &game);
    let mut ai = touring_seat(VictoryTarget::Culture);
    ai.base.band_plays_at_level_three = false;
    original(&ai, &game);
    ai.base.band_plays_at_level_three = true;
    ai.base.band_plays_what_it_can_reach = false;
    ai.victory_planning = false;
    original(&ai, &game);
    ai.victory_planning = true;
    ai.base.band_plays_what_it_can_reach = true;
    ai.lane_lost = true;
    original(&ai, &game);
    ai.lane_lost = false;
    game.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(name!("pop_star"));
    original(&ai, &game);
}

#[cfg(any())]
fn roadies_can_reach_a_six_hex_performance_with_movement_left() {
    let (mut game, band) = world_with_theaters();
    let from = (5, 6);
    let to = (11, 6);
    for tile in game.map.tiles.values_mut() {
        tile.river_edges = [false; 6];
    }
    game.relocate(band, from);
    game.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(name!("indie"));
    let normal = game.unit_max_moves(band);
    game.units.get_mut(&band).unwrap().moves_left = normal;
    assert_eq!(normal, 4.0);
    assert!(!game.reachable(band).contains(&to));
    let unit = game.units.get_mut(&band).unwrap();
    unit.promotions.clear();
    unit.promotions.insert(name!("roadies"));
    game.board_written();
    let faster = game.unit_max_moves(band);
    game.units.get_mut(&band).unwrap().moves_left = faster;
    assert_eq!(faster, 8.0);
    game.apply(0, &Action::MoveTo { unit: band, to }).unwrap();
    assert_eq!(game.units[&band].pos, to);
    assert!(game.units[&band].moves_left > 0.0);
    assert!(game.rock_concert_tourism(0, band).is_some());
}
