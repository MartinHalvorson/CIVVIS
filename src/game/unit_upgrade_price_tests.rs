use super::*;

/// ★★★ THE UPGRADE BILL IS PINNED TO THE HOST'S OWN `GlobalParameters`.
///
/// Every constant below was read out of the shipped
/// `Cache/DebugGameplay.sqlite`, table `GlobalParameters`, and then confirmed
/// against `Rules::Units::Instance::GetUpgradeCost` inside the shipped
/// `GameCore_XP2_FinalRelease.dll`, which reads exactly these five rows and
/// nothing else:
///
/// ```text
/// UPGRADE_BASE_COST                    10
/// UPGRADE_MINIMUM_COST                 15
/// UPGRADE_NET_PRODUCTION_PERCENT_COST 100
/// GOLD_EQUIVALENT_OTHER_YIELDS          2
/// PURCHASE_DIVISOR                      5
/// ```
///
/// ⚠ The per-Production coefficient reads as "doubled" and is not. The host
/// takes ALL of the net Production difference (`..._PERCENT_COST` is 100) and
/// then converts Production into Gold at `GOLD_EQUIVALENT_OTHER_YIELDS`, which
/// is 2. A coefficient of one would halve every upgrade in the game, so these
/// tests assert against that reading explicitly rather than only for 110 Gold.
const UPGRADE_BASE_COST: f64 = 10.0;
const UPGRADE_MINIMUM_COST: f64 = 15.0;
const UPGRADE_NET_PRODUCTION_PERCENT_COST: f64 = 100.0;
const GOLD_EQUIVALENT_OTHER_YIELDS: f64 = 2.0;
const PURCHASE_DIVISOR: f64 = 5.0;

/// The host's formula, written out from the parameter names alone.
fn shipped_upgrade_gold(from: f64, to: f64) -> f64 {
    UPGRADE_BASE_COST
        + (to - from).max(0.0)
            * (UPGRADE_NET_PRODUCTION_PERCENT_COST / 100.0)
            * GOLD_EQUIVALENT_OTHER_YIELDS
}

/// A settled seat that can quote Warrior -> Swordsman. Egypt has no melee
/// replacement, so the generic upgrade edge is the one under test.
fn settled_seat(seed: u64) -> Game {
    let mut game = Game::new_full(2, 26, 16, seed, 300, 0, false);
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("a starting settler");
        game.found_city_for(player, game.units[&settler].pos, None);
    }
    game.players[0].civ = "Egypt".to_string();
    game.players[0].techs.insert(crate::name!("iron_working"));
    game
}

#[test]
fn the_upgrade_bill_is_the_hosts_base_cost_plus_two_gold_per_production() {
    let game = settled_seat(7_401);

    // The repo's own table must still be the host's table, or the rest of
    // this test is pinning CIVVIS to CIVVIS.
    let warrior = game.rules.units["warrior"].cost;
    let swordsman = game.rules.units["swordsman"].cost;
    assert_eq!(
        (warrior, swordsman),
        (40.0, 90.0),
        "`data/units.json` must still carry the shipped `Units.Cost` rows"
    );

    let (target, gold, _) = game
        .unit_upgrade_price(0, "warrior")
        .expect("Iron Working unlocks the Swordsman");
    assert_eq!(target, "swordsman");
    assert_eq!(gold, shipped_upgrade_gold(warrior, swordsman));
    assert_eq!(gold, 110.0, "10 + 2 x (90 - 40)");

    // ⚠ The reading this guards against: taking the percent row as the whole
    // conversion and dropping `GOLD_EQUIVALENT_OTHER_YIELDS`.
    assert_ne!(
        gold,
        UPGRADE_BASE_COST + (swordsman - warrior),
        "a per-Production coefficient of one quotes 60 Gold and halves every \
         upgrade in the game"
    );
}

#[test]
fn a_bill_under_the_minimum_settles_at_the_shipped_floor() {
    let mut game = settled_seat(7_402);
    // No Production difference at all leaves only `UPGRADE_BASE_COST`, which
    // is below `UPGRADE_MINIMUM_COST`. No shipped pair is this cheap, so the
    // floor is unreachable without moving a cost.
    let warrior = game.rules.units["warrior"].cost;
    game.edit_rules()
        .units
        .get_mut("swordsman")
        .expect("the Swordsman row")
        .cost = warrior;

    let (_, gold, _) = game
        .unit_upgrade_price(0, "warrior")
        .expect("the edge still exists");
    assert!(shipped_upgrade_gold(warrior, warrior) < UPGRADE_MINIMUM_COST);
    assert_eq!(gold, UPGRADE_MINIMUM_COST);
}

#[test]
fn game_speed_scales_the_bill_and_purchase_divisor_rounds_it_down() {
    let mut game = settled_seat(7_403);

    // The host speed-scales the base cost and differences two already scaled
    // Production costs, so the whole bill moves with the speed.
    game.game_speed = GameSpeed::Online; // 50%
    assert_eq!(game.unit_upgrade_price(0, "warrior").unwrap().1, 55.0);
    game.game_speed = GameSpeed::Marathon; // 300%
    assert_eq!(game.unit_upgrade_price(0, "warrior").unwrap().1, 330.0);

    // 67% of 110 is 73.7, and the host quotes 70: the final step truncates to
    // whole Gold and rounds DOWN to a multiple of `PURCHASE_DIVISOR`.
    game.game_speed = GameSpeed::Quick;
    let gold = game.unit_upgrade_price(0, "warrior").unwrap().1;
    assert_eq!(gold, 70.0);
    assert_eq!(gold % PURCHASE_DIVISOR, 0.0);
    assert!(gold < GameSpeed::Quick.scale(110.0));
}

/// Two upgrades whose new unit has an odd cost, at the prices 2 logged games on
/// Online quoted 33 times: half of 205 is 102 there, and half of 165 is 82.
#[test]
fn a_unit_costs_a_whole_number_before_the_difference_is_taken() {
    let mut game = settled_seat(7_406);
    game.game_speed = GameSpeed::Online;
    let price = |game: &Game, from: &str, to: &str| {
        let quote = game.unit_upgrade_price_to(0, Name::new(from), Name::new(to));
        quote.expect("a direct upgrade").0
    };
    game.players[0].civ = "Hungary".to_string();
    assert_eq!(price(&game, "horseman", "black_army"), 125.0);
    let card = crate::name!("professional_army");
    game.players[0].policies.insert(card);
    assert_eq!(price(&game, "horseman", "black_army"), 60.0);
    game.players[0].policies.remove(&card);
    game.players[0].civ = "Inca".to_string();
    assert_eq!(price(&game, "scout", "warakaq"), 135.0);
}

#[test]
fn the_upgrade_discount_is_taken_before_the_floor_and_the_rounding() {
    let mut game = settled_seat(7_404);
    game.players[0]
        .policies
        .insert(crate::name!("professional_army"));
    assert_eq!(
        game.policy_effect(0, crate::name!("upgrade_gold_discount_pct")),
        50.0,
        "Professional Army is the shipped 50% upgrade discount"
    );
    assert_eq!(game.unit_upgrade_price(0, "warrior").unwrap().1, 55.0);

    // Half of 55 is 27.5, and the host cannot quote half a Gold piece: the
    // rounding runs after the discount, not before it.
    game.game_speed = GameSpeed::Online;
    assert_eq!(game.unit_upgrade_price(0, "warrior").unwrap().1, 25.0);
}

#[test]
fn a_same_resource_upgrade_spends_gold_without_rebuying_the_material() {
    let mut game = settled_seat(73_841);
    game.players[0].techs.insert(crate::name!("castles"));
    game.players[0].gold = 500.0;
    game.game_speed = GameSpeed::Online;
    let pos = game.cities[&game.player_city_ids(0)[0]].pos;
    let uid = game.spawn_test_unit("horseman", 0, pos);
    assert_eq!(game.strategic_stockpile(0, crate::name!("horses")), 0.0);
    let (target, gold, materials) = game.unit_gold_upgrade_offer(0, uid).unwrap();
    assert_eq!(target, "courser");
    assert!(gold > 0.0);
    assert_eq!(materials, 0.0);
    game.apply(0, &Action::UpgradeUnit { unit: uid }).unwrap();
    assert_eq!(game.units[&uid].kind, target);
    assert_eq!(game.players[0].gold, 500.0 - gold);
    assert_eq!(game.strategic_stockpile(0, crate::name!("horses")), 0.0);

    // A unique predecessor may have a smaller training bill.
    for formation in 0..=2 {
        let (_, iron) = game
            .unit_upgrade_price_in_formation(
                0,
                crate::name!("tagma"),
                crate::name!("cuirassier"),
                formation,
            )
            .unwrap();
        assert_eq!(iron, 0.0);
    }
}

#[test]
fn a_new_resource_is_charged_for_each_member_before_the_policy_discount() {
    let mut game = settled_seat(73_842);
    game.game_speed = GameSpeed::Online;
    for (formation, niter) in [(0, 10.0), (1, 20.0), (2, 30.0)] {
        let quote = game
            .unit_upgrade_price_in_formation(
                0,
                crate::name!("man_at_arms"),
                crate::name!("musketman"),
                formation,
            )
            .unwrap();
        assert_eq!(quote.1, niter);
    }
    game.players[0].policies.insert(crate::name!("retinues"));
    for (formation, oil) in [(0, 1.0), (1, 1.0), (2, 2.0)] {
        let quote = game
            .unit_upgrade_price_in_formation(
                0,
                crate::name!("ironclad"),
                crate::name!("destroyer"),
                formation,
            )
            .unwrap();
        assert_eq!(quote.1, oil);
    }
}

#[test]
fn a_corps_and_an_army_pay_for_every_body_they_carry() {
    let mut game = settled_seat(7_405);
    let pos = game.cities[&game.player_city_ids(0)[0]].pos;
    let warrior = game
        .place_new_unit("warrior", 0, pos)
        .expect("the capital tile takes a unit");
    game.players[0].gold = 5_000.0;
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 500.0);

    for (formation, expected) in [(0u8, 110.0), (1, 220.0), (2, 330.0)] {
        game.units.get_mut(&warrior).unwrap().formation = formation;
        let (_, gold, _) = game
            .unit_gold_upgrade_offer(0, warrior)
            .expect("a garrisoned, unspent Warrior can upgrade at home");
        assert_eq!(
            gold, expected,
            "`GetUpgradeCost` multiplies the bill by 2 for a Corps and 3 for \
             an Army before the minimum and the rounding"
        );
    }
}

/// 367 city-turns in the logged games had an aircraft stronger than every other
/// unit, and no city's Strength read it.
#[test]
fn an_aircraft_lends_no_city_its_strength() {
    let mut game = settled_seat(7_406);
    let city = game.player_city_ids(0)[0];
    let pos = game.cities[&city].pos;
    let before = game.city_banner_strength(city);
    game.spawn_test_unit("bomber", 0, pos);
    assert_eq!(game.city_banner_strength(city), before);
    // Nor on a board that kept no record of the units built.
    game.players[0].counters.remove("strongest_unit_built");
    assert_eq!(game.city_banner_strength(city), before);
    game.spawn_test_unit("tank", 0, pos);
    assert_eq!(game.players[0].counters["strongest_unit_built"], 85);
}

/// Knowing Gunpowder, a Warrior becomes a Musketman in one upgrade: one bill from
/// the first unit's cost to the last one's, in Niter, and no Iron for the two units
/// between. Logged games quoted this very jump 482 times.
#[test]
fn a_unit_upgrades_straight_to_its_newest_unlocked_successor() {
    let mut game = settled_seat(7_408);
    let (warrior, musketman) = (crate::name!("warrior"), crate::name!("musketman"));
    game.players[0]
        .techs
        .extend([crate::name!("apprenticeship"), crate::name!("gunpowder")]);
    game.players[0].strategic_resources.clear();
    game.players[0].gold = 1_000.0;
    let city = game.player_city_ids(0)[0];
    let unit = game.spawn_test_unit("warrior", 0, game.cities[&city].pos);

    let (target, gold, niter) = game.unit_upgrade_price(0, "warrior").unwrap();
    assert_eq!(target, musketman);
    let cost = |kind: Name| game.rules.units[kind].cost;
    assert_eq!(gold, shipped_upgrade_gold(cost(warrior), cost(musketman)));
    assert_eq!(niter, game.rules.units[musketman].resource_cost);

    // The game does not step back to a unit the stockpile could pay for.
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 100.0);
    assert_eq!(
        game.unit_gold_upgrade_detail(0, unit),
        Err("not enough strategic material")
    );

    game.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), niter);
    game.apply(0, &Action::UpgradeUnit { unit }).unwrap();
    assert_eq!(game.units[&unit].kind, musketman);
    assert_eq!(game.players[0].gold, 1_000.0 - gold);
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 100.0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("niter")), 0.0);
}

/// An upgrade stops at the first locked unit, whatever is unlocked past it: 187
/// quotes in logged games had an unlocked unit beyond a locked one, and none
/// reached it. A queue still moves one unit at a time.
#[test]
fn an_upgrade_stops_at_the_first_locked_unit() {
    let mut game = settled_seat(7_409);
    let warrior = crate::name!("warrior");
    game.players[0]
        .techs
        .extend([crate::name!("gunpowder"), crate::name!("replaceable_parts")]);
    let target = |game: &Game| game.unit_upgrade_target(0, warrior);
    assert_eq!(target(&game), Some(crate::name!("swordsman")));

    game.players[0].techs.insert(crate::name!("apprenticeship"));
    assert_eq!(target(&game), Some(crate::name!("musketman")));
    assert_eq!(
        game.next_unit_in_line(0, warrior),
        Some(crate::name!("swordsman"))
    );

    game.players[0].techs.remove(&crate::name!("iron_working"));
    assert_eq!(target(&game), None);
}
