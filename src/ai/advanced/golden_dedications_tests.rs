//! Unit tests for all-lane Golden and Heroic Age dedication mastery
//! (`golden_dedications.rs`).

use super::golden_dedications::EarlyAge;
use super::*;
use crate::hex::offset_to_axial;

fn golden_board(world_era: usize) -> (Game, u32) {
    let mut g = Game::new_full(2, 32, 20, 99_401, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let cap = g.found_city_for(0, offset_to_axial(6, 8), None);
    g.found_city_for(1, offset_to_axial(24, 8), None);
    g.current = 0;
    g.world_era = world_era;
    g.players[0].age = "golden".to_string();
    g.players[0].dedication_choices = 1;
    g.board_written();
    (g, cap)
}

#[test]
fn faith_rich_culture_seat_picks_monumentality_over_alphabetical_exodus() {
    let (mut g, _) = golden_board(1); // Classical era
    g.players[0].faith = 300.0;
    g.board_written();

    let mut legacy = AdvancedAi::legacy();
    let mut legacy_board = g.clone();
    legacy.dedicate_the_age(&mut legacy_board, 0);
    assert!(
        legacy_board.players[0]
            .dedications
            .contains("exodus_of_the_evangelists"),
        "frozen legacy chair keeps alphabetical Exodus fallback; got {:?}",
        legacy_board.players[0].dedications
    );

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.dedicate_the_age(&mut g, 0);
    assert!(
        g.players[0].dedications.contains("monumentality"),
        "Faith-rich Culture seat must pick Monumentality instead of dead Exodus; got {:?}",
        g.players[0].dedications
    );
}

#[test]
fn atomic_culture_seat_picks_wish_you_were_here_and_science_picks_sky_and_stars() {
    let (base, cap) = golden_board(7); // Information era (offers automaton_warfare, sky_and_stars, wish_you_were_here, bodyguard_of_lies)

    let mut culture_game = base.clone();
    let nbrs = culture_game.nbrs(culture_game.cities[&cap].pos);
    for (idx, w) in ["oracle", "pyramids", "colosseum", "bolshoi_theatre"]
        .into_iter()
        .enumerate()
    {
        culture_game
            .cities
            .get_mut(&cap)
            .unwrap()
            .wonders
            .insert(Name::new(w), nbrs[idx]);
    }
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.dedicate_the_age(&mut culture_game, 0);
    assert!(
        culture_game.players[0]
            .dedications
            .contains("wish_you_were_here"),
        "Wonder-rich Culture seat must pick Wish You Were Here (+50% Wonder Tourism) over alphabetical Automaton Warfare; got {:?}",
        culture_game.players[0].dedications
    );

    let mut parkless_culture = base.clone();
    let mut culture2 = AdvancedAi::targeting(VictoryTarget::Culture);
    culture2.dedicate_the_age(&mut parkless_culture, 0);
    assert!(
        parkless_culture.players[0]
            .dedications
            .contains("sky_and_stars"),
        "Park-less / Wonder-poor Culture seat must take Sky and Stars instead of an empty Wish You Were Here; got {:?}",
        parkless_culture.players[0].dedications
    );

    let mut science_game = base.clone();
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.dedicate_the_age(&mut science_game, 0);
    assert!(
        science_game.players[0].dedications.contains("sky_and_stars"),
        "Science seat must pick Sky and Stars (+2 Aluminum & Eurekas) over alphabetical Automaton Warfare; got {:?}",
        science_game.players[0].dedications
    );
}

#[test]
fn industrial_science_seat_with_campuses_picks_heartbeat_of_steam() {
    let (mut g, cap) = golden_board(4); // Industrial era
    let campus_pos = g.nbrs(g.cities[&cap].pos).into_iter().next().unwrap();
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    for n in g.nbrs(campus_pos) {
        if n != g.cities[&cap].pos {
            if let Some(tile) = g.map.tiles.get_mut(&n) {
                tile.terrain = crate::name!("mountain");
            }
        }
    }
    g.board_written();

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.dedicate_the_age(&mut g, 0);
    assert!(
        g.players[0].dedications.contains("heartbeat_of_steam"),
        "Industrial Science seat with high Campus adjacency must pick Heartbeat of Steam; got {:?}",
        g.players[0].dedications
    );
}

#[test]
fn culture_seat_overrides_conquest_dedication_list_for_wish_you_were_here() {
    let (mut g, cap) = golden_board(7); // Information era
    let nbrs = g.nbrs(g.cities[&cap].pos);
    for (idx, w) in ["oracle", "pyramids", "colosseum", "bolshoi_theatre"]
        .into_iter()
        .enumerate()
    {
        g.cities
            .get_mut(&cap)
            .unwrap()
            .wonders
            .insert(Name::new(w), nbrs[idx]);
    }
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_golden_dedication_serves_the_conquest();
    culture.dedicate_the_age(&mut g, 0);
    assert!(
        g.players[0].dedications.contains("wish_you_were_here"),
        "Wonder-rich live Culture seat with golden-dedication-serves-the-conquest enabled must still pick Wish You Were Here over Sky and Stars; got {:?}",
        g.players[0].dedications
    );
}

#[test]
fn bbg_golden_dedications_respect_drums_of_war_and_renaissance_windows() {
    let bbg_golden = |era: usize| {
        let mut g = Game::new_with(crate::game::GameOptions {
            base_ruleset: crate::setup::BaseRuleset::Bbg,
            ..crate::game::GameOptions::new(2, 32, 20, 936_250, 250, 0)
        });
        g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        g.world_era = era;
        g.players[0].age = "golden".into();
        g.players[0].dedication_choices = 1;
        g
    };

    // BBG Religion seat in Classical Golden Age must NOT take Drums of War.
    let mut rel_g = bbg_golden(1);
    rel_g.players[0].religion = Some("TestFaith".into());
    rel_g.players[0].faith = 300.0;
    let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
    rel.enable_religious_seat_dedicates_to_the_evangelists();
    rel.dedicate_the_age(&mut rel_g, 0);
    assert!(
        rel_g.players[0].dedications.contains("monumentality"),
        "BBG Religion seat should pick Monumentality over Drums of War; got {:?}",
        rel_g.players[0].dedications
    );

    // BBG Domination seat in Classical Golden Age picks Drums of War.
    let mut dom_g = bbg_golden(1);
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.dedicate_the_age(&mut dom_g, 0);
    assert!(
        dom_g.players[0]
            .dedications
            .contains("exodus_of_the_evangelists"),
        "BBG Domination seat should pick Drums of War; got {:?}",
        dom_g.players[0].dedications
    );

    // A seat in recovery at war is not after Domination: with a few districts
    // it takes their Culture and Gold (Series 5, Games 2-4, turns 56-58).
    let mut weak_g = bbg_golden(2);
    let cap = weak_g.player_city_ids(0)[0];
    let ring = weak_g.nbrs(weak_g.cities[&cap].pos);
    let districts = ["campus", "theater_square", "commercial_hub", "encampment"];
    for (district, pos) in districts.into_iter().zip(ring) {
        let name = crate::name::Name::new(district);
        weak_g.map.tiles.get_mut(&pos).unwrap().district = Some(name);
        let city = weak_g.cities.get_mut(&cap).unwrap();
        city.districts.insert(name, pos);
    }
    weak_g.at_war.insert((0, 1));
    weak_g.players[0].dedication_choices = 1;
    weak_g.board_written();
    let mut weak = AdvancedAi::targeting(VictoryTarget::Culture);
    weak.dedicate_the_age(&mut weak_g, 0);
    assert!(
        weak_g.players[0]
            .dedications
            .contains("pen_brush_and_voice"),
        "four districts and a war: Pen, Brush and Voice; got {:?}",
        weak_g.players[0].dedications
    );

    // BBG Renaissance Golden Age never asks for expired Monumentality/Exodus.
    let mut ren_g = bbg_golden(3);
    let mut cul = AdvancedAi::targeting(VictoryTarget::Culture);
    cul.dedicate_the_age(&mut ren_g, 0);
    assert!(
        ren_g.players[0].dedications.contains("hic_sunt_dracones"),
        "BBG expanding Renaissance Culture seat should pick Hic Sunt Dracones; got {:?}",
        ren_g.players[0].dedications
    );
}

/// The yields each of BBG's four early dedications pays a turn.
#[test]
fn bbg_early_dedications_are_ranked_by_what_they_pay() {
    let seat = || EarlyAge {
        specialty_districts: 8,
        trade_adjacency: 6.0,
        faith: 90.0,
        expanding: true,
        unimproved: 0,
        science: true,
        conquest: false,
        major_war: true,
    };
    let best = |age: &EarlyAge| {
        [
            "exodus_of_the_evangelists",
            "free_inquiry",
            "monumentality",
            "pen_brush_and_voice",
        ]
        .into_iter()
        .max_by(|a, b| age.worth(a).unwrap().total_cmp(&age.worth(b).unwrap()))
        .unwrap()
    };
    assert_eq!(best(&seat()), "pen_brush_and_voice");
    let mut trader = seat();
    trader.trade_adjacency = 16.0;
    assert_eq!(best(&trader), "free_inquiry");
    let mut pious = seat();
    pious.faith = 1_000.0;
    assert_eq!(best(&pious), "monumentality");
    let mut raider = seat();
    raider.specialty_districts = 4;
    raider.conquest = true;
    assert_eq!(best(&raider), "exodus_of_the_evangelists");
    assert_eq!(seat().worth("hic_sunt_dracones"), None);
}

#[test]
fn large_no_barbarians_bbg_expanding_seat_prefers_monumentality_with_faith_and_parity() {
    let make_board = |barb: bool, faith: f64, districts: usize, at_war: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 936_291, 250, 0);
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let cap = g.found_city_for(0, offset_to_axial(10, 10), None);
        let c2 = g.found_city_for(0, offset_to_axial(18, 10), None);
        let _rival = g.found_city_for(1, offset_to_axial(40, 20), None);
        let names = [
            "campus",
            "theater_square",
            "commercial_hub",
            "encampment",
            "holy_site",
            "industrial_zone",
        ];
        for (idx, name) in names.into_iter().take(districts).enumerate() {
            let cid = if idx < 3 { cap } else { c2 };
            let ring = g.nbrs(g.cities[&cid].pos);
            let pos = ring[idx % 3];
            let d = Name::new(name);
            g.map.tiles.get_mut(&pos).unwrap().district = Some(d);
            g.cities.get_mut(&cid).unwrap().districts.insert(d, pos);
        }
        if at_war {
            g.at_war.insert((0, 1));
            g.at_war.insert((1, 0));
        }
        g.world_era = 2; // Medieval
        g.players[0].age = "golden".into();
        g.players[0].dedication_choices = 1;
        g.players[0].faith = faith;
        g.board_written();
        g
    };

    // 1. Expanding Science seat with 220 Faith and 6 specialty districts picks
    //    Monumentality for compounding Faith Settlers/Builders instead of
    //    linear Pen, Brush and Voice.
    let mut g_faith = make_board(false, 220.0, 6, false);
    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.dedicate_the_age(&mut g_faith, 0);
    assert!(
        g_faith.players[0].dedications.contains("monumentality"),
        "large No-Barbarians BBG expanding seat with 220 Faith should take Monumentality; got {:?}",
        g_faith.players[0].dedications
    );

    // 2. Expanding non-Domination seat at war with 180 Faith picks
    //    Monumentality over Drums of War.
    let mut g_war = make_board(false, 180.0, 2, true);
    let mut adaptive = AdvancedAi::new();
    adaptive.dedicate_the_age(&mut g_war, 0);
    assert!(
        g_war.players[0].dedications.contains("monumentality"),
        "large No-Barbarians BBG expanding adaptive seat at war should pick Monumentality over Drums of War; got {:?}",
        g_war.players[0].dedications
    );

    // 3. Zero-Faith seat with 6 specialty districts still picks Pen, Brush and Voice.
    let mut g_zero = make_board(false, 0.0, 6, false);
    let mut sci2 = AdvancedAi::targeting(VictoryTarget::Science);
    sci2.dedicate_the_age(&mut g_zero, 0);
    assert!(
        g_zero.players[0]
            .dedications
            .contains("pen_brush_and_voice"),
        "zero-Faith seat with 6 specialty districts keeps Pen, Brush and Voice; got {:?}",
        g_zero.players[0].dedications
    );

    // 4. Parity: Barbarian-active boards keep EarlyAge linear worth unchanged.
    let mut g_barbs = make_board(true, 220.0, 6, false);
    let mut sci3 = AdvancedAi::targeting(VictoryTarget::Science);
    sci3.dedicate_the_age(&mut g_barbs, 0);
    assert!(
        g_barbs.players[0]
            .dedications
            .contains("pen_brush_and_voice"),
        "Barbarian-active board preserves EarlyAge worth; got {:?}",
        g_barbs.players[0].dedications
    );
}

#[test]
fn bbg_normal_and_dark_ages_project_board_era_score_over_alphabetical_espionage_and_automaton() {
    let bbg_banking = |era: usize, age: &str| {
        let mut g = Game::new_with(crate::game::GameOptions {
            base_ruleset: crate::setup::BaseRuleset::Bbg,
            ..crate::game::GameOptions::new(2, 32, 20, 936_410, 250, 0)
        });
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let cap = g.found_city_for(0, offset_to_axial(8, 8), None);
        g.found_city_for(1, offset_to_axial(24, 8), None);
        let campus_pos = g.nbrs(g.cities[&cap].pos)[0];
        let campus = crate::name!("campus");
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(campus);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(campus, campus_pos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
        g.current = 0;
        g.world_era = era;
        g.players[0].age = age.to_string();
        g.players[0].dedication_choices = 1;
        g.board_written();
        (g, cap)
    };

    // 1. BBG Industrial (era 4) Dark Age with zero Spies and empty trigger tally
    //    picks Sky and Stars (+1 Era Score per Great Person) instead of
    //    alphabetical Bodyguard of Lies (`COMMEMORATION_ESPIONAGE`).
    let (mut ind_dark, _) = bbg_banking(4, "dark");
    let mut legacy = AdvancedAi::legacy();
    let mut legacy_ind = ind_dark.clone();
    legacy.dedicate_the_age(&mut legacy_ind, 0);
    assert!(
        legacy_ind.players[0]
            .dedications
            .contains("bodyguard_of_lies"),
        "frozen legacy chair keeps alphabetical Bodyguard of Lies; got {:?}",
        legacy_ind.players[0].dedications
    );
    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.dedicate_the_age(&mut ind_dark, 0);
    assert!(
        ind_dark.players[0].dedications.contains("sky_and_stars"),
        "BBG Industrial Dark Age seat with Campus GPP and 0 Spies must pick Sky and Stars; got {:?}",
        ind_dark.players[0].dedications
    );

    // 2. BBG Modern/Atomic (era 5+) Normal Age with zero Giant Death Robots
    //    picks Sky and Stars instead of alphabetical Automaton Warfare.
    let (mut mod_norm, _) = bbg_banking(6, "normal");
    let mut adaptive = AdvancedAi::new();
    adaptive.dedicate_the_age(&mut mod_norm, 0);
    assert!(
        mod_norm.players[0].dedications.contains("sky_and_stars"),
        "BBG Modern/Atomic Normal Age seat with 0 GDRs must pick Sky and Stars over Automaton Warfare; got {:?}",
        mod_norm.players[0].dedications
    );

    // 3. When the seat actually fields multiple active Spies and lacks GPP,
    //    Bodyguard of Lies can legitimately win.
    let (mut spy_board, cap) = bbg_banking(5, "dark");
    spy_board.cities.get_mut(&cap).unwrap().districts.clear();
    spy_board.cities.get_mut(&cap).unwrap().buildings.clear();
    for idx in 0..4 {
        spy_board.spawn_test_unit("spy", 0, offset_to_axial(9 + idx, 8));
    }
    spy_board.board_written();
    let mut diplo = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplo.dedicate_the_age(&mut spy_board, 0);
    assert!(
        spy_board.players[0]
            .dedications
            .contains("bodyguard_of_lies"),
        "Spy-heavy seat with no GPP districts takes Bodyguard of Lies; got {:?}",
        spy_board.players[0].dedications
    );
}

#[test]
fn bbg_renaissance_banking_prefers_trade_routes_and_golden_scores_underdeveloped_cities() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        ..crate::game::GameOptions::new(2, 48, 28, 936_422, 250, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let mut cities = Vec::new();
    for idx in 0..6 {
        let cid = g.found_city_for(0, offset_to_axial(6 + idx * 5, 10), None);
        cities.push(cid);
    }
    let rival_city = g.found_city_for(1, offset_to_axial(40, 20), None);
    for &origin in cities.iter().take(4) {
        g.routes.push(crate::game::TradeRoute {
            origin,
            dest: rival_city,
            owner: 0,
            ends: g.turn + 15,
        });
    }
    g.current = 0;
    g.world_era = 3; // Renaissance
    g.players[0].age = "normal".into();
    g.players[0].dedication_choices = 1;
    g.board_written();

    // 1. BBG Renaissance Normal Age with 4 active Trade Routes and no Era-4
    //    techs picks Reform the Coinage instead of alphabetical Heartbeat of Steam.
    let mut norm_g = g.clone();
    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.dedicate_the_age(&mut norm_g, 0);
    assert!(
        norm_g.players[0].dedications.contains("reform_the_coinage"),
        "BBG Renaissance Normal Age with 4 routes and 0 Industrial techs should pick Reform the Coinage; got {:?}",
        norm_g.players[0].dedications
    );

    // 2. BBG Renaissance Golden Age at peace with 6 cities all holding < 2
    //    specialty districts picks Hic Sunt Dracones (+100% district Production)
    //    instead of peacetime To Arms, even when not actively expanding city count.
    let mut gold_g = g;
    gold_g.players[0].age = "golden".into();
    let mut sci_gold = AdvancedAi::targeting(VictoryTarget::Science);
    sci_gold.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
    });
    sci_gold.dedicate_the_age(&mut gold_g, 0);
    assert!(
        gold_g.players[0].dedications.contains("hic_sunt_dracones"),
        "Peaceful 6-city BBG Renaissance Golden Age with <2 specialty districts per city should pick Hic Sunt Dracones over To Arms; got {:?}",
        gold_g.players[0].dedications
    );
}

#[test]
fn classical_banking_avoids_ancient_monument_trap_when_districts_are_open() {
    let mut g = Game::new_full(2, 36, 22, 936_433, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for idx in 0..3 {
        let cid = g.found_city_for(0, offset_to_axial(6 + idx * 6, 10), None);
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.buildings.push(crate::name!("monument"));
    }
    g.found_city_for(1, offset_to_axial(30, 14), None);
    // Ancient Era completed 3 Monuments and 2 Inspirations, which already stood
    // by Classical and will not repeat without new cities or Theater Squares.
    g.players[0]
        .last_era_triggers
        .insert("culture_building".into(), 3);
    g.players[0]
        .last_era_triggers
        .insert("inspiration".into(), 2);
    g.players[0].techs.insert(crate::name!("writing"));
    g.current = 0;
    g.world_era = 1; // Classical
    g.players[0].age = "dark".into();
    g.players[0].dedication_choices = 1;
    g.board_written();

    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
    });
    sci.dedicate_the_age(&mut g, 0);
    assert!(
        g.players[0].dedications.contains("monumentality")
            || g.players[0].dedications.contains("free_inquiry"),
        "Classical Dark Age Science seat whose cities already built Monuments should pick Monumentality or Free Inquiry over Pen, Brush and Voice; got {:?}",
        g.players[0].dedications
    );
}

#[test]
fn religious_banking_seat_ignores_unheld_worship_buildings_and_follows_ruleset_triggers() {
    let make_board = |base_ruleset: crate::setup::BaseRuleset| {
        let mut g = Game::new_with(crate::game::GameOptions {
            base_ruleset,
            ..crate::game::GameOptions::new(2, 42, 26, 936_455, 250, 0)
        });
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let holy_site = crate::name!("holy_site");
        for idx in 0..4 {
            let cid = g.found_city_for(0, offset_to_axial(6 + idx * 6, 10), None);
            let hs_pos = g.nbrs(g.cities[&cid].pos)[0];
            g.map.tiles.get_mut(&hs_pos).unwrap().district = Some(holy_site);
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(holy_site, hs_pos);
            city.buildings.push(crate::name!("monument"));
            city.buildings.push(crate::name!("shrine"));
            city.buildings.push(crate::name!("temple"));
        }
        g.found_city_for(1, offset_to_axial(36, 16), None);
        g.players[0].religion = Some("Protestantism".into());
        g.players[0].faith = 280.0;
        g.current = 0;
        g.world_era = 2; // Medieval Normal Age, native board without conversion tallies
        g.players[0].age = "normal".into();
        g.players[0].dedication_choices = 1;
        g.board_written();
        g
    };

    // 1. In BBG, Exodus is Drums of War (`great_person: 1`, `city_converted: null`),
    //    and Holy Sites with Temples but without the Dar-e Mehr worship belief must
    //    NOT count phantom Culture worship buildings toward Pen, Brush and Voice.
    let mut bbg_g = make_board(crate::setup::BaseRuleset::Bbg);
    let mut rel_bbg = AdvancedAi::targeting(VictoryTarget::Religion);
    rel_bbg.dedicate_the_age(&mut bbg_g, 0);
    assert!(
        bbg_g.players[0].dedications.contains("free_inquiry")
            || bbg_g.players[0].dedications.contains("monumentality"),
        "BBG Religious Normal Age seat without Dar-e Mehr belief or non-Prophet GPP should pick Free Inquiry or Monumentality; got {:?}",
        bbg_g.players[0].dedications
    );

    // 2. In stock Gathering Storm (`city_converted: 2`), the same Religious seat
    //    projects missionary conversions and picks Exodus of the Evangelists.
    let gs_ruleset = crate::game::GameOptions::new(2, 42, 26, 936_455, 250, 0).base_ruleset;
    let mut gs_g = make_board(gs_ruleset);
    let mut rel_gs = AdvancedAi::targeting(VictoryTarget::Religion);
    rel_gs.dedicate_the_age(&mut gs_g, 0);
    assert!(
        gs_g.players[0]
            .dedications
            .contains("exodus_of_the_evangelists"),
        "Stock GS Religious Normal Age seat with Faith bank must pick Exodus (+2 Era Score/conversion); got {:?}",
        gs_g.players[0].dedications
    );
}

/// Exercise the actual dedication order with a two-choice host menu.
fn banks_over(g: &Game, quest: Name, alternative: Name) -> bool {
    let mut board = g.clone();
    board.players[0].host_dedication_choices = Some([quest, alternative].into_iter().collect());
    board.board_written();
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.dedicate_the_age(&mut board, 0);
    assert_eq!(board.players[0].dedications.len(), 1);
    board.players[0].dedications.contains(quest.as_str())
}

#[test]
fn to_arms_counts_only_visible_enemy_formations_even_before_nationalism() {
    let (mut g, cap) = golden_board(4);
    g.players[0].age = "normal".into();
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    g.rules = crate::rules::Rules::base(g.base_ruleset);
    let takes_arms =
        |g: &Game| banks_over(g, crate::name!("to_arms"), crate::name!("sky_and_stars"));
    let near = g.nbrs(g.cities[&cap].pos);
    let far = offset_to_axial(23, 8);
    let enemy = g.spawn_test_unit("infantry", 1, near[0]);
    g.units.get_mut(&enemy).unwrap().formation = 1;
    assert!(!takes_arms(&g), "peaceful Corps");

    g.at_war.insert((0, 1));
    assert!(takes_arms(&g), "enemy Corps");
    g.units.get_mut(&enemy).unwrap().formation = 2;
    assert!(takes_arms(&g), "enemy Army");
    g.units.get_mut(&enemy).unwrap().formation = 0;
    let hidden = g.spawn_test_unit("infantry", 1, far);
    g.units.get_mut(&hidden).unwrap().formation = 2;
    g.board_written();
    assert!(!g.player_can_see(0, far));
    assert!(!takes_arms(&g), "Army in fog");

    let own = g.spawn_test_unit("infantry", 0, near[1]);
    g.units.get_mut(&own).unwrap().formation = 2;
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].civics.insert(crate::name!("mobilization"));
    assert!(!takes_arms(&g), "own Army and civics");
}

#[test]
fn a_naval_kill_needs_a_visible_non_barbarian_enemy_ship() {
    let (mut g, cap) = golden_board(4);
    g.players[0].age = "dark".into();
    let takes_sailing = |g: &Game| {
        banks_over(
            g,
            crate::name!("hic_sunt_dracones"),
            crate::name!("heartbeat_of_steam"),
        )
    };
    let near = g.nbrs(g.cities[&cap].pos);
    for &pos in &near[..3] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    g.at_war.insert((0, 1));
    for &pos in &near[..3] {
        g.spawn_test_unit("galley", 0, pos);
    }
    assert!(!takes_sailing(&g), "own ship");
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for &pos in &near[..3] {
        g.spawn_test_unit("galley", 1, pos);
    }
    assert!(takes_sailing(&g), "enemy ship");
    g.players[1].is_barbarian = true;
    assert!(!takes_sailing(&g), "Barbarian ship");
}

#[test]
fn exhausted_scientists_cannot_finance_sky_and_stars() {
    let (mut g, cap) = golden_board(7);
    g.players[0].age = "dark".into();
    let near = g.nbrs(g.cities[&cap].pos);
    let campus = crate::name!("campus");
    g.map.tiles.get_mut(&near[0]).unwrap().district = Some(campus);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(campus, near[0]);
    g.players[0].gpp.insert("scientist".into(), 5000.0);
    g.spawn_test_unit("spy", 0, near[1]);
    let takes_sky = |g: &Game| {
        banks_over(
            g,
            crate::name!("sky_and_stars"),
            crate::name!("bodyguard_of_lies"),
        )
    };
    g.players[0].live_great_person_exhausted = Some(Default::default());
    assert!(takes_sky(&g), "a recruitable Scientist with enough points");
    g.players[0].live_great_person_exhausted = Some(["scientist".to_string()].into());
    assert!(!takes_sky(&g), "excess Scientist points turn into Faith");
}

/// A BBG board of six cities in a Dark Age of `world_era`, with what the last
/// era did in `tally`.
fn dark_age_of_six_cities(world_era: usize, tally: &[(&str, i64)]) -> Game {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        ..crate::game::GameOptions::new(2, 48, 28, 936_477, 250, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for idx in 0..6 {
        let cid = g.found_city_for(0, offset_to_axial(6 + idx * 5, 10), None);
        g.cities.get_mut(&cid).unwrap().pop = 5;
    }
    g.found_city_for(1, offset_to_axial(40, 20), None);
    for &(trigger, count) in tally {
        g.players[0].last_era_triggers.insert(trigger.into(), count);
    }
    g.current = 0;
    g.world_era = world_era;
    g.players[0].age = "dark".into();
    g.players[0].dedication_choices = 1;
    g.board_written();
    g
}

fn chosen(mut g: Game) -> String {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.dedicate_the_age(&mut g, 0);
    assert_eq!(g.players[0].dedications.len(), 1);
    g.players[0].dedications.iter().next().unwrap().to_string()
}

#[test]
fn a_medieval_seat_expects_more_districts_than_it_built_last_era() {
    // What a seat of Series 5 did in its Classical era. In the Medieval one
    // these seats completed 8.3 Districts, and 6.9 Eurekas and Science
    // buildings together.
    let g = dark_age_of_six_cities(
        2,
        &[
            ("district", 5),
            ("eureka", 5),
            ("inspiration", 3),
            ("culture_building", 2),
        ],
    );
    assert_eq!(chosen(g), "monumentality");
}

#[test]
fn an_industrial_seat_with_spies_serves_bodyguard_of_lies() {
    let board = |spies: i32| {
        let mut g = dark_age_of_six_cities(4, &[("district", 8)]);
        // Great Person points in every city: at today's prices they buy about
        // four people in the era, and nine rivals want the same ones.
        for cid in g.player_city_ids(0) {
            let around = g.nbrs(g.cities[&cid].pos);
            for (name, at) in [
                "campus",
                "theater_square",
                "industrial_zone",
                "commercial_hub",
            ]
            .into_iter()
            .zip(around)
            {
                let district = crate::name::Name::from(name);
                g.map.tiles.get_mut(&at).unwrap().district = Some(district);
                let city = g.cities.get_mut(&cid).unwrap();
                city.districts.insert(district, at);
            }
        }
        for idx in 0..spies {
            g.spawn_test_unit("spy", 0, offset_to_axial(7 + idx, 12));
        }
        g.players[0].host_dedication_choices = Some(
            ["bodyguard_of_lies", "sky_and_stars"]
                .into_iter()
                .map(crate::name::Name::from)
                .collect(),
        );
        g.board_written();
        g
    };
    assert_eq!(chosen(board(2)), "bodyguard_of_lies");
    assert_eq!(chosen(board(0)), "sky_and_stars");
}

#[test]
fn a_bench_game_and_a_live_game_dedicate_alike() {
    // Only a bench game knows that the last era found a continent. It used to
    // count on another one and serve Hic Sunt Dracones, which no live game did.
    let bench = dark_age_of_six_cities(3, &[("district", 8), ("continent_or_wonder", 1)]);
    let mut live = bench.clone();
    std::sync::Arc::make_mut(&mut live.host_observed).insert(offset_to_axial(6, 10));
    live.players[0]
        .last_era_triggers
        .remove("continent_or_wonder");
    live.board_written();
    assert_eq!(chosen(bench), chosen(live));
}
