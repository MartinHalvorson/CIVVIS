use super::*;
use crate::setup::BaseRuleset;

/// Two Romes on open grassland, nothing standing on it.
fn board(civ: &str) -> Game {
    board_by(BaseRuleset::Civ6, civ)
}

pub(super) fn board_by(base_ruleset: BaseRuleset, civ: &str) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 591_106, 250, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
        player.religion = None;
    }
    game.players[0].civ = civ.into();
    game.handicap_exempt.extend([0, 1]);
    game
}

pub(super) const OURS: Pos = (4, 4);
pub(super) const THEIRS: Pos = (5, 4);

/// What seat 0 has over a Rome in the same place, striking and struck, with a
/// Warrior and with an Archer: `[strikes, shoots, is struck, is shot at]`.
pub(super) fn edge(game: &Game) -> [f64; 4] {
    let strengths = |mut game: Game, civ: Option<&str>| {
        if let Some(civ) = civ {
            game.players[0].civ = civ.into();
            Arc::make_mut(&mut game.observed_leader_types).remove(&0);
        }
        let ours = game.spawn_test_unit("warrior", 0, OURS);
        let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
        for uid in [ours, theirs] {
            let hp = if game.turn == 99 { 50 } else { 100 };
            game.units.get_mut(&uid).unwrap().hp = hp;
        }
        let strikes = game.melee_exchange_strengths(ours, theirs).unwrap().0;
        let struck = game.melee_exchange_strengths(theirs, ours).unwrap().1;
        game.units.get_mut(&ours).unwrap().kind = crate::name!("archer");
        let shoots = game
            .ranged_strike_strengths(ours, theirs, THEIRS)
            .unwrap()
            .0;
        game.units.get_mut(&ours).unwrap().kind = crate::name!("warrior");
        game.units.get_mut(&theirs).unwrap().kind = crate::name!("archer");
        let shot = game.ranged_strike_strengths(theirs, ours, OURS).unwrap().1;
        [strikes, shoots, struck, shot]
    };
    let with = strengths(game.clone(), None);
    let without = strengths(game.clone(), Some("Rome"));
    std::array::from_fn(|i| with[i] - without[i])
}

pub(super) fn observe(game: &mut Game, leader: &str) {
    Arc::make_mut(&mut game.observed_leader_types).insert(0, leader.to_string());
}

pub(super) fn set(game: &mut Game, at: Pos, change: impl FnOnce(&mut Tile)) {
    change(game.map.tiles.get_mut(&at).unwrap());
}

#[cfg(any())]
fn a_leaders_ground_is_the_tile_under_attack_for_either_side() {
    // Menelik on Hills: the unit's own tile counts only when it is struck.
    let mut game = board("Ethiopia");
    assert_eq!(edge(&game), [0.0; 4]);
    set(&mut game, OURS, |tile| tile.hills = true);
    assert_eq!(edge(&game), [0.0, 0.0, 4.0, 4.0]);
    set(&mut game, THEIRS, |tile| tile.hills = true);
    assert_eq!(edge(&game), [4.0; 4]);
}

#[cfg(any())]
fn ba_trieu_has_ten_in_her_own_woods_and_five_in_others() {
    let mut game = board("Vietnam");
    for feature in ["forest", "jungle", "marsh"] {
        set(&mut game, THEIRS, |tile| {
            tile.feature = Some(feature.into())
        });
        assert_eq!(edge(&game), [5.0, 5.0, 0.0, 0.0], "{feature}");
    }
    let home = game.found_city_for(0, (9, 4), None);
    set(&mut game, THEIRS, |tile| tile.owner_city = Some(home));
    assert_eq!(edge(&game)[..2], [10.0, 10.0]);
    // Land units only: 30 logged blows of hers at sea had nothing.
    let galley = game.spawn_test_unit("galley", 0, OURS);
    assert_eq!(game.ground_strength(&game.units[&galley], THEIRS), 0.0);
}

#[cfg(any())]
fn lady_six_sky_fights_better_within_six_tiles_of_her_capital() {
    let mut game = board("Maya");
    assert_eq!(edge(&game), [0.0; 4]);
    game.found_city_for(0, (10, 4), None);
    assert_eq!(game.wdist((10, 4), OURS), 6);
    assert_eq!(edge(&game), [5.0; 4]);
}

#[cfg(any())]
fn ambiorix_counts_the_fighters_beside_his_foot() {
    // The unit he fights stands beside his own, and counts.
    let mut game = board("Gaul");
    assert_eq!(edge(&game), [2.0; 4]);
    game.spawn_test_unit("warrior", 0, (3, 4));
    game.spawn_test_unit("builder", 0, (4, 5));
    assert_eq!(edge(&game), [4.0; 4]);
    // `ABILITY_AMBIORIX_NEIGHBOR_COMBAT_BONUS` leaves the cavalry out.
    let knight = game.spawn_test_unit("knight", 0, OURS);
    assert_eq!(game.leader_unit_strength(&game.units[&knight]), 0.0);
}

#[cfg(any())]
fn hojo_fights_better_beside_the_coast() {
    let mut game = board("Japan");
    assert_eq!(edge(&game), [0.0; 4]);
    set(&mut game, (6, 4), |tile| tile.terrain = "coast".into());
    assert_eq!(edge(&game), [5.0, 5.0, 0.0, 0.0]);
    let galley = game.spawn_test_unit("galley", 0, OURS);
    let galley = game.units[&galley].clone();
    // Both rows ask the one question of the tile under attack, so a ship has
    // its 5 against the shore and a land unit against a ship.
    assert_eq!(game.ground_strength(&galley, (6, 4)), 5.0);
    assert_eq!(game.ground_strength(&galley, THEIRS), 5.0);
    assert_eq!(game.ground_strength(&galley, OURS), 0.0);
    game.remove_unit(galley.id);
    let warrior = game.spawn_test_unit("warrior", 0, OURS);
    assert_eq!(game.ground_strength(&game.units[&warrior], (6, 4)), 5.0);
    // Embarked it stands in shallow water itself.
    game.relocate(warrior, (6, 4));
    assert!(game.is_embarked(&game.units[&warrior]));
    assert_eq!(game.ground_strength(&game.units[&warrior], (6, 4)), 5.0);
    game.remove_unit(warrior);
    // Tokugawa's Japan has none of it.
    observe(&mut game, "LEADER_TOKUGAWA");
    assert_eq!(edge(&game), [0.0; 4]);
}

#[cfg(any())]
fn the_leaders_a_civilization_can_also_be_played_without_need_to_be_seen() {
    for (civ, leader) in [
        ("Greece", "LEADER_GORGO"),
        ("Ottomans", "LEADER_SULEIMAN_ALT"),
        ("Persia", "LEADER_NADER_SHAH"),
    ] {
        let mut game = board(civ);
        game.players[0].policies.insert("discipline".into());
        assert_eq!(edge(&game), [0.0; 4], "{civ}");
        observe(&mut game, leader);
        let expected = match civ {
            // One Military policy slotted.
            "Greece" => [1.0; 4],
            "Ottomans" => [4.0; 4],
            // Only striking, and only at a unit at full health.
            _ => [5.0, 5.0, 0.0, 0.0],
        };
        assert_eq!(edge(&game), expected, "{leader}");
        game.turn = 99;
        let expected = if civ == "Persia" { [0.0; 4] } else { expected };
        assert_eq!(edge(&game), expected, "{leader}, wounded");
    }
}

#[cfg(any())]
fn ages_religions_and_wounds_decide_the_rest() {
    let mut game = board("Mapuche");
    assert_eq!(edge(&game), [0.0; 4]);
    game.players[1].age = "golden".into();
    assert_eq!(edge(&game), [10.0; 4]);

    let mut game = board("Ottomans");
    observe(&mut game, "LEADER_SULEIMAN_ALT");
    game.players[1].age = "golden".into();
    assert_eq!(edge(&game), [0.0; 4]);

    let mut game = board("Spain");
    game.players[0].religion = Some("Catholicism".into());
    assert_eq!(edge(&game), [0.0; 4]);
    game.players[1].religion = Some("Islam".into());
    assert_eq!(edge(&game), [5.0; 4]);

    let mut game = board("Scythia");
    assert_eq!(edge(&game), [0.0; 4]);
    game.turn = 99;
    assert_eq!(edge(&game), [5.0, 5.0, 0.0, 0.0]);
}

/// `civvis-t12-20261220T174847Z`: "+5 from Adventures of Enkidu" in 94 previews
/// of Gilgamesh's. His ally Dido had it too (`civvis-t12-20261221T014648Z`), and
/// so did the units of rival allies of his that we struck.
#[cfg(any())]
fn gilgamesh_and_his_ally_fight_better_against_a_common_foe() {
    let allied = |ours: &str, ally: &str| {
        let mut game = Game::new_full(3, 20, 14, 591_106, 250, 0, false);
        for id in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(id);
        }
        for (player, civ) in game.players.iter_mut().zip([ours, "Rome", ally]) {
            player.civ = civ.into();
        }
        for (one, other) in [(0, 2), (2, 0)] {
            game.players[one].alliances.insert(
                other,
                AllianceState {
                    kind: "research".to_string(),
                    points: 0.0,
                    level: 1,
                    ends: game.turn + 30,
                },
            );
        }
        game.at_war.insert(pair(0, 1));
        game.at_war.insert(pair(1, 2));
        let foe = game.spawn_test_unit("warrior", 1, THEIRS);
        (game, foe)
    };
    let has = |game: &Game, foe: u32| {
        let mut game = game.clone();
        let ours = game.spawn_test_unit("warrior", 0, OURS);
        let (ours, foe) = (&game.units[&ours], &game.units[&foe]);
        [true, false].map(|attacking| game.leader_strength_against_unit(ours, foe, attacking))
    };
    for (ours, ally, bonus) in [
        ("Sumeria", "Phoenicia", 5.0),
        ("Phoenicia", "Sumeria", 5.0),
        ("Phoenicia", "Rome", 0.0),
    ] {
        let (game, foe) = allied(ours, ally);
        assert_eq!(has(&game, foe), [bonus; 2], "{ours} with {ally}");
    }
    // Not against a foe the ally is at peace with, nor barbarians, nor once
    // the alliance has ended.
    let (mut game, foe) = allied("Sumeria", "Phoenicia");
    game.at_war.remove(&pair(1, 2));
    assert_eq!(has(&game, foe), [0.0; 2]);
    let (mut game, foe) = allied("Sumeria", "Phoenicia");
    game.players[1].is_barbarian = true;
    assert_eq!(has(&game, foe), [0.0; 2]);
    let (mut game, foe) = allied("Sumeria", "Phoenicia");
    game.turn += 30;
    assert_eq!(has(&game, foe), [0.0; 2]);
}

/// The card asks the era of the unit it meets. Its owner's says nothing, and a
/// city has none.
#[cfg(any())]
fn cyber_warfare_reads_the_era_of_the_unit() {
    let mut game = board("Rome");
    let ours = game.spawn_test_unit("warrior", 0, OURS);
    let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
    for tech in ["robotics", "lasers", "satellites"] {
        game.players[1].techs.insert(crate::name::Name::new(tech));
    }
    let read = |game: &Game| {
        [
            "warrior",
            "tank",
            "helicopter",
            "modern_armor",
            "giant_death_robot",
        ]
        .map(|kind| {
            let mut foe = game.units[&theirs].clone();
            foe.kind = crate::name::Name::new(kind);
            [true, false].map(|attacking| game.matchup_bonus(ours, &foe, attacking))
        })
    };
    let bare = read(&game);
    let against_a_city = game.matchup_bonus_against_player(0, 1);
    game.players[0]
        .policies
        .insert(crate::name!("cyber_warfare"));
    let carded = read(&game);
    let gained: Vec<[f64; 2]> = (0..5)
        .map(|i| [carded[i][0] - bare[i][0], carded[i][1] - bare[i][1]])
        .collect();
    assert_eq!(gained, [[0.0; 2], [0.0; 2], [0.0; 2], [10.0; 2], [10.0; 2]]);
    assert_eq!(game.matchup_bonus_against_player(0, 1), against_a_city);
}
