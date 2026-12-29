//! The league changes what several commanders do and where they may do it.

use super::*;

const HOME: Pos = (5, 6);
const PORT: Pos = (5, 7);
const OUTPOST: Pos = (16, 6);
const FIELD: Pos = (13, 6);

fn board(rules: BaseRuleset) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(1, 32, 18, 719_341, 250, 0)
    });
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    g.players[0].civ = "Rome".into();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = Tile::new(tile.pos);
        tile.terrain = if tile.pos == PORT {
            crate::name!("coast")
        } else {
            crate::name!("grassland")
        };
    }
    for site in [HOME, OUTPOST] {
        g.found_city_for(0, site, None);
    }
    g.current = 0;
    g
}

fn field(g: &mut Game, id: &str, site: Pos) -> Action {
    let person = g.rules.great_people[id].clone();
    g.field_commander(0, id, &person);
    let unit = g.great_commanders.last().unwrap().unit.unwrap();
    g.relocate(unit, site);
    g.units.get_mut(&unit).unwrap().moves_left = 1.0;
    Action::RetireGreatPerson { unit }
}

fn gift<'g>(g: &'g Game, kind: &str) -> &'g Unit {
    let mut found = g
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == kind);
    let given = found.next().unwrap_or_else(|| panic!("missing {kind}"));
    assert!(found.next().is_none(), "another {kind}");
    given
}

#[cfg(any())]
fn joan_needs_an_eligible_soldier_and_napoleon_a_clear_tile() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = board(rules);
        let joan = field(&mut g, "joan_of_arc", FIELD);
        assert!(g.apply(0, &joan).is_err());
        let robot = g.spawn_unit("giant_death_robot", 0, FIELD);
        assert!(!g.legal_actions(0).contains(&joan));
        assert!(g.apply(0, &joan).is_err());
        assert_eq!(g.units[&robot].formation, 0);
        g.remove_unit(robot);
        let soldier = g.spawn_unit("warrior", 0, FIELD);
        assert!(g.legal_actions(0).contains(&joan));
        g.apply(0, &joan).unwrap();
        assert_eq!(g.units[&soldier].formation, 2);
        assert_eq!(g.players[0].counters.get("great_work:relic"), None);

        g.remove_unit(soldier);
        let ordinary = g.spawn_unit("warrior", 0, FIELD);
        let napoleon = field(&mut g, "napoleon_bonaparte", FIELD);
        assert!(g.apply(0, &napoleon).is_err());
        assert_eq!(g.units[&ordinary].formation, 0);
        g.remove_unit(ordinary);
        g.apply(0, &napoleon).unwrap();
        assert_eq!(gift(&g, "observation_balloon").pos, FIELD);
        assert_eq!(gift(&g, "observation_balloon").xp, 0);
    }
    let mut stock = board(BaseRuleset::Civ6);
    let soldier = stock.spawn_unit("warrior", 0, FIELD);
    let napoleon = field(&mut stock, "napoleon_bonaparte", FIELD);
    stock.apply(0, &napoleon).unwrap();
    assert_eq!(stock.units[&soldier].formation, 2);
    assert_eq!(
        stock.rules.great_people["joan_of_arc"].effects["relics"],
        1.0
    );
}

#[cfg(any())]
fn capital_and_nearest_city_grants_are_distinct_from_the_commanders_tile() {
    let start = board(BaseRuleset::CplPractice);
    for (id, kind, pos) in [
        ("aethelflaed", "trebuchet", HOME),
        ("boudica", "military_engineer", HOME),
        ("dandara", "battering_ram", OUTPOST),
    ] {
        let mut g = start.clone();
        g.players[0].techs.clear();
        g.players[0].techs.insert(crate::name!("masonry"));
        let retire = field(&mut g, id, FIELD);
        let guard = g.spawn_unit("warrior", 0, FIELD);
        assert!(g.apply(0, &retire).is_err());
        g.remove_unit(guard);
        g.apply(0, &retire).unwrap();
        let unit = gift(&g, kind);
        assert_eq!(unit.pos, pos, "{id}");
        assert_eq!(unit.xp, 0, "{id}");
        assert!(g.units.values().all(|u| u.kind != "great_general"));
    }
    let mut later = start;
    later.players[0].techs.insert(crate::name!("masonry"));
    later.players[0].techs.insert(crate::name!("machinery"));
    let retire = field(&mut later, "dandara", FIELD);
    later.apply(0, &retire).unwrap();
    assert_eq!(gift(&later, "siege_tower").pos, OUTPOST);
}

#[cfg(any())]
fn promoted_units_and_extraction_match_both_resource_paths() {
    let mut start = board(BaseRuleset::Bbg);
    for tech in ["refining", "radio", "combined_arms"] {
        start.players[0].techs.insert(Name::new(tech));
    }
    let resources = ["oil", "aluminum", "uranium"].map(Name::new);
    for (id, kind, at, earned) in [
        ("rani_lakshmibai", "helicopter", FIELD, [1.0, 0.0, 0.0]),
        ("simon_bolivar", "tank", FIELD, [2.0, 0.0, 0.0]),
        ("douglas_macarthur", "tank", FIELD, [0.0, 0.0, 2.0]),
        ("sudirman", "fighter", HOME, [0.0, 2.0, 0.0]),
    ] {
        let mut g = start.clone();
        let retire = field(&mut g, id, at);
        g.apply(0, &retire).unwrap();
        let unit = gift(&g, kind);
        assert_eq!(unit.pos, at, "{id}");
        assert_eq!(unit.xp, Game::promotion_threshold(unit.level), "{id}");
        let batch = g.modeled_strategic_resource_rates_batch(0, &resources);
        for (res, extra) in resources.into_iter().zip(earned) {
            let expected = start.strategic_resource_rate(0, res.as_str()) + extra;
            assert_eq!(
                g.strategic_resource_rate(0, res.as_str()),
                expected,
                "{id} {res}"
            );
            assert!(batch.contains(&(res, expected)), "{id} {res} {batch:?}");
        }
    }
}

#[cfg(any())]
fn league_admirals_swap_luxury_and_combat_and_drake_keeps_both_ship_bonuses() {
    let start = board(BaseRuleset::CplPractice);
    let mut chola = start.clone();
    let retire = field(&mut chola, "rajendra_chola", PORT);
    assert!(chola.apply(0, &retire).is_err());
    chola.map.tiles.get_mut(&PORT).unwrap().resource = Some(crate::name!("pearls"));
    let before = chola.players[0].gold;
    chola.apply(0, &retire).unwrap();
    assert_eq!(
        chola.players[0].gold,
        before + chola.game_speed.scale(300.0)
    );
    assert_eq!(
        chola.great_person_bonus(0, "great_person:naval_combat_strength"),
        0.0
    );

    let mut magellan = start.clone();
    let retire = field(&mut magellan, "ferdinand_magellan", PORT);
    magellan.apply(0, &retire).unwrap();
    assert_eq!(
        magellan.great_person_bonus(0, "great_person:naval_combat_strength"),
        3.0
    );
    let mut drake = start;
    let retire = field(&mut drake, "francis_drake", PORT);
    drake.apply(0, &retire).unwrap();
    assert_eq!(gift(&drake, "privateer").pos, PORT);
    for class in ["ranged", "raider"] {
        let key = format!("great_person:naval_{class}_production_pct");
        assert_eq!(drake.great_person_bonus(0, &key), 25.0);
    }
    assert_eq!(
        drake.great_person_bonus(0, "great_person:naval_trade_plunder_pct"),
        50.0
    );
}
