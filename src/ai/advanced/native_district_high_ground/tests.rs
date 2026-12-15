use super::*;
use std::sync::Arc;

fn coast(family: &str, civ: &str) -> (Game, u32, Name, Pos, Pos) {
    let mut g = Game::new_full(1, 24, 16, 91_989, 250, 0, false);
    g.players[0].civ = civ.to_string();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    let cid = g.found_city_for(0, center, None);
    g.remove_unit(settler);
    g.cities.get_mut(&cid).unwrap().pop = 9;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    let district = g.civ_district_variant(0, family);
    let sites = g.district_sites(cid, district);
    let (old, dry) = (sites[0], sites[1]);
    g.map.tiles.get_mut(&old).unwrap().coastal_lowland = 2;
    g.host_observed = Arc::new([old, dry].into_iter().collect());
    Arc::make_mut(&mut g.host_district_plots)
        .entry(cid)
        .or_default()
        .insert(district, [old, dry].into_iter().collect());
    (g, cid, district, old, dry)
}

#[cfg(any())]
fn equal_high_ground_keeps_each_native_specialty_and_its_unique_replacement() {
    for (family, civ, concrete) in [
        ("holy_site", "Mali", "holy_site"),
        ("holy_site", "Russia", "lavra"),
        ("theater_square", "Korea", "theater_square"),
        ("industrial_zone", "Germany", "hansa"),
    ] {
        let (g, cid, district, old, dry) = coast(family, civ);
        assert_eq!(district, concrete);
        assert_eq!(
            g.district_yields(district, old),
            g.district_yields(district, dry)
        );
        assert_eq!(
            AdvancedAi::new().native_district_high_ground_position(&g, 0, cid, district, old),
            Some(dry),
            "{family} ({concrete})"
        );
    }
}

#[cfg(any())]
fn a_dry_choice_must_be_observed_and_on_this_citys_exact_menu() {
    let (mut g, cid, district, old, dry) = coast("holy_site", "Mali");
    let ai = AdvancedAi::new();
    Arc::make_mut(&mut g.host_observed).remove(&dry);
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
    Arc::make_mut(&mut g.host_observed).insert(dry);
    Arc::make_mut(&mut g.host_district_plots).clear();
    // A short-lived offer from a previous refusal is not the exact menu.
    Arc::make_mut(&mut g.host_district_sites)
        .entry(cid)
        .or_default()
        .insert(district, [old, dry].into_iter().collect());
    assert!(g.can_produce(0, cid, &Item::District { district, pos: dry }));
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
}

#[cfg(any())]
fn a_stronger_lowland_site_does_not_trade_away_its_faith_for_dry_ground() {
    let (mut g, cid, district, old, dry) = coast("holy_site", "Mali");
    let around_dry = g.nbrs(dry);
    let mountain = g
        .nbrs(old)
        .into_iter()
        .find(|p| *p != dry && *p != g.cities[&cid].pos && !around_dry.contains(p))
        .expect("adjacent plots have distinct outer neighbors");
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    assert!(g.district_yields(district, old).faith > g.district_yields(district, dry).faith);
    assert_eq!(
        AdvancedAi::new().native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
}

#[cfg(any())]
fn completed_barrier_or_placed_foundation_keeps_the_current_site() {
    let (mut g, cid, district, old, dry) = coast("industrial_zone", "Mali");
    let ai = AdvancedAi::new();
    let barrier = crate::name!("flood_barrier");
    g.cities.get_mut(&cid).unwrap().buildings.push(barrier);
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
    g.cities
        .get_mut(&cid)
        .unwrap()
        .pillaged_buildings
        .insert(barrier);
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, district, old),
        Some(dry)
    );
    g.map.tiles.get_mut(&old).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district,
            cost: 150.0,
        });
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
}

#[cfg(any())]
fn the_campus_rule_is_independent() {
    let (g, cid, district, old, _) = coast("campus", "France");
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Science)
            .native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
}
