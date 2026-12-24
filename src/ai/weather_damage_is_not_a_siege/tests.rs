use super::*;
use crate::game::{Action, Item};
use crate::Pos;

/// A founded capital on an emptied board (no unit, no camp, no war) with 46
/// health missing, as Kyoto read on turn 3 of duel-dev-20261129T0248Z. The
/// controller carries `garrison-under-fire`, as the live seat does, and this
/// gene as asked.
fn flooded_capital(gene: bool) -> (Game, u32, BasicAi) {
    let mut g = Game::new_full(2, 40, 24, 936_025, 200, 1, true);
    g.current = 0;
    let founder = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .expect("the start holds a Settler");
    g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    let city = g.player_city_ids(0)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.barb_camp_guards.clear();
    for tile in g.map.tiles.values_mut() {
        if tile.improvement.as_deref() == Some("barbarian_camp") {
            tile.improvement = None;
        }
    }
    g.at_war.clear();
    g.cities.get_mut(&city).unwrap().hp = 154;
    let mut ai = BasicAi::new();
    ai.garrison_under_fire = true;
    ai.weather_damage_is_not_a_siege = gene;
    (g, city, ai)
}

/// The lowest map tile exactly `distance` from the city with no unit on it.
fn ring_tile(g: &Game, city: u32, distance: i32) -> Pos {
    let center = g.cities[&city].pos;
    g.wdisk(center, distance)
        .into_iter()
        .filter(|pos| g.wdist(center, *pos) == distance)
        .filter(|pos| g.map.get(*pos).is_some() && g.unit_ids_at(*pos).is_empty())
        .min()
        .expect("a tile in the ring")
}

fn siege(ai: &BasicAi, g: &Game, city: u32) -> Option<Item> {
    ai.besieged_city_item(g, 0, city)
}

fn city_state(g: &Game) -> usize {
    g.players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .expect("the fixture seats a city-state")
        .id
}

#[cfg(any())]
fn a_flood_on_an_empty_board_is_no_siege_and_the_gene_off_still_reads_one() {
    let (g, city, off) = flooded_capital(false);
    assert!(
        matches!(siege(&off, &g, city), Some(Item::Unit { .. })),
        "the control: without the gene 46 missing health is a siege and asks for a defender"
    );
    let (g, city, on) = flooded_capital(true);
    assert_eq!(
        siege(&on, &g, city),
        None,
        "nobody could have dealt the damage"
    );
    assert!(!on.city_damage_has_a_possible_attacker(&g, 0, city));
    assert!(
        off.city_damage_has_a_possible_attacker(&g, 0, city),
        "off, nothing is read and the damage keeps its proof"
    );
}

#[cfg(any())]
fn a_war_keeps_the_siege_reading_with_nothing_in_sight() {
    // A siege piece, a ship or an aircraft can fire from fog (Rome t115).
    let (mut g, city, ai) = flooded_capital(true);
    g.at_war.insert((0, 1));
    assert!(matches!(siege(&ai, &g, city), Some(Item::Unit { .. })));
    let (mut g, city, ai) = flooded_capital(true);
    let minor = city_state(&g);
    g.at_war.insert((0, minor));
    assert!(g.is_at_war(0, minor));
    assert!(
        matches!(siege(&ai, &g, city), Some(Item::Unit { .. })),
        "a city-state war is a war"
    );
}

#[cfg(any())]
fn the_uppsala_ring_keeps_its_defender() {
    // civvis-20260802T205959Z: at war, a swordsman at range 1 and a catapult
    // at range 2 while Uppsala bled.
    let (mut g, city, ai) = flooded_capital(true);
    g.at_war.insert((0, 1));
    let near = ring_tile(&g, city, 1);
    g.spawn_test_unit("swordsman", 1, near);
    let far = ring_tile(&g, city, 2);
    g.spawn_test_unit("catapult", 1, far);
    assert!(matches!(siege(&ai, &g, city), Some(Item::Unit { .. })));
}

#[cfg(any())]
fn a_foreign_soldier_at_the_gate_keeps_the_reading_whatever_the_war_state() {
    let (mut g, city, ai) = flooded_capital(true);
    assert!(!g.is_at_war(0, 1));
    let pos = ring_tile(&g, city, DAMAGE_WITNESS_RADIUS);
    let uid = g.spawn_test_unit("warrior", 1, pos);
    assert!(
        matches!(siege(&ai, &g, city), Some(Item::Unit { .. })),
        "a soldier {DAMAGE_WITNESS_RADIUS} tiles off keeps the defender"
    );
    g.remove_unit(uid);
    let pos = ring_tile(&g, city, DAMAGE_WITNESS_RADIUS + 1);
    g.spawn_test_unit("warrior", 1, pos);
    assert_eq!(
        siege(&ai, &g, city),
        None,
        "a peaceful soldier one tile farther out could not have struck"
    );
}

#[cfg(any())]
fn barbarians_keep_the_reading_in_their_home_ring() {
    let (mut g, city, ai) = flooded_capital(true);
    let barbarian = g.barb_pid.expect("the fixture plays barbarians");
    // duel-dev-20261129T0248Z p1 t6 frame 1: a barbarian Scout three tiles
    // from Kyoto. Barbarians are always at war, and a Scout can strike.
    let pos = ring_tile(&g, city, 3);
    let scout = g.spawn_test_unit("scout", barbarian, pos);
    assert!(matches!(siege(&ai, &g, city), Some(Item::Unit { .. })));
    g.remove_unit(scout);
    let pos = ring_tile(&g, city, HOME_THREAT_RADIUS);
    let raider = g.spawn_test_unit("warrior", barbarian, pos);
    assert!(matches!(siege(&ai, &g, city), Some(Item::Unit { .. })));
    g.remove_unit(raider);
    let pos = ring_tile(&g, city, HOME_THREAT_RADIUS + 1);
    g.spawn_test_unit("warrior", barbarian, pos);
    assert_eq!(siege(&ai, &g, city), None, "outside the home ring");
}

#[cfg(any())]
fn a_known_camp_keeps_the_reading() {
    let (mut g, city, ai) = flooded_capital(true);
    let camp = ring_tile(&g, city, HOME_CAMP_RADIUS);
    g.barb_camps.insert(camp, 0);
    assert!(matches!(siege(&ai, &g, city), Some(Item::Unit { .. })));
    g.barb_camps.clear();
    g.barb_naval_camps.insert(camp);
    assert!(
        matches!(siege(&ai, &g, city), Some(Item::Unit { .. })),
        "a naval camp raises raiders too"
    );
    g.barb_naval_camps.clear();
    let farther = ring_tile(&g, city, HOME_CAMP_RADIUS + 1);
    g.barb_camps.insert(farther, 0);
    assert_eq!(siege(&ai, &g, city), None, "a camp beyond the camp ring");
}

#[cfg(any())]
fn our_own_soldier_or_a_foreign_civilian_is_no_attacker() {
    let (mut g, city, ai) = flooded_capital(true);
    let home = g.cities[&city].pos;
    g.spawn_test_unit("warrior", 0, home);
    let pos = ring_tile(&g, city, 1);
    g.spawn_test_unit("builder", 1, pos);
    assert_eq!(siege(&ai, &g, city), None);
}

#[cfg(any())]
fn a_healthy_city_is_no_siege_either_way() {
    for gene in [false, true] {
        let (mut g, city, ai) = flooded_capital(gene);
        g.cities.get_mut(&city).unwrap().hp = 200;
        assert_eq!(siege(&ai, &g, city), None, "gene {gene}");
    }
}
