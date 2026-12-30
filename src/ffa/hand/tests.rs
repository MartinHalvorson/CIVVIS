//! An intermediate economic card cannot pay for a Builder and then
//! disappear from the submitted hand. Check the actual unit as well.
use super::*;
use civvis::name::Name;

fn put(key: &str) -> Action {
    Action::SlotPolicy {
        policy: Name::new(key),
    }
}
fn remove(key: &str) -> Action {
    Action::UnslotPolicy {
        policy: Name::new(key),
    }
}
fn chiefdom() -> Action {
    Action::Government {
        government: civvis::name!("chiefdom"),
    }
}
fn research() -> Action {
    Action::Research {
        tech: civvis::name!("mining"),
    }
}
fn position() -> Game {
    let mut g = Game::new_full(1, 20, 14, 7717, 300, 0, false);
    g.turn = 20;
    g.players[0].civics.insert(civvis::name!("code_of_laws"));
    g.players[0].gold = 5000.;
    g
}
fn issue(g: &mut Game, limit: usize, orders: &[Action]) -> Vec<Action> {
    let mark = g.log.len();
    let mut first = true;
    play(g, 0, limit, |v| {
        assert!(first);
        first = false;
        for order in orders {
            v.apply(0, order).unwrap();
        }
    });
    assert!(!first);
    g.log.since(mark).map(|(_, a)| a.clone()).collect()
}

#[test]
fn the_first_government_can_confirm_only_with_both_rows_filled() {
    let orders = vec![chiefdom(), put("god_king"), research()];
    for limit in 1..=4 {
        let mut g = position();
        let plan = issue(&mut g, limit, &orders);
        if limit < 3 {
            assert_eq!(plan, [chiefdom(), research()]);
            assert!(g.players[0].policies.is_empty());
        } else {
            assert_eq!(
                plan,
                [chiefdom(), put("god_king"), put("survey"), research()]
            );
            assert_eq!(g.players[0].policies.len(), 2);
        }
        assert_eq!(g.players[0].gold, 5000.);
    }
}

#[test]
fn a_late_change_only_needs_the_actual_difference() {
    let mut g = position();
    for a in [chiefdom(), put("discipline"), put("god_king")] {
        g.apply(0, &a).unwrap();
    }
    g.turn += 1;
    g.players[0].policy_clock.civic = Some(g.turn);
    let mark = g.log.len();
    let original = g.clone();
    let orders = [
        remove("discipline"),
        put("survey"),
        research(),
        remove("god_king"),
        put("urban_planning"),
        remove("survey"),
        put("discipline"),
    ];
    assert_eq!(
        issue(&mut g, mark + 2, &orders),
        [remove("god_king"), put("urban_planning"), research()]
    );
    let mut clipped = original;
    assert_eq!(issue(&mut clipped, mark + 1, &orders), [research()]);
    assert!(clipped.players[0]
        .policies
        .contains(&civvis::name!("god_king")));
}

fn train(want_serfdom: bool, limit: usize) -> (i32, Vec<Action>) {
    let mut g = position();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    g.players[0].civics.insert(civvis::name!("feudalism"));
    g.players[0].government = Some("chiefdom".into());
    g.players[0]
        .policies
        .extend([civvis::name!("survey"), civvis::name!("urban_planning")]);
    let buy = Action::Buy {
        city,
        unit: civvis::name!("builder"),
        formation: 0,
        currency: "gold".to_owned(),
    };
    let next = g.next_id;
    let mut sketch = vec![remove("urban_planning"), put("serfdom"), buy];
    if !want_serfdom {
        sketch.extend([remove("serfdom"), put("urban_planning")]);
    }
    let budget = g.log.len() + limit;
    let orders = issue(&mut g, budget, &sketch);
    let id = g
        .player_unit_ids(0)
        .into_iter()
        .find(|&id| id >= next && g.units[&id].kind == "builder")
        .unwrap();
    (g.units[&id].charges, orders)
}

#[test]
fn a_temporary_serfdom_never_adds_charges_and_a_confirmed_one_does() {
    let (baseline, brief) = train(false, 40);
    let (more, confirmed) = train(true, 40);
    let (clipped, low) = train(true, 1);
    assert_eq!(more, baseline + 2);
    assert_eq!(clipped, baseline);
    assert_eq!(brief, low);
    assert_eq!(brief.len(), 1);
    assert_eq!(confirmed.len(), 3);
    assert!(matches!(brief[0], Action::Buy { .. }));
    assert_eq!(&confirmed[2..], &brief);
}

#[test]
fn an_open_slot_in_a_draft_is_not_permission_to_pay_for_a_closed_deck() {
    let mut g = position();
    for a in [chiefdom(), put("survey"), put("god_king")] {
        g.apply(0, &a).unwrap();
    }
    g.turn += 1;
    let fee = g.policy_change_cost(0);
    assert!(fee > 0.);
    let mark = g.log.len();
    let funds = g.players[0].gold;
    let mut local = g.clone();
    local.players[0].policies.remove(&civvis::name!("god_king"));
    local.apply(0, &put("urban_planning")).unwrap();
    assert_eq!(local.players[0].gold, funds);
    confirm(&mut g, 0, usize::MAX, &local);
    assert_eq!(g.players[0].gold, funds);
    assert_eq!(g.log.len(), mark);
    assert!(g.players[0].policies.contains(&civvis::name!("god_king")));
    let change = [remove("god_king"), put("urban_planning")];
    assert_eq!(issue(&mut g, usize::MAX, &change), change);
    assert_eq!(g.players[0].gold, funds - fee);
}

#[test]
fn returning_to_an_old_government_retains_the_cards_through_anarchy() {
    let mut g = position();
    for a in [chiefdom(), put("discipline"), put("god_king")] {
        g.apply(0, &a).unwrap();
    }
    g.turn += 1;
    g.players[0].policy_clock.civic = Some(g.turn);
    g.players[0]
        .civics
        .insert(civvis::name!("political_philosophy"));
    g.apply(
        0,
        &Action::Government {
            government: civvis::name!("oligarchy"),
        },
    )
    .unwrap();
    g.turn += 1;
    g.players[0].policy_clock.civic = Some(g.turn);
    let before = g.players[0].policies.clone();
    let mut sketch = vec![chiefdom()];
    sketch.extend(before.iter().map(|&policy| Action::UnslotPolicy { policy }));
    let out = issue(&mut g, usize::MAX, &sketch);
    assert!(g.in_anarchy(0));
    assert!(!before.is_empty());
    assert_eq!(g.players[0].policies, before);
    assert_eq!(out, [chiefdom()]);
}

#[test]
fn obsolete_opening_cards_do_not_leave_an_empty_slot() {
    let mut g = position();
    g.players[0].civics.extend([
        civvis::name!("colonialism"),
        civvis::name!("theology"),
        civvis::name!("the_enlightenment"),
    ]);
    let submitted = issue(&mut g, 3, &[chiefdom(), put("scripture")]);
    assert_eq!(submitted.len(), 3);
    assert!(g.players[0].policies.contains(&civvis::name!("scripture")));
    assert_eq!(g.players[0].policies.len(), 2);
    for &card in &g.players[0].policies {
        assert!(!g.rules.policies[&card].dark_age);
    }
}

#[test]
fn fill_the_missing_slot_without_dropping_a_card_that_still_fits() {
    let mut g = position();
    g.apply(0, &chiefdom()).unwrap();
    g.apply(0, &put("god_king")).unwrap();
    g.turn += 1;
    let one = g.log.len() + 1;
    let sketch = [
        research(),
        remove("god_king"),
        put("urban_planning"),
        put("discipline"),
    ];
    assert_eq!(issue(&mut g, one, &sketch), [put("discipline"), research()]);
    assert!(g.players[0].policies.contains(&civvis::name!("god_king")));
    assert_eq!(g.players[0].gold, 5000.);
}

#[test]
fn a_blank_chiefdom_can_start_using_both_bonuses_next_peaceful_turn() {
    let mut g = position();
    g.apply(0, &chiefdom()).unwrap();
    g.turn += 1;
    let two = g.log.len() + 2;
    let mut late = g.clone();
    assert_eq!(issue(&mut late, two - 1, &[research()]), [research()]);
    assert!(late.players[0].policies.is_empty());
    assert_eq!(
        issue(&mut g, two, &[research()]),
        [put("urban_planning"), put("survey"), research()]
    );
}

#[test]
fn filling_cards_cannot_jump_the_queue_during_a_war() {
    let mut g = Game::new_full(2, 30, 20, 7728, 300, 0, false);
    g.players[0].civics.insert(civvis::name!("code_of_laws"));
    g.apply(0, &chiefdom()).unwrap();
    g.turn += 1;
    g.at_war.insert((0, 1));
    assert!(g.at_war_with_a_major(0));
    let id = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let guard = Action::Fortify { unit: id };
    let two = g.log.len() + 2;
    let sketch = [guard.clone(), put("god_king"), put("survey")];
    assert_eq!(issue(&mut g, two, &sketch), [guard]);
    assert!(g.players[0].policies.is_empty());
}

#[test]
fn an_unaffordable_purchase_beyond_the_limit_cannot_erase_a_complete_request() {
    let mut g = position();
    for tile in g.map.tiles.values_mut() {
        *tile = civvis::world::Tile::new(tile.pos);
        tile.terrain = civvis::name!("grassland");
    }
    g.place_city(0, (5, 7), None);
    let city = g.player_city_ids(0)[0];
    g.players[0].civics.insert(civvis::name!("early_empire"));
    for action in [chiefdom(), put("discipline"), put("god_king")] {
        g.apply(0, &action).unwrap();
    }
    let mut discount = g.clone();
    discount.apply(0, &remove("god_king")).unwrap();
    discount.apply(0, &put("land_surveyors")).unwrap();
    let (pos, cost) = g
        .map
        .tiles
        .keys()
        .find_map(|&pos| {
            let normal = g.plot_purchase_cost(0, city, pos)?;
            let sale = discount.plot_purchase_cost(0, city, pos)?;
            (sale < normal).then_some((pos, sale))
        })
        .unwrap();
    g.players[0].gold = cost;
    let sketch = [
        remove("god_king"),
        put("land_surveyors"),
        Action::BuyPlot { city, pos, cost },
        remove("land_surveyors"),
        put("urban_planning"),
    ];
    let two = g.log.len() + 2;
    assert_eq!(
        issue(&mut g, two, &sketch),
        [remove("god_king"), put("urban_planning")]
    );
    assert_eq!(g.players[0].gold, cost);
}

// A proposed Professional Army can make orders look affordable, then
// disappear from the one hand that this turn can actually confirm.
fn upgrade_sketch(keep_card: bool) -> (Game, u32, Vec<Action>, f64) {
    let mut g = position();
    g.players[0].civ = "Egypt".into();
    g.players[0].techs.insert(civvis::name!("archery"));
    g.players[0].civics.insert(civvis::name!("mercenaries"));
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let pos = g.units[&settler].pos;
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let unit = g.spawn_unit("slinger", 0, pos);
    for order in [chiefdom(), put("god_king"), put("discipline")] {
        g.apply(0, &order).unwrap();
    }
    let amount = g.unit_gold_upgrade_detail(0, unit).unwrap().1;
    let mut orders = vec![remove("discipline"), put("professional_army")];
    let mut test = g.clone();
    for action in &orders {
        test.apply(0, action).unwrap();
    }
    let price = test.unit_gold_upgrade_detail(0, unit).unwrap().1;
    assert!(price < amount);
    g.players[0].gold = price;
    orders.push(Action::UpgradeUnit { unit });
    if !keep_card {
        orders.extend([remove("professional_army"), put("discipline")]);
    }
    orders.push(research());
    (g, unit, orders, price)
}

#[test]
fn losing_a_discount_still_allows_a_later_research_order() {
    let (mut g, unit, orders, price) = upgrade_sketch(false);
    let limit = g.log.len() + 1;
    assert_eq!(issue(&mut g, limit, &orders), [research()]);
    assert_eq!(g.units[&unit].kind, "slinger");
    assert_eq!(g.players[0].gold, price);
    assert!(g.players[0].policies.contains(&civvis::name!("discipline")));
}

#[test]
fn keeping_the_discount_preserves_the_affordable_upgrade() {
    let (mut g, unit, orders, _) = upgrade_sketch(true);
    assert_eq!(issue(&mut g, usize::MAX, &orders), orders);
    assert_eq!(g.units[&unit].kind, "archer");
    assert_eq!(g.players[0].gold, 0.);
}

#[test]
fn after_losing_a_discount_a_failed_unit_purchase_still_stops_the_plan() {
    let (mut g, unit, _, _) = upgrade_sketch(false);
    let city = g.player_city_ids(0)[0];
    // The failed purchase could have assigned an id used by a later order.
    // Use the recovery boundary directly with a deliberately broken suffix.
    let orders = [
        Action::UpgradeUnit { unit },
        Action::Buy {
            city,
            unit: civvis::name!("builder"),
            formation: 0,
            currency: "gold".into(),
        },
        research(),
    ];
    let plan = g.clone();
    let mark = g.log.len();
    let next = g.next_id;
    let refs = orders.iter().collect::<Vec<_>>();
    resume(&mut g, 0, &refs, 0, usize::MAX, &plan);
    assert_eq!(g.log.len(), mark);
    assert_eq!(g.next_id, next);
}

#[test]
fn a_failed_embassy_cannot_shift_a_human_offer_id() {
    for human in [false, true] {
        let mut g = Game::new_full(2, 26, 16, 7401, 300, 0, false);
        g.current = 0;
        if human {
            g.human_seats.insert(1);
        }
        let mark = g.log.len();
        let next = g.next_deal_id;
        let plan = g.clone();
        let embassy = Action::SendEmbassy { player: 1 };
        let science = research();
        assert!(g.apply(0, &embassy).is_err());
        resume(&mut g, 0, &[&embassy, &science], 0, usize::MAX, &plan);
        assert_eq!(g.log.len() - mark, usize::from(!human));
        assert_eq!(g.next_deal_id, next);
    }
}
