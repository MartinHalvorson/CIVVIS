//! Check that the Tourism lens and pressure use the same eligible sources.
use super::*;

fn capital() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    (game, city)
}

#[cfg(any())]
fn palace_and_monument_culture_do_not_send_tourists_abroad() {
    let (mut game, city) = capital();
    let palace = game.city_yields(city).culture;
    assert!(palace > 0.0);
    assert_eq!(game.tourism_per_turn(0), 0.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    assert!(game.city_yields(city).culture > palace);
    game.players[0].culture_lifetime = 300.0;
    assert_eq!(game.domestic_tourists(0), 3);
    game.record_contact(0, 1);
    for flight in [false, true] {
        if flight {
            game.players[0].techs.insert(crate::name!("flight"));
        }
        let paid = game.city_tourism(0);
        assert_eq!(paid.iter().map(|city| city.total()).sum::<f64>(), 0.0);
        assert!(game.tourism_by_tile(0).is_empty());
        game.add_passive_tourism(0, &paid, 0.0);
        assert_eq!(game.tourism_pressure_against(0, 1), 0.0);
    }
}

#[cfg(any())]
fn the_palace_counts_its_housed_writing_once_and_preserves_the_host_reading() {
    let (mut game, city) = capital();
    let pos = game.cities[&city].pos;
    game.grant_great_work(0, "writing", 1, "Homer");
    assert_eq!(game.tourism_per_turn(0), 2.0);
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(pos, 4.0)]));
    assert_eq!(game.tourism_per_turn(0), 4.0);
    std::sync::Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, 11.0);
    assert_eq!(game.tourism_per_turn(0), 11.0);
    assert_eq!(game.tourism_per_turn_model(0), 4.0);
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(pos, 4.0)]));
}

#[cfg(any())]
fn wonder_tourism_counts_personal_eras_from_each_unlock() {
    let (mut game, city) = capital();
    let ring = game.nbrs(game.cities[&city].pos);
    let (oracle, petra) = (ring[0], ring[1]);
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(crate::name!("oracle"), oracle);
    wonders.insert(crate::name!("petra"), petra);
    game.players[0].civics.insert(crate::name!("mysticism"));
    game.players[0].techs.insert(crate::name!("mathematics"));
    // The Oracle unlocks in the Ancient Era and Petra in the Classical.
    // A late build and a rival's progress leave those eras unchanged.
    game.world_era = 5;
    game.players[1].techs.insert(crate::name!("flight"));
    let check = |game: &Game, ancient: f64, classical: f64| {
        assert_eq!(
            game.tourism_by_tile(0),
            BTreeMap::from([(oracle, ancient), (petra, classical)])
        );
        assert_eq!(game.tourism_per_turn_model(0), ancient + classical);
    };
    check(&game, 3.0, 2.0);
    game.players[0].civics.insert(crate::name!("feudalism"));
    check(&game, 4.0, 3.0);
    game.players[0].techs.insert(crate::name!("printing"));
    check(&game, 5.0, 4.0);
    assert_eq!(game.tourism_per_turn_model(1), 0.0);
}

#[cfg(any())]
fn acquired_wonders_keep_the_base_and_use_the_new_owners_starting_era_floor() {
    let (mut game, city) = capital();
    let ring = game.nbrs(game.cities[&city].pos);
    let (oracle, taj_mahal) = (ring[0], ring[1]);
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(crate::name!("oracle"), oracle);
    wonders.insert(crate::name!("taj_mahal"), taj_mahal);
    game.start_era = 2;
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(game.tourism_per_turn_model(0), 9.0);
    game.cities.get_mut(&city).unwrap().owner = 1;
    assert_eq!(game.tourism_per_turn_model(0), 0.0);
    assert_eq!(game.tourism_per_turn_model(1), 6.0);
    assert_eq!(
        game.tourism_by_tile(1),
        BTreeMap::from([(oracle, 4.0), (taj_mahal, 2.0)])
    );
}

/// `GameCore_XP2.dll` 0x2dc458: a city's sources are added up, the empire's
/// percentages taken of the sum and the fraction dropped. Computers' 25% of the
/// 2 a book pays is nothing.
#[cfg(any())]
fn a_citys_tourism_is_a_whole_number() {
    let (mut game, city) = capital();
    let pos = game.cities[&city].pos;
    game.grant_great_work(0, "writing", 1, "Homer");
    game.players[0].techs.insert(crate::name!("computers"));
    assert_eq!(game.tourism_per_turn(0), 2.0);
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(pos, 2.0)]));
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(game.tourism_per_turn(0), 5.0);
    // The religious part is rounded by itself: 8 of the Holy City make 10.
    game.players[0].holy_city = Some(city);
    assert_eq!(game.religious_tourism_per_turn(0), 10.0);
    assert_eq!(game.tourism_per_turn(0), 15.0);
}

/// 0x2a2448 adds up every percentage on a work, those of the empire with those
/// of its city.
#[cfg(any())]
fn the_percentages_on_a_great_work_are_added() {
    let (mut game, city) = capital();
    assert_eq!(game.great_work_tourism_with(0, "art", 100.0), 4.0);
    game.players[0]
        .policies
        .insert(crate::name!("heritage_tourism"));
    assert_eq!(game.great_work_tourism_with(0, "art", 100.0), 6.0);
    // The Cathedral with Reliquaries makes 400% of a Relic, not 600%.
    assert_eq!(game.great_work_tourism_with(0, "relic", 300.0), 32.0);
    let pos = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("st_basils_cathedral"), pos);
    assert_eq!(game.relic_tourism_pct(&game.cities[&city]), 100.0);
}

/// 0x9ff860 asks for the Holy City of the owner's own religion.
#[cfg(any())]
fn a_holy_city_pays_its_founder_alone() {
    let (mut game, city) = capital();
    game.players[1].holy_city = Some(city);
    assert_eq!(game.religious_tourism_per_turn(0), 0.0);
    game.players[0].holy_city = Some(city);
    assert_eq!(game.religious_tourism_per_turn(0), 8.0);
}

/// Bare land `distance` from the city, among coast, in the city's hands.
fn beach(game: &mut Game, city: u32, distance: i32) -> Pos {
    let centre = game.cities[&city].pos;
    let site = (game.map.tiles.values())
        .map(|tile| tile.pos)
        .find(|pos| game.wdist(centre, *pos) == distance && game.nbrs(*pos).len() == 6)
        .unwrap();
    for pos in game.nbrs(site).into_iter().chain([site]) {
        let terrain = if pos == site {
            crate::name!("grassland")
        } else {
            crate::name!("coast")
        };
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = terrain;
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.owner_city = Some(city);
    tile.improvement = Some(crate::name!("seaside_resort"));
    let there = game.cities.get_mut(&city).unwrap();
    if !there.owned_tiles.contains(&site) {
        there.owned_tiles.push(site);
    }
    site
}

#[cfg(any())]
fn geothermal_power_and_biosphere_tourism_follow_the_league_upgrade_together() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, id) = capital();
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        let pos = beach(&mut g, id, 2);
        let site = g.map.tiles.get_mut(&pos).unwrap();
        site.feature = Some(crate::name!("geothermal_fissure"));
        site.improvement = Some(crate::name!("geothermal_plant"));
        let watts = |g: &Game| g.city_renewable_power(&g.cities[&id]);
        let tourism = |g: &Game| g.tourism_by_tile(0).get(&pos).copied().unwrap_or(0.);
        let base = if rules.uses_bbg() { 3. } else { 4. };
        assert_eq!((watts(&g), tourism(&g)), (base, 0.));
        let center = g.cities[&id].pos;
        g.cities
            .get_mut(&id)
            .unwrap()
            .wonders
            .insert(crate::name!("biosphere"), center);
        assert_eq!((watts(&g), tourism(&g)), (base * 3., base * 3.));
        g.players[0]
            .techs
            .insert(crate::name!("synthetic_materials"));
        let upgraded = if rules.uses_bbg() { 18. } else { 12. };
        assert_eq!((watts(&g), tourism(&g)), (upgraded, upgraded));
        g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        assert_eq!((watts(&g), tourism(&g)), (0., 0.));
    }
}

/// 0x2dc7b8 looks for improvements in the 37 plots about the City Center.
#[cfg(any())]
fn an_improvement_pays_within_three_tiles_of_its_city() {
    for (distance, pays) in [(3, true), (4, false)] {
        let (mut game, city) = capital();
        let site = beach(&mut game, city, distance);
        let appeal = f64::from(game.tile_appeal(site));
        assert!(appeal >= 4.0);
        let expected = if pays { appeal } else { 0.0 };
        assert_eq!(game.tourism_per_turn(0), expected, "{distance} tiles away");
    }
}

/// `Improvement_Tourism` gives the Open-Air Museum's row no `PrereqTech`: in
/// 175 of 179 live cases before Flight, Tourism rose by the new museum's
/// Culture or more. That is 2 for each kind of ground the empire's cities
/// stand on, whatever land the museum's own city holds.
#[cfg(any())]
fn an_open_air_museum_pays_its_culture_before_flight_and_once() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let centre = game.cities[&city].pos;
    game.map.tiles.get_mut(&centre).unwrap().terrain = crate::name!("plains");
    game.map.tiles.get_mut(&site).unwrap().improvement = Some(crate::name!("open_air_museum"));
    assert_eq!(game.tourism_per_turn(0), 2.0);

    let far = (game.map.tiles.keys().copied())
        .find(|at| {
            game.cities
                .values()
                .all(|city| game.wdist(city.pos, *at) > 8)
        })
        .unwrap();
    let ground = game.map.tiles.get_mut(&far).unwrap();
    ground.terrain = crate::name!("tundra");
    ground.hills = true;
    ground.feature = None;
    game.found_city_for(0, far, None);
    assert_eq!(game.tourism_per_turn(0), 4.0);

    game.players[0].techs.insert(crate::name!("flight"));
    assert_eq!(game.tourism_per_turn(0), 4.0, "Flight adds nothing to it");
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(game.tourism_per_turn(0), 0.0);
}

#[cfg(any())]
fn a_seasteads_reefs_draw_once() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("coast");
    tile.improvement = Some(crate::name!("seastead"));
    for reef in game.nbrs(site).into_iter().take(2) {
        game.map.tiles.get_mut(&reef).unwrap().feature = Some(crate::name!("reef"));
    }
    for knows_flight in [false, true] {
        if knows_flight {
            game.players[0].techs.insert(crate::name!("flight"));
        }
        assert_eq!(game.tourism_per_turn(0), 2.0, "Flight: {knows_flight}");
    }
}

/// Greece's Tourism went from 0 to 4 with Flight at t110 of
/// `civvis-20261223T045429Z`: four Pastures, God of the Open Sky.
#[cfg(any())]
fn flight_draws_visitors_to_a_pasture_that_has_culture() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(crate::name!("cattle"));
    tile.improvement = Some(crate::name!("pasture"));
    game.players[0].pantheon = Some("god_of_the_open_sky".into());
    assert_eq!(game.tourism_per_turn(0), 0.0);
    game.players[0].techs.insert(crate::name!("flight"));
    assert_eq!(game.tourism_per_turn(0), 1.0);
    game.players[0].pantheon = None;
    assert_eq!(game.tourism_per_turn(0), 0.0);
}

/// `civvis-t12-20261215T174136Z`: 75 to 77 with Flight, for one Plantation on
/// Rainforest in the city with Chichen Itza. `civvis-t11-20261215T172910Z`: 47 to
/// 53, for three. What the land has by itself draws nobody.
#[cfg(any())]
fn an_improvement_draws_by_all_that_its_tile_has_beyond_the_bare_land() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = Some(crate::name!("jungle"));
    tile.resource = Some(crate::name!("coffee"));
    tile.improvement = Some(crate::name!("plantation"));
    game.players[0].techs.insert(crate::name!("flight"));
    let mut game = game.clone();
    assert_eq!(game.tourism_per_turn(0), 0.0, "Coffee's own Culture");
    let ring = game.nbrs(game.cities[&city].pos);
    let chichen_itza = crate::name!("chichen_itza");
    let before = game.city_yields(city).culture;
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(chichen_itza, ring[0]);
    let mut game = game.clone();
    assert!(game.city_yields(city).culture >= before);
    let by_tile = game.tourism_by_tile(0);
    assert_eq!(by_tile[&site], 2.0);
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    let game = game.clone();
    assert!(!game.tourism_by_tile(0).contains_key(&site));
}

/// A Kampung draws by its Food, and a Lighthouse's is on its tile too.
#[cfg(any())]
fn a_kampung_draws_by_a_lighthouses_food_as_well() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("coast");
    tile.improvement = Some(crate::name!("kampung"));
    game.players[0].techs.insert(crate::name!("flight"));
    let mut game = game.clone();
    let alone = game.tourism_per_turn(0);
    crate::game::install_test_district(&mut game, city, "harbor");
    let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
    buildings.push(crate::name!("lighthouse"));
    let game = game.clone();
    assert_eq!(game.tourism_per_turn(0), alone + 1.0);
}

#[cfg(any())]
fn every_improvement_that_draws_by_its_culture_is_one_of_ours() {
    let rules = crate::rules::Rules::shared();
    let named = crate::rules::CULTURE_DRAWS_AFTER_FLIGHT.iter();
    for improvement in named.chain(&crate::rules::CULTURE_DRAWS_AT_ONCE) {
        if *improvement == "conuco" {
            let practice = crate::rules::Rules::base(BaseRuleset::CplPractice);
            assert!(practice.improvements.contains_key(*improvement));
            assert!(!rules.improvements.contains_key(*improvement));
            continue;
        }
        assert!(
            rules.improvements.contains_key(*improvement),
            "{improvement}"
        );
    }
}

/// In the live games a Seaside Resort's pillage cost 1 Tourism in 6 of 14 cases
/// and 2 or 3 in another 3, not the 4 or more it was built on.
#[cfg(any())]
fn a_pillaged_resort_pays_the_appeal_it_has_left() {
    let (mut game, city) = capital();
    let site = beach(&mut game, city, 2);
    let whole = game.tile_appeal(site);
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(game.tile_appeal(site), whole - 1);
    assert_eq!(game.tourism_per_turn(0), f64::from(whole - 1));
}

fn paying(secular: f64, religious: f64, modern_pct: f64) -> CityTourism {
    CityTourism {
        secular,
        religious,
        modern_pct,
    }
}

/// 0x8e8694, city by city: each cut of the religious part drops its fraction,
/// and so does the Film Studio's share.
#[cfg(any())]
fn what_reaches_a_rival_is_counted_city_by_city() {
    let (mut game, _) = capital();
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let theirs = game.found_city_for(1, game.units[&settler].pos, None);
    game.record_contact(0, 1);
    let cities = [paying(3.0, 7.0, 0.0), paying(0.0, 7.0, 0.0)];
    assert_eq!(game.tourism_toward(0, 1, &cities), 17.0);

    game.players[0].religion = Some("ours".to_string());
    let there = game.cities.get_mut(&theirs).unwrap();
    there.pressure = [("theirs".to_string(), 1_000.0)].into_iter().collect();
    there.atheist_pressure = 0.0;
    // 7 leaves 3 each time, not 7 of the 14 together.
    assert_eq!(game.tourism_toward(0, 1, &cities), 9.0);
    game.players[1]
        .civics
        .insert(crate::name!("the_enlightenment"));
    assert_eq!(game.tourism_toward(0, 1, &cities), 5.0);

    // Half as much again of 3 is 4, and only from the Modern era.
    let studio = [paying(3.0, 0.0, 50.0)];
    assert_eq!(game.tourism_toward(0, 1, &studio), 3.0);
    game.players[1].techs.insert(crate::name!("radio"));
    assert_eq!(game.tourism_toward(0, 1, &studio), 4.0);
}

/// The share of a Cultural Alliance is added behind the percentages, to every
/// rival alike.
#[cfg(any())]
fn what_an_ally_shares_reaches_each_rival_whole() {
    let (mut game, _) = capital();
    game.record_contact(0, 1);
    game.players[1].open_borders_until.insert(0, game.turn + 30);
    game.add_passive_tourism(0, &[paying(8.0, 0.0, 0.0)], 1.6);
    assert_eq!(game.tourism_pressure_against(0, 1), 11.6);
    assert_eq!(game.players[0].tourism_lifetime, 9.6);
}

/// Governments differ where both have one.
#[cfg(any())]
fn a_civilization_without_a_government_keeps_no_tourists_from_another() {
    let (mut game, _) = capital();
    game.players[0].government = Some("democracy".to_string());
    game.players[1].government = None;
    assert_eq!(game.international_tourism_multiplier(0, 1, false), 1.0);
    game.players[1].government = Some("communism".to_string());
    assert_eq!(game.international_tourism_multiplier(0, 1, false), 0.6);
}

/// A nuclear strike leaves a Wonder standing in ruins: it pays nothing, and
/// what it added to others is gone with it.
#[cfg(any())]
fn a_wonder_in_ruins_pays_no_tourism() {
    let (mut game, city) = capital();
    let ring = game.nbrs(game.cities[&city].pos);
    let oracle = crate::name!("oracle");
    let cathedral = crate::name!("st_basils_cathedral");
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(oracle, ring[0]);
    wonders.insert(cathedral, ring[1]);
    game.players[0].holy_city = Some(city);
    assert_eq!(game.religious_tourism_per_turn(0), 16.0);
    let both = game.tourism_per_turn(0) - 16.0;
    let one = game.tourism_by_tile(0)[&ring[0]];
    game.cities.get_mut(&city).unwrap().ruined.insert(oracle);
    assert_eq!(game.tourism_per_turn(0) - 16.0, both - one);
    game.cities.get_mut(&city).unwrap().ruined.insert(cathedral);
    assert_eq!(game.tourism_per_turn(0), 8.0);
}

#[cfg(any())]
fn a_league_resort_draws_from_the_gold_it_adds_and_stops_when_pillaged() {
    use crate::setup::BaseRuleset;
    use std::sync::Arc;

    let resort = crate::name!("seaside_resort");
    for ruleset in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut game, city) = capital();
        game.base_ruleset = ruleset;
        game.rules = crate::rules::Rules::base(ruleset);
        game.players[0].techs.insert(crate::name!("radio"));
        let site = beach(&mut game, city, 2);
        game.map.tiles.get_mut(&site).unwrap().improvement = None;
        for appeal in [1, 2, 3, 4] {
            Arc::make_mut(&mut game.observed_appeal).insert(site, appeal);
            let offered = game.valid_improvements(0, site).contains(&resort);
            assert_eq!(offered, appeal >= if ruleset.uses_bbg() { 2 } else { 4 });
        }
        game.map.tiles.get_mut(&site).unwrap().improvement = Some(resort);
        // An extra two Gold separates this source from Appeal before Flight.
        game.edit_rules()
            .improvements
            .get_mut(resort)
            .unwrap()
            .yields
            .gold = 2.0;
        let expected = if ruleset.uses_bbg() { 6.0 } else { 4.0 };
        assert_eq!(game.tourism_per_turn(0), expected);
        game.map.tiles.get_mut(&site).unwrap().pillaged = true;
        assert_eq!(
            game.tourism_per_turn(0),
            if ruleset.uses_bbg() { 0.0 } else { 4.0 }
        );
    }
}
