//! Two tiles that differ in one field are two tiles.

use super::*;
use std::mem::{offset_of, size_of};

#[test]
fn a_tile_that_differs_in_any_field_is_not_the_same() {
    let plain = Tile::new((0, 0));
    let name = |id: &str| Some(Name::new(id));
    let site = |cost: f64| {
        Some(DistrictFoundation {
            district: Name::new("campus"),
            cost,
        })
    };
    type Change = Box<dyn Fn(&mut Tile)>;
    let mut changes: Vec<(String, Change)> = Vec::new();
    macro_rules! differs {
        ($($field:ident = $value:expr;)*) => {
            $({
                let value = $value;
                let change = move |tile: &mut Tile| tile.$field = value;
                changes.push((stringify!($field).to_string(), Box::new(change)));
            })*
        };
    }
    differs! {
        terrain = Name::new("tundra");
        assumed_traversable = true;
        assumed_navigable = true;
        feature = name("forest");
        hills = true;
        resource = name("wheat");
        improvement = name("farm");
        improvement_owner = Some(0);
        pillaged = true;
        district = name("campus");
        district_foundation = site(54.0);
        wonder = name("petra");
        wonder_foundation = name("petra");
        owner_city = Some(0);
        riverside = true;
        road = 1;
        pillaged_road = 1;
        continent = Some(0);
        disaster_faith = 1.0;
        disaster_food = 1.0;
        disaster_production = 1.0;
        disaster_science = 1;
        disaster_culture = 1;
        drought = true;
        coastal_lowland = 1;
        flooded = true;
        submerged = true;
        still_walked = true;
        second_growth = true;
        jahazi_boats = true;
        fallout_until = 1;
        storm = name("tornado");
    }
    for edge in 0..6 {
        let river = move |tile: &mut Tile| tile.river_edges[edge] = true;
        changes.push((format!("river {edge}"), Box::new(river)));
        let cliff = move |tile: &mut Tile| tile.cliff_edges[edge] = true;
        changes.push((format!("cliff {edge}"), Box::new(cliff)));
    }
    let changed: Vec<(&str, Tile)> = (changes.iter())
        .map(|(what, change)| {
            let mut tile = plain;
            change(&mut tile);
            (what.as_str(), tile)
        })
        .collect();
    for (at, (what, tile)) in changed.iter().enumerate() {
        assert!(tile.same_contents(tile), "{what}");
        assert!(tile.compare_contents::<true>(tile), "{what}");
        assert!(!tile.compare_contents::<true>(&plain), "{what}");
        assert!(!plain.compare_contents::<true>(tile), "{what}");
        assert!(
            !tile.same_contents(&plain) && !plain.same_contents(tile),
            "{what}"
        );
        for (other, unlike) in &changed[at + 1..] {
            assert!(!tile.same_contents(unlike), "{what} for {other}");
            assert!(!tile.compare_contents::<true>(unlike), "{what} for {other}");
        }
    }

    let (mut cheap, mut dear) = (plain, plain);
    (cheap.district_foundation, dear.district_foundation) = (site(54.0), site(60.0));
    assert!(!cheap.same_contents(&dear));
    let (mut elsewhere, mut minus) = (plain, plain);
    elsewhere.pos = (3, 4);
    minus.disaster_food = -0.0;
    assert!(plain.same_contents(&elsewhere) && plain != elsewhere);
    assert!(plain.same_contents(&minus), "no silt is no silt");
    assert!(plain.compare_contents::<true>(&elsewhere));
    assert!(plain.compare_contents::<true>(&minus));
    assert!(!cheap.compare_contents::<true>(&dear));
}

#[test]
fn lua_and_native_keep_the_same_float_comparisons() {
    let costs = [
        0.0,
        -0.0,
        80.0,
        f64::NAN,
        f64::from_bits(f64::NAN.to_bits() + 1),
    ];
    let tile = |cost, silt| {
        let mut t = Tile::new((0, 0));
        t.district_foundation = Some(DistrictFoundation {
            district: Name::new("campus"),
            cost,
        });
        t.disaster_faith = silt;
        t
    };
    for a in costs {
        for b in costs {
            let named = tile(a, b);
            for c in costs {
                for d in costs {
                    let other = tile(c, d);
                    assert_eq!(
                        named.compare_contents::<true>(&other),
                        named.compare_contents::<false>(&other)
                    );
                }
            }
        }
    }
}

/// [`Tile::packed`] names the small fields in this order, so that they are read
/// eight bytes at a time. A new one goes in there where the compiler puts it.
#[test]
fn small_fields_lie_side_by_side() {
    macro_rules! at {
        ($($field:ident)*) => { [$((stringify!($field), offset_of!(Tile, $field))),*] };
    }
    let follow = |fields: &[(&str, usize)], size: usize| {
        for pair in fields.windows(2) {
            assert_eq!(
                pair[0].1 + size,
                pair[1].1,
                "{} then {}",
                pair[0].0,
                pair[1].0
            );
        }
    };
    follow(&at![river_edges cliff_edges], 6);
    follow(
        &at![terrain feature resource improvement district wonder wonder_foundation storm],
        size_of::<Option<Name>>(),
    );
    follow(
        &at![assumed_traversable assumed_navigable hills pillaged riverside drought flooded submerged
             still_walked second_growth jahazi_boats road pillaged_road disaster_science disaster_culture coastal_lowland],
        1,
    );
}
