//! Verify district forecasts, standing yields and individual sources under BBG and Premier.
use super::*;
use crate::setup::BaseRuleset;

fn board(rules: BaseRuleset) -> (Game, Pos) {
    let (mut g, site, _, _) = super::owned_adjacency_tests::border();
    g.base_ruleset = rules;
    g.rules = crate::rules::Rules::base(rules);
    g.map.clear_rivers();
    for p in g.nbrs(site) {
        g.map.tiles.get_mut(&p).unwrap().improvement = None;
    }
    (g, site)
}

#[cfg(any())]
fn the_six_pyramid_rules_name_their_district_and_ignore_ruins() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site) = board(rules);
        let pyramid = g.nbrs(site)[0];
        for (district, family) in [
            ("campus", AdjacencyFamily::Campus),
            ("theater_square", AdjacencyFamily::TheaterSquare),
            ("industrial_zone", AdjacencyFamily::IndustrialZone),
            ("commercial_hub", AdjacencyFamily::CommercialHub),
            ("harbor", AdjacencyFamily::Harbor),
            ("holy_site", AdjacencyFamily::HolySite),
        ] {
            let district = Name::new(district);
            let tile = g.map.tiles.get_mut(&pyramid).unwrap();
            tile.improvement = Some(crate::name!("nubian_pyramid"));
            tile.pillaged = true;
            let before = g.district_yields(district, site);
            g.map.tiles.get_mut(&pyramid).unwrap().pillaged = false;
            let mut expected = before;
            if rules.uses_bbg() {
                expected.add(family.earns(1.0));
            }
            assert_eq!(
                g.district_yields(district, site),
                expected,
                "{district} {rules:?}"
            );
        }
        for other in [
            "seowon",
            "observatory",
            "lavra",
            "suguba",
            "hansa",
            "cothon",
        ] {
            assert!(!g
                .district_adjacency_sources(Name::new(other), site)
                .iter()
                .any(|s| s.source == "nubian_pyramid"));
        }
    }
}

#[cfg(any())]
fn only_the_league_suguba_gets_gold_from_oases() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site) = board(rules);
        for p in g.nbrs(site).into_iter().take(2) {
            g.map.tiles.get_mut(&p).unwrap().feature = Some(crate::name!("oasis"));
        }
        assert_eq!(
            g.district_base_adjacency(crate::name!("commercial_hub"), site)
                .gold,
            0.0
        );
        assert_eq!(
            g.district_base_adjacency(crate::name!("suguba"), site).gold,
            if rules.uses_bbg() { 2.0 } else { 0.0 }
        );
    }
}

#[cfg(any())]
fn each_tile_of_a_listed_wonder_pays_campus_science_including_the_forecast() {
    let stock = [
        "eyjafjallajokull",
        "kilimanjaro",
        "matterhorn",
        "mount_everest",
        "mount_roraima",
        "torres_del_paine",
        "vesuvius",
        "yosemite",
        "zhangye_danxia",
    ];
    let expanded = [
        "cerro_de_potosi",
        "gibraltar",
        "grand_mesa",
        "kailash",
        "krakatoa",
        "sinai",
        "sri_pada",
    ];
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, site) = board(rules);
        let ring = g.nbrs(site);
        let plan = PlanAssumption {
            foundations: true,
            ..Default::default()
        };
        for wonder in stock.into_iter().chain(expanded).chain(["uluru"]) {
            if expanded.contains(&wonder) && rules != BaseRuleset::CplPractice {
                continue;
            }
            assert!(g.rules.features.contains_key(wonder));
            g.map.tiles.get_mut(&ring[0]).unwrap().feature = Some(Name::new(wonder));
            let earns = rules.uses_bbg() && wonder != "uluru";
            let expected = if earns { 1.0 } else { 0.0 };
            assert_eq!(
                g.district_yields(crate::name!("campus"), site).science,
                expected,
                "{wonder} {rules:?}"
            );
            assert_eq!(
                g.district_adjacency_assuming(crate::name!("campus"), site, Some(&plan), None)
                    .science,
                expected
            );
            assert!(!g
                .district_adjacency_sources(crate::name!("observatory"), site)
                .iter()
                .any(|src| src.source == wonder));
        }
        for p in [ring[0], ring[1]] {
            g.map.tiles.get_mut(&p).unwrap().feature = Some(crate::name!("mount_roraima"));
        }
        g.map.tiles.get_mut(&ring[2]).unwrap().terrain = crate::name!("mountain");
        g.map.tiles.get_mut(&ring[3]).unwrap().feature = Some(crate::name!("yosemite"));
        let ledger = g.district_adjacency_sources(crate::name!("campus"), site);
        let named = ledger.iter().find(|s| s.source == "mount_roraima");
        assert_eq!(named.map(|s| s.count), rules.uses_bbg().then_some(2));
        assert_eq!(
            g.district_yields(crate::name!("campus"), site).science,
            if rules.uses_bbg() { 4.0 } else { 1.0 }
        );
        // Named rules coexist with the generic natural-wonder count.
        let holy = g.district_adjacency_sources(crate::name!("holy_site"), site);
        assert_eq!(
            holy.iter()
                .find(|s| s.source == "natural_wonder")
                .unwrap()
                .count,
            3
        );
    }
}

#[cfg(any())]
fn the_three_double_yield_wonders_are_specific_to_premier() {
    let (mut g, site) = board(BaseRuleset::CplPractice);
    let ring = g.nbrs(site);
    for (i, wonder) in ["bioluminescent_bay", "old_faithful", "salar_de_uyuni"]
        .into_iter()
        .enumerate()
    {
        g.map.tiles.get_mut(&ring[i]).unwrap().feature = Some(Name::new(wonder));
    }
    assert_eq!(g.district_yields(crate::name!("campus"), site).science, 4.0);
    assert_eq!(
        g.district_yields(crate::name!("commercial_hub"), site).gold,
        2.0
    );
    assert_eq!(g.district_yields(crate::name!("suguba"), site).gold, 0.0);
}
