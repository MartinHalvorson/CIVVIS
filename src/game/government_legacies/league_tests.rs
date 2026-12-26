//! The governments of the rules league games are played on, and their cards.

use super::*;
use crate::setup::BaseRuleset;

const HOME: Pos = (6, 8);
const AWAY: Pos = (16, 8);

fn board(base_ruleset: BaseRuleset, government: &str) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 207, 200, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cid = g.found_city_for(0, HOME, None);
    g.found_city_for(1, AWAY, None);
    g.install_government(0, government);
    (g, cid)
}

fn league(government: &str) -> (Game, u32) {
    board(BaseRuleset::Bbg, government)
}

/// The same board under a government that pays nothing.
fn without(g: &Game) -> Game {
    let mut bare = g.clone();
    bare.players[0].government = Some("chiefdom".into());
    bare.players[0].policies.clear();
    bare.board_written();
    bare
}

/// The government has gone and its card is held.
fn with_the_card(g: &Game, card: &str) -> Game {
    let mut left = without(g);
    left.players[0].policies.insert(Name::new(card));
    left.board_written();
    left
}

fn built(g: &mut Game, cid: u32, building: &str) {
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(Name::new(building));
    g.board_written();
}

fn district(g: &mut Game, cid: u32, district: &str) {
    crate::game::install_test_district(g, cid, district);
    g.board_written();
}

fn each(amount: f64) -> Yields {
    Yields {
        food: amount,
        production: amount,
        gold: amount,
        science: amount,
        culture: amount,
        faith: amount,
    }
}

/// What the city makes more than under no government.
fn gained(g: &Game, cid: u32) -> Yields {
    let (with, bare) = (g.city_yields(cid), without(g).city_yields(cid));
    let round = |more: f64| (more * 1e6).round() / 1e6;
    Yields {
        food: round(with.food - bare.food),
        production: round(with.production - bare.production),
        gold: round(with.gold - bare.gold),
        science: round(with.science - bare.science),
        culture: round(with.culture - bare.culture),
        faith: round(with.faith - bare.faith),
    }
}

#[cfg(any())]
fn autocracy_pays_for_the_plaza_and_a_monument_and_not_for_the_palace() {
    let (mut g, cid) = league("autocracy");
    g.cities.get_mut(&cid).unwrap().buildings = vec![crate::name!("palace")];
    g.board_written();
    assert_eq!(gained(&g, cid), Yields::default());
    built(&mut g, cid, "monument");
    assert_eq!(gained(&g, cid), Yields::default());
    // The Plaza is a specialty district, so the Monument has its 1 and 1.
    district(&mut g, cid, "government_plaza");
    let mut all = each(1.0);
    all.food += 1.0;
    all.production += 1.0;
    assert_eq!(gained(&g, cid), all);
    built(&mut g, cid, "ancestral_hall");
    all.add(each(1.0));
    assert_eq!(gained(&g, cid), all);
    assert_eq!(gained(&with_the_card(&g, "gov_autocracy"), cid), all);
}

#[cfg(any())]
fn oligarchy_pays_for_promotions_and_not_for_a_class_of_unit() {
    let (mut g, _) = league("oligarchy");
    let mut strength = |kind: &str, promotions: &[&str]| {
        let uid = g.spawn_test_unit(kind, 0, (9, 8));
        g.units.get_mut(&uid).unwrap().promotions =
            promotions.iter().map(|name| Name::new(name)).collect();
        let more = [&g.clone(), &with_the_card(&g, "gov_oligarchy")].map(|held| {
            let bare = without(held);
            let of = |g: &Game| {
                let unit = &g.units[&uid];
                g.unit_strength(unit, false)
                    .max(g.unit_ranged_strength(unit))
            };
            of(held) - of(&bare)
        });
        g.remove_unit(uid);
        assert_eq!(more[0], more[1], "{kind}");
        more[0]
    };
    assert_eq!(strength("warrior", &[]), 0.0);
    assert_eq!(strength("warrior", &["battlecry", "tortoise"]), 2.0);
    assert_eq!(strength("archer", &["volley"]), 1.0);
    assert_eq!(strength("giant_death_robot", &["gdr_siege_laser"]), 0.0);
}

#[cfg(any())]
fn oligarchy_trains_faster_and_its_civilians_leave_home_faster() {
    let (mut g, _) = league("oligarchy");
    let warrior = g.spawn_test_unit("warrior", 0, HOME);
    let builder = g.spawn_test_unit("builder", 0, HOME);
    let abroad = g.spawn_test_unit("builder", 0, (12, 3));
    assert_eq!(g.modified_xp(warrior, 10.0), 14);
    let card = with_the_card(&g, "gov_oligarchy");
    assert_eq!(card.modified_xp(warrior, 10.0), 14);
    let bare = without(&g);
    let more = |g: &Game, uid: u32| g.unit_turn_moves_model(uid) - bare.unit_turn_moves_model(uid);
    assert_eq!(
        [warrior, builder, abroad].map(|uid| more(&g, uid)),
        [0.0, 1.0, 0.0]
    );
    assert_eq!(more(&card, builder), 0.0);
    g.reset_player_units_for_turn(0);
    let full = g.unit_turn_moves_model(builder);
    assert_eq!(g.units[&builder].moves_left, full);

    let (mut stock, _) = board(BaseRuleset::Civ6, "oligarchy");
    let warrior = stock.spawn_test_unit("warrior", 0, HOME);
    assert_eq!(stock.modified_xp(warrior, 10.0), 12);
    assert_eq!(
        with_the_card(&stock, "gov_oligarchy").modified_xp(warrior, 10.0),
        10
    );
}

#[cfg(any())]
fn monarchys_renaissance_walls_make_culture_and_no_favor() {
    let (mut g, cid) = league("monarchy");
    assert_eq!(gained(&g, cid).culture, 0.0);
    for walls in ["walls", "medieval_walls", "renaissance_walls"] {
        built(&mut g, cid, walls);
    }
    assert_eq!(gained(&g, cid).culture, 2.0);
    let card = with_the_card(&g, "gov_monarchy");
    assert_eq!(gained(&card, cid).culture, 2.0);
    assert_eq!(g.gov_effects(0).walled_city_diplomatic_favor, 0.0);
}

#[cfg(any())]
fn the_merchant_republics_ships_and_embarked_units_are_faster() {
    let (mut g, _) = league("merchant_republic");
    let water: Pos = (10, 3);
    let tile = g.map.tiles.get_mut(&water).unwrap();
    tile.terrain = "coast".into();
    (tile.feature, tile.hills, tile.resource) = (None, false, None);
    g.board_written();
    let galley = g.spawn_test_unit("galley", 0, water);
    let warrior = g.spawn_test_unit("warrior", 0, HOME);
    let bare = without(&g);
    for held in [&g, &with_the_card(&g, "gov_merchant_republic")] {
        let more = |uid: u32, at: Pos| {
            held.unit_base_max_moves_at(uid, at) - bare.unit_base_max_moves_at(uid, at)
        };
        assert_eq!(more(galley, water), 1.0);
        assert_eq!(more(warrior, water), 1.0);
        assert_eq!(more(warrior, HOME), 0.0);
    }
}

#[cfg(any())]
fn communisms_science_is_for_a_city_with_a_campus() {
    let (mut g, cid) = league("communism");
    let share = |g: &Game| {
        let (with, bare) = (
            g.city_yields(cid).science,
            without(g).city_yields(cid).science,
        );
        ((with / bare - 1.0) * 1e4).round() / 1e2
    };
    assert_eq!(share(&g), 0.0);
    district(&mut g, cid, "campus");
    assert!((share(&g) - 10.0).abs() < 1.5, "{}", share(&g));
    let (stock, _) = board(BaseRuleset::Civ6, "communism");
    assert!(share(&stock) > 8.0);
}

#[cfg(any())]
fn democracy_pays_a_city_with_eight_amenities_to_spare() {
    let (mut g, cid) = league("democracy");
    let effects = g.gov_effects(0);
    assert_eq!(effects.allied_suzerain_trade_food, 5.0);
    assert_eq!(effects.allied_suzerain_trade_production, 2.0);
    assert_eq!(effects.allied_suzerain_trade_gold, 4.0);
    assert_eq!(effects.alliance_points, 0.0);
    let surplus = |g: &Game| g.city_amenity_surplus(&g.cities[&cid]);
    let short = 8 - surplus(&g);
    for (extra, paid) in [(short - 1, false), (short, true)] {
        // Both governments give the Amenities, so only the percentage differs.
        for government in ["democracy", "chiefdom"] {
            g.edit_rules()
                .governments
                .get_mut(government)
                .unwrap()
                .effects
                .amenity = extra as f64;
        }
        g.board_written();
        assert_eq!(surplus(&g), if paid { 8 } else { 7 });
        let more = gained(&g, cid);
        assert_eq!(more.gold > 0.0 && more.culture > 0.0, paid);
        assert_eq!((more.science, more.production), (0.0, 0.0));
    }
}

/// Both ends of a route to an ally have the Gold, from the sender's government.
#[cfg(any())]
fn democracys_trade_routes_carry_gold() {
    let (mut g, cid) = league("democracy");
    let ally = g.player_city_ids(1)[0];
    for (one, other) in [(0, 1), (1, 0)] {
        let alliance = AllianceState {
            kind: "military".to_string(),
            points: 0.0,
            level: 1,
            ends: g.turn + 30,
        };
        g.players[one].alliances.insert(other, alliance);
    }
    g.board_written();
    for held in [&g, &with_the_card(&g, "gov_democracy")] {
        let mut sent = held.clone();
        sent.routes.push(TradeRoute {
            owner: 0,
            origin: cid,
            dest: ally,
            ends: sent.turn + 20,
        });
        sent.board_written();
        let bare = without(&sent);
        for city in [cid, ally] {
            let [with, less] = [&sent, &bare].map(|g| g.city_yields(city));
            assert!(with.gold - less.gold >= 4.0, "{city}");
            assert!(with.food - less.food >= 5.0, "{city}");
        }
    }
}

#[cfg(any())]
fn fascism_strengthens_defenders_and_robots_and_its_card_whoever_is_abroad() {
    let (mut g, _) = league("fascism");
    let bare = without(&g);
    let card = with_the_card(&g, "gov_fascism");
    for (kind, reached) in [
        ("warrior", 5.0),
        ("giant_death_robot", 5.0),
        ("warrior_monk", 5.0),
        ("aircraft_carrier", 0.0),
    ] {
        let uid = g.spawn_test_unit(kind, 0, (9, 8));
        let unit = g.units[&uid].clone();
        g.remove_unit(uid);
        for defending in [true, false] {
            let more = g.unit_strength(&unit, defending) - bare.unit_strength(&unit, defending);
            assert_eq!(more, reached, "{kind}");
        }
        assert_eq!(card.government_strength(&unit), 0.0);
        assert_eq!(card.government_attack_strength(&unit), 0.0);
        assert_eq!(card.ground_strength(&unit, HOME), 0.0);
        assert_eq!(card.ground_strength(&unit, AWAY), reached, "{kind}");
        assert_eq!(card.ground_strength(&unit, (12, 3)), reached, "{kind}");
    }
    assert_eq!(g.gov_effects(0).war_weariness_reduction_pct, 0.0);
    assert_eq!(card.gov_effects(0).war_weariness_reduction_pct, 0.0);
}

#[cfg(any())]
fn corporate_libertarianism_arms_everybody() {
    let (mut g, cid) = league("corporate_libertarianism");
    let carrier = g.spawn_test_unit("aircraft_carrier", 0, (9, 8));
    assert_eq!(g.government_strength(&g.units[&carrier]), 5.0);
    let tank = Item::Unit {
        unit: crate::name!("tank"),
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let faster = |g: &Game, item: &Item| {
        let more =
            g.item_prod_mult(0, cid, Some(item)) - without(g).item_prod_mult(0, cid, Some(item));
        (more * 100.0).round()
    };
    assert_eq!(faster(&g, &tank), 0.0);
    district(&mut g, cid, "encampment");
    assert_eq!(faster(&g, &tank), 50.0);
    assert_eq!(faster(&g, &builder), 0.0);
    assert_eq!(gained(&g, cid).gold, 0.0);
    district(&mut g, cid, "commercial_hub");
    assert!(gained(&g, cid).gold > 0.0);
    // A resource nobody can see pays nothing.
    let refined = |g: &Game| g.modeled_strategic_resource_rate(0, "oil");
    assert_eq!(refined(&g), 0.0);
    let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
    g.players[0].techs.extend(techs);
    g.board_written();
    let bare = without(&g);
    for (resource, more) in [
        ("oil", 5.0),
        ("aluminum", 5.0),
        ("uranium", 5.0),
        ("coal", 0.0),
    ] {
        let rates = [&g, &bare].map(|g| g.modeled_strategic_resource_rate(0, resource));
        assert_eq!(rates[0] - rates[1], more, "{resource}");
    }
}

#[cfg(any())]
fn digital_democracy_draws_tourists_and_keeps_its_own_at_home() {
    let (mut g, cid) = league("digital_democracy");
    let warrior = g.spawn_test_unit("warrior", 0, (9, 8));
    assert_eq!(g.government_strength(&g.units[&warrior]), 0.0);
    let more = |g: &Game| g.tourism_per_turn(0) - without(g).tourism_per_turn(0);
    assert_eq!(more(&g), 0.0);
    for name in ["campus", "aqueduct"] {
        district(&mut g, cid, name);
    }
    assert_eq!(more(&g), 4.0);
    let let_in = |g: &Game| g.international_tourism_multiplier(1, 0, false);
    assert_eq!(let_in(&g), 0.5);
    assert_eq!(let_in(&without(&g)), 1.0);
}

#[cfg(any())]
fn synthetic_technocracy_hurries_its_works_and_the_space_race() {
    let (g, cid) = league("synthetic_technocracy");
    let faster = |item: Item| {
        let more =
            g.item_prod_mult(0, cid, Some(&item)) - without(&g).item_prod_mult(0, cid, Some(&item));
        (more * 100.0).round()
    };
    let building = |name: &str| Item::Building {
        building: Name::new(name),
    };
    let district = |name: &str| Item::District {
        district: Name::new(name),
        pos: (7, 8),
    };
    let project = |name: &str| Item::Project {
        project: Name::new(name),
    };
    assert_eq!(faster(building("library")), 100.0);
    assert_eq!(faster(building("factory")), 100.0);
    assert_eq!(faster(building("market")), 0.0);
    assert_eq!(faster(district("spaceport")), 100.0);
    assert_eq!(faster(district("theater_square")), 0.0);
    assert_eq!(faster(project("launch_mars_colony")), 50.0);
    assert_eq!(faster(project("campus_research_grants")), 0.0);
    assert_eq!(g.gov_effects(0).power_per_city, 10.0);
    assert_eq!(g.gov_effects(0).tourism_pct, 0.0);
}

/// `OtherGovernmentIntolerance`, both governments' off the Tourism between them.
#[cfg(any())]
fn some_governments_are_less_tolerant_than_others() {
    let kept = |ruleset, ours: &str, theirs: &str| {
        let (mut g, _) = board(ruleset, ours);
        g.install_government(1, theirs);
        (g.international_tourism_multiplier(1, 0, false) * 100.0).round()
    };
    assert_eq!(kept(BaseRuleset::Bbg, "communism", "democracy"), 70.0);
    assert_eq!(kept(BaseRuleset::Bbg, "fascism", "communism"), 40.0);
    assert_eq!(
        kept(BaseRuleset::Bbg, "corporate_libertarianism", "monarchy"),
        60.0
    );
    assert_eq!(kept(BaseRuleset::Civ6, "communism", "democracy"), 60.0);
    assert_eq!(kept(BaseRuleset::Civ6, "monarchy", "autocracy"), 100.0);
}
