use super::*;
use crate::rules::Rules;

/// The chart has to be a rectangle before anything reading it by column
/// means what it says. A short row would shift every cell after it north
/// and west without any of the tables below noticing.
#[test]
fn the_chart_is_rectangular() {
    for (row, line) in CHART.iter().enumerate() {
        assert_eq!(
            line.len() as i32,
            WIDTH,
            "chart row {row} is {} cells wide, not {WIDTH}",
            line.len()
        );
        assert!(
            line.bytes()
                .all(|cell| matches!(cell, b'~' | b':' | b'.' | b'#')),
            "chart row {row} has a cell that is not sea, shoal, shore or inland"
        );
    }
}

/// Sixty ships of the line, which is the count both fleets are known by:
/// twenty-seven against thirty-three. If either table is edited into a
/// different battle, this is where it is caught.
#[test]
fn both_fleets_are_the_size_history_records() {
    assert_eq!(BRITISH.len(), 27, "Nelson had twenty-seven of the line");
    assert_eq!(COMBINED.len(), 33, "the Combined Fleet had thirty-three");
}

/// Every ship rates something a ship of the line rated, and the two fleets
/// carry the rates history gave them. A gun figure typed with a digit
/// missing would otherwise silently move a ship between bands.
#[test]
fn every_ship_rates_what_a_ship_of_the_line_rated() {
    for ship in BRITISH.iter().chain(COMBINED.iter()) {
        assert!(
            (64..=136).contains(&ship.guns),
            "{} rates {} guns, which is not a ship of the line",
            ship.name,
            ship.guns
        );
    }
    let heaviest = COMBINED.iter().max_by_key(|ship| ship.guns).unwrap();
    assert_eq!(
        heaviest.guns, 136,
        "the Santisima Trinidad was the largest ship afloat"
    );
    assert!(heaviest.name.starts_with("Santisima Trinidad"));
    // First rates: three British against four. The Combined Fleet was the
    // heavier as well as the larger, which is the position Nelson chose to
    // attack and the reason it is worth modelling at all.
    let first_rates = |fleet: &[Ship]| fleet.iter().filter(|ship| ship.guns >= 100).count();
    assert_eq!(first_rates(&BRITISH), 3);
    assert_eq!(first_rates(&COMBINED), 4);
}

/// A ship's rate reaches the board as promotions, by one rule applied to
/// both fleets — and every promotion it grants has to be one the Frigate
/// could take and one that does something in *this* battle. Most of the
/// naval tree is anti-land, anti-district, anti-air or healing, and a
/// grant out of those branches would look like modelling while changing
/// nothing.
#[test]
fn a_ships_rate_grants_promotions_that_do_something_here() {
    let rules = Rules::embedded();
    // What a fleet action can actually feel: a bigger broadside against
    // ships, and reach. Nothing else on the board is a land unit, a
    // district or an aircraft, and `unit_heal_rate` returns 0 on every
    // Tactics map, so a healing promotion is inert here by construction.
    let live = ["ranged_vs_naval", "ranged_vs_units", "range"];
    for guns in [64u16, 74, 80, 98, 100, 112, 136] {
        let granted = rate_promotions(guns);
        let held: BTreeSet<&str> = granted.iter().copied().collect();
        assert_eq!(
            held.len(),
            granted.len(),
            "{guns} guns grants a promotion twice"
        );
        for name in granted {
            let spec = rules
                .promotions
                .get(&crate::name::Name::new(name))
                .unwrap_or_else(|| panic!("{name} is not a promotion in the ruleset"));
            // The Frigate's own tree, so these are promotions this ship
            // could be offered rather than borrowed from another class.
            assert_eq!(
                spec.class, "naval_ranged",
                "{name} is a {} promotion, not one a ship of the line can take",
                spec.class
            );
            assert!(
                spec.effects
                    .keys()
                    .any(|effect| live.contains(&effect.as_str())),
                "{name} is granted at {guns} guns but its effects {:?} do nothing in a \
                     fleet action",
                spec.effects.keys().collect::<Vec<_>>()
            );
        }
    }

    // The ladder itself: a heavier ship never carries less, and never
    // loses something a lighter one has.
    assert!(rate_promotions(64).is_empty(), "a 64 is the plain ship");
    let ladder = [64u16, 74, 80, 98, 100, 112, 136];
    for pair in ladder.windows(2) {
        let (lighter, heavier) = (rate_promotions(pair[0]), rate_promotions(pair[1]));
        assert!(
            heavier.len() >= lighter.len() && lighter.iter().all(|name| heavier.contains(name)),
            "{} guns does not carry everything {} guns does",
            pair[1],
            pair[0]
        );
    }
    // The bands are read off the gun figure alone, so the same rate gets
    // the same ship whichever line she was in.
    assert_eq!(rate_promotions(74), rate_promotions(98));
    assert_eq!(rate_promotions(100), rate_promotions(136));
    // And a first rate is a ship of the line and no more. The band that
    // would have separated her was measured and removed — see
    // `rate_promotions` for the runs. Asserted rather than assumed,
    // because the tempting fix is to give the biggest ships the only
    // remaining lever (+1 attack range) and that lever decides the battle.
    assert_eq!(
        rate_promotions(136),
        rate_promotions(74),
        "a three-decker has been given something a 74 has not; re-measure before keeping it"
    );
    assert!(
        !rate_promotions(136).contains(&"coincidence_rangefinding"),
        "outranging the whole board turned this scenario into a rout inside thirty turns"
    );
}

/// Every ship is on open water, on the chart, and alone on her tile. Only
/// one military unit stands on a hex, so a duplicate coordinate would
/// silently drop a ship from the board — and a ship placed on the shore or
/// on the shoals could not be there at all.
#[test]
fn every_ship_is_afloat_and_on_her_own_tile() {
    let mut taken: BTreeSet<(i32, i32)> = BTreeSet::new();
    for Ship {
        at: (col, row),
        name: ship,
        ..
    } in BRITISH.iter().chain(COMBINED.iter())
    {
        assert!(
            (0..WIDTH).contains(col) && (0..HEIGHT).contains(row),
            "{ship} is off the chart at ({col}, {row})"
        );
        assert_eq!(
            cell(*col, *row),
            Some(b'~'),
            "{ship} is not on open water at ({col}, {row})"
        );
        assert!(
            taken.insert((*col, *row)),
            "{ship} shares a tile at ({col}, {row})"
        );
    }
    assert_eq!(
        taken.len(),
        60,
        "sixty ships of the line were in the action"
    );
}

/// The seats are the two commanders-in-chief, in that order. Britain first
/// is the whole of "Britain moves first", so it is asserted rather than
/// left to the order two constants happen to be written in.
#[test]
fn the_seats_are_victory_then_bucentaure() {
    assert_eq!(FLAGSHIPS[0], BRITISH[0].at);
    assert!(BRITISH[0].name.starts_with("Victory"));
    assert_eq!(FLAGSHIPS[1], COMBINED[11].at);
    assert!(COMBINED[11].name.starts_with("Bucentaure"));
}

/// The two British columns start west of the Combined Fleet's line, and
/// clear of it. A scenario whose fleets began interleaved would open with
/// the approach already over — and the approach is the battle.
#[test]
fn the_british_are_to_windward_with_water_still_to_cross() {
    let van_and_line = COMBINED.iter().map(|ship| ship.at.0).min().unwrap();
    let leading_briton = BRITISH.iter().map(|ship| ship.at.0).max().unwrap();
    assert!(
        leading_briton < van_and_line,
        "the leading British ship is at column {leading_briton}, not west of the \
             Combined Fleet's nearest ship at {van_and_line}"
    );
    // Collingwood beat Nelson into action, so his column starts nearer.
    let royal_sovereign = &BRITISH[11];
    assert!(royal_sovereign.name.starts_with("Royal Sovereign"));
    assert!(
        royal_sovereign.at.0 > BRITISH[0].at.0,
        "Royal Sovereign should start ahead of Victory"
    );
}

/// The Combined Fleet's line has to be sailable along its whole length, or
/// the crescent is really two fleets with a wall between them.
#[test]
fn the_enemy_line_stands_in_open_water_from_van_to_rear() {
    let rows: Vec<i32> = COMBINED.iter().map(|ship| ship.at.1).collect();
    let (top, bottom) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
    assert!(
        bottom - top >= 20,
        "the line should span most of the map north to south"
    );
    for row in top..=bottom {
        assert!(
            COMBINED.iter().any(|ship| ship.at.1 == row),
            "the line has a gap at row {row}"
        );
    }
}

/// The cape is under the Combined Fleet's lee, which is the position they
/// could not retreat out of. Shoals exist, and they are to seaward of the
/// headland where a fleet driven east would strike them first.
#[test]
fn cape_trafalgar_and_its_shoals_are_on_the_lee_side() {
    let shoals: Vec<(i32, i32)> = (0..HEIGHT)
        .flat_map(|row| (0..WIDTH).map(move |col| (col, row)))
        .filter(|(col, row)| cell(*col, *row) == Some(b':'))
        .collect();
    assert!(!shoals.is_empty(), "the cape has no shoals");
    for (col, row) in &shoals {
        assert!(
            !is_sea(col + 2, *row) || cell(col + 2, *row) == Some(b':'),
            "the shoal at ({col}, {row}) has open water behind it rather than the cape"
        );
    }
    let rear = COMBINED.last().unwrap().at;
    assert!(
        shoals.iter().any(|(col, _)| *col > rear.0),
        "the shoals should lie to leeward of the Combined Fleet's rear"
    );
}

/// Nine flag officers, where history put them, rated on one scale.
///
/// The counts are the load-bearing part: three British flags against six
/// in the Combined Fleet is why an admiral's rating is spent on his
/// fleet's flanking rather than on his own hull — see
/// `fleet_flanking_bonus_pct`. If a rating is ever edited, this says out
/// loud that the larger fleet still holds more flags.
#[test]
fn the_nine_flag_officers_are_aboard_the_ships_they_flew_in() {
    let flags = |fleet: &'static [Ship]| -> Vec<&'static Ship> {
        fleet.iter().filter(|ship| ship.stars > 0).collect()
    };
    let (british, combined) = (flags(&BRITISH), flags(&COMBINED));
    assert_eq!(british.len(), 3, "Nelson, Collingwood and Northesk");
    assert_eq!(
        combined.len(),
        6,
        "Villeneuve, Gravina, Alava, Magon, Dumanoir, Cisneros"
    );
    assert!(
        combined.len() > british.len(),
        "the Combined Fleet held more flags, which is the whole reason a \
             per-flagship bonus was rejected"
    );
    for ship in british.iter().chain(combined.iter()) {
        assert!(
            (2..=5).contains(&ship.stars),
            "{} is rated {} stars, off the 2-to-5 scale",
            ship.name,
            ship.stars
        );
    }
    let nelson = commander_in_chief(0);
    let villeneuve = commander_in_chief(1);
    assert!(nelson.name.contains("Nelson") && nelson.stars == 5);
    assert!(villeneuve.name.contains("Villeneuve") && villeneuve.stars == 2);

    // The threshold is what turns more Combined flags into less Combined
    // advantage, so it is asserted as the counts rather than as a rule.
    let worth = |fleet: &'static [Ship]| -> usize {
        fleet
            .iter()
            .filter(|ship| admiral_formation(ship.stars) > 0)
            .count()
    };
    assert_eq!(worth(&BRITISH), 2, "Nelson and Collingwood");
    assert_eq!(worth(&COMBINED), 1, "Gravina alone");
    assert!(
        worth(&BRITISH) > worth(&COMBINED),
        "the side with fewer flags must still come out ahead on the ones that count"
    );
    assert_eq!(
        admiral_formation(3),
        0,
        "three stars is not a fighting tier"
    );
    assert_eq!(admiral_formation(4), 1);
    assert_eq!(admiral_formation(5), 1);
}
