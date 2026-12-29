use super::*;

/// A city on open grassland with Rome's plain rates, and its center.
fn board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    let cid = g.found_city_for(0, center, None);
    g.remove_unit(settler);
    g.map.clear_rivers();
    for pos in g.wdisk(center, 2) {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.owner_city = g.cities[&cid].owned_tiles.contains(&pos).then_some(cid);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = "Rome".to_string();
    (g, cid, center)
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn district(name: &str, pos: Pos) -> Item {
    Item::District {
        district: Name::new(name),
        pos,
    }
}

fn wonder(name: &str, pos: Pos) -> Item {
    Item::Wonder {
        wonder: Name::new(name),
        pos,
    }
}

/// What `item` is built at under `civ`, with `leader` seen if there is one.
fn rate(g: &mut Game, cid: u32, civ: &str, leader: Option<&str>, item: &Item) -> f64 {
    g.players[0].civ = civ.to_string();
    let observed = Arc::make_mut(&mut g.observed_leader_types);
    match leader {
        Some(leader) => observed.insert(0, leader.to_string()),
        None => observed.remove(&0),
    };
    let rate = g.item_prod_mult(0, cid, Some(item));
    (rate * 1000.0).round() / 1000.0
}

#[cfg(any())]
fn league_ta_seti_adds_ranged_ships_but_no_other_ships() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, cid, _) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        for kind in [
            "archer",
            "quadrireme",
            "frigate",
            "battleship",
            "missile_cruiser",
        ] {
            assert_eq!(rate(&mut g, cid, "Nubia", None, &unit(kind)), 1.3, "{kind}");
            assert_eq!(rate(&mut g, cid, "Rome", None, &unit(kind)), 1.0);
        }
        for kind in ["galley", "privateer", "catapult"] {
            assert_eq!(rate(&mut g, cid, "Nubia", None, &unit(kind)), 1.0, "{kind}");
        }
    }
}

#[cfg(any())]
fn league_pyramids_hurry_districts_in_their_own_city_even_in_the_second_ring() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, cid, center) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let ring = g.nbrs(center);
        let campus = district("campus", ring[0]);
        let far = g
            .wdisk(center, 2)
            .into_iter()
            .find(|&pos| g.wdist(center, pos) == 2)
            .unwrap();
        let at = |game: &mut Game| rate(game, cid, "Nubia", None, &campus);
        assert_eq!(at(&mut g), 1.2);
        let pyramid = Some(crate::name!("nubian_pyramid"));
        let tile = g.map.tiles.get_mut(&far).unwrap();
        tile.improvement = pyramid;
        tile.owner_city = Some(cid);
        g.cities.get_mut(&cid).unwrap().owned_tiles.push(far);
        assert_eq!(at(&mut g), if base.uses_bbg() { 1.4 } else { 1.2 });
        g.map.tiles.get_mut(&far).unwrap().pillaged = true;
        assert_eq!(at(&mut g), 1.2);
        let tile = g.map.tiles.get_mut(&ring[1]).unwrap();
        tile.improvement = pyramid;
        tile.owner_city = None;
        assert_eq!(at(&mut g), if base.uses_bbg() { 1.2 } else { 1.4 });
    }
}

#[cfg(any())]
fn units_are_trained_faster_only_in_the_class_the_trait_names() {
    let (mut g, cid, _) = board();
    for (civ, leader, name, paid) in [
        ("Ottomans", None, "catapult", 1.5),
        ("Ottomans", None, "warrior", 1.0),
        ("Ottomans", None, "settler", 1.0),
        ("Nubia", None, "archer", 1.3),
        ("Nubia", None, "quadrireme", 1.0),
        ("Norway", None, "galley", 1.5),
        ("Norway", Some("LEADER_HARDRADA"), "galley", 1.5),
        ("Norway", Some("LEADER_HARALD_ALT"), "galley", 1.0),
        ("Mongolia", None, "horseman", 1.0),
        ("Macedon", None, "warrior", 1.0),
        ("Phoenicia", None, "settler", 1.0),
    ] {
        assert_eq!(
            rate(&mut g, cid, civ, leader, &unit(name)),
            paid,
            "{civ} {name}"
        );
    }
}

#[cfg(any())]
fn districts_follow_the_leader_the_river_and_the_city_center() {
    let (mut g, cid, center) = board();
    let near = g.nbrs(center)[0];
    let campus = district("campus", near);
    let holy = district("holy_site", near);
    assert_eq!(rate(&mut g, cid, "Germany", None, &campus), 1.0);
    assert_eq!(rate(&mut g, cid, "Japan", None, &holy), 2.0);
    assert_eq!(rate(&mut g, cid, "Japan", None, &campus), 1.0);
    let tokugawa = Some("LEADER_TOKUGAWA");
    assert_eq!(rate(&mut g, cid, "Japan", tokugawa, &holy), 1.0);

    assert_eq!(rate(&mut g, cid, "Nubia", None, &campus), 1.2);
    let desert = g.nbrs(center)[3];
    g.map.tiles.get_mut(&desert).unwrap().improvement = Some(crate::name!("nubian_pyramid"));
    assert_eq!(rate(&mut g, cid, "Nubia", None, &campus), 1.4);

    let plaza = (crate::name!("government_plaza"), desert);
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(plaza.0, plaza.1);
    // Dido's 50% is part of the city's own Production, not of the build's speed.
    let district = |g: &mut Game, civ: &str| {
        g.players[0].civ = civ.to_string();
        g.order_production_pct(&g.cities[&cid], OrderKind::District)
    };
    assert_eq!(district(&mut g, "Phoenicia"), 50.0);
    assert_eq!(district(&mut g, "Nubia"), 0.0);
    assert_eq!(rate(&mut g, cid, "Phoenicia", None, &campus), 1.0);
    g.cities.get_mut(&cid).unwrap().districts.remove(plaza.0);
    assert_eq!(district(&mut g, "Phoenicia"), 0.0, "no Plaza here");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(plaza.0, plaza.1);

    assert_eq!(rate(&mut g, cid, "Hungary", None, &campus), 1.0);
    assert_eq!(rate(&mut g, cid, "Egypt", None, &campus), 1.0);
    assert!(g.map.set_river_edge(center, near, true));
    assert_eq!(rate(&mut g, cid, "Hungary", None, &campus), 1.5);
    assert_eq!(rate(&mut g, cid, "Egypt", None, &campus), 1.15);
    let library = building("library");
    assert_eq!(rate(&mut g, cid, "Hungary", None, &library), 1.0);
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("campus"), near);
    assert_eq!(rate(&mut g, cid, "Hungary", None, &library), 1.5);
    assert_eq!(
        rate(&mut g, cid, "Hungary", None, &building("granary")),
        1.0
    );
}

#[cfg(any())]
fn walls_flood_barriers_and_wonders_have_their_own_builders() {
    let (mut g, cid, center) = board();
    let at = g.nbrs(center)[1];
    for (civ, item, paid) in [
        ("Georgia", building("walls"), 1.5),
        ("Georgia", building("granary"), 1.0),
        ("Netherlands", building("flood_barrier"), 1.5),
        ("France", wonder("oracle", at), 1.0),
        ("France", wonder("forbidden_city", at), 1.2),
        ("France", wonder("eiffel_tower", at), 1.0),
    ] {
        assert_eq!(rate(&mut g, cid, civ, None, &item), paid, "{civ} {item:?}");
    }
}

#[cfg(any())]
fn golden_ages_pay_what_the_host_paid() {
    let (mut g, cid, center) = board();
    let at = g.nbrs(center)[1];
    g.players[0].age = "golden".to_string();
    for (dedication, item, paid) in [
        ("to_arms", unit("warrior"), 1.15),
        ("to_arms", unit("observation_balloon"), 1.15),
        ("to_arms", unit("builder"), 1.0),
        ("heartbeat_of_steam", wonder("oracle", at), 1.0),
        ("heartbeat_of_steam", wonder("statue_of_liberty", at), 1.1),
    ] {
        g.players[0].dedications.clear();
        g.players[0].dedications.insert(dedication.to_string());
        let paid_here = rate(&mut g, cid, "Rome", None, &item);
        assert_eq!(paid_here, paid, "{dedication} {item:?}");
    }
}

#[cfg(any())]
fn league_production_follows_the_district_family_and_leader() {
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, cid, center) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let at = g.nbrs(center)[0];
        let holy = district("holy_site", at);
        for (civ, leader, item, ordinary, league) in [
            ("Sweden", None, building("library"), 1.0, 1.5),
            ("Sweden", None, building("workshop"), 1.0, 1.5),
            ("Sweden", None, building("ancestral_hall"), 1.0, 1.5),
            ("Sweden", None, building("monument"), 1.0, 1.0),
            ("Sweden", None, district("campus", at), 1.0, 1.0),
            ("America", None, district("industrial_zone", at), 1.0, 2.0),
            (
                "America",
                Some("LEADER_ABRAHAM_LINCOLN"),
                district("aqueduct", at),
                1.0,
                2.0,
            ),
            (
                "America",
                Some("LEADER_T_ROOSEVELT"),
                district("aqueduct", at),
                1.0,
                1.0,
            ),
            ("America", None, building("factory"), 1.0, 1.0),
            (
                "England",
                Some("LEADER_ELEANOR_ENGLAND"),
                building("amphitheater"),
                1.0,
                2.0,
            ),
            (
                "France",
                Some("LEADER_ELEANOR_FRANCE"),
                building("amphitheater"),
                1.0,
                2.0,
            ),
            ("France", None, building("amphitheater"), 1.0, 1.0),
            (
                "China",
                Some("LEADER_QIN_ALT"),
                building("barracks"),
                1.0,
                1.5,
            ),
            ("China", None, building("barracks"), 1.0, 1.0),
            ("Mali", None, holy.clone(), 1.0, 1.1),
            (
                "Mali",
                Some("LEADER_SUNDIATA_KEITA"),
                holy.clone(),
                1.0,
                1.0,
            ),
            ("Mali", None, building("shrine"), 0.7, 1.1),
            (
                "Mali",
                Some("LEADER_SUNDIATA_KEITA"),
                building("shrine"),
                0.7,
                1.0,
            ),
            ("Norway", None, holy.clone(), 1.0, 1.5),
            ("Norway", Some("LEADER_HARALD_ALT"), holy, 1.0, 1.5),
            ("Norway", None, building("temple"), 1.0, 1.0),
            (
                "Norway",
                Some("LEADER_HARALD_ALT"),
                building("temple"),
                1.0,
                1.25,
            ),
        ] {
            let expected = if base.uses_bbg() { league } else { ordinary };
            assert_eq!(
                rate(&mut g, cid, civ, leader, &item),
                expected,
                "{base:?} {civ} {item:?}"
            );
        }
    }
}

#[cfg(any())]
fn egypt_checks_the_centers_river_separately_from_the_district() {
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, cid, center) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let near = g.nbrs(center)[0];
        let far = g.nbrs(center)[3];
        for (leader, first, second, other) in [
            (None, "commercial_hub", "theater_square", "holy_site"),
            (
                Some("LEADER_CLEOPATRA_ALT"),
                "campus",
                "encampment",
                "commercial_hub",
            ),
            (
                Some("LEADER_RAMSES"),
                "holy_site",
                "industrial_zone",
                "campus",
            ),
        ] {
            g.map.clear_rivers();
            let pay = |g: &mut Game, kind, pos| rate(g, cid, "Egypt", leader, &district(kind, pos));
            assert_eq!(pay(&mut g, first, near), 1.0);
            assert!(g.map.set_river_edge(center, near, true));
            assert_eq!(
                pay(&mut g, first, near),
                if base.uses_bbg() { 1.3 } else { 1.15 }
            );
            assert_eq!(
                pay(&mut g, second, far),
                if base.uses_bbg() { 1.15 } else { 1.0 }
            );
            assert_eq!(pay(&mut g, other, near), 1.15);
            assert_eq!(pay(&mut g, other, far), 1.0);
        }
    }
}

#[cfg(any())]
fn germany_has_one_more_district_in_every_city() {
    let (mut g, cid, _) = board();
    for (pop, rome) in [(1, 1), (3, 1), (4, 2), (7, 3)] {
        g.cities.get_mut(&cid).unwrap().pop = pop;
        for (civ, more) in [("Rome", 0), ("Germany", 1)] {
            g.players[0].civ = civ.to_string();
            let capacity = g.city_specialty_district_capacity(&g.cities[&cid]);
            assert_eq!(capacity, rome + more, "{civ} at {pop}");
        }
    }
}
