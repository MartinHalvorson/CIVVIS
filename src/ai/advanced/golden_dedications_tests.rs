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
