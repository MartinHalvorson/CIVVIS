//! A seat dealt a disabled victory can plan for the remaining routes.

use super::*;
use crate::game::{PlayOnMode, VictoryConditions};

#[cfg(any())]
fn the_lobby_releases_only_disabled_assignments() {
    let mut game = Game::new_full(2, 30, 18, 772, 300, 0, false);
    for target in VictoryTarget::ALL {
        let mut ai = AdvancedAi::targeting(target);
        game.victory_conditions = VictoryConditions::parse(target.as_str()).unwrap();
        ai.release_disabled_target(&game);
        assert_eq!(ai.victory_target(), Some(target));
        game.victory_conditions = VictoryConditions::parse(if target == VictoryTarget::Score {
            "science"
        } else {
            "score"
        })
        .unwrap();
        ai.release_disabled_target(&game);
        assert_eq!(ai.victory_target(), None, "{target:?}");
    }
}

#[cfg(any())]
fn domination_only_lobby_retargets_disabled_lanes_to_domination() {
    let mut game = Game::new_full(2, 30, 18, 773, 300, 0, false);
    game.victory_conditions = VictoryConditions::parse("domination").unwrap();
    for disabled in [
        VictoryTarget::Religion,
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
        VictoryTarget::Score,
    ] {
        let mut ai = AdvancedAi::targeting(disabled);
        ai.release_disabled_target(&game);
        assert_eq!(
            ai.victory_target(),
            Some(VictoryTarget::Domination),
            "domination-only lobby should retarget disabled {disabled:?} to Domination"
        );
    }

    // When Score is also enabled, release_disabled_target still hands off to
    // adaptive_early_victory so points-opening rules decide.
    game.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.release_disabled_target(&game);
    assert_eq!(ai.victory_target(), None);
}

#[cfg(any())]
fn an_unavailable_assignment_plays_the_adaptive_opening() {
    let mut opening = Game::new_full(2, 30, 18, 774, 300, 0, false);
    opening.victory_conditions =
        VictoryConditions::parse("science,culture,domination,score").unwrap();
    let mut adaptive = AdvancedAi::new();
    let mut reference = opening.clone();
    adaptive.take_turn(&mut reference, 0);
    assert!(reference.log.len() > opening.log.len());
    for target in [VictoryTarget::Diplomacy, VictoryTarget::Religion] {
        let mut ai = AdvancedAi::new();
        ai.retarget(target);
        let mut game = opening.clone();
        assert_eq!(
            ai.diplomatic_lane_refuses_fossil_power("coal_power_plant"),
            target == VictoryTarget::Diplomacy
        );
        ai.take_turn(&mut game, 0);
        assert_eq!(ai.victory_target(), None);
        assert!(!ai.diplomatic_lane_refuses_fossil_power("coal_power_plant"));
        assert_eq!(game.victory_conditions, opening.victory_conditions);
        assert!(reference.log.since(0).eq(game.log.since(0)), "{target:?}");
    }
}

#[cfg(any())]
fn a_counter_campaign_the_frozen_control_and_last_civ_keep_their_orders() {
    let mut game = Game::new_full(2, 30, 18, 775, 300, 0, false);
    game.victory_conditions = VictoryConditions::parse("score").unwrap();
    let mut counter = AdvancedAi::new();
    counter.retarget_against(VictoryTarget::Domination, 1);
    counter.release_disabled_target(&game);
    assert_eq!(counter.forced_target_player(), Some(1));
    assert_eq!(counter.victory_target(), Some(VictoryTarget::Domination));

    let mut legacy = AdvancedAi::legacy();
    legacy.retarget(VictoryTarget::Diplomacy);
    legacy.release_disabled_target(&game);
    assert_eq!(legacy.victory_target(), Some(VictoryTarget::Diplomacy));

    game.winner = Some(1);
    game.victory_type = Some("score".to_string());
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    let mut survivor = AdvancedAi::targeting(VictoryTarget::Domination);
    survivor.release_disabled_target(&game);
    assert_eq!(survivor.victory_target(), Some(VictoryTarget::Domination));
}

#[cfg(any())]
fn disabled_science_victory_blocks_spaceports_and_space_projects() {
    use crate::game::{Action, Item};
    let mut base = Game::new_full(2, 24, 16, 779, 250, 0, false);
    let settler = base
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| base.units[uid].kind == "settler")
        .unwrap();
    base.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = base.player_city_ids(0)[0];
    for pos in base.cities[&city].owned_tiles.clone() {
        let tile = base.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.wonder = None;
    }
    base.players[0].techs = base.rules.techs.keys().copied().collect();
    base.cities.get_mut(&city).unwrap().queue.clear();

    // 1. Delegated governor must not build a Spaceport when Science is disabled.
    let mut disabled = base.clone();
    disabled.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    let ai = AdvancedAi::new();
    assert!(ai.space_race_unavailable(&disabled));
    let pick = ai
        .base
        .pick_item(&disabled, 0, city, 1, 0, 1, 1, 0, 4, 2, 2);
    assert!(
        !matches!(pick, Some(Item::District { district, .. }) if disabled.district_family(district) == "spaceport"),
        "expected no Spaceport when Science victory is disabled, got {pick:?}"
    );

    // 2. With a standing Spaceport, neither delegated pick nor space_race_production
    //    may queue Launch Earth Satellite when Science is disabled.
    let pad_pos = disabled.district_sites(city, crate::name!("spaceport"))[0];
    disabled
        .cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);
    disabled.map.tiles.get_mut(&pad_pos).unwrap().district = Some(crate::name!("spaceport"));
    let pick_with_pad = ai
        .base
        .pick_item(&disabled, 0, city, 1, 0, 1, 1, 0, 4, 2, 2);
    assert!(
        !matches!(pick_with_pad, Some(Item::Project { project }) if project == "launch_earth_satellite"),
        "expected no space project when Science victory is disabled, got {pick_with_pad:?}"
    );
    let plan = ai.assess(&disabled, 0);
    ai.space_race_production(&mut disabled, 0, &plan);
    assert!(
        disabled.cities[&city].queue.is_empty(),
        "space_race_production must not queue launches when Science is disabled, got {:?}",
        disabled.cities[&city].queue
    );

    // Control: enabling Science victory restores Earth Satellite queuing.
    let mut enabled = disabled.clone();
    enabled.victory_conditions = VictoryConditions::parse("science,domination,score").unwrap();
    assert!(!ai.space_race_unavailable(&enabled));
    ai.space_race_production(&mut enabled, 0, &plan);
    assert!(
        matches!(enabled.cities[&city].queue.first(), Some(Item::Project { project }) if project == "launch_earth_satellite"),
        "control expected Launch Earth Satellite with Science enabled, got {:?}",
        enabled.cities[&city].queue
    );
}
