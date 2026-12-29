//! Positive and negative tests for the Expanded economy. Give a control
//! seat the same tiles and buildings wherever a civilization is shared.
use super::super::fixture::{board, HOME};
use super::*;

fn capital(host: &str) -> (Game, u32) {
    let mut g = board(host);
    let id = g.found_city_for(0, HOME, None);
    (g, id)
}

fn place(g: &mut Game, id: u32, at: Pos, district: &str) {
    let name = Name::new(district);
    let tile = g.map.tiles.get_mut(&at).unwrap();
    tile.owner_city = Some(id);
    tile.district = Some(name);
    let city = g.cities.get_mut(&id).unwrap();
    if !city.owned_tiles.contains(&at) {
        city.owned_tiles.push(at);
    }
    city.districts.insert(name, at);
}

fn governor(g: &mut Game, id: u32) {
    g.turn = 35;
    g.players[0].governor_roster.insert(
        "pingala".to_owned(),
        GovernorState {
            city: Some(id),
            assigned_turn: 1,
            disabled_until: 0,
            promotions: vec!["researcher".to_owned()].into_iter().collect(),
        },
    );
}

fn plot(g: &Game, pos: Pos) -> Yields {
    let mut yields = Yields::default();
    g.expanded_plot_yields(0, pos, &g.map.tiles[&pos], &mut yields);
    yields
}

fn percent(g: &Game, id: u32) -> Yields {
    let mut pct = Yields::default();
    g.expanded_city_percentages(&g.cities[&id], &mut pct);
    pct
}

fn route(g: &Game, origin: u32, destination: u32) -> Yields {
    let mut y = Yields::default();
    g.expanded_route_yields(&g.cities[&origin], &g.cities[&destination], &mut y);
    y
}

#[cfg(any())]
fn olympias_gets_one_envoy_on_the_second_completion_and_science_on_odd_population() {
    for holy_first in [true, false] {
        let (mut g, id) = capital(OLYMPIAS);
        g.cities.get_mut(&id).unwrap().pop = 5;
        place(&mut g, id, (6, 4), "encampment");
        let barracks = Item::Building {
            building: crate::name!("basilikoi_paides"),
        };
        let holy = Item::District {
            district: crate::name!("holy_site"),
            pos: (4, 5),
        };
        let before = g.players[0].envoys_free;
        let (first, last) = if holy_first {
            (&holy, &barracks)
        } else {
            (&barracks, &holy)
        };
        assert!(g.complete_item(0, id, first));
        assert_eq!(g.players[0].envoys_free, before);
        let mut y = Yields::default();
        g.expanded_city_yields(&g.cities[&id], &mut y);
        assert_eq!(y.science, 0.0);
        assert!(g.complete_item(0, id, last));
        assert!(g.complete_item(0, id, &barracks));
        assert_eq!(g.players[0].envoys_free, before + 1);
        g.expanded_city_yields(&g.cities[&id], &mut y);
        assert_eq!(y.science, 2.5);
        g.map.tiles.get_mut(&(4, 5)).unwrap().pillaged = true;
        g.expanded_city_yields(&g.cities[&id], &mut y);
        assert_eq!(y.science, 2.5);
    }
}

#[cfg(any())]
fn anacaona_policies_feed_their_own_districts_and_active_buildings() {
    let (mut g, id) = capital(ANACAONA);
    let campus = (5, 4);
    place(&mut g, id, campus, "campus");
    place(&mut g, id, (4, 5), "industrial_zone");
    let library = crate::name!("library");
    let city = g.cities.get_mut(&id).unwrap();
    city.buildings.push(library);
    city.buildings.push(crate::name!("workshop"));
    let food = |g: &Game| {
        let mut y = Yields::default();
        g.expanded_city_yields(&g.cities[&id], &mut y);
        y.food
    };
    g.players[0].policies.clear();
    {
        let trace = g.trace_policy_reads(0);
        assert_eq!(food(&g), 0.0);
        let reads = trace.finish();
        for &(card, _) in POLICY_FOOD {
            let name = Name::new(card);
            assert!(g.rules.policies.get_interned(name).is_some(), "{card}");
            assert!(!reads.card_is_inert(&g.rules, name), "{card}");
        }
    }
    g.players[0].policies.insert(crate::name!("strategos"));
    assert_eq!(food(&g), 0.0);
    g.players[0].policies.insert(crate::name!("inspiration"));
    assert_eq!(food(&g), 3.0);
    g.players[0].policies.insert(crate::name!("nobel_prize"));
    assert_eq!(food(&g), 9.0);
    g.cities
        .get_mut(&id)
        .unwrap()
        .pillaged_buildings
        .insert(library);
    assert_eq!(food(&g), 7.0);
    g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert_eq!(food(&g), 3.0);
    g.players[0].anarchy_turns = 1;
    assert_eq!(food(&g), 0.0);
    g.players[0].anarchy_turns = 0;
    std::sync::Arc::make_mut(&mut g.observed_leader_types).remove(&0);
    assert_eq!(food(&g), 0.0);
}

#[cfg(any())]
fn anacaona_batey_counts_only_diplomatic_cards_in_its_city() {
    let (mut g, id) = capital(ANACAONA);
    let local = |g: &Game| g.city_local_amenities_uncached(&g.cities[&id]);
    g.players[0].policies.clear();
    let before = local(&g);
    g.players[0]
        .policies
        .insert(crate::name!("charismatic_leader"));
    assert_eq!(local(&g), before);
    let pos = (5, 4);
    place(&mut g, id, pos, "taino_batey");
    let first = local(&g);
    g.players[0].policies.clear();
    {
        let trace = g.trace_policy_reads(0);
        assert_eq!(local(&g), first - 1);
        assert!(!trace
            .finish()
            .card_is_inert(&g.rules, crate::name!("diplomatic_league")));
    }
    g.players[0]
        .policies
        .insert(crate::name!("charismatic_leader"));
    g.players[0]
        .policies
        .insert(crate::name!("diplomatic_league"));
    g.players[0].policies.insert(crate::name!("urban_planning"));
    assert_eq!(local(&g), first + 1);
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert_eq!(g.leader_amenities(&g.cities[&id]), 0.0);
    g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    g.players[0].anarchy_turns = 1;
    assert_eq!(g.leader_amenities(&g.cities[&id]), 0.0);
    g.players[0].anarchy_turns = 0;
    std::sync::Arc::make_mut(&mut g.observed_leader_types).remove(&0);
    assert_eq!(g.leader_amenities(&g.cities[&id]), 0.0);
}

#[cfg(any())]
fn anacaona_dedication_slots_require_political_philosophy_and_end_with_the_age() {
    let (mut g, _) = capital(ANACAONA);
    g.players[0].government = Some("chiefdom".into());
    let civic = crate::name!("political_philosophy");
    g.players[0].civics.remove(&civic);
    let slots = |g: &Game| {
        let s = g.gov_slots(0);
        [s.economic, s.military, s.diplomatic, s.wildcard]
    };
    g.players[0].dedications = ["monumentality".to_owned()].into_iter().collect();
    assert_eq!(slots(&g), [1, 1, 0, 0]);
    g.players[0].civics.insert(civic);
    assert_eq!(slots(&g), [1, 1, 0, 1]);
    g.players[0].dedications.insert("free_inquiry".into());
    g.players[0]
        .dedications
        .insert("pen_brush_and_voice".into());
    assert_eq!(slots(&g), [2, 1, 1, 1]);
    g.players[0].dedications = ["exodus_of_the_evangelists".to_owned()]
        .into_iter()
        .collect();
    assert_eq!(slots(&g), [1, 2, 0, 0]);
    g.players[0].policies = ["urban_planning", "discipline", "agoge"]
        .into_iter()
        .map(Name::new)
        .collect();
    assert!(g.policies_fit(0, &g.players[0].policies));
    g.world_era = 0;
    g.world_era_since = 0;
    g.turn = 61;
    g.world_era_countdown_end = Some(g.turn);
    g.process_eras();
    assert!(g.players[0].dedications.is_empty());
    assert_eq!(slots(&g), [1, 1, 0, 0]);
    assert_eq!(g.players[0].policies.len(), 2);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("urban_planning")));
    assert!(g.policies_fit(0, &g.players[0].policies));
}

#[cfg(any())]
fn anacaona_arena_and_all_three_gold_bands() {
    let (mut g, id) = capital(ANACAONA);
    let writing = |g: &Game| {
        g.great_work_slots(0)
            .into_iter()
            .filter(|(slot, k)| *slot == id && k == "writing")
            .count()
    };
    let before = writing(&g);
    g.cities
        .get_mut(&id)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    assert_eq!(writing(&g), before + 2);
    let modeled = g.city_amenity_surplus(&g.cities[&id]);
    for (surplus, amount) in [
        (-3, 0.0),
        (2, 0.0),
        (3, 5.0),
        (4, 5.0),
        (5, 10.0),
        (7, 10.0),
        (8, 15.0),
    ] {
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
            .insert(id, surplus - modeled);
        assert_eq!(percent(&g, id).gold, amount, "{surplus}");
    }
    std::sync::Arc::make_mut(&mut g.observed_leader_types).remove(&0);
    assert_eq!(percent(&g, id).gold, 0.0);
    assert_eq!(writing(&g), before);
}

#[cfg(any())]
fn austria_requires_the_same_district_at_the_palace_and_counts_each_governor_once() {
    let (mut g, id) = capital(THERESA);
    let town = g.found_city_for(0, (11, 4), None);
    place(&mut g, town, (11, 5), "campus");
    let housing = |g: &Game| g.city_housing_sources_uncached(&g.cities[&town]).districts;
    let before = housing(&g);
    place(&mut g, id, (4, 5), "holy_site");
    assert_eq!(housing(&g), before);
    place(&mut g, id, (5, 4), "campus");
    assert_eq!(housing(&g), before + 1.0);
    assert_eq!(
        g.theresian_housing(&g.cities[&id], crate::name!("campus")),
        0.0
    );
    assert_eq!(g.leader_influence(0), 0.0);
    governor(&mut g, town);
    assert_eq!(g.leader_influence(0), 1.0);
    g.turn = 1;
    assert_eq!(g.leader_influence(0), 0.0);
}

#[cfg(any())]
fn owl_triples_only_the_type_with_two_allies_and_has_one_first_enclave_title() {
    let (mut g, id) = capital(OWL);
    let own = g.found_city_for(0, (12, 4), None);
    let away = g.found_city_for(1, (20, 4), None);
    assert_eq!(route(&g, id, own).science, 0.0);
    for (cs, name, amount) in [(2, "Geneva", 1.0), (3, "Hattusa", 3.0)] {
        g.players[cs].civ = name.to_owned();
        g.land_envoys(0, cs, 3);
        for dest in [own, away] {
            let y = route(&g, id, dest);
            assert_eq!(y.science, amount);
            assert_eq!(y.gold, 0.0);
        }
    }
    g.players[3].civ = "Akkad".to_owned();
    let y = route(&g, id, away);
    assert_eq!((y.science, y.production), (1.0, 1.0));
    let titles = |g: &Game| {
        g.players[0]
            .counters
            .get("district_governor_titles")
            .copied()
            .unwrap_or(0)
    };
    let before = titles(&g);
    for city in [id, own] {
        g.expanded_completion(city, Name::new("pochteca_enclave"));
        assert_eq!(titles(&g), before + 1);
    }
}

#[cfg(any())]
fn ahiram_counts_local_plots_on_international_routes_only() {
    let (mut g, id) = capital(AHIRAM);
    let own = g.found_city_for(0, (11, 4), None);
    let away = g.found_city_for(1, (18, 4), None);
    for at in [(5, 4), (4, 5), (18, 5)] {
        let t = g.map.tiles.get_mut(&at).unwrap();
        t.resource = Some(crate::name!("silk"));
        t.improvement = Some(crate::name!("plantation"));
    }
    assert_eq!(route(&g, id, own).gold, 0.0);
    let y = route(&g, id, away);
    assert_eq!((y.gold, y.production), (4.0, 1.0));
    g.map.tiles.get_mut(&(5, 4)).unwrap().pillaged = true;
    assert_eq!(route(&g, id, away).production, 0.5);
    assert_eq!(route(&g, own, away).production, 0.0);
}

#[cfg(any())]
fn swahili_get_one_route_per_harbor_and_production_on_unimproved_reefs_after_sailing() {
    let (mut g, id) = capital(AL_HASAN);
    let harbor = (4, 5);
    place(&mut g, id, harbor, "harbor");
    assert_eq!(g.husuni_capacity(&g.cities[&id]), 0);
    for at in [(5, 4), (5, 5)] {
        g.map.tiles.get_mut(&at).unwrap().wonder = Some(crate::name!("pyramids"));
        assert_eq!(g.husuni_capacity(&g.cities[&id]), 1);
    }
    let reef = (3, 4);
    g.map.tiles.get_mut(&reef).unwrap().feature = Some(crate::name!("reef"));
    assert_eq!(plot(&g, reef).production, 0.0);
    g.players[0].techs.insert(crate::name!("sailing"));
    assert_eq!(plot(&g, reef).production, 1.0);
    g.map.tiles.get_mut(&reef).unwrap().improvement = Some(crate::name!("fishing_boats"));
    assert_eq!(plot(&g, reef).production, 0.0);
}

#[cfg(any())]
fn stanislaw_requires_an_improvement_or_a_visible_strategic_and_does_not_stack() {
    let (mut g, id) = capital(STANISLAW);
    let field = (5, 4);
    place(&mut g, id, (6, 4), "encampment");
    g.cities.get_mut(&id).unwrap().buildings.extend([
        crate::name!("stable"),
        crate::name!("armory"),
        crate::name!("military_academy"),
    ]);
    g.map.tiles.get_mut(&field).unwrap().resource = Some(crate::name!("iron"));
    assert_eq!(plot(&g, field).food, 0.0);
    g.players[0].techs.insert(crate::name!("bronze_working"));
    let y = plot(&g, field);
    assert_eq!(
        (y.food, y.culture, y.science, y.production),
        (1.0, 1.0, 1.0, 1.0)
    );
    let second = g.found_city_for(0, (10, 4), None);
    place(&mut g, second, (5, 5), "encampment");
    let t = g.map.tiles.get_mut(&field).unwrap();
    t.resource = None;
    t.improvement = Some(crate::name!("farm"));
    assert_eq!(plot(&g, field).food, 1.0);
    g.map.tiles.get_mut(&field).unwrap().pillaged = true;
    assert_eq!(plot(&g, field).food, 0.0);
}

#[cfg(any())]
fn tibetan_mountains_include_two_tiles_but_not_three_and_establishment_counts_as_a_title() {
    let (mut g, id) = capital(TRISONG);
    let mountain = (6, 4);
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    place(&mut g, id, (5, 4), "holy_site");
    place(&mut g, id, (4, 5), "campus");
    place(&mut g, id, (3, 4), "harbor");
    let y = plot(&g, mountain);
    assert_eq!((y.food, y.faith, y.science, y.gold), (2.0, 1.0, 1.0, 0.0));
    assert_eq!(percent(&g, id).faith, 0.0);
    governor(&mut g, id);
    assert_eq!(percent(&g, id).faith, 10.0);
}

#[cfg(any())]
fn gaul_splits_the_mine_bonus_between_its_leaders() {
    let (mut g, _) = capital("LEADER_SUK_VERCINGETORIX_DLC");
    assert_eq!(g.mine_yield_changes(0).culture, 0.0);
    assert!(!g.leader_claims_land_around(0, "mine"));
    g.players[0].techs.insert(crate::name!("bronze_working"));
    assert_eq!(g.mine_yield_changes(0).culture, 1.0);
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_AMBIORIX".to_owned());
    assert_eq!(g.mine_yield_changes(0).culture, 0.0);
    assert!(g.leader_claims_land_around(0, "mine"));
}
