//! A district has one price for a query. Only active districts keep it across queries.

use crate::game::city_state_unique_tests::game_with_capitals;
use crate::game::install_test_district;

#[test]
fn only_the_holder_of_the_plot_can_supply_a_bonus() {
    let (mut g, cities) = game_with_capitals(2, 77_102);
    let site = install_test_district(&mut g, cities[0], "campus");
    let coast = g
        .nbrs(site)
        .into_iter()
        .find(|p| *p != g.cities[&cities[0]].pos)
        .unwrap();
    g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    let campus = crate::name!("campus");
    let index = g.map.tiles.index_of(site);
    let city = &g.cities[&cities[0]];
    let plain = g.district_yields(campus, site);
    let other = &g.cities[&cities[1]];
    let foreign = g.district_yields_with_bonus(other, campus, site, index, || panic!("wrong city"));
    assert_eq!(foreign, plain);
    {
        let _query = g.query_memo();
        let extra = g.district_yields_with_bonus(city, campus, site, None, || Some(true));
        assert!(extra.culture > plain.culture);
        assert_eq!(g.district_yields(campus, site), extra);
        let same =
            g.district_yields_with_bonus(city, campus, site, index, || panic!("already read"));
        assert_eq!(same, extra);
    }
    assert_eq!(g.district_yields_for_city(city, campus, site, index), plain);
}

#[test]
fn a_damaged_or_hypothetical_district_cannot_leave_a_standing_price() {
    let (mut g, cities) = game_with_capitals(2, 45_193);
    let cid = cities[1];
    let site = install_test_district(&mut g, cid, "encampment");
    let encampment = crate::name!("encampment");
    g.current = 0;
    g.keep_rival_yields(true);
    g.audit_rival_yields(true);
    for (name, tile_hit, city_hit, active) in [
        (crate::name!("campus"), false, false, false),
        (encampment, true, false, false),
        (encampment, false, true, false),
        (encampment, false, false, true),
    ] {
        g.map.tiles.get_mut(&site).unwrap().pillaged = tile_hit;
        g.cities.get_mut(&cid).unwrap().encampment_pillaged = city_hit;
        let city = &g.cities[&cid];
        let fresh = g.district_yields_uncached(name, site);
        let kept = || g.kept_district_yields(1, cid, name, site);
        assert_eq!(kept(), None);
        let paid = g.district_yields_for_city(city, name, site, None);
        assert_eq!(paid, fresh);
        assert_eq!(kept(), active.then_some(fresh));
        assert_eq!(g.district_yields(name, site), fresh);
        assert_eq!(kept(), active.then_some(fresh));
        if active {
            let same =
                g.district_yields_with_bonus(city, name, site, None, || panic!("already kept"));
            assert_eq!(same, fresh);
        }
    }
}
