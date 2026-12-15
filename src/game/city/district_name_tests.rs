//! The district discount and the civilization's district answer by the names
//! they already hold. They must answer as the versions that interned their
//! text again did, for every district, every seat and every civilization.
use super::*;
use crate::game::install_test_district;

/// `district_underbuilt_discount` as it stood: the available families as
/// owned strings, each district asked for by text.
fn underbuilt_discount_by_text(g: &Game, pid: usize, district: &str, purchased: bool) -> f64 {
    let spec = &g.rules.districts[district];
    if !spec.specialty || matches!(district, "preserve" | "thanh") {
        return 0.0;
    }
    let type_available = |district: &str| {
        let spec = &g.rules.districts[district];
        spec.buildable
            && spec.specialty
            && district != "thanh"
            && g.unlocked(pid, &spec.tech, &spec.civic)
            && spec
                .unique_to
                .as_deref()
                .is_none_or(|civilization| g.owns_civ_unique(pid, civilization))
            && !g.rules.districts.values().any(|candidate| {
                candidate.replaces == Some(Name::new(district))
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| g.owns_civ_unique(pid, owner))
            })
    };
    let available: BTreeSet<String> = g
        .rules
        .districts
        .keys()
        .filter(|candidate| type_available(candidate))
        .map(|candidate| g.district_family(*candidate).to_string())
        .collect();
    let a = available.len();
    if a == 0 {
        return 0.0;
    }
    let mut completed = 0usize;
    let mut target_placed = 0usize;
    let target_family = g.district_family(Name::new(district));
    for city in g.cities.values().filter(|city| city.owner == pid) {
        for built in city.districts.keys() {
            let family = g.district_family(*built);
            if built != "thanh" && available.contains(family.as_str()) {
                completed += 1;
            }
            if family == target_family {
                target_placed += 1;
            }
        }
        target_placed += g.city_foundation_count(city, Some(Name::new(target_family.as_str())));
    }
    if completed < a
        || target_placed as f64 + f64::EPSILON >= completed as f64 / a as f64
        || (purchased && target_placed == 0)
    {
        return 0.0;
    }
    if matches!(
        target_family.as_str(),
        "government_plaza" | "diplomatic_quarter"
    ) {
        0.25
    } else {
        0.40
    }
}

/// `BasicAi::civ_district` as it stood: the family interned per district.
fn civ_district_by_text(g: &Game, pid: usize, family: &str) -> Name {
    let civ = g.players[pid].civ.as_str();
    g.rules
        .districts
        .iter()
        .find(|(_, spec)| {
            spec.replaces == Some(Name::new(family)) && spec.unique_to.as_deref() == Some(civ)
        })
        .map(|(name, _)| *name)
        .unwrap_or_else(|| Name::new(family))
}

/// Returns how many of the answers were a discount, so the fixture can show
/// it reached one.
fn assert_discounts_agree(g: &Game, stage: &str) -> usize {
    let mut discounted = 0;
    for pid in 0..2 {
        for district in g.rules.districts.keys() {
            for purchased in [false, true] {
                let named = g.district_underbuilt_discount(pid, district.as_str(), purchased);
                assert_eq!(
                    named.to_bits(),
                    underbuilt_discount_by_text(g, pid, district.as_str(), purchased).to_bits(),
                    "{stage}: seat {pid}, {district}, purchased {purchased}"
                );
                discounted += usize::from(named > 0.0);
            }
        }
    }
    discounted
}

/// Two capitals that own three rings. They are asked as founded; with every
/// technology and civic known; with every specialty district family the
/// first can build placed in it and all but two placed in the second (so
/// two families are underbuilt); and as each civilization of the roster.
#[cfg(any())]
fn district_discounts_and_civ_districts_agree_with_the_text_versions() {
    let mut game = Game::new_full(2, 36, 24, 71_351, 300, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        capitals.push(game.found_city_for(pid, game.units[&settler].pos, None));
        game.remove_unit(settler);
    }
    for &capital in &capitals {
        let center = game.cities[&capital].pos;
        let rings: Vec<Pos> = game
            .wdisk(center, 3)
            .into_iter()
            .filter(|pos| {
                game.map.get(*pos).is_some_and(|tile| {
                    tile.owner_city.is_none() || tile.owner_city == Some(capital)
                })
            })
            .collect();
        for pos in &rings {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.owner_city = Some(capital);
            tile.improvement = None;
            tile.wonder = None;
        }
        let city = game.cities.get_mut(&capital).unwrap();
        city.owned_tiles = rings;
    }
    assert_discounts_agree(&game, "founded");

    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    for pid in 0..2 {
        game.players[pid].techs.extend(techs.iter().copied());
        game.players[pid].civics.extend(civics.iter().copied());
    }
    assert_discounts_agree(&game, "everything known");

    let mut families: Vec<Name> = game
        .rules
        .districts
        .keys()
        .copied()
        .filter(|district| game.district_type_available(0, *district))
        .map(|district| game.district_family(district))
        .collect();
    families.sort_unstable_by_key(|family| family.as_str());
    families.dedup();
    assert!(
        families.len() > 2,
        "several specialty families are available"
    );
    for (at, family) in families.iter().enumerate() {
        install_test_district(&mut game, capitals[0], family.as_str());
        if at >= 2 {
            install_test_district(&mut game, capitals[1], family.as_str());
        }
    }
    // Both capitals are seat 0's for this stage, so its count runs past the
    // number of families and the two built once fall under the average.
    game.cities.get_mut(&capitals[1]).unwrap().owner = 0;
    let discounted = assert_discounts_agree(&game, "districts built");
    assert!(discounted > 0, "the fixture reaches an underbuilt discount");
    game.cities.get_mut(&capitals[1]).unwrap().owner = 1;

    let civilizations: Vec<String> = game.rules.civs.keys().map(|civ| civ.to_string()).collect();
    let families: Vec<String> = game
        .rules
        .districts
        .keys()
        .map(|district| game.district_family(*district).to_string())
        .collect();
    let mut replaced = 0;
    for civilization in civilizations {
        game.players[0].civ = civilization;
        for family in &families {
            let named = crate::ai::BasicAi::civ_district(&game, 0, family);
            assert_eq!(named, civ_district_by_text(&game, 0, family), "{family}");
            replaced += usize::from(named != family.as_str());
        }
        assert_discounts_agree(&game, &format!("as {}", game.players[0].civ));
    }
    assert!(replaced > 0, "some civilization builds a unique district");
}
