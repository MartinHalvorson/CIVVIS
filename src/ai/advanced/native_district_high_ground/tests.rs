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
        ("campus", "France", "campus"),
        ("commercial_hub", "Mali", "suguba"),
        ("entertainment_complex", "Brazil", "street_carnival"),
        ("aerodrome", "France", "aerodrome"),
        ("government_plaza", "France", "government_plaza"),
        ("diplomatic_quarter", "France", "diplomatic_quarter"),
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

/// Plots beside `old` and not beside `dry`, the city center left out.
fn beside_old_only(g: &Game, cid: u32, old: Pos, dry: Pos) -> Vec<Pos> {
    let around_dry = g.nbrs(dry);
    g.nbrs(old)
        .into_iter()
        .filter(|p| *p != dry && *p != g.cities[&cid].pos && !around_dry.contains(p))
        .collect()
}

#[cfg(any())]
fn a_point_of_adjacency_is_given_up_for_dry_ground() {
    let (mut g, cid, district, old, dry) = coast("holy_site", "Mali");
    let mountain = beside_old_only(&g, cid, old, dry)[0];
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    assert!(g.district_yields(district, old).faith > g.district_yields(district, dry).faith);
    assert_eq!(
        AdvancedAi::new().native_district_high_ground_position(&g, 0, cid, district, old),
        Some(dry)
    );
}

#[cfg(any())]
fn a_much_stronger_lowland_site_is_kept() {
    let (mut g, cid, district, old, dry) = coast("campus", "France");
    let outer = beside_old_only(&g, cid, old, dry);
    assert!(outer.len() >= 2);
    for pos in &outer[..2] {
        g.map.tiles.get_mut(pos).unwrap().feature = Some(crate::name!("geothermal_fissure"));
    }
    assert!(
        g.district_yields(district, old).science
            > g.district_yields(district, dry).science + DRY_GROUND_SLACK
    );
    assert_eq!(
        AdvancedAi::new().native_district_high_ground_position(&g, 0, cid, district, old),
        None
    );
}

#[cfg(any())]
fn a_plaza_goes_to_the_dry_site_beside_a_district() {
    let (mut g, cid, plaza, old, _) = coast("government_plaza", "France");
    let campus = g.civ_district_variant(0, "campus");
    // The first ring can lie on the board's edge: the city owns the second too.
    let center = g.cities[&cid].pos;
    for pos in g.wdisk(center, 2) {
        if g.map.get(pos).is_some_and(|tile| tile.owner_city.is_none()) {
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    // The model's own list stops at two sites; the host's menu has them all.
    let sites: Vec<Pos> = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center)
        .collect();
    // A Campus next to the first dry site and not to the second or to `old`.
    // The first is a hill: between equal sites the poorer, second one is taken.
    let (built, beside, away) = sites
        .iter()
        .flat_map(|&built| sites.iter().map(move |&beside| (built, beside)))
        .flat_map(|(built, beside)| sites.iter().map(move |&away| (built, beside, away)))
        .find(|&(built, beside, away)| {
            let near = g.nbrs(built);
            built != old
                && beside != old
                && away != old
                && away != built
                && near.contains(&beside)
                && !near.contains(&old)
                && !near.contains(&away)
        })
        .unwrap_or_else(|| panic!("no such triple among {sites:?}, old {old:?}"));
    g.map.tiles.get_mut(&beside).unwrap().hills = true;
    let menu = [old, beside, away];
    g.host_observed = Arc::new(menu.into_iter().collect());
    Arc::make_mut(&mut g.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .insert(plaza, menu.into_iter().collect());
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, plaza, old),
        Some(away)
    );
    g.map.tiles.get_mut(&built).unwrap().district = Some(campus);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(campus, built);
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, plaza, old),
        Some(beside)
    );
}

#[cfg(any())]
fn an_encampment_stays_where_defence_put_it() {
    let (mut g, cid, campus, old, dry) = coast("campus", "France");
    let encampment = g.civ_district_variant(0, "encampment");
    let menu = g.host_district_plots[&cid][&campus].clone();
    Arc::make_mut(&mut g.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .insert(encampment, menu);
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, campus, old),
        Some(dry)
    );
    assert_eq!(
        ai.native_district_high_ground_position(&g, 0, cid, encampment, old),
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
fn a_campus_moves_without_the_campus_gene() {
    let (g, cid, district, old, dry) = coast("campus", "France");
    for target in [VictoryTarget::Science, VictoryTarget::Diplomacy] {
        let ai = AdvancedAi::targeting(target);
        assert_eq!(
            ai.native_campus_above_sea_position(&g, 0, cid, old),
            None,
            "the gene is off"
        );
        assert_eq!(
            ai.native_district_high_ground_position(&g, 0, cid, district, old),
            Some(dry)
        );
    }
}
