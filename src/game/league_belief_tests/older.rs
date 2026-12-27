//! The beliefs of Civilization VI's two older rule sets, each beside Gathering Storm's.

use super::*;

/// Gathering Storm and what it says, then the two older rule sets and what they do.
fn each<T: Copy>(newest: T, older: T) -> [(BaseRuleset, T); 3] {
    [
        (BaseRuleset::Civ6, newest),
        (BaseRuleset::RiseAndFall, older),
        (BaseRuleset::Standard, older),
    ]
}

/// (belief, feature, resource, improvement, Gathering Storm's pay, the older one).
type Plot = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    Pay,
    Pay,
);

const BOTH: Pay = &[("production", 1.0), ("faith", 1.0)];
const PLOTS: [Plot; 10] = [
    (
        "god_of_craftsmen",
        None,
        Some("iron"),
        Some("mine"),
        BOTH,
        &[("production", 1.0)],
    ),
    (
        "god_of_craftsmen",
        None,
        Some("horses"),
        Some("pasture"),
        BOTH,
        &[],
    ),
    (
        "goddess_of_festivals",
        None,
        Some("wine"),
        Some("plantation"),
        &[("culture", 1.0)],
        &[("food", 1.0)],
    ),
    (
        "goddess_of_festivals",
        None,
        Some("silk"),
        Some("plantation"),
        &[("culture", 1.0)],
        &[],
    ),
    ("goddess_of_festivals", None, Some("wine"), None, &[], &[]),
    (
        "oral_tradition",
        None,
        Some("silk"),
        Some("plantation"),
        &[],
        &[("culture", 1.0)],
    ),
    (
        "oral_tradition",
        None,
        Some("wine"),
        Some("plantation"),
        &[],
        &[],
    ),
    (
        "goddess_of_the_hunt",
        None,
        Some("deer"),
        Some("camp"),
        &[("food", 1.0), ("production", 1.0)],
        &[("food", 1.0)],
    ),
    (
        "lady_of_the_reeds_and_marshes",
        Some("marsh"),
        None,
        None,
        &[("production", 2.0)],
        &[("production", 1.0)],
    ),
    (
        "goddess_of_fire",
        Some("volcanic_soil"),
        None,
        None,
        &[("faith", 2.0)],
        &[],
    ),
];

#[cfg(any())]
fn an_older_pantheon_pays_its_own_plots() {
    let mut wrong = Vec::new();
    for (belief, feature, resource, improvement, newest, older) in PLOTS {
        for (rules, pay) in each(newest, older) {
            let (mut g, _, _) = board(rules);
            // Iron and Horses pay once their technology shows them.
            g.players[0].techs = g.rules.techs.keys().copied().collect();
            let plot = g.nbrs(HOME)[0];
            let tile = g.map.tiles.get_mut(&plot).unwrap();
            tile.feature = feature.map(Name::new);
            tile.resource = resource.map(Name::new);
            tile.improvement = improvement.map(Name::new);
            let g = with_pantheon(&g, belief);
            let more = less(
                g.workable_tile_yields(plot),
                unbelieving(&g).workable_tile_yields(plot),
            );
            if more != paid(pay) {
                let plot = format!("{belief} {feature:?} {resource:?} {improvement:?}");
                wrong.push(format!("{plot} {rules:?}: {more:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Charming is an Appeal of 2 and Breathtaking of 4. Both count the City Center.
#[cfg(any())]
fn the_older_earth_goddess_asks_for_a_charming_plot() {
    for woods in 0..=6_usize {
        for (rules, asked) in each(4, 2) {
            let (mut g, _, _) = board(rules);
            for at in g.nbrs(HOME).into_iter().take(woods) {
                g.map.tiles.get_mut(&at).unwrap().feature = Some(crate::name!("forest"));
            }
            let g = with_pantheon(&g, "earth_goddess");
            let faith = f64::from(u8::from(g.tile_appeal(HOME) >= asked));
            let more = less(
                g.workable_tile_yields(HOME),
                unbelieving(&g).workable_tile_yields(HOME),
            );
            assert_eq!(more, paid(&[("faith", faith)]), "{rules:?}, {woods} woods");
        }
    }
}

/// Divine Spark asked for the districts alone.
#[cfg(any())]
fn an_older_divine_spark_needs_no_building() {
    for (home, class, newest) in [
        ("campus", "scientist", 0.0),
        ("holy_site", "prophet", 1.0),
        ("theater_square", "writer", 0.0),
    ] {
        for (rules, points) in each(newest, 1.0) {
            let (mut g, cid, _) = board(rules);
            district(&mut g, cid, home, &[]);
            let g = with_pantheon(&g, "divine_spark");
            let of = |g: &Game| {
                let all = g.great_person_points_per_turn(0);
                all.get(class).copied().unwrap_or(0.0)
            };
            let more = round(of(&g) - of(&unbelieving(&g)));
            assert_eq!(more, points, "{home} {rules:?}");
        }
    }
}

#[cfg(any())]
fn clearing_land_pays_the_goddess_of_the_harvest() {
    for (rules, pays) in each(false, true) {
        let (mut g, _, _) = board(rules);
        let plot = g.nbrs(HOME)[0];
        g.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("forest"));
        g.players[0].techs.insert(crate::name!("mining"));
        let mut g = with_pantheon(&g, "goddess_of_the_harvest");
        let payout = g.builder_operation_payout(0, plot, "chop_woods");
        let production = payout[0].1;
        assert_eq!(payout[0].0, "production");
        assert!(production > 0.0);
        let more: Vec<_> = payout[1..].to_vec();
        let faith = if pays { production } else { 0.0 };
        assert_eq!(
            more.iter().map(|row| row.1).sum::<f64>(),
            faith,
            "{rules:?}"
        );
        let builder = g.spawn_unit("builder", 0, plot);
        let before = g.players[0].faith;
        g.do_builder_operation(0, builder, "chop_woods").unwrap();
        assert_eq!(g.players[0].faith - before, faith, "{rules:?}");
    }
}

/// One percent of Production for each follower, in a city without a building too;
/// Gathering Storm's Work Ethic pays by the Holy Site.
#[cfg(any())]
fn an_older_work_ethic_pays_by_the_follower() {
    for (rules, share) in each(0.0, 0.01) {
        let (mut g, cid, _) = board(rules);
        g.cities.get_mut(&cid).unwrap().buildings.clear();
        for followers in [1, 4, 9] {
            g.cities.get_mut(&cid).unwrap().pop = followers;
            let g = with_religion(&g, "work_ethic", &[cid]);
            let bare = unbelieving(&g).city_yields(cid).production;
            let base = bare / g.amenity_yield_mult(&g.cities[&cid]);
            assert!(base > 0.0);
            assert_eq!(
                gained(&g, cid),
                paid(&[("production", round(base * share * f64::from(followers)))]),
                "{rules:?}, {followers} followers"
            );
        }
    }
}

/// A city of ours and one of theirs follow the religion, 5 and 7 people.
#[cfg(any())]
fn an_older_founder_belief_pays_for_followers_and_for_cities_abroad() {
    let cases: [(&str, Pay, Pay); 5] = [
        ("tithe", &[("gold", 6.0)], &[("gold", 3.0)]),
        ("pilgrimage", &[("faith", 4.0)], &[("faith", 2.0)]),
        ("church_property", &[], &[("gold", 4.0)]),
        ("world_church", &[("culture", 3.0)], &[("culture", 1.0)]),
        (
            "cross_cultural_dialogue",
            &[("science", 3.0)],
            &[("science", 1.0)],
        ),
    ];
    for (belief, newest, older) in cases {
        for (rules, pay) in each(newest, older) {
            let (mut g, ours, theirs) = board(rules);
            g.cities.get_mut(&ours).unwrap().pop = 5;
            g.cities.get_mut(&theirs).unwrap().pop = 7;
            let g = with_religion(&g, belief, &[ours, theirs]);
            assert_eq!(g.founder_belief_yields(0), paid(pay), "{belief} {rules:?}");
        }
    }
}

#[cfg(any())]
fn an_older_follower_belief_pays_a_shrine_and_a_temple() {
    let cases: [(&str, Pay, Pay, f64, f64); 2] = [
        (
            "feed_the_world",
            &[("food", 6.0)],
            &[("food", 6.0)],
            4.0,
            0.0,
        ),
        ("religious_community", &[], &[], 0.0, 2.0),
    ];
    for (belief, newest, older, houses_now, housed_then) in cases {
        for ((rules, pay), (_, housing)) in each(newest, older)
            .into_iter()
            .zip(each(houses_now, housed_then))
        {
            let (mut g, cid, _) = board(rules);
            district(&mut g, cid, "holy_site", &["shrine", "temple"]);
            let g = with_religion(&g, belief, &[cid]);
            assert_eq!(gained(&g, cid), paid(pay), "{belief} {rules:?}");
            let of = |g: &Game| g.city_housing(&g.cities[&cid]);
            assert_eq!(of(&g) - of(&unbelieving(&g)), housing, "{belief} {rules:?}");
        }
    }
}
