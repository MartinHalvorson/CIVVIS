use super::super::Order;
use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, TilesChunk};

fn observation() -> (Snapshot, StateSnapshot) {
    observation_at(60)
}

fn observation_at(turn: u32) -> (Snapshot, StateSnapshot) {
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":turn, "width":44, "height":26, "plots":[
            {"x":13,"y":10,"oc":65536,"yl":[2,2,0,0,0,0]},
            {"x":12,"y":10,"oc":65536,"yl":[1,4,3,0,0,0]},
            {"x":13,"y":9,"oc":65536,"yl":[1,2,0,0,0,0]},
            {"x":12,"y":11,"oc":65536,"yl":[3,1,0,0,0,0]}
        ]
    }))
    .unwrap();
    let state = serde_json::from_value(serde_json::json!({"turn":turn,"cities":[{
        "id":65536,"x":13,"y":10,"pop":2,"housing":6,
        "food_surplus":0,"overall_growth_mult":1.19922,
        "damage":0,"wall_damage":0,
        "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
        "worked":[
            {"x":13,"y":10,"yields":{"food":2,"production":2}},
            {"x":12,"y":10,"yields":{"food":1,"production":4}},
            {"x":13,"y":9,"yields":{"food":1,"production":2}}
        ]
    }]}))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

fn orders(snapshot: &Snapshot, state: &StateSnapshot) -> Vec<Order> {
    orders_widened(snapshot, state, false)
}

fn orders_widened(snapshot: &Snapshot, state: &StateSnapshot, widened: bool) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        widened,
        ProductionLeans::default(),
        &mut proposed,
    );
    proposed
}

/// `settler-pump-leans-on-production` on, `food-focus-grows-the-small-city`
/// off.
fn orders_pump(snapshot: &Snapshot, state: &StateSnapshot) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        false,
        ProductionLeans {
            settler_pump: true,
            ..ProductionLeans::default()
        },
        &mut proposed,
    );
    proposed
}

/// `space-city-leans-on-production` on, the settler pump as given.
fn orders_space(snapshot: &Snapshot, state: &StateSnapshot, settler_pump: bool) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        false,
        ProductionLeans {
            settler_pump,
            space_city: true,
            ..ProductionLeans::default()
        },
        &mut proposed,
    );
    proposed
}

/// `diplo-wonder-leans-on-production` on, with the settler pump on or off.
fn orders_wonder(snapshot: &Snapshot, state: &StateSnapshot, settler_pump: bool) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        false,
        ProductionLeans {
            settler_pump,
            diplo_wonder: true,
            ..ProductionLeans::default()
        },
        &mut proposed,
    );
    proposed
}

/// `capped-city-leans-on-production` on, the other Production rules as
/// `leans` gives them.
fn orders_capped(snapshot: &Snapshot, state: &StateSnapshot, leans: ProductionLeans) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        false,
        ProductionLeans {
            capped_city: true,
            ..leans
        },
        &mut proposed,
    );
    proposed
}

#[test]
fn stalled_small_city_favors_an_observed_food_improvement() {
    let (snapshot, state) = observation();
    let proposed = orders(&snapshot, &state);
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].kind, "city_focus");
    assert_eq!(proposed[0].subject, Some(65536));
    assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_FOOD"));
}

#[test]
fn unknown_preferences_and_growth_metrics_do_not_invent_a_stall() {
    let (snapshot, state) = observation();
    for change in 0..6 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.food_favored = None,
            1 => city.food_disfavored = None,
            2 => city.food_focus_managed = None,
            3 => city.food_surplus = -1.0,
            4 => city.overall_growth_mult = -1.0,
            _ => city.housing = None,
        }
        assert!(orders(&snapshot, &altered).is_empty(), "case {change}");
    }
    let legacy: mirror::StateCity = serde_json::from_str(r#"{"x":1,"y":1}"#).unwrap();
    assert_eq!(legacy.food_favored, None);
    assert_eq!(legacy.food_disfavored, None);
    assert_eq!(legacy.food_focus_managed, None);
}

#[test]
fn current_unworked_workable_food_is_required() {
    let (snapshot, state) = observation();
    for quote in [
        serde_json::json!({"x":12,"y":11,"oc":65536,"yl":[1,4,0,0,0,0]}),
        serde_json::json!({"x":12,"y":11,"oc":2,"yl":[3,1,0,0,0,0]}),
        serde_json::json!({"x":12,"y":11,"oc":65536,"d":"DISTRICT_CAMPUS","yl":[3,1,0,0,0,0]}),
        serde_json::json!({"x":12,"y":11,"oc":65536,"p":true,"yl":[3,1,0,0,0,0]}),
        serde_json::json!({"x":12,"y":11,"oc":65536,"i":true,"yl":[3,1,0,0,0,0]}),
        serde_json::json!({"x":12,"y":11,"oc":65536,"yl":[3]}),
    ] {
        let chunk = serde_json::from_value(serde_json::json!({
            "turn":60,"width":44,"height":26,"plots":[quote]
        }))
        .unwrap();
        assert!(orders(&Snapshot::from_chunks(&[chunk]), &state).is_empty());
    }
    let mut stale = state;
    stale.turn += 1;
    assert!(orders(&snapshot, &stale).is_empty());
}

#[test]
fn growth_focus_preserves_defense_housing_and_existing_preferences() {
    let (snapshot, state) = observation();
    for change in 0..8 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.damage = 1.0,
            1 => city.wall_damage = 1.0,
            2 => city.housing = Some(3.0),
            3 => city.food_surplus = 0.25,
            4 => city.food_disfavored = Some(true),
            5 => city.food_favored = Some(true),
            6 => city.pop = 5,
            _ => altered.turn = 101,
        }
        assert!(orders(&snapshot, &altered).is_empty(), "case {change}");
    }
}

#[test]
fn an_owned_growth_preference_persists_then_releases() {
    let (snapshot, mut state) = observation();
    state.cities[0].food_favored = Some(true);
    state.cities[0].food_focus_managed = Some(true);
    state.cities[0].food_surplus = 3.0;
    assert!(
        orders(&snapshot, &state).is_empty(),
        "positive surplus does not oscillate the focus"
    );
    for change in 0..4 {
        let mut altered = state.clone();
        match change {
            0 => altered.cities[0].housing = Some(3.0),
            1 => altered.cities[0].pop = 6,
            2 => altered.cities[0].damage = 1.0,
            _ => altered.turn = 130,
        }
        let proposed = orders(&snapshot, &altered);
        assert_eq!(proposed.len(), 1, "case {change}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"));
        altered.cities[0].food_focus_managed = Some(false);
        assert!(
            orders(&snapshot, &altered).is_empty(),
            "do not release a preference set elsewhere"
        );
    }
}

#[test]
fn requests_are_not_verified_until_the_native_preference_changes() {
    let (_, mut after) = observation();
    let mut order = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(65536),
        verb: Some("FAVOR_FOOD".into()),
        pos: None,
    };
    after.cities[0].food_focus_managed = Some(true);
    assert!(matches!(verify(&order, &after), Verdict::Failed(_)));
    after.cities[0].food_favored = Some(true);
    assert!(matches!(verify(&order, &after), Verdict::Verified));
    order.verb = Some("RELEASE_FOOD".into());
    assert!(matches!(verify(&order, &after), Verdict::Failed(_)));
    after.cities[0].food_favored = Some(false);
    assert!(
        matches!(verify(&order, &after), Verdict::Failed(_)),
        "release ownership also needs readback"
    );
    after.cities[0].food_focus_managed = Some(false);
    assert!(matches!(verify(&order, &after), Verdict::Verified));
    after.cities[0].food_favored = None;
    assert!(matches!(verify(&order, &after), Verdict::Unverifiable));
}

/// `food-focus-grows-the-small-city`: a city growing at +2 a turn is not
/// stalled, so only the widened request favours its Food. Above +2, at six
/// citizens, or below zero, neither does.
#[test]
fn the_widened_request_favors_a_slow_small_city() {
    let (snapshot, state) = observation();
    let mut slow = state.clone();
    slow.cities[0].food_surplus = 2.0;
    slow.cities[0].pop = 5;
    slow.cities[0].housing = Some(9.0);
    assert!(orders(&snapshot, &slow).is_empty(), "off: +2 is no stall");
    let proposed = orders_widened(&snapshot, &slow, true);
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_FOOD"));
    for (surplus, pop) in [(2.5, 5), (2.0, 6), (-1.0, 3)] {
        let mut other = state.clone();
        other.cities[0].food_surplus = surplus;
        other.cities[0].pop = pop;
        other.cities[0].housing = Some(9.0);
        assert!(
            orders_widened(&snapshot, &other, true).is_empty(),
            "surplus {surplus}, pop {pop}"
        );
    }
    // The stalled city is still served with the gene on.
    assert_eq!(orders_widened(&snapshot, &state, true).len(), 1);
}

/// `food-focus-grows-the-small-city` v2: the settler pump keeps its
/// Production. A slow small city training a Settler gets no widened request,
/// and a growing focused city releases when a Settler starts; a stalled one
/// (zero surplus) keeps #4003's focus.
#[test]
fn the_widened_request_spares_the_settler_pump() {
    let (snapshot, state) = observation();
    let mut pump = state.clone();
    pump.cities[0].food_surplus = 2.0;
    pump.cities[0].pop = 3;
    pump.cities[0].producing = Some("UNIT_SETTLER".into());
    assert!(orders_widened(&snapshot, &pump, true).is_empty());
    pump.cities[0].producing = Some("UNIT_WARRIOR".into());
    assert_eq!(orders_widened(&snapshot, &pump, true).len(), 1);

    let mut focused = state.clone();
    focused.cities[0].food_favored = Some(true);
    focused.cities[0].food_focus_managed = Some(true);
    focused.cities[0].food_surplus = 3.0;
    focused.cities[0].producing = Some("UNIT_SETTLER".into());
    let proposed = orders_widened(&snapshot, &focused, true);
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"));
    assert!(orders(&snapshot, &focused).is_empty(), "off: no release");
    focused.cities[0].food_surplus = 0.0;
    assert!(
        orders_widened(&snapshot, &focused, true).is_empty(),
        "a stalled city keeps its focus"
    );
}

/// `food-focus-grows-the-small-city` v3: the capital is the settler pump for
/// the whole opening, whatever it is training. It gets no widened request
/// and releases a growing focus through turn `CAPITAL_PUMP_UNTIL`; a stalled
/// capital keeps #4003's focus, and afterwards it is a city like any other.
#[test]
fn the_widened_request_spares_the_capital_in_the_opening() {
    let (snapshot, state) = observation();
    let mut capital = state.clone();
    capital.cities[0].capital = true;
    capital.cities[0].food_surplus = 2.0;
    capital.cities[0].pop = 3;
    capital.cities[0].producing = Some("UNIT_WARRIOR".into());
    assert!(
        orders_widened(&snapshot, &capital, true).is_empty(),
        "the opening capital gets no widened request"
    );
    let mut town = capital.clone();
    town.cities[0].capital = false;
    assert_eq!(orders_widened(&snapshot, &town, true).len(), 1);

    capital.cities[0].food_surplus = 0.0;
    assert_eq!(
        orders_widened(&snapshot, &capital, true).len(),
        1,
        "a stalled capital keeps the zero-surplus request"
    );

    let mut focused = capital.clone();
    focused.cities[0].food_favored = Some(true);
    focused.cities[0].food_focus_managed = Some(true);
    focused.cities[0].food_surplus = 3.0;
    let proposed = orders_widened(&snapshot, &focused, true);
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"));
    assert!(orders(&snapshot, &focused).is_empty(), "off: no release");

    let (later, state) = observation_at(CAPITAL_PUMP_UNTIL + 1);
    let mut grown = state.clone();
    grown.cities[0].capital = true;
    grown.cities[0].food_surplus = 2.0;
    grown.cities[0].pop = 3;
    let proposed = orders_widened(&later, &grown, true);
    assert_eq!(proposed.len(), 1, "past the opening it is served again");
    assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_FOOD"));
}

/// `food-focus-grows-the-small-city` and `stalled-capital-keeps-the-food-focus`
/// both on.
fn orders_stall_kept(snapshot: &Snapshot, state: &StateSnapshot) -> Vec<Order> {
    let mut proposed = Vec::new();
    super::super::append_citizen_growth_orders(
        snapshot,
        state,
        FoodRules {
            widened: true,
            capital_keeps_stall: true,
        },
        ProductionLeans::default(),
        &mut proposed,
    );
    proposed
}

/// `stalled-capital-keeps-the-food-focus`: live 025926Z's Niani, the frame
/// after #4003 favoured Food at zero surplus. The focus has made it grow, and
/// the widened pump rule releases it in the same turn; with the gene the
/// opening capital keeps it. The ordinary releases still apply, a capital
/// that stalled nowhere is asked nothing new, and past the opening or in
/// another city training a Settler the pump release is unchanged.
#[test]
fn the_opening_capital_keeps_its_stall_focus() {
    let (snapshot, state) = observation();
    let mut stalled = state.clone();
    stalled.cities[0].capital = true;
    stalled.cities[0].producing = Some("UNIT_SETTLER".into());
    let favour = orders_stall_kept(&snapshot, &stalled);
    assert_eq!(favour.len(), 1);
    assert_eq!(favour[0].verb.as_deref(), Some("FAVOR_FOOD"));
    assert_eq!(
        orders_widened(&snapshot, &stalled, true)[0].verb.as_deref(),
        Some("FAVOR_FOOD"),
        "the request itself is the same either way"
    );

    let mut focused = stalled.clone();
    focused.cities[0].food_favored = Some(true);
    focused.cities[0].food_focus_managed = Some(true);
    focused.cities[0].food_surplus = 2.0;
    let off = orders_widened(&snapshot, &focused, true);
    assert_eq!(off.len(), 1);
    assert_eq!(
        off[0].verb.as_deref(),
        Some("RELEASE_FOOD"),
        "off: released"
    );
    assert!(
        orders_stall_kept(&snapshot, &focused).is_empty(),
        "on: the opening capital keeps the focus"
    );
    let mut training_warrior = focused.clone();
    training_warrior.cities[0].producing = Some("UNIT_WARRIOR".into());
    assert!(orders_stall_kept(&snapshot, &training_warrior).is_empty());

    for (what, city) in [
        ("damaged", {
            let mut c = focused.cities[0].clone();
            c.damage = 10.0;
            c
        }),
        ("housing", {
            let mut c = focused.cities[0].clone();
            c.housing = Some(f64::from(c.pop) + 1.0);
            c
        }),
        ("six citizens", {
            let mut c = focused.cities[0].clone();
            c.pop = 6;
            c.housing = Some(12.0);
            c
        }),
    ] {
        let mut board = focused.clone();
        board.cities[0] = city;
        let proposed = orders_stall_kept(&snapshot, &board);
        assert_eq!(proposed.len(), 1, "{what}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"), "{what}");
    }

    let mut town = focused.clone();
    town.cities[0].capital = false;
    let proposed = orders_stall_kept(&snapshot, &town);
    assert_eq!(proposed.len(), 1, "another pump city is released as before");
    assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"));

    let (later, state) = observation_at(CAPITAL_PUMP_UNTIL + 1);
    let mut grown = state.clone();
    grown.cities[0].capital = true;
    grown.cities[0].producing = Some("UNIT_SETTLER".into());
    grown.cities[0].food_favored = Some(true);
    grown.cities[0].food_focus_managed = Some(true);
    grown.cities[0].food_surplus = 2.0;
    let proposed = orders_stall_kept(&later, &grown);
    assert_eq!(
        proposed.len(),
        1,
        "past the opening the pump release returns"
    );
    assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_FOOD"));

    let mut growing = stalled.clone();
    growing.cities[0].food_surplus = 1.0;
    assert!(
        orders_stall_kept(&snapshot, &growing).is_empty(),
        "a capital that did not stall is asked nothing"
    );
}

/// Seat p3's capital on turn 11 of `hotseat-20261128T031456Z`, as its first
/// `state` frame exported it (the fields the rule reads): four citizens, a
/// Settler half built at 4 Production a turn on a Food surplus of 7, no
/// citizen preference set. It started the 40-Production Settler on turn 7
/// and was still training it on turn 16.
fn cree_capital_turn_11() -> (Snapshot, StateSnapshot) {
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({"turn":11,"cities":[{
        "id":65536,"name":"Mikisiw-Wac\u{ee}hk","x":14,"y":13,"pop":4,"capital":true,
        "production":4,"production_cost":40,"production_progress":20,
        "producing":"UNIT_SETTLER","food_surplus":7,"housing":7,
        "damage":0,"wall_damage":0,"overall_growth_mult":1,
        "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
        "production_favored":false,"production_disfavored":false,"production_focus_managed":false
    }]}))
    .unwrap();
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":11, "width":44, "height":26, "plots":[]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn the_slow_settler_pump_asks_for_a_production_focus() {
    let (snapshot, state) = cree_capital_turn_11();
    assert!(
        orders(&snapshot, &state).is_empty(),
        "off, the Cree capital is asked nothing: +7 Food is no stall"
    );
    assert!(orders_widened(&snapshot, &state, true).is_empty());
    let proposed = orders_pump(&snapshot, &state);
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].kind, "city_focus");
    assert_eq!(proposed[0].subject, Some(65536));
    assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_PRODUCTION"));
    // Exactly at both edges it still asks.
    let mut edge = state.clone();
    edge.cities[0].food_surplus = SETTLER_PUMP_MIN_FOOD;
    edge.cities[0].production = SETTLER_PUMP_MAX_PRODUCTION;
    assert_eq!(orders_pump(&snapshot, &edge).len(), 1);
}

#[test]
fn only_a_slow_settler_pump_with_food_to_spare_and_no_preference_asks() {
    let (snapshot, state) = cree_capital_turn_11();
    for change in 0..13 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("UNIT_WARRIOR".into()),
            1 => city.producing = None,
            2 => city.production = 5.5,
            3 => city.food_surplus = 3.5,
            4 => city.food_favored = Some(true),
            5 => city.food_favored = None,
            6 => city.production_favored = Some(true),
            7 => city.production = f64::NAN,
            8 => city.food_surplus = f64::NAN,
            9 => city.production_disfavored = Some(true),
            10 => city.production_favored = None,
            11 => city.production_focus_managed = None,
            _ => city.food_disfavored = Some(true),
        }
        assert!(orders_pump(&snapshot, &altered).is_empty(), "case {change}");
    }
}

#[test]
fn an_owned_production_focus_holds_until_the_settler_is_done() {
    let (snapshot, mut state) = cree_capital_turn_11();
    {
        let city = &mut state.cities[0];
        city.production_favored = Some(true);
        city.production_focus_managed = Some(true);
        // The focus traded Food for Production: past both thresholds now.
        city.production = 8.0;
        city.food_surplus = 2.0;
    }
    assert!(
        orders_pump(&snapshot, &state).is_empty(),
        "while the Settler trains the focus stays and is not asked again"
    );
    for change in 0..3 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("BUILDING_MONUMENT".into()),
            1 => city.producing = None,
            _ => city.food_surplus = -1.0,
        }
        let proposed = orders_pump(&snapshot, &altered);
        assert_eq!(proposed.len(), 1, "case {change}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_PRODUCTION"));
        assert!(orders(&snapshot, &altered).is_empty(), "off: no release");
        altered.cities[0].production_focus_managed = Some(false);
        assert!(
            orders_pump(&snapshot, &altered).is_empty(),
            "a Production preference set elsewhere is never released: case {change}"
        );
    }
}

#[test]
fn a_production_focus_is_read_back_from_its_own_pair() {
    let (_, mut after) = cree_capital_turn_11();
    let mut order = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(65536),
        verb: Some("FAVOR_PRODUCTION".into()),
        pos: None,
    };
    // Old hosts issued no production readback. Historical proposals still
    // cannot use those frames as proof.
    after.cities[0].production_favored = None;
    after.cities[0].production_focus_managed = None;
    assert_eq!(
        verify(&order, &after),
        Verdict::Failed("production_focus_not_exported".into())
    );
    after.cities[0].production_favored = Some(false);
    after.cities[0].production_focus_managed = Some(false);
    assert_eq!(
        verify(&order, &after),
        Verdict::Failed("production_focus_unchanged".into())
    );
    after.cities[0].production_favored = Some(true);
    after.cities[0].production_focus_managed = Some(true);
    assert_eq!(verify(&order, &after), Verdict::Verified);
    order.verb = Some("RELEASE_PRODUCTION".into());
    assert!(matches!(verify(&order, &after), Verdict::Failed(_)));
    after.cities[0].production_favored = Some(false);
    after.cities[0].production_focus_managed = Some(false);
    assert_eq!(verify(&order, &after), Verdict::Verified);
    // A Food order is still read from the Food pair.
    order.verb = Some("FAVOR_FOOD".into());
    assert_eq!(
        verify(&order, &after),
        Verdict::Failed("food_focus_unchanged".into())
    );
}

/// Lisbon on turn 140 of T11 `civvis-t11-20261205T032806Z`, as its `state`
/// frame exported it (the fields the rule reads): fourteen citizens building
/// the empire's first Spaceport, 265 of 900 Production in at 47 a turn, on a
/// Food surplus of 14, with no citizen preference set. It started the pad on
/// turn 136 and it stood on turn 153; the game was lost on turn 172 at one
/// launch of four.
fn lisbon_spaceport_turn_140() -> (Snapshot, StateSnapshot) {
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({"turn":140,"cities":[{
        "id":65536,"name":"Lisbon","x":22,"y":22,"pop":14,"capital":true,
        "production":47,"production_cost":900,"production_progress":265,
        "producing":"DISTRICT_SPACEPORT","food_surplus":14,"housing":17,
        "damage":0,"wall_damage":0,"overall_growth_mult":1,
        "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
        "production_favored":false,"production_disfavored":false,"production_focus_managed":false
    }]}))
    .unwrap();
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":140, "width":44, "height":26, "plots":[]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn a_spaceport_city_with_food_to_spare_asks_for_a_production_focus() {
    let (snapshot, state) = lisbon_spaceport_turn_140();
    assert!(
        orders(&snapshot, &state).is_empty(),
        "off, Lisbon is asked nothing"
    );
    assert!(
        orders_pump(&snapshot, &state).is_empty(),
        "the settler pump alone never leans a 47-Production Spaceport city"
    );
    for settler_pump in [false, true] {
        let proposed = orders_space(&snapshot, &state, settler_pump);
        assert_eq!(proposed.len(), 1);
        assert_eq!(proposed[0].kind, "city_focus");
        assert_eq!(proposed[0].subject, Some(65536));
        assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_PRODUCTION"));
    }
    // Every launch after the pad, and exactly at the Food edge.
    for head in [
        "PROJECT_LAUNCH_EARTH_SATELLITE",
        "PROJECT_LAUNCH_MOON_LANDING",
        "PROJECT_LAUNCH_MARS_BASE",
        "PROJECT_LAUNCH_EXOPLANET_EXPEDITION",
        "PROJECT_TERRESTRIAL_LASER",
        "PROJECT_ORBITAL_LASER",
    ] {
        let mut altered = state.clone();
        altered.cities[0].producing = Some(head.into());
        altered.cities[0].food_surplus = SPACE_CITY_MIN_FOOD;
        assert_eq!(orders_space(&snapshot, &altered, false).len(), 1, "{head}");
    }
}

#[test]
fn only_a_fed_undamaged_launch_build_with_no_preference_asks() {
    let (snapshot, state) = lisbon_spaceport_turn_140();
    for change in 0..12 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("BUILDING_RESEARCH_LAB".into()),
            1 => city.producing = Some("DISTRICT_CAMPUS".into()),
            2 => city.producing = Some("PROJECT_ENHANCE_DISTRICT_CAMPUS".into()),
            3 => city.producing = None,
            4 => city.food_surplus = 1.5,
            5 => city.food_surplus = f64::NAN,
            6 => city.food_favored = Some(true),
            7 => city.production_favored = Some(true),
            8 => city.production_disfavored = Some(true),
            9 => city.production_focus_managed = None,
            10 => city.damage = 20.0,
            _ => city.food_disfavored = Some(true),
        }
        assert!(
            orders_space(&snapshot, &altered, false).is_empty(),
            "case {change}"
        );
    }
}

#[test]
fn a_launch_sites_focus_holds_until_the_launch_builds_are_done() {
    let (snapshot, mut state) = lisbon_spaceport_turn_140();
    {
        let city = &mut state.cities[0];
        city.production_favored = Some(true);
        city.production_focus_managed = Some(true);
        // The focus traded Food for Production: under the asking edge now.
        city.production = 58.0;
        city.food_surplus = 1.0;
    }
    assert!(
        orders_space(&snapshot, &state, true).is_empty(),
        "while the pad builds the focus stays and is not asked again"
    );
    assert_eq!(
        orders_pump(&snapshot, &state)[0].verb.as_deref(),
        Some("RELEASE_PRODUCTION"),
        "without the gene the settler pump releases a non-Settler's focus, as before"
    );
    let mut satellite = state.clone();
    satellite.cities[0].producing = Some("PROJECT_LAUNCH_EARTH_SATELLITE".into());
    assert!(
        orders_space(&snapshot, &satellite, false).is_empty(),
        "the next launch keeps it"
    );
    for change in 0..3 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("BUILDING_RESEARCH_LAB".into()),
            1 => city.producing = None,
            _ => city.food_surplus = -1.0,
        }
        let proposed = orders_space(&snapshot, &altered, false);
        assert_eq!(proposed.len(), 1, "case {change}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_PRODUCTION"));
        altered.cities[0].production_focus_managed = Some(false);
        assert!(
            orders_space(&snapshot, &altered, false).is_empty(),
            "a Production preference set elsewhere is never released: case {change}"
        );
    }
}

#[test]
fn the_launch_rule_leaves_the_settler_pump_as_it_was() {
    let (snapshot, state) = cree_capital_turn_11();
    let pump: Vec<_> = orders_pump(&snapshot, &state)
        .into_iter()
        .map(|order| (order.subject, order.verb))
        .collect();
    let both: Vec<_> = orders_space(&snapshot, &state, true)
        .into_iter()
        .map(|order| (order.subject, order.verb))
        .collect();
    assert_eq!(pump, both);
    assert!(
        orders_space(&snapshot, &state, false).is_empty(),
        "the launch rule alone never leans a Settler"
    );
}

/// Porto, T11 `civvis-t11-20261205T032806Z` (Lv 8 Deity Portugal, all
/// victories) at turn 140, as its first `state` frame exported it (the fields
/// the rule reads): building the Statue of Liberty, 252 of 620, at 26
/// Production on a Food surplus of 15, no citizen preference set. It built
/// the Statue from t131 to t155; the game was lost to Science at t172 on 18
/// of the twenty Diplomatic points.
fn porto_turn_140() -> (Snapshot, StateSnapshot) {
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({"turn":140,"cities":[{
        "id":131073,"name":"Porto","x":20,"y":17,"pop":11,"capital":false,
        "production":26,"production_cost":620,"production_progress":252,
        "producing":"BUILDING_STATUE_LIBERTY","food_surplus":15,"housing":11,
        "damage":0,"wall_damage":0,"overall_growth_mult":1,
        "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
        "production_favored":false,"production_disfavored":false,"production_focus_managed":false
    }]}))
    .unwrap();
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":140, "width":44, "height":26, "plots":[]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn a_diplomatic_wonder_city_asks_for_a_production_focus() {
    let (snapshot, state) = porto_turn_140();
    assert!(
        orders(&snapshot, &state).is_empty(),
        "off: nothing is asked"
    );
    assert!(
        orders_pump(&snapshot, &state).is_empty(),
        "the settler pump alone does not lean a wonder city"
    );
    for settler_pump in [false, true] {
        let proposed = orders_wonder(&snapshot, &state, settler_pump);
        assert_eq!(proposed.len(), 1);
        assert_eq!(proposed[0].kind, "city_focus");
        assert_eq!(proposed[0].subject, Some(131073));
        assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_PRODUCTION_WONDER"));
    }
    for wonder in ["BUILDING_MAHABODHI_TEMPLE", "BUILDING_POTALA_PALACE"] {
        let mut other = state.clone();
        other.cities[0].producing = Some(wonder.into());
        assert_eq!(orders_wonder(&snapshot, &other, false).len(), 1, "{wonder}");
    }
    // Exactly at the Food edge it still asks.
    let mut edge = state.clone();
    edge.cities[0].food_surplus = DIPLO_WONDER_MIN_FOOD;
    assert_eq!(orders_wonder(&snapshot, &edge, false).len(), 1);
}

#[test]
fn only_a_fed_diplomatic_wonder_city_with_no_preference_asks() {
    let (snapshot, state) = porto_turn_140();
    for change in 0..11 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("BUILDING_BROADWAY".into()),
            1 => city.producing = None,
            2 => city.food_surplus = 1.5,
            3 => city.food_surplus = f64::NAN,
            4 => city.food_favored = Some(true),
            5 => city.food_favored = None,
            6 => city.food_disfavored = Some(true),
            7 => city.production_favored = Some(true),
            8 => city.production_disfavored = Some(true),
            9 => city.production_focus_managed = None,
            _ => city.production_favored = None,
        }
        assert!(
            orders_wonder(&snapshot, &altered, true).is_empty(),
            "case {change}"
        );
    }
}

#[test]
fn an_owned_production_focus_holds_while_the_wonder_does() {
    let (snapshot, mut state) = porto_turn_140();
    {
        let city = &mut state.cities[0];
        city.production_favored = Some(true);
        city.production_focus_managed = Some(true);
        city.production = 32.0;
        city.food_surplus = 1.0;
    }
    assert!(
        orders_wonder(&snapshot, &state, true).is_empty(),
        "while the wonder builds the focus stays and is not asked again"
    );
    assert_eq!(
        orders_pump(&snapshot, &state)[0].verb.as_deref(),
        Some("RELEASE_PRODUCTION"),
        "the settler pump alone releases it, as before"
    );
    for change in 0..3 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.producing = Some("UNIT_TANK".into()),
            1 => city.producing = None,
            _ => city.food_surplus = -1.0,
        }
        let proposed = orders_wonder(&snapshot, &altered, false);
        assert_eq!(proposed.len(), 1, "case {change}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_PRODUCTION"));
        altered.cities[0].production_focus_managed = Some(false);
        assert!(
            orders_wonder(&snapshot, &altered, false).is_empty(),
            "a Production preference set elsewhere is never released: case {change}"
        );
    }
}

#[test]
fn the_settler_pump_is_unchanged_with_the_wonder_rule_on() {
    let (snapshot, state) = cree_capital_turn_11();
    assert_eq!(
        orders_wonder(&snapshot, &state, true)[0].verb.as_deref(),
        Some("FAVOR_PRODUCTION")
    );
    assert!(
        orders_wonder(&snapshot, &state, false).is_empty(),
        "the wonder rule alone does not lean a Settler"
    );
    let mut owned = state.clone();
    owned.cities[0].production_favored = Some(true);
    owned.cities[0].production_focus_managed = Some(true);
    owned.cities[0].producing = Some("BUILDING_MONUMENT".into());
    assert_eq!(
        orders_wonder(&snapshot, &owned, true)[0].verb.as_deref(),
        Some("RELEASE_PRODUCTION")
    );
}

#[test]
fn a_wonder_focus_is_read_back_from_the_production_pair() {
    let (_, mut after) = porto_turn_140();
    let order = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(131073),
        verb: Some("FAVOR_PRODUCTION_WONDER".into()),
        pos: None,
    };
    assert_eq!(
        verify(&order, &after),
        Verdict::Failed("production_focus_unchanged".into())
    );
    after.cities[0].production_favored = Some(true);
    after.cities[0].production_focus_managed = Some(true);
    assert_eq!(verify(&order, &after), Verdict::Verified);
}

#[test]
fn every_diplomatic_wonder_is_a_shipped_building() {
    let shipped: Vec<String> =
        serde_json::from_str(include_str!("../../../data/civ6_type_names.json")).unwrap();
    for wonder in DIPLO_WONDERS {
        assert!(shipped.iter().any(|name| name == wonder), "{wonder}");
    }
}

#[test]
fn every_space_build_is_a_shipped_type_the_control_mod_also_names() {
    let shipped: Vec<String> =
        serde_json::from_str(include_str!("../../../data/civ6_type_names.json")).unwrap();
    let lua = include_str!("../../../tools/civ6_control/mod/CivvisControlAgent.lua");
    for build in SPACE_BUILDS {
        assert!(shipped.iter().any(|name| name == build), "{build}");
        assert!(
            lua.contains(&format!("[\"{build}\"] = true")),
            "CivvisProductionFocus.SPACE_BUILDS lacks {build}"
        );
    }
}

/// Rome, T11 `civvis-t11-20261205T140935Z` (Lv 8 Deity Rome, Science lane) at
/// turn 120, as its first `state` frame exported it (the fields the rule
/// reads): twelve citizens on eleven Housing, growth at a quarter
/// (`overall_growth_mult` 0.246), a Food surplus of 21 and 43 Production,
/// training Pike and Shot, no citizen preference set. The game was lost to
/// America's Science victory at t176.
fn rome_turn_120() -> (Snapshot, StateSnapshot) {
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({"turn":120,"cities":[{
        "id":65536,"name":"Rome","x":20,"y":31,"pop":12,"capital":true,
        "production":43,"producing":"UNIT_PIKE_AND_SHOT","food_surplus":21,"housing":11,
        "damage":0,"wall_damage":0,"overall_growth_mult":0.246094,
        "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
        "production_favored":false,"production_disfavored":false,"production_focus_managed":false
    }]}))
    .unwrap();
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":120, "width":74, "height":46, "plots":[]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn a_capped_city_with_food_to_spare_asks_for_a_production_focus() {
    let (snapshot, state) = rome_turn_120();
    assert!(
        orders(&snapshot, &state).is_empty(),
        "off: nothing is asked"
    );
    for other in [
        orders_pump(&snapshot, &state),
        orders_space(&snapshot, &state, true),
        orders_wonder(&snapshot, &state, true),
    ] {
        assert!(
            other.is_empty(),
            "the other rules do not lean a capped city"
        );
    }
    let proposed = orders_capped(&snapshot, &state, ProductionLeans::default());
    assert_eq!(proposed.len(), 1);
    assert_eq!(proposed[0].kind, "city_focus");
    assert_eq!(proposed[0].subject, Some(65536));
    assert_eq!(proposed[0].verb.as_deref(), Some("FAVOR_PRODUCTION_CAPPED"));
    // Exactly at both edges it still asks: Housing equal to the citizens,
    // and the smallest Food surplus.
    let mut edge = state.clone();
    edge.cities[0].housing = Some(12.0);
    edge.cities[0].food_surplus = CAPPED_CITY_MIN_FOOD;
    assert_eq!(
        orders_capped(&snapshot, &edge, ProductionLeans::default())[0]
            .verb
            .as_deref(),
        Some("FAVOR_PRODUCTION_CAPPED")
    );
}

#[test]
fn only_a_fed_capped_city_with_no_preference_asks() {
    let (snapshot, state) = rome_turn_120();
    for change in 0..11 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.housing = Some(12.5),
            1 => city.housing = None,
            2 => city.housing = Some(f64::NAN),
            3 => city.food_surplus = 3.5,
            4 => city.food_surplus = f64::NAN,
            5 => city.food_favored = Some(true),
            6 => city.food_disfavored = Some(true),
            7 => city.production_favored = Some(true),
            8 => city.production_disfavored = Some(true),
            9 => city.production_focus_managed = None,
            _ => city.food_favored = None,
        }
        assert!(
            orders_capped(&snapshot, &altered, ProductionLeans::default()).is_empty(),
            "case {change}"
        );
    }
}

#[test]
fn a_capped_citys_focus_holds_until_housing_frees_room() {
    let (snapshot, mut state) = rome_turn_120();
    {
        let city = &mut state.cities[0];
        city.production_favored = Some(true);
        city.production_focus_managed = Some(true);
        city.production = 52.0;
        city.food_surplus = 2.0;
    }
    assert!(
        orders_capped(&snapshot, &state, ProductionLeans::default()).is_empty(),
        "capped, fed: the focus stays and is not asked again"
    );
    // Room of one still holds: growth there runs at half.
    let mut one = state.clone();
    one.cities[0].housing = Some(13.0);
    assert!(orders_capped(&snapshot, &one, ProductionLeans::default()).is_empty());
    for change in 0..3 {
        let mut altered = state.clone();
        let city = &mut altered.cities[0];
        match change {
            0 => city.housing = Some(14.0),
            1 => city.housing = Some(17.0),
            _ => city.food_surplus = -1.0,
        }
        let proposed = orders_capped(&snapshot, &altered, ProductionLeans::default());
        assert_eq!(proposed.len(), 1, "case {change}");
        assert_eq!(proposed[0].verb.as_deref(), Some("RELEASE_PRODUCTION"));
        altered.cities[0].production_focus_managed = Some(false);
        assert!(
            orders_capped(&snapshot, &altered, ProductionLeans::default()).is_empty(),
            "a Production preference set elsewhere is never released: case {change}"
        );
    }
}

#[test]
fn the_other_production_rules_are_unchanged_with_the_capped_rule_on() {
    // A slow Settler pump still asks for the pump's own verb.
    let (snapshot, state) = cree_capital_turn_11();
    let pump = ProductionLeans {
        settler_pump: true,
        ..ProductionLeans::default()
    };
    assert_eq!(
        orders_capped(&snapshot, &state, pump)[0].verb.as_deref(),
        Some("FAVOR_PRODUCTION")
    );
    // A Diplomatic wonder city asks for the wonder's verb.
    let (snapshot, state) = porto_turn_140();
    let wonder = ProductionLeans {
        diplo_wonder: true,
        ..ProductionLeans::default()
    };
    assert_eq!(
        orders_capped(&snapshot, &state, wonder)[0].verb.as_deref(),
        Some("FAVOR_PRODUCTION_WONDER")
    );
    // Porto stands at its Housing on +15 Food, so the capped rule alone
    // leans it too.
    assert_eq!(
        orders_capped(&snapshot, &state, ProductionLeans::default())[0]
            .verb
            .as_deref(),
        Some("FAVOR_PRODUCTION_CAPPED")
    );
}

#[test]
fn a_capped_focus_is_read_back_from_the_production_pair() {
    let (_, mut after) = rome_turn_120();
    let order = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(65536),
        verb: Some("FAVOR_PRODUCTION_CAPPED".into()),
        pos: None,
    };
    assert_eq!(
        verify(&order, &after),
        Verdict::Failed("production_focus_unchanged".into())
    );
    after.cities[0].production_favored = Some(true);
    after.cities[0].production_focus_managed = Some(true);
    assert_eq!(verify(&order, &after), Verdict::Verified);
}

#[test]
fn the_control_mod_takes_the_capped_verb() {
    let lua = include_str!("../../../tools/civ6_control/mod/CivvisControlAgent.lua");
    assert!(lua.contains("verb == \"FAVOR_PRODUCTION_CAPPED\""));
    assert!(lua.contains("\"capped\""));
}
