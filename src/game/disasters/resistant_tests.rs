//! Which improvements a disaster takes, and which it only pillages.
use super::*;

#[cfg(any())]
fn a_disaster_pillages_a_great_wall_and_never_destroys_it() {
    let ruin = DisasterDamage {
        improvement_destroyed: 1.0,
        improvement_pillaged: 1.0,
        ..DisasterDamage::default()
    };
    let seed = crate::rng::fixture_seed("RESISTANT", 4_248);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    let pos = *game.map.tiles.keys().next().unwrap();
    let mut after = |improvement: &str| {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = Some(Name::new(improvement));
        tile.pillaged = false;
        game.strike_tile_by_rows(pos, ruin, &mut Rng::new(1));
        let tile = &game.map.tiles[&pos];
        (tile.improvement.is_some(), tile.pillaged)
    };
    assert_eq!(after("farm"), (false, false));
    for pillaged in ["great_wall", "rock_hewn_church"] {
        assert_eq!(after(pillaged), (true, true), "{pillaged}");
    }
    for untouched in ["ski_resort", "mountain_tunnel", "qhapaq_nan"] {
        assert_eq!(after(untouched), (true, false), "{untouched}");
    }
}

#[cfg(any())]
fn a_drought_pillages_what_its_rows_name_and_an_extreme_one_takes_three_in_ten() {
    let seed = crate::rng::fixture_seed("RESISTANT", 4_248);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    let pos = *game.map.tiles.keys().next().unwrap();
    let mut struck = |improvement: &str, severity: u8, roll: u64| {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = Some(Name::new(improvement));
        tile.pillaged = false;
        game.resolve_drought(&[pos], severity, &mut Rng::new(roll));
        let tile = &game.map.tiles[&pos];
        (tile.improvement.is_some(), tile.pillaged)
    };
    for named in [
        "farm",
        "camp",
        "pasture",
        "plantation",
        "mound",
        "hacienda",
        "outback_station",
    ] {
        assert_eq!(struck(named, 1, 1), (true, true), "{named}");
    }
    assert_eq!(struck("mine", 2, 1), (true, false));
    let gone = (0..1_000).filter(|roll| struck("farm", 2, *roll) == (false, false));
    assert!((250..350).contains(&gone.count()));
}
