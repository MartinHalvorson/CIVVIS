//! Fields withheld before contact and fields present with a null value.
use super::*;

#[test]
fn standings_distinguish_hidden_rows_from_missing_totals() {
    let mut g = Game::new_full(2, 40, 26, 81_902, 200, 2, false);
    let rows = |g: &Game, all| Standings::new(g, 0, all, CityMetrics::default()).rows();
    let hidden = rows(&g, false);
    for key in ["leader", "agenda", "victories", "totals"] {
        assert!(hidden[1].get(key).is_none(), "{key}");
    }

    let visible = rows(&g, true);
    let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for key in ["victories", "totals"] {
        assert_eq!(visible[minor].get(key), Some(&Value::Null), "{key}");
    }
    assert_eq!(visible[1]["totals"], totals_json(&yield_totals(&g)[1]));
    assert!(visible[1]["victories"]["science"]["progress"].is_number());

    g.record_contact(0, 1);
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats).insert(1, Default::default());
    let known = rows(&g, false);
    assert_eq!(known[1].get("totals"), Some(&Value::Null));
    assert!(known[1]["victories"]["science"]["progress"].is_number());
    for key in ["leader", "agenda"] {
        assert_eq!(known[1].get(key).unwrap(), &visible[1][key]);
    }
}
