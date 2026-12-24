//! `hunt-skips-prey-in-a-rival-city`: the Apostle army no longer hunts a
//! rival religious unit that stands in a rival city's centre.

use super::*;
use crate::game::install_test_district;

const OURS: &str = "Buddhism";
const THEIRS: &str = "Hinduism";

/// Our founder on open grassland with a Holy Site city of its faith, and a
/// rival city on another faith 24 tiles east. Returns the game, our city and
/// the rival city.
fn field() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 60, 24, 936_312, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (6, 8), None);
    let home = g.player_city_ids(0)[0];
    install_test_district(&mut g, home, "holy_site");
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name::Name::new("shrine"));
    g.players[0].religion = Some(OURS.into());
    g.players[0].holy_city = Some(home);
    g.players[1].religion = Some(THEIRS.into());
    g.found_city_for(1, (30, 8), None);
    let abroad = g.player_city_ids(1)[0];
    g.cities
        .get_mut(&abroad)
        .unwrap()
        .pressure
        .insert(THEIRS.into(), 500.0);
    g.current = 0;
    g.turn = 80;
    (g, home, abroad)
}

fn spawn(g: &mut Game, kind: &str, owner: usize, at: Pos, hp: i32, charges: i32) -> u32 {
    let unit = g.spawn_unit(kind, owner, at);
    let faith = if owner == 0 { OURS } else { THEIRS };
    let body = g.units.get_mut(&unit).unwrap();
    body.religion = Some(faith.into());
    body.hp = hp;
    body.charges = charges;
    unit
}

fn debater(g: &mut Game, at: Pos) -> u32 {
    let unit = spawn(g, "apostle", 0, at, 100, 3);
    g.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("debater"));
    unit
}

/// The live Religion seat's army doctrine, with or without the gene.
fn army(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_lane_spreads_from_founding();
    ai.enable_apostle_evangelizes_unspent();
    ai.enable_last_charge_joins_the_army();
    if gene {
        ai.enable_hunt_skips_prey_in_a_rival_city();
    }
    ai
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.hunt_skips_prey_in_a_rival_city, "ships off");
    let gene = super::super::GENES
        .iter()
        .find(|gene| gene.tag == "hunt-skips-prey-in-a-rival-city")
        .expect("registered");
    assert!(gene.opt_in());
    let mut on = AdvancedAi::new();
    (gene.enable)(&mut on);
    assert!(on.hunt_skips_prey_in_a_rival_city);
    (gene.disable)(&mut on);
    assert!(!on.hunt_skips_prey_in_a_rival_city);
}

/// The live case: a rival unit in its city's centre, a Debater beside it.
/// Off, the Debater picks it as prey, its strike is refused and it does
/// nothing this turn; with the gene the unit is not prey, so the Debater
/// goes on to spread.
#[test]
fn a_debater_beside_a_rival_city_spreads_instead_of_striking_its_guest() {
    let (g, _, abroad) = field();
    let centre = g.cities[&abroad].pos;
    let beside = g.nbrs(centre)[0];

    let mut off = g.clone();
    let guest = spawn(&mut off, "missionary", 1, centre, 20, 3);
    let hunter = debater(&mut off, beside);
    assert!(
        !off.theological_target_open(hunter, centre),
        "the engine refuses a strike into a rival city's centre"
    );
    assert_eq!(
        army(false).army_apostle_step(&mut off, 0, hunter),
        Some(false),
        "off: the Debater is held on prey it cannot strike"
    );
    assert_eq!(off.units[&guest].hp, 20, "off: no blow lands");

    let mut on = g.clone();
    let guest = spawn(&mut on, "missionary", 1, centre, 20, 3);
    let hunter = debater(&mut on, beside);
    assert!(army(true).hunt_prey_in_a_rival_city(&on, 0, centre));
    assert_eq!(
        army(true).army_apostle_step(&mut on, 0, hunter),
        None,
        "on: no prey, so the Debater spreads as usual"
    );
    assert_eq!(on.units[&guest].hp, 20);
}

/// A rival unit on open ground is hunted exactly as before.
#[test]
fn a_heretic_on_open_ground_is_still_hunted() {
    let (mut g, _, _) = field();
    let hunter = debater(&mut g, (16, 8));
    let prey = spawn(&mut g, "apostle", 1, (19, 8), 100, 3);
    let ai = army(true);
    assert!(!ai.hunt_prey_in_a_rival_city(&g, 0, (19, 8)));
    let before = g.wdist(g.units[&hunter].pos, g.units[&prey].pos);
    assert_eq!(ai.army_apostle_step(&mut g, 0, hunter), Some(true));
    assert!(g.wdist(g.units[&hunter].pos, g.units[&prey].pos) < before);
}

/// An Apostle on its kept last charge with only a city guest in sight
/// covers the corps instead: it walks toward our Holy City, not into the
/// refused strike. It starts on the city's home side: from the far side the
/// only step that closes on home is the rival centre itself.
#[test]
fn the_kept_apostle_covers_the_corps_rather_than_the_guest() {
    let (g, home, abroad) = field();
    let centre = g.cities[&abroad].pos;
    let holy = g.cities[&home].pos;
    let beside = g
        .nbrs(centre)
        .into_iter()
        .min_by_key(|pos| (g.wdist(*pos, holy), *pos))
        .unwrap();

    let mut off = g.clone();
    spawn(&mut off, "missionary", 1, centre, 20, 3);
    let kept = spawn(&mut off, "apostle", 0, beside, 100, 1);
    assert!(army(false).keeps_its_last_charge(&off, 0, kept));
    assert_eq!(
        army(false).army_apostle_step(&mut off, 0, kept),
        Some(false)
    );
    assert_eq!(off.units[&kept].pos, beside, "off: it stands where it was");

    let mut on = g.clone();
    spawn(&mut on, "missionary", 1, centre, 20, 3);
    let kept = spawn(&mut on, "apostle", 0, beside, 100, 1);
    let before = on.wdist(beside, holy);
    assert_eq!(army(true).army_apostle_step(&mut on, 0, kept), Some(true));
    assert!(
        on.wdist(on.units[&kept].pos, holy) < before,
        "on: it walks back toward the Holy City it covers"
    );
}

/// Off, the reading is never true, even for a unit in a rival city.
#[test]
fn off_reads_nothing() {
    let (g, home, abroad) = field();
    let ai = army(false);
    assert!(!ai.hunt_prey_in_a_rival_city(&g, 0, g.cities[&abroad].pos));
    assert!(!army(true).hunt_prey_in_a_rival_city(&g, 0, g.cities[&home].pos));
}
