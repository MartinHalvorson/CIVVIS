//! `Improvement_Adjacencies`: what an improvement is paid for its neighbours.

use super::*;

/// A plot of flat, bare grassland beside a lone City Center, carrying
/// `improvement`, and its other five neighbours.
fn plot_with(improvement: &str) -> (Game, Pos, Vec<Pos>) {
    let mut g = Game::new_full(1, 40, 24, 86_947, 200, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = (8, 12);
    g.found_city_for(0, home, None);
    let plot = g.nbrs(home)[0];
    improve(&mut g, plot, improvement);
    let around = g
        .nbrs(plot)
        .into_iter()
        .filter(|&pos| pos != home)
        .collect();
    (g, plot, around)
}

fn improve(g: &mut Game, pos: Pos, improvement: &str) {
    g.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new(improvement));
}

/// `Terrace_MedievalAdjacency` and `Terrace_MechanizedAdjacency` name the
/// Terrace Farm. In civvis-t12-20261222T134952Z one kept its 3 Food on turn 193
/// when a Farm was built beside it.
#[cfg(any())]
fn terrace_farms_feed_each_other_and_take_nothing_from_a_farm() {
    let (mut g, plot, around) = plot_with("terrace_farm");
    let bare = g.modeled_tile_yields(plot).food;
    let gain = |g: &Game| g.modeled_tile_yields(plot).food - bare;
    for &pos in &around[..3] {
        improve(&mut g, pos, "terrace_farm");
    }
    assert_eq!(gain(&g), 0.0, "Feudalism is not known");
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(gain(&g), 1.0, "three hold one pair");
    g.map.tiles.get_mut(&around[0]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 1.0);
    g.map.tiles.get_mut(&around[1]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 0.0);
    g.players[0].techs.insert(crate::name!("replaceable_parts"));
    assert_eq!(gain(&g), 1.0, "one is whole");
    for &pos in &around[..3] {
        improve(&mut g, pos, "farm");
        g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    }
    assert_eq!(gain(&g), 0.0, "a Farm is no Terrace Farm");
}

/// `Terrace_AqueductAdjacency` pays 2 Production for each Aqueduct, and beside
/// one the river pays nothing more.
#[cfg(any())]
fn a_terrace_farm_is_paid_for_each_aqueduct() {
    let (mut g, plot, around) = plot_with("terrace_farm");
    let bare = g.modeled_tile_yields(plot).production;
    g.map.tiles.get_mut(&plot).unwrap().river_edges = [true; 6];
    assert_eq!(g.modeled_tile_yields(plot).production - bare, 1.0);
    for (built, production) in [(0, 2.0), (1, 4.0)] {
        g.map.tiles.get_mut(&around[built]).unwrap().district = Some(crate::name!("aqueduct"));
        assert_eq!(g.modeled_tile_yields(plot).production - bare, production);
    }
}

/// single-20261224T124449Z: with Steam Power, Australia's Pasture beside an
/// Outback Station went from 3 to 4 Production and its Pasture without one
/// stayed at 2. A rival's Pasture gained the same from Australia's station.
#[cfg(any())]
fn a_pasture_is_worked_harder_beside_an_outback_station() {
    let (mut g, plot, around) = plot_with("pasture");
    // Read first: the board keeps a note that it holds no Outback Station.
    let bare = g.modeled_tile_yields(plot).production;
    let gain = |g: &Game| g.modeled_tile_yields(plot).production - bare;
    improve(&mut g, around[0], "outback_station");
    assert_eq!(gain(&g), 0.0, "Steam Power is not known");
    g.players[0].techs.insert(crate::name!("steam_power"));
    assert_eq!(gain(&g), 1.0);
    improve(&mut g, around[1], "outback_station");
    assert_eq!(gain(&g), 2.0);
    g.map.tiles.get_mut(&around[0]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 1.0);
}

/// `OtherDistrictAdjacent` takes the City Center. In
/// civvis-t12-20261222T123730Z-cont1 a Mound beside one alone was paid 1 Food
/// after Replaceable Parts, 2 with a district more and 3 with two.
#[cfg(any())]
fn a_mound_counts_the_city_center_with_the_districts() {
    let (mut g, plot, around) = plot_with("mound");
    let bare = g.modeled_tile_yields(plot).food;
    let gain = |g: &Game| g.modeled_tile_yields(plot).food - bare;
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(gain(&g), 0.0, "the City Center is half a pair");
    g.map.tiles.get_mut(&around[0]).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(gain(&g), 1.0);
    g.players[0].techs.insert(crate::name!("replaceable_parts"));
    assert_eq!(gain(&g), 2.0);
    g.map.tiles.get_mut(&around[1]).unwrap().district = Some(crate::name!("harbor"));
    assert_eq!(gain(&g), 3.0);
}

/// `ColossalHead_FaithForestEarly` and `ColossalHead_FaithJungleEarly` are two
/// rows, so before Humanism one Woods and one Rainforest make no pair.
#[cfg(any())]
fn a_colossal_head_pairs_woods_and_rainforest_apart() {
    let (mut g, plot, around) = plot_with("colossal_head");
    let bare = g.modeled_tile_yields(plot).faith;
    let gain = |g: &Game| g.modeled_tile_yields(plot).faith - bare;
    let grow = |g: &mut Game, at: usize, feature: &str| {
        g.map.tiles.get_mut(&around[at]).unwrap().feature = Some(Name::new(feature));
    };
    grow(&mut g, 0, "forest");
    grow(&mut g, 1, "jungle");
    assert_eq!(gain(&g), 0.0);
    grow(&mut g, 2, "forest");
    assert_eq!(gain(&g), 1.0);
    grow(&mut g, 3, "jungle");
    assert_eq!(gain(&g), 2.0);
    g.players[0].civics.insert(crate::name!("humanism"));
    assert_eq!(gain(&g), 4.0);
}

#[cfg(any())]
fn league_improvements_have_distinct_terrain_spacing_and_appeal() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let league = rules.uses_bbg();
        let (mut g, plot, near) = plot_with("farm");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        let spec = &g.rules.improvements;
        for name in ["mission", "ziggurat", "nubian_pyramid"] {
            assert_eq!(spec[name].same_adjacent_valid, !league, "{name}");
        }
        assert_eq!(spec["city_park"].one_per_city, league);
        assert_eq!(spec["nubian_pyramid"].one_per_city, league);

        g.map.tiles.get_mut(&plot).unwrap().improvement = None;
        g.players[0].civ = "Australia".into();
        g.players[0].civics.insert(crate::name!("guilds"));
        let offers = |g: &Game, job: &str| g.valid_improvements(0, plot).contains(&Name::new(job));
        assert!(offers(&g, "outback_station"));
        let bare = g.tile_appeal(near[0]);
        improve(&mut g, plot, "outback_station");
        assert_eq!(g.tile_appeal(near[0]) - bare, i32::from(league));
        let t = g.map.tiles.get_mut(&plot).unwrap();
        t.improvement = None;
        t.hills = true;
        assert_eq!(offers(&g, "outback_station"), league);

        g.players[0].civ = "Nubia".into();
        g.players[0].techs.insert(crate::name!("masonry"));
        g.players[0].civics.insert(crate::name!("craftsmanship"));
        assert!(!offers(&g, "nubian_pyramid"));
        g.map.tiles.get_mut(&plot).unwrap().hills = false;
        assert_eq!(offers(&g, "nubian_pyramid"), league);
        g.map.tiles.get_mut(&plot).unwrap().terrain = crate::name!("desert");
        g.map.tiles.get_mut(&plot).unwrap().hills = true;
        assert!(offers(&g, "nubian_pyramid"));
        improve(&mut g, near[0], "nubian_pyramid");
        assert_eq!(offers(&g, "nubian_pyramid"), !league);
    }
}
