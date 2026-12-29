//! BBG replaces Aquaculture and moves every other Liang promotion.

use super::*;

fn capital(rules: BaseRuleset) -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(2, 26, 16, 91782, 200, 0)
    });
    game.players[0].civ = "Rome".into();
    game.players[0]
        .counters
        .insert("district_governor_titles".into(), 10);
    let id = found_capital(&mut game, 0);
    let center = game.cities[&id].pos;
    let sites = game.cities[&id]
        .owned_tiles
        .iter()
        .copied()
        .filter(|p| *p != center)
        .collect();
    (game, id, sites)
}

fn tile(g: &Game, at: Pos) -> Yields {
    g.player_tile_yields(0, at, &g.map.tiles[&at])
}

#[cfg(any())]
fn agriculture_and_zoning_require_a_settled_or_improved_resource() {
    let (mut g, id, sites) = capital(BaseRuleset::CplPractice);
    let center = g.cities[&id].pos;
    let positions = [center, sites[0], sites[1], sites[2], sites[3]];
    for (i, pos) in positions.into_iter().enumerate() {
        let t = g.map.tiles.get_mut(&pos).unwrap();
        t.terrain = crate::name!("grassland");
        t.feature = None;
        t.resource = (i != 3).then_some(crate::name!("wheat"));
        t.improvement = (i == 1 || i >= 3).then_some(crate::name!("farm"));
        t.pillaged = i == 4;
    }
    appoint_established(&mut g, 0, "liang", id, &[]);
    let before = positions.map(|pos| tile(&g, pos));
    assert!(g.do_promote_governor(0, "liang", "aquaculture").is_err());
    assert!(g
        .do_promote_governor(0, "liang", "zoning_commissioner")
        .is_err());
    g.do_promote_governor(0, "liang", "agriculture").unwrap();
    let food = positions.map(|pos| tile(&g, pos));
    g.do_promote_governor(0, "liang", "zoning_commissioner")
        .unwrap();
    for (i, pos) in positions.into_iter().enumerate() {
        let want = if i < 2 { 1.0 } else { 0.0 };
        assert_eq!(food[i].food - before[i].food, want, "site {i}");
        assert_eq!(food[i].production, before[i].production);
        assert_eq!(
            tile(&g, pos).production - food[i].production,
            want,
            "site {i}"
        );
    }
    assert_eq!(g.governor_effect(0, id, "district_production_pct"), 0.0);
}

#[cfg(any())]
fn reinforced_materials_pays_every_floodplain_and_volcanic_soil() {
    let (mut g, id, sites) = capital(BaseRuleset::Bbg);
    for (i, feature) in [
        "floodplains",
        "grassland_floodplains",
        "plains_floodplains",
        "volcanic_soil",
        "geothermal_fissure",
    ]
    .into_iter()
    .enumerate()
    {
        g.map.tiles.get_mut(&sites[i]).unwrap().feature = Some(Name::new(feature));
    }
    let before: Vec<_> = sites.iter().map(|&p| tile(&g, p).production).collect();
    appoint_established(&mut g, 0, "liang", id, &[]);
    g.do_promote_governor(0, "liang", "reinforced_materials")
        .unwrap();
    for i in 0..5 {
        let gain = tile(&g, sites[i]).production - before[i];
        assert_eq!(gain, if i < 4 { 1.0 } else { 0.0 });
    }
    assert_eq!(g.governor_effect(0, id, "disaster_immunity"), 1.0);
}

#[cfg(any())]
fn fisheries_need_navigation_and_the_inland_park_still_needs_liang() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, id, sites) = capital(rules);
        let park = sites[0];
        let water = *sites.iter().find(|&&pos| g.wdist(pos, park) > 1).unwrap();
        for pos in g.nbrs(park).into_iter().chain([park, water]) {
            let t = g.map.tiles.get_mut(&pos).unwrap();
            t.terrain = if pos == water {
                crate::name!("coast")
            } else {
                crate::name!("plains")
            };
            t.hills = false;
            t.feature = None;
            t.resource = None;
            t.improvement = None;
        }
        let fishery = crate::name!("fishery");
        let city_park = crate::name!("city_park");
        g.players[0].techs.insert(crate::name!("sailing"));
        assert!(!g.valid_improvements(0, water).contains(&fishery));
        g.players[0]
            .techs
            .insert(crate::name!("celestial_navigation"));
        assert!(g.valid_improvements(0, water).contains(&fishery));
        g.players[0].civics.insert(crate::name!("games_recreation"));
        assert!(!g.valid_improvements(0, park).contains(&city_park));
        appoint_established(&mut g, 0, "liang", id, &["reinforced_materials"]);
        g.do_promote_governor(0, "liang", "parks_and_recreation")
            .unwrap();
        assert!(g.valid_improvements(0, park).contains(&city_park));
        let housing = g.city_housing(&g.cities[&id]);
        let amenities = g.city_local_amenities(&g.cities[&id]);
        let bare = tile(&g, park);
        g.map.tiles.get_mut(&park).unwrap().improvement = Some(city_park);
        assert_eq!(tile(&g, park).science - bare.science, 3.0);
        assert_eq!(tile(&g, park).culture - bare.culture, 2.0);
        assert_eq!(g.city_housing(&g.cities[&id]) - housing, 2.0);
        assert_eq!(g.city_local_amenities(&g.cities[&id]) - amenities, 1);
        g.players[0].governor_roster.clear();
        g.sync_governor_cities(0);
        assert_eq!(tile(&g, park).culture - bare.culture, 2.0);
    }
}

#[cfg(any())]
fn housing_boom_counts_the_center_and_each_working_district_and_wonder_once() {
    for branch in [
        ["agriculture", "zoning_commissioner"],
        ["reinforced_materials", "parks_and_recreation"],
    ] {
        let (mut g, id, sites) = capital(BaseRuleset::Bbg);
        set_district(&mut g, id, sites[0], "aqueduct");
        set_district(&mut g, id, sites[1], "campus");
        set_district(&mut g, id, sites[2], "dam");
        g.map.tiles.get_mut(&sites[2]).unwrap().pillaged = true;
        let city = g.cities.get_mut(&id).unwrap();
        city.wonders.insert(crate::name!("oracle"), sites[3]);
        city.wonders.insert(crate::name!("pyramids"), sites[4]);
        city.ruined.insert(crate::name!("pyramids"));
        appoint_established(&mut g, 0, "liang", id, &branch);
        let before = &g.cities[&id];
        let housing = g.city_housing(before);
        let amenities = g.city_local_amenities(before);
        g.do_promote_governor(0, "liang", "water_works").unwrap();
        assert_eq!(g.city_housing(&g.cities[&id]) - housing, 4.0);
        assert_eq!(g.city_local_amenities(&g.cities[&id]) - amenities, 4);
    }
}
