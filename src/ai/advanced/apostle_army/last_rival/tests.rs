use super::*;

const OURS: &str = "Buddhism";
const THEIRS: &str = "Hinduism";

/// A founder and two rivals on open grassland. Rival 2's one city follows us;
/// rival 1, at war with us, has one city of its own faith and a Warrior
/// beside it. Returns the game and rival 1's city.
fn one_left() -> (Game, u32) {
    let mut g = Game::new_full(3, 60, 24, 936_314, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let mut city = |owner: usize, at: Pos, faith: &str| {
        g.found_city_for(owner, at, None);
        let cid = g.player_city_ids(owner)[0];
        let city = g.cities.get_mut(&cid).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure.clear();
        city.pressure.insert(faith.into(), 500.0);
        cid
    };
    city(0, (6, 8), OURS);
    let last = city(1, (30, 8), THEIRS);
    city(2, (46, 8), OURS);
    g.players[0].religion = Some(OURS.into());
    g.players[1].religion = Some(THEIRS.into());
    g.at_war.insert((0, 1));
    g.spawn_unit("warrior", 1, (29, 8));
    g.current = 0;
    g.turn = 140;
    (g, last)
}

fn spreader(g: &mut Game, at: Pos, charges: i32) -> u32 {
    let uid = g.spawn_unit("apostle", 0, at);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(OURS.into());
    unit.charges = charges;
    uid
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_corps_comes_home_alive();
    ai.enable_religion_finishes_majorities();
    ai
}

/// ★ The 133025Z shape. The city asks two charges, so four given in two turns
/// are a wave: two Apostles with charges stop steering round the soldier, and
/// the one beside the city spreads where it stood in the soldier's reach.
#[cfg(any())]
fn a_wave_beside_the_last_rival_spreads_in_its_soldiers_reach() {
    let (mut g, last) = one_left();
    let near = spreader(&mut g, (30, 9), 3);
    let ai = seat();
    assert_eq!(ai.last_rival_to_press(&g, 0), None, "one is no wave");
    assert_eq!(ai.condemners_near(&g, 0, near).len(), 1);
    assert_eq!(
        ai.religious_unit_evades_raiders(&mut g.clone(), 0, near),
        Some(true),
        "alone it leaves"
    );

    let second = spreader(&mut g, (33, 8), 3);
    assert_eq!(ai.last_rival_to_press(&g, 0), Some(1));
    assert!(ai.condemners_near(&g, 0, near).is_empty());
    assert!(ai.advanced_missionary_step(&mut g, 0, near, true));
    assert_eq!(g.units[&near].charges, 2);
    assert_eq!(g.units[&near].pos, (30, 9));

    // The second walks in from the side the soldier does not hold, though its
    // reach covers that tile, and gives the charge that flips the city.
    for _ in 0..4 {
        if !ai.advanced_missionary_step(&mut g, 0, second, true) {
            break;
        }
    }
    let city = &g.cities[&last];
    let walked = &g.units[&second];
    assert_eq!(
        g.city_religion(city),
        Some(OURS),
        "{:?} {:?}, the second at {:?} with {} charges and {} moves",
        city.pressure,
        city.atheist_pressure,
        walked.pos,
        walked.charges,
        walked.moves_left
    );
}

/// Far spreaders, a single charge each and a second rival still to convert
/// leave the old rule standing.
#[cfg(any())]
fn no_wave_or_two_rivals_left_keeps_the_corps_out_of_reach() {
    let (mut g, _) = one_left();
    spreader(&mut g, (30, 9), 3);
    let far = spreader(&mut g, (30 - PRESS_REACH - 1, 8), 3);
    let ai = seat();
    assert_eq!(ai.last_rival_to_press(&g, 0), None, "too far to count");
    g.relocate(far, (30 - PRESS_REACH, 8));
    assert_eq!(ai.last_rival_to_press(&g, 0), Some(1));

    let mut spent = g.clone();
    spent.units.get_mut(&far).unwrap().charges = 1;
    assert_eq!(ai.last_rival_to_press(&spent, 0), None);

    let mut two = g.clone();
    let other = two.player_city_ids(2)[0];
    let city = two.cities.get_mut(&other).unwrap();
    city.pressure.clear();
    city.pressure.insert(THEIRS.into(), 500.0);
    assert_eq!(ai.last_rival_to_press(&two, 0), None);

    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(ai.last_rival_to_press(&peace, 0), None);

    // Cities we have not seen: a tiny pair of spreaders still holds off.
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(4);
    assert_eq!(ai.last_rival_to_press(&g, 0), None);
}

#[cfg(any())]
fn a_large_wave_presses_an_under_charted_at_war_final_holdout() {
    let (mut g, _) = one_left();
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(12);
    // Six full Apostles standing beside the last holdout's known border city
    // deliver 12 charges in two turns — enough to punch past border soldiers,
    // convert the known cities, and uncover the remaining interior.
    for pos in [(30, 9), (31, 8), (31, 9), (32, 8), (32, 9), (33, 8)] {
        spreader(&mut g, pos, 3);
    }
    let ai = seat();
    assert_eq!(ai.last_rival_to_press(&g, 0), Some(1));
}
