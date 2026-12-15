//! `border-cities-wall-against-the-stronger-2`: the border climbs the tiers.
use super::*;

/// Our unwalled capital at (12, 10), a second city at (24, 10) behind
/// Ancient Walls, and a rival city `gap` tiles east of it. Both of our
/// cities make 30 Production (a Builder at the head takes two turns) and 100
/// Science; every ancestor of Castles is known. The rival fields `theirs` to
/// our 100 and has denounced us.
fn walled_border(gap: i32, theirs: f64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (24 + gap, 10), None);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.pop = 6;
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    game.observed_city_yield_adjustments = Arc::new(
        [capital, front]
            .into_iter()
            .map(|cid| {
                (
                    cid,
                    crate::rules::Yields {
                        production: 30.0,
                        science: 100.0,
                        ..Default::default()
                    },
                )
            })
            .collect(),
    );
    game.current = 0;
    game.turn = 150;
    game.record_contact(0, 1);
    let castles = crate::name!("castles");
    let held: Vec<_> = game.rules.tech_ancestors[castles.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    game.players[0].techs.extend(held);
    game.players[1].denounced_until.insert(0, 180);
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, theirs);
    assert!(!game.is_at_war(0, 1));
    for cid in [capital, front] {
        game.apply(
            0,
            &Action::Produce {
                city: cid,
                item: builder(),
            },
        )
        .unwrap();
    }
    (game, capital, front)
}

fn climbing() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_border_cities_wall_against_the_stronger_2();
    ai
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn medieval() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

#[cfg(any())]
fn a_hostile_stronger_neighbour_calls_castles_for_the_walled_border() {
    // Rome, civvis-t11-20261211T232732Z: India, 4 tiles off, Unfriendly
    // from t148 at 1.2-1.3x; it declared at t171 and took Rome at t174.
    let (game, _, front) = walled_border(4, 130.0);
    let castles = crate::name!("castles");
    let mut ai = AdvancedAi::new();
    ai.enable_border_cities_wall_against_the_stronger();
    assert_eq!(ai.border_climb_research(&game, 0), None, "version 1 alone");
    let ai = climbing();
    let (rival, distance, ratio) = ai.border_climb_threat(&game, 0, front).unwrap();
    assert_eq!((rival, distance), (1, 4));
    assert!((ratio - 1.3).abs() < 1e-9);
    assert_eq!(ai.border_climb_research(&game, 0), Some(castles));
    let reason = ai.border_climb_research_reason(&game, 0, castles).unwrap();
    assert!(
        reason.contains("border-cities-wall-against-the-stronger-2"),
        "{reason}"
    );
}

#[cfg(any())]
fn a_calm_far_or_weaker_neighbour_asks_for_nothing() {
    for case in ["calm", "far", "weaker", "friendly reading"] {
        let (mut game, _, front) = walled_border(4, 130.0);
        match case {
            "calm" => {
                game.players[1].denounced_until.clear();
            }
            "far" => {
                game = walled_border(12, 130.0).0;
            }
            "weaker" => {
                Arc::make_mut(&mut game.observed_military_power).insert(1, 90.0);
            }
            _ => {
                // The host's reading outranks the modelled denouncement.
                game.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".to_string());
            }
        }
        let ai = climbing();
        assert_eq!(ai.border_climb_threat(&game, 0, front), None, "{case}");
        assert_eq!(ai.border_climb_research(&game, 0), None, "{case}");
    }
}

#[cfg(any())]
fn the_hosts_unfriendly_reading_counts_as_hostile() {
    let (mut game, _, front) = walled_border(4, 130.0);
    game.players[1].denounced_until.clear();
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    assert!(climbing().border_climb_threat(&game, 0, front).is_some());
}

#[cfg(any())]
fn a_known_castles_raises_the_medieval_walls_at_the_head() {
    let (mut game, capital, front) = walled_border(4, 130.0);
    game.players[0].techs.insert(crate::name!("castles"));
    assert!(game.can_produce(0, front, &medieval()));
    let ai = climbing();
    assert_eq!(ai.border_climb_research(&game, 0), None, "Castles is known");
    ai.claim_border_walls_climb(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&medieval()));
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder()));
    // Off, nothing is claimed.
    let (mut off_game, _, off_front) = walled_border(4, 130.0);
    off_game.players[0].techs.insert(crate::name!("castles"));
    AdvancedAi::new().claim_border_walls_climb(&mut off_game, 0);
    assert_eq!(off_game.cities[&off_front].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn medieval_walls_name_siege_tactics_inside_the_window_only() {
    let (mut game, _, front) = walled_border(4, 130.0);
    game.cities
        .get_mut(&front)
        .unwrap()
        .buildings
        .push(crate::name!("medieval_walls"));
    assert_eq!(
        AdvancedAi::border_climb_tier(&game, front),
        Some((
            crate::name!("renaissance_walls"),
            crate::name!("siege_tactics")
        ))
    );
    let ai = climbing();
    // Without Castles, Siege Tactics is not yet researchable.
    assert_eq!(ai.border_climb_research(&game, 0), None);
    game.players[0].techs.insert(crate::name!("castles"));
    let siege = crate::name!("siege_tactics");
    let expected = BasicAi::era_window_techs(&game, 0)
        .contains(&siege)
        .then_some(siege);
    assert_eq!(ai.border_climb_research(&game, 0), expected);
}

#[cfg(any())]
fn version_two_carries_the_first_tier() {
    let (mut game, _, front) = walled_border(4, 130.0);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.buildings.retain(|b| *b != crate::name!("walls"));
        city.wall_hp = 0;
    }
    game.players[0].techs.insert(crate::name!("masonry"));
    climbing().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(
        game.cities[&front].queue.first(),
        Some(&Item::Building {
            building: crate::name!("walls")
        })
    );
}

#[cfg(any())]
fn version_two_is_opt_in() {
    let ai = AdvancedAi::new();
    assert!(!ai.border_cities_wall_against_the_stronger_2);
    let (game, _, front) = walled_border(4, 130.0);
    assert_eq!(ai.border_climb_threat(&game, 0, front), None);
}
