//! A specialist's job keeps the district family name even when its pay differs.
use super::*;
use crate::setup::BaseRuleset;

const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

fn city(base_ruleset: BaseRuleset) -> (Game, u32, Pos) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 311, 200, 0)
    });
    g.players[0].civ = "Russia".into();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    let cid = g.found_city_for(0, center, None);
    g.remove_unit(settler);
    let pos = *g.cities[&cid]
        .owned_tiles
        .iter()
        .find(|&&p| p != center)
        .unwrap();
    (g, cid, pos)
}

fn place(g: &mut Game, cid: u32, pos: Pos, district: &str) {
    let name = Name::new(district);
    g.map.tiles.get_mut(&pos).unwrap().district = Some(name);
    let c = g.cities.get_mut(&cid).unwrap();
    c.districts = Default::default();
    c.districts.insert(name, pos);
    c.buildings.clear();
}

#[cfg(any())]
fn replacements_use_the_specialist_pay_of_their_own_rows() {
    for base in RULES {
        let (mut g, cid, pos) = city(base);
        let league = base.uses_bbg();
        let raised = if league { 3.0 } else { 2.0 };
        let extra = f64::from(u8::from(league));
        let mut cases = vec![
            (
                "campus",
                "campus",
                "library",
                Yields {
                    science: raised,
                    ..Default::default()
                },
            ),
            (
                "observatory",
                "campus",
                "library",
                Yields {
                    science: raised,
                    ..Default::default()
                },
            ),
            (
                "seowon",
                "campus",
                "library",
                Yields {
                    science: raised,
                    food: extra,
                    ..Default::default()
                },
            ),
            (
                "acropolis",
                "theater_square",
                "amphitheater",
                Yields {
                    culture: raised,
                    ..Default::default()
                },
            ),
            (
                "hansa",
                "industrial_zone",
                "workshop",
                Yields {
                    production: raised,
                    ..Default::default()
                },
            ),
            (
                "lavra",
                "holy_site",
                "shrine",
                Yields {
                    faith: raised,
                    ..Default::default()
                },
            ),
            (
                "royal_navy_dockyard",
                "harbor",
                "lighthouse",
                Yields {
                    food: 1.0,
                    gold: raised,
                    ..Default::default()
                },
            ),
            (
                "thanh",
                "encampment",
                "barracks",
                Yields {
                    gold: 2.0,
                    production: 1.0 + extra,
                    ..Default::default()
                },
            ),
            (
                "suguba",
                "commercial_hub",
                "market",
                Yields {
                    gold: 4.0,
                    ..Default::default()
                },
            ),
        ];
        if base == BaseRuleset::CplPractice {
            cases.push((
                "dzong",
                "holy_site",
                "shrine",
                Yields {
                    faith: 2.0,
                    ..Default::default()
                },
            ));
        }
        for (district, family, building, pay) in cases {
            place(&mut g, cid, pos, district);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(Name::new(building));
            let jobs = g.city_specialist_jobs(&g.cities[&cid]);
            assert_eq!(jobs, [(family.to_owned(), pay)], "{base:?} {district}");
            g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
            assert!(g.city_specialist_jobs(&g.cities[&cid]).is_empty());
            g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
        }
    }
}

fn points(g: &Game, name: &str) -> f64 {
    g.great_person_points_per_turn(0)
        .get(name)
        .copied()
        .unwrap_or_default()
}

#[cfg(any())]
fn lavra_waits_for_temple_and_worship_in_league_play() {
    for base in RULES {
        let (mut g, cid, pos) = city(base);
        let league = base.uses_bbg();
        let rate = if league { 1.0 } else { 2.0 };
        let early = if league { 0.0 } else { 1.0 };
        place(&mut g, cid, pos, "royal_navy_dockyard");
        assert_eq!(points(&g, "admiral"), rate);
        place(&mut g, cid, pos, "lavra");
        assert_eq!(points(&g, "prophet"), rate);
        let arts = |g: &Game| ["writer", "artist", "musician"].map(|k| points(g, k));
        assert_eq!(arts(&g), [0.0; 3]);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("shrine"));
        assert_eq!(arts(&g), [early, 0.0, 0.0]);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("temple"));
        assert_eq!(arts(&g), [1.0, early, 0.0]);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("pagoda"));
        assert_eq!(arts(&g), [1.0, 1.0, early]);
        if league {
            g.cities
                .get_mut(&cid)
                .unwrap()
                .pillaged_buildings
                .insert(crate::name!("pagoda"));
            assert_eq!(arts(&g), [1.0, 0.0, 0.0]);
            g.players[0].civ = "Rome".into();
            assert_eq!(arts(&g), [0.0; 3]);
        }
    }
}
