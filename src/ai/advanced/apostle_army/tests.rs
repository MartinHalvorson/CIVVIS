use super::*;
use crate::game::install_test_district;

const OURS: &str = "Buddhism";
const THEIRS: &str = "Hinduism";

/// Our founder on flat open grassland with one Holy Site city of its own
/// faith (Shrine built, so the ring heals) and a rival city on another faith.
/// Returns the game, our city, the Holy Site tile and the rival city.
fn field() -> (Game, u32, Pos, u32) {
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
    g.map.clear_rivers();
    g.found_city_for(0, (6, 8), None);
    let home = g.player_city_ids(0)[0];
    let site = install_test_district(&mut g, home, "holy_site");
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name::Name::new("shrine"));
    g.players[0].religion = Some(OURS.into());
    g.players[1].religion = Some(THEIRS.into());
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(OURS.into(), 500.0);
    g.found_city_for(1, (30, 8), None);
    let abroad = g.player_city_ids(1)[0];
    g.cities
        .get_mut(&abroad)
        .unwrap()
        .pressure
        .insert(THEIRS.into(), 500.0);
    g.current = 0;
    g.turn = 80;
    (g, home, site, abroad)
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

fn home_alive() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_corps_comes_home_alive();
    ai
}

/// The live Religion seat's spreading genes, without the doctrine: the
/// control that spends the last charge.
fn spender() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_lane_spreads_from_founding();
    ai.enable_apostle_evangelizes_unspent();
    ai
}

fn army() -> AdvancedAi {
    let mut ai = spender();
    ai.enable_last_charge_joins_the_army();
    ai
}

#[test]
fn both_genes_are_off_by_default() {
    let (mut g, _, _, _) = field();
    let wounded = spawn(&mut g, "missionary", 0, (16, 8), 40, 3);
    let last = spawn(&mut g, "apostle", 0, (17, 8), 100, 1);
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(ai.wounded_preacher_goes_home(&mut g, 0, wounded), None);
    assert!(!ai.corps_declines_the_fight(&g, wounded, (10.0, 90.0, 100)));
    assert!(!ai.keeps_its_last_charge(&g, 0, last));
    assert_eq!(ai.army_apostle_step(&mut g, 0, last), None);
}

#[test]
fn a_wounded_missionary_walks_toward_our_holy_site() {
    let (mut g, _, site, _) = field();
    let wounded = spawn(&mut g, "missionary", 0, (16, 8), 50, 3);
    let before = g.wdist(g.units[&wounded].pos, site);
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, wounded),
        Some(true)
    );
    assert!(g.wdist(g.units[&wounded].pos, site) < before);
    assert_eq!(
        g.units[&wounded].charges, 3,
        "no charge is spent on the way"
    );
}

#[test]
fn a_lightly_hurt_unit_in_the_field_carries_on() {
    let (mut g, _, _, _) = field();
    let hurt = spawn(&mut g, "missionary", 0, (16, 8), 75, 3);
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, hurt),
        None
    );
}

#[test]
fn a_unit_in_the_ring_finishes_healing_before_it_leaves() {
    let (mut g, _, site, _) = field();
    let healing = spawn(&mut g, "apostle", 0, site, 75, 3);
    assert!(g.unit_heal_rate(healing) > 0, "fixture: the ring heals");
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, healing),
        Some(false)
    );
    g.units.get_mut(&healing).unwrap().hp = 95;
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, healing),
        None
    );
}

#[test]
fn a_chaplain_abroad_is_no_healing_ring() {
    let (mut g, _, _, _) = field();
    let chaplain = spawn(&mut g, "apostle", 0, (20, 8), 80, 3);
    g.units
        .get_mut(&chaplain)
        .unwrap()
        .promotions
        .insert(crate::name!("chaplain"));
    let wounded = spawn(&mut g, "apostle", 0, (21, 8), 50, 3);
    assert!(
        g.unit_heal_rate(wounded) > 0 && g.unit_heal_rate(chaplain) > 0,
        "fixture: the engine reads a heal beside the Chaplain"
    );
    let ai = home_alive();
    assert!(!AdvancedAi::heals_in_a_ring_of_ours(&g, 0, wounded));
    // The Chaplain above the floor works on; the unit below it walks home.
    assert_eq!(ai.wounded_preacher_goes_home(&mut g, 0, chaplain), None);
    let before = g.units[&wounded].pos;
    assert_eq!(
        ai.wounded_preacher_goes_home(&mut g, 0, wounded),
        Some(true)
    );
    assert_ne!(g.units[&wounded].pos, before, "it does not park beside it");
}

#[test]
fn an_inquisitor_in_the_ring_keeps_working_above_the_floor() {
    let (mut g, _, site, _) = field();
    let inquisitor = spawn(&mut g, "inquisitor", 0, site, 75, 3);
    let ai = home_alive();
    assert_eq!(ai.wounded_preacher_goes_home(&mut g, 0, inquisitor), None);
    g.units.get_mut(&inquisitor).unwrap().hp = 50;
    assert_eq!(
        ai.wounded_preacher_goes_home(&mut g, 0, inquisitor),
        Some(false)
    );
}

#[test]
fn a_guru_with_a_heal_left_heals_itself_instead() {
    let (mut g, _, _, _) = field();
    let guru = spawn(&mut g, "guru", 0, (16, 8), 40, 2);
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, guru),
        None
    );
}

#[test]
fn a_fight_is_declined_when_the_blow_back_could_kill() {
    let (mut g, _, _, _) = field();
    let healthy = spawn(&mut g, "apostle", 0, (16, 8), 100, 3);
    let ai = home_alive();
    assert!(!ai.corps_declines_the_fight(&g, healthy, (45.0, 45.0, 100)));
    assert!(
        ai.corps_declines_the_fight(&g, healthy, (45.0, 85.0, 100)),
        "85 at the mean is 106 at the top of the roll"
    );
}

#[test]
fn a_wounded_apostle_takes_only_the_kill() {
    let (mut g, _, _, _) = field();
    let wounded = spawn(&mut g, "apostle", 0, (16, 8), 55, 3);
    let ai = home_alive();
    assert!(ai.corps_declines_the_fight(&g, wounded, (30.0, 20.0, 100)));
    assert!(!ai.corps_declines_the_fight(&g, wounded, (30.0, 20.0, 25)));
}

#[test]
fn two_rivals_beside_a_hurt_apostle_make_its_tile_unsafe_together() {
    let (mut g, _, _, _) = field();
    let ours = spawn(&mut g, "apostle", 0, (16, 8), 69, 3);
    spawn(&mut g, "apostle", 1, (17, 8), 100, 3);
    let reaching = |ai: &AdvancedAi, g: &Game| {
        let threats = ai.theological_threats(g, 0, ours);
        AdvancedAi::theological_threats_reaching(g, ours, g.units[&ours].pos, &threats)
    };
    let mut pressing = AdvancedAi::targeting(VictoryTarget::Religion);
    pressing.enable_spreader_steps_out_of_the_apostle();
    pressing.enable_religion_seat_presses_the_campaign();
    let mut careful = pressing.clone();
    careful.enable_corps_comes_home_alive();
    assert_eq!(reaching(&careful, &g), 0, "one blow does not kill at 69");
    spawn(&mut g, "apostle", 1, (15, 8), 100, 3);
    assert_eq!(reaching(&pressing, &g), 0, "neither blow is lethal alone");
    assert_eq!(reaching(&careful, &g), 2, "two blows at the quartile do");
}

#[test]
fn a_religion_seat_minds_only_the_rivals_beside_a_hurt_unit() {
    let (mut g, _, _, _) = field();
    let ours = spawn(&mut g, "missionary", 0, (16, 8), 100, 3);
    for at in [(18, 8), (18, 9), (14, 8)] {
        spawn(&mut g, "apostle", 1, at, 100, 3);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_spreader_steps_out_of_the_apostle();
    ai.enable_corps_comes_home_alive();
    let reaching = |ai: &AdvancedAi, g: &Game| {
        let threats = ai.theological_threats(g, 0, ours);
        AdvancedAi::theological_threats_reaching(g, ours, g.units[&ours].pos, &threats)
    };
    assert_eq!(reaching(&ai, &g), 3, "every rival that could walk to it");
    ai.enable_religion_seat_presses_the_campaign();
    assert_eq!(reaching(&ai, &g), 0, "healthy");
    g.units.get_mut(&ours).unwrap().hp = 40;
    assert_eq!(reaching(&ai, &g), 0, "hurt, and nobody beside it");
    spawn(&mut g, "apostle", 1, (17, 8), 100, 3);
    assert_eq!(reaching(&ai, &g), 1, "hurt, and one beside it");
    g.units.get_mut(&ours).unwrap().hp = 70;
    assert_eq!(reaching(&ai, &g), 0, "fit to stand beside it");
}

#[test]
fn a_unit_refused_every_step_runs_for_home() {
    let (mut g, _, site, _) = field();
    let ours = spawn(&mut g, "missionary", 0, (16, 8), 50, 3);
    spawn(&mut g, "apostle", 1, (17, 8), 100, 3);
    spawn(&mut g, "apostle", 1, (16, 9), 100, 3);
    let mut pressing = AdvancedAi::targeting(VictoryTarget::Religion);
    pressing.enable_spreader_steps_out_of_the_apostle();
    pressing.enable_religion_seat_presses_the_campaign();
    let before = g.wdist(g.units[&ours].pos, site);
    assert!(!pressing.preacher_runs_for_home(&mut g, 0, ours));
    assert_eq!(g.wdist(g.units[&ours].pos, site), before, "gene off");
    let mut careful = pressing.clone();
    careful.enable_corps_comes_home_alive();
    assert!(careful.preacher_runs_for_home(&mut g, 0, ours));
    // The unit loop calls again while the unit has movement left.
    for _ in 0..6 {
        careful.preacher_runs_for_home(&mut g, 0, ours);
    }
    assert!(g.wdist(g.units[&ours].pos, site) < before);
    assert_eq!(g.units[&ours].charges, 3);
}

#[test]
fn a_unit_with_nowhere_better_stays() {
    let (mut g, _, site, _) = field();
    let ours = spawn(&mut g, "missionary", 0, site, 50, 3);
    assert!(!home_alive().preacher_runs_for_home(&mut g, 0, ours));
    assert_eq!(g.units[&ours].pos, site);
}

#[test]
fn an_apostle_on_its_last_charge_is_kept_and_hunts() {
    let (mut g, _, _, _) = field();
    let hunter = spawn(&mut g, "apostle", 0, (16, 8), 100, 1);
    let prey = spawn(&mut g, "missionary", 1, (19, 8), 100, 3);
    let ai = army();
    assert!(ai.keeps_its_last_charge(&g, 0, hunter));
    let before = g.wdist(g.units[&hunter].pos, g.units[&prey].pos);
    assert_eq!(ai.army_apostle_step(&mut g, 0, hunter), Some(true));
    assert!(g.wdist(g.units[&hunter].pos, g.units[&prey].pos) < before);
    assert_eq!(g.units[&hunter].charges, 1);
}

#[test]
fn a_hunter_beside_its_prey_strikes() {
    let (mut g, _, _, _) = field();
    let hunter = spawn(&mut g, "apostle", 0, (16, 8), 100, 1);
    let at = g.nbrs((16, 8))[0];
    let prey = spawn(&mut g, "missionary", 1, at, 100, 3);
    assert_eq!(army().army_apostle_step(&mut g, 0, hunter), Some(true));
    assert!(g.units.get(&prey).is_none_or(|unit| unit.hp < 100));
    assert!(g.units.contains_key(&hunter));
}

#[test]
fn with_no_prey_the_kept_apostle_never_spends_the_charge() {
    let (mut g, _, _, abroad) = field();
    let beside = g.nbrs(g.cities[&abroad].pos)[0];
    let kept = spawn(&mut g, "apostle", 0, beside, 100, 1);
    let ai = army();
    for _ in 0..4 {
        ai.advanced_religious_step(&mut g, 0, kept, true);
    }
    assert_eq!(g.units[&kept].charges, 1);
    let (mut g, _, _, abroad) = field();
    let beside = g.nbrs(g.cities[&abroad].pos)[0];
    let spent = spawn(&mut g, "apostle", 0, beside, 100, 1);
    let spends = spender();
    for _ in 0..4 {
        if g.units.contains_key(&spent) {
            spends.advanced_religious_step(&mut g, 0, spent, true);
        }
    }
    assert!(
        g.units.get(&spent).is_none_or(|unit| unit.charges == 0),
        "control: off, the charge is spent"
    );
}

#[test]
fn a_debater_fights_what_stands_beside_it_and_walks_after_nothing() {
    let (mut g, _, _, _) = field();
    let debater = spawn(&mut g, "apostle", 0, (16, 8), 100, 3);
    g.units
        .get_mut(&debater)
        .unwrap()
        .promotions
        .insert(crate::name!("debater"));
    let ai = army();
    assert_eq!(ai.army_apostle_step(&mut g, 0, debater), None);
    let far = spawn(&mut g, "missionary", 1, (19, 8), 100, 3);
    assert_eq!(
        ai.army_apostle_step(&mut g, 0, debater),
        None,
        "a walk away"
    );
    g.remove_unit(far);
    let beside = g.nbrs((16, 8))[0];
    spawn(&mut g, "missionary", 1, beside, 100, 3);
    assert_eq!(ai.army_apostle_step(&mut g, 0, debater), Some(true));
}

#[test]
fn a_rival_inside_its_own_city_is_no_prey_and_the_city_is_converted() {
    let (mut g, home, _, abroad) = field();
    let center = g.cities[&abroad].pos;
    let beside = g.nbrs(center)[0];
    spawn(&mut g, "missionary", 1, center, 100, 3);
    let ai = army();
    let debater = spawn(&mut g, "apostle", 0, beside, 100, 3);
    g.units
        .get_mut(&debater)
        .unwrap()
        .promotions
        .insert(crate::name!("debater"));
    assert!(
        ai.theology_fight_is_winnable(&g, debater, center),
        "it would win"
    );
    assert_eq!(ai.army_apostle_step(&mut g, 0, debater), None);
    assert!(ai.advanced_missionary_step(&mut g, 0, debater, true));
    assert_eq!(g.units[&debater].charges, 2, "it spreads instead");
    g.remove_unit(debater);
    // The kept charge does not walk to that city either.
    let kept = spawn(&mut g, "apostle", 0, (24, 8), 100, 1);
    let before = g.wdist((24, 8), center);
    ai.army_apostle_step(&mut g, 0, kept);
    assert!(g.wdist(g.units[&kept].pos, center) >= before);
    // A raider in a city of ours is one it can reach.
    g.remove_unit(kept);
    let hall = g.cities[&home].pos;
    let raider = spawn(&mut g, "missionary", 1, hall, 100, 3);
    let gate = g.nbrs(hall)[0];
    let guard = spawn(&mut g, "apostle", 0, gate, 100, 3);
    assert_eq!(ai.army_apostle_step(&mut g, 0, guard), Some(true));
    assert!(g.units.get(&raider).is_none_or(|unit| unit.hp < 100));
}

#[test]
fn a_plain_apostle_with_charges_is_not_held() {
    let (mut g, _, _, _) = field();
    let plain = spawn(&mut g, "apostle", 0, (16, 8), 100, 3);
    spawn(&mut g, "missionary", 1, (19, 8), 100, 3);
    assert_eq!(army().army_apostle_step(&mut g, 0, plain), None);
}

#[test]
fn any_apostle_strikes_a_raider_beside_it_on_home_ground() {
    let (mut g, _, _, _) = field();
    let guard = spawn(&mut g, "apostle", 0, (9, 8), 100, 3);
    let far = spawn(&mut g, "missionary", 1, (11, 8), 100, 3);
    assert_eq!(
        army().army_apostle_step(&mut g, 0, guard),
        None,
        "charges to spend: it does not walk after the raider"
    );
    g.remove_unit(far);
    let beside = g.nbrs((9, 8))[0];
    let raider = spawn(&mut g, "missionary", 1, beside, 100, 3);
    assert_eq!(army().army_apostle_step(&mut g, 0, guard), Some(true));
    assert!(g.units.get(&raider).is_none_or(|unit| unit.hp < 100));
    assert_eq!(g.units[&guard].charges, 3);
    assert_eq!(
        spender().army_apostle_step(&mut g, 0, guard),
        None,
        "gene off"
    );
}

#[test]
fn the_kept_charge_does_not_count_against_the_caps() {
    let (mut g, _, _, _) = field();
    spawn(&mut g, "apostle", 0, (16, 8), 100, 1);
    spawn(&mut g, "apostle", 0, (17, 8), 100, 3);
    assert_eq!(army().founder_corps_count(&g, 0, "apostle", OURS), 1);
    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(off.founder_corps_count(&g, 0, "apostle", OURS), 2);
}

#[test]
fn a_city_of_ours_in_need_nearby_releases_the_charge() {
    let (mut g, home, _, _) = field();
    let near = g.nbrs(g.cities[&home].pos)[0];
    let apostle = spawn(&mut g, "apostle", 0, near, 100, 1);
    let ai = army();
    assert!(ai.keeps_its_last_charge(&g, 0, apostle));
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(THEIRS.into(), 900.0);
    assert!(!ai.keeps_its_last_charge(&g, 0, apostle));
}

#[test]
fn the_army_has_a_ceiling() {
    let (mut g, _, _, _) = field();
    let apostles: Vec<u32> = (0..=ARMY_CEILING as i32)
        .map(|index| spawn(&mut g, "apostle", 0, (12 + index, 12), 100, 1))
        .collect();
    let ai = army();
    assert!(ai.keeps_its_last_charge(&g, 0, apostles[ARMY_CEILING - 1]));
    assert!(!ai.keeps_its_last_charge(&g, 0, apostles[ARMY_CEILING]));
}

#[test]
fn another_lane_keeps_no_charge() {
    let (mut g, _, _, _) = field();
    let apostle = spawn(&mut g, "apostle", 0, (16, 8), 100, 1);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_last_charge_joins_the_army();
    assert!(!ai.keeps_its_last_charge(&g, 0, apostle));
}

#[test]
fn a_last_charge_missionary_scouts_instead_of_spreading() {
    let (mut g, _, _, abroad) = field();
    let beside = g.nbrs(g.cities[&abroad].pos)[0];
    let scout = spawn(&mut g, "missionary", 0, beside, 100, 1);
    let ai = army();
    assert!(ai.keeps_its_last_charge(&g, 0, scout));
    for _ in 0..4 {
        ai.advanced_missionary_step(&mut g, 0, scout, true);
    }
    assert_eq!(g.units[&scout].charges, 1);
    let (mut g, _, _, abroad) = field();
    let beside = g.nbrs(g.cities[&abroad].pos)[0];
    let spent = spawn(&mut g, "missionary", 0, beside, 100, 1);
    let spends = spender();
    for _ in 0..4 {
        if g.units.contains_key(&spent) {
            spends.advanced_missionary_step(&mut g, 0, spent, true);
        }
    }
    assert!(
        g.units.get(&spent).is_none_or(|unit| unit.charges == 0),
        "control: off, the charge is spent"
    );
}

/// The tiles `soldier` can stand on before our next move, its own included.
fn soldier_reach(g: &Game, soldier: u32) -> Vec<Pos> {
    let mut reach = g.threat_reach(soldier);
    reach.push(g.units[&soldier].pos);
    reach
}

#[test]
fn a_religious_unit_leaves_the_reach_of_a_soldier_at_war() {
    let (mut g, _, _, _) = field();
    g.at_war.insert((0, 1));
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    let soldier = g.spawn_unit("warrior", 1, (21, 8));
    let ai = home_alive();
    assert!(soldier_reach(&g, soldier).contains(&g.units[&apostle].pos));
    for _ in 0..6 {
        if ai.religious_unit_evades_raiders(&mut g, 0, apostle) != Some(true) {
            break;
        }
    }
    assert!(
        !soldier_reach(&g, soldier).contains(&g.units[&apostle].pos),
        "the Apostle ends where the soldier cannot walk onto it"
    );
    // Off, the soldier is not read at all.
    let (mut g, _, _, _) = field();
    g.at_war.insert((0, 1));
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    g.spawn_unit("warrior", 1, (21, 8));
    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(off.religious_unit_evades_raiders(&mut g, 0, apostle), None);
}

#[test]
fn the_flight_is_the_whole_move_not_one_step() {
    let (mut g, _, _, _) = field();
    g.at_war.insert((0, 1));
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    let rider = g.spawn_unit("horseman", 1, (21, 8));
    let ai = home_alive();
    let reach = soldier_reach(&g, rider);
    assert!(
        g.nbrs((20, 8))
            .into_iter()
            .all(|next| reach.contains(&next)),
        "the rider reaches every neighbour, so one step saves nothing"
    );
    assert_eq!(
        ai.religious_unit_evades_raiders(&mut g, 0, apostle),
        Some(true)
    );
    assert!(
        !soldier_reach(&g, rider).contains(&g.units[&apostle].pos),
        "one order carries the Apostle out of the rider's reach"
    );
}

#[test]
fn a_warship_reaches_the_embarked_unit_and_not_the_shore() {
    let (mut g, _, _, _) = field();
    g.at_war.insert((0, 1));
    for x in 20..=26 {
        g.map.tiles.get_mut(&(x, 8)).unwrap().terrain = crate::name!("coast");
    }
    let apostle = spawn(&mut g, "apostle", 0, (19, 8), 100, 3);
    g.spawn_unit("galley", 1, (22, 8));
    let ai = home_alive();
    let threats = ai.condemners_near(&g, 0, apostle);
    assert_eq!(threats.len(), 1, "the warship at war is read");
    assert!(
        AdvancedAi::religious_tile_in_reach(&g, 0, (20, 8), &threats),
        "the water beside the shore is where it condemns"
    );
    assert!(
        !AdvancedAi::religious_tile_in_reach(&g, 0, (19, 8), &threats),
        "a unit on the shore is out of a warship's reach"
    );
    assert_eq!(ai.religious_unit_evades_raiders(&mut g, 0, apostle), None);
}

/// The Barbarians' ships are this rule's to read, and were read by neither
/// until 2026-12-31.
#[test]
fn a_barbarian_ship_reaches_the_embarked_unit_and_not_the_shore() {
    let (mut g, _, _, _) = field();
    g.barb_pid = Some(1);
    for x in 20..=26 {
        g.map.tiles.get_mut(&(x, 8)).unwrap().terrain = crate::name!("coast");
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let ashore = spawn(&mut g, "apostle", 0, (19, 8), 100, 3);
    let ship = g.spawn_unit("galley", 1, (21, 8));
    let ai = home_alive();
    assert!(
        ai.condemners_near(&g, 0, ashore).is_empty(),
        "the rule on soldiers at war leaves the Barbarians out"
    );
    assert_eq!(ai.religious_raider_threats(&g, 0).len(), 1);
    assert_eq!(
        ai.religious_unit_evades_raiders(&mut g, 0, ashore),
        None,
        "a unit on the shore is out of a ship's reach"
    );
    let afloat = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    assert!(soldier_reach(&g, ship).contains(&(20, 8)));
    assert_eq!(
        ai.religious_unit_evades_raiders(&mut g, 0, afloat),
        Some(true)
    );
    let threats = ai.religious_raider_threats(&g, 0);
    assert!(
        !AdvancedAi::religious_tile_in_reach(&g, 0, g.units[&afloat].pos, &threats),
        "the Apostle ends where the ship cannot sail onto it"
    );
}

#[test]
fn a_soldier_at_peace_is_no_threat() {
    let (mut g, _, _, _) = field();
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    g.spawn_unit("warrior", 1, (21, 8));
    let ai = home_alive();
    assert!(ai.condemners_near(&g, 0, apostle).is_empty());
    assert_eq!(ai.religious_unit_evades_raiders(&mut g, 0, apostle), None);
}

/// Only soldiers of a player at war count, whoever else stands as near.
#[test]
fn soldiers_are_looked_for_among_players_at_war() {
    let (mut g, _, _, _) = field();
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    let near = g.spawn_unit("warrior", 1, (21, 8));
    g.spawn_unit("missionary", 1, (20, 9));
    if let Some(barbarians) = g.barb_pid {
        g.spawn_unit("warrior", barbarians, (19, 8));
    }
    let ai = home_alive();
    let found = |g: &Game| -> Vec<Vec<Pos>> {
        let near = ai.condemners_of(g, 0, apostle, false).into_iter();
        near.map(|threat| threat.capture_tiles).collect()
    };
    assert!(found(&g).is_empty());
    g.at_war.insert((0, 1));
    let reach = soldier_reach(&g, near);
    assert_eq!(found(&g), [reach.clone()]);
    // With the answer about wars kept for a while, and without.
    let _memo = g.query_memo();
    assert_eq!(found(&g), [reach]);
}

#[test]
fn the_march_never_enters_a_soldiers_reach() {
    let (mut g, _, _, abroad) = field();
    g.at_war.insert((0, 1));
    let apostle = spawn(&mut g, "apostle", 0, (16, 8), 100, 3);
    let soldier = g.spawn_unit("warrior", 1, (21, 8));
    let target = g.cities[&abroad].pos;
    let ai = home_alive();
    let start = g.units[&apostle].pos;
    for _ in 0..8 {
        if !ai.religious_step_toward_range(&mut g, 0, apostle, target, 1) {
            break;
        }
        assert!(
            !soldier_reach(&g, soldier).contains(&g.units[&apostle].pos),
            "no step of the march ends in the soldier's reach"
        );
    }
    assert_ne!(
        g.units[&apostle].pos, start,
        "it still marches while the road is clear"
    );
}

#[test]
fn a_tile_under_our_own_soldier_is_a_refuge() {
    let (mut g, _, _, _) = field();
    g.at_war.insert((0, 1));
    let apostle = spawn(&mut g, "apostle", 0, (20, 8), 100, 3);
    g.spawn_unit("warrior", 0, (20, 8));
    g.spawn_unit("warrior", 1, (21, 8));
    let ai = home_alive();
    assert!(!ai.condemners_near(&g, 0, apostle).is_empty());
    assert_eq!(
        ai.religious_unit_evades_raiders(&mut g, 0, apostle),
        None,
        "the rival must beat the guard before it can condemn"
    );
}

fn spends_far_from_home() -> AdvancedAi {
    let mut ai = home_alive();
    ai.enable_wounded_spreader_spends_far_from_home();
    ai
}

#[test]
fn a_wounded_spreader_far_from_home_spends_beside_a_rival_city() {
    let (mut g, _, site, abroad) = field();
    let rival = g.cities[&abroad].pos;
    let beside = (rival.0 - 1, rival.1);
    let walker = spawn(&mut g, "missionary", 0, beside, 40, 3);
    assert!(
        g.wdist(beside, site) > FAR_FROM_HOME,
        "fixture: home is far"
    );
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_corps_comes_home_alive();
    assert_eq!(
        legacy.wounded_preacher_goes_home(&mut g, 0, walker),
        Some(true)
    );
    assert_eq!(
        g.units[&walker].charges, 3,
        "legacy controller walks home and spends nothing"
    );
    assert!(g.wdist(g.units[&walker].pos, site) < g.wdist(beside, site));

    let (mut g, _, site, abroad) = field();
    let rival = g.cities[&abroad].pos;
    let beside = (rival.0 - 1, rival.1);
    let frozen_walker = spawn(&mut g, "missionary", 0, beside, 40, 3);
    let mut frozen = home_alive();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.wounded_preacher_goes_home(&mut g, 0, frozen_walker),
        Some(true)
    );
    assert_eq!(
        g.units[&frozen_walker].charges, 3,
        "frozen rival chair stays off and walks home"
    );
    assert!(g.wdist(g.units[&frozen_walker].pos, site) < g.wdist(beside, site));

    let (mut g, _, _, abroad) = field();
    let planning_spender = spawn(&mut g, "missionary", 0, beside, 40, 3);
    let before = g.cities[&abroad].pressure.get(OURS).copied().unwrap_or(0.0);
    assert_eq!(
        home_alive().wounded_preacher_goes_home(&mut g, 0, planning_spender),
        Some(true)
    );
    assert_eq!(
        g.units[&planning_spender].charges, 2,
        "planning seat activates the rule and spends the charge here"
    );
    assert!(g.cities[&abroad].pressure.get(OURS).copied().unwrap_or(0.0) > before);

    let (mut g, _, _, abroad) = field();
    let spender = spawn(&mut g, "missionary", 0, beside, 40, 3);
    let before = g.cities[&abroad].pressure.get(OURS).copied().unwrap_or(0.0);
    assert_eq!(
        spends_far_from_home().wounded_preacher_goes_home(&mut g, 0, spender),
        Some(true)
    );
    assert_eq!(g.units[&spender].charges, 2, "on, the charge is spent here");
    assert!(g.cities[&abroad].pressure.get(OURS).copied().unwrap_or(0.0) > before);
}

#[test]
fn a_wounded_spreader_far_from_home_steps_toward_a_city_in_reach() {
    let (mut g, _, _, abroad) = field();
    let rival = g.cities[&abroad].pos;
    let start = (rival.0 - SPEND_REACH, rival.1);
    let walker = spawn(&mut g, "missionary", 0, start, 40, 3);
    assert_eq!(
        spends_far_from_home().wounded_preacher_goes_home(&mut g, 0, walker),
        Some(true)
    );
    assert!(g.wdist(g.units[&walker].pos, rival) < SPEND_REACH);
    assert_eq!(g.units[&walker].charges, 3);
}

#[test]
fn a_wounded_spreader_with_nothing_in_reach_still_walks_home() {
    let (mut g, _, site, abroad) = field();
    let rival = g.cities[&abroad].pos;
    let start = (rival.0 - SPEND_REACH - 4, rival.1);
    let walker = spawn(&mut g, "missionary", 0, start, 40, 3);
    assert!(g.wdist(start, site) > FAR_FROM_HOME);
    assert_eq!(
        spends_far_from_home().wounded_preacher_goes_home(&mut g, 0, walker),
        Some(true)
    );
    assert!(g.wdist(g.units[&walker].pos, site) < g.wdist(start, site));
    assert_eq!(g.units[&walker].charges, 3);
}

#[test]
fn a_wounded_army_apostle_keeps_its_last_charge_and_walks_home() {
    let (mut g, _, site, abroad) = field();
    let rival = g.cities[&abroad].pos;
    let beside = (rival.0 - 1, rival.1);
    let kept = spawn(&mut g, "apostle", 0, beside, 40, 1);
    let mut ai = army();
    ai.enable_corps_comes_home_alive();
    ai.enable_wounded_spreader_spends_far_from_home();
    assert!(
        ai.keeps_its_last_charge(&g, 0, kept),
        "fixture: an army Apostle"
    );
    assert_eq!(ai.wounded_preacher_goes_home(&mut g, 0, kept), Some(true));
    assert_eq!(g.units[&kept].charges, 1);
    assert!(g.wdist(g.units[&kept].pos, site) < g.wdist(beside, site));
}
