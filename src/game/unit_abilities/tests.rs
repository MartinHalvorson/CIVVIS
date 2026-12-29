//! Every row of `UnitAbility`, in the shipped condition and out of it, in
//! every exchange a unit can be in. `docs/FIDELITY.md`, "What unique units
//! fight with", names the modifiers.

use super::super::*;
use super::UnitAbility;

const OURS: Pos = (4, 4);
const THEIRS: Pos = (5, 4);
const SHOOTER: Pos = (6, 4);
const CITY: Pos = (14, 9);

fn board() -> Game {
    board_of(2)
}

fn board_of(players: usize) -> Game {
    let mut game = Game::new_full(players, 20, 14, 591_106, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.continent = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
        player.religion = None;
    }
    game.handicap_exempt.extend([0, 1]);
    game.at_war.insert((0, 1));
    game.found_city_for(1, CITY, None);
    game
}

/// Each way a unit fights: `[it attacks, it is struck, it is shot at, it
/// attacks a city]`.
type Quotes = [f64; 4];

/// `kind`'s strength in each exchange over its printed one, on a board `setup`
/// has arranged around it, as the resolver has it and as `ai/advanced/
/// fight_model` reads it.
fn quotes(kind: &str, setup: &dyn Fn(&mut Game, u32, [u32; 2])) -> Quotes {
    quotes_under(crate::rules::Rules::shared(), kind, setup)
}

fn quotes_under(
    rules: std::sync::Arc<crate::rules::Rules>,
    kind: &str,
    setup: &dyn Fn(&mut Game, u32, [u32; 2]),
) -> Quotes {
    let mut game = board();
    game.rules = rules;
    let ours = game.spawn_test_unit(kind, 0, OURS);
    let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
    let shooter = game.spawn_test_unit("archer", 1, SHOOTER);
    // Only a Carolean fights by it, and its own rows give it some.
    game.units.get_mut(&ours).unwrap().moves_left = 0.0;
    setup(&mut game, ours, [theirs, shooter]);
    let spec = game.rules.units[kind].clone();
    let shoots = spec.ranged_strength > 0.0;
    let resolved = [
        if shoots {
            let at = game.units[&theirs].pos;
            game.ranged_strike_strengths(ours, theirs, at).unwrap().0
        } else {
            game.melee_exchange_strengths(ours, theirs).unwrap().0
        },
        game.melee_exchange_strengths(theirs, ours).unwrap().1,
        game.ranged_strike_strengths(shooter, ours, OURS).unwrap().1,
    ];
    let bases = [
        if shoots {
            game.ranged_pair_bases(ours, theirs).unwrap().0
        } else {
            game.melee_pair_bases(ours, theirs).unwrap().0
        },
        game.melee_pair_bases(theirs, ours).unwrap().1,
        game.ranged_pair_bases(shooter, ours).unwrap().1,
    ];
    let at_city = game
        .city_pair_bases(ours, game.city_at(CITY).unwrap())
        .unwrap();
    let attack = if shoots {
        spec.ranged_strength
    } else {
        spec.strength
    };
    let printed = [attack, spec.strength, spec.strength];
    // The model leaves the ground a defender stands on to its caller.
    let ground = game.tile_defense_bonus(OURS);
    for i in 0..3 {
        let left_out = if i == 0 { 0.0 } else { ground };
        assert_eq!(resolved[i] - left_out, bases[i], "{kind}, exchange {i}");
    }
    let city = if shoots { at_city.1 } else { at_city.0 };
    [
        resolved[0] - printed[0],
        resolved[1] - printed[1],
        resolved[2] - printed[2],
        city - attack,
    ]
}

fn set(game: &mut Game, at: &[Pos], change: impl Fn(&mut Tile)) {
    for pos in at {
        change(game.map.tiles.get_mut(pos).unwrap());
    }
}

const GROUNDS: [Pos; 3] = [OURS, THEIRS, CITY];

type Setup = fn(&mut Game, u32, [u32; 2]);

/// `(kind, the plain unit it is measured against, where, what it has more)`.
#[rustfmt::skip]
const ROWS: &[(&str, &str, &str, Setup, Quotes)] = &[
    ("khevsureti", "man_at_arms", "hills", hills, [7.0; 4]),
    ("khevsureti", "man_at_arms", "open", open, [0.0; 4]),
    ("highlander", "ranger", "hills", hills, [5.0; 4]),
    ("highlander", "ranger", "woods", woods, [5.0; 4]),
    ("highlander", "ranger", "rainforest", rainforest, [0.0; 4]),
    ("highlander", "ranger", "open", open, [0.0; 4]),
    ("rough_rider", "cuirassier", "hills", hills, [10.0; 4]),
    ("rough_rider", "cuirassier", "open", open, [0.0; 4]),
    ("redcoat", "line_infantry", "abroad", abroad, [10.0; 4]),
    ("redcoat", "line_infantry", "at home", at_home, [0.0; 4]),
    // No continent holds the sea. Struck, it is on land.
    ("redcoat", "line_infantry", "home, foes at sea", foes_at_sea, [10.0, 0.0, 0.0, 0.0]),
    ("garde_imperiale", "line_infantry", "home, foes at sea", foes_at_sea, [0.0, 10.0, 10.0, 10.0]),
    // Nobody has said where home is.
    ("redcoat", "line_infantry", "unknown", open, [0.0; 4]),
    ("garde_imperiale", "line_infantry", "at home", at_home, [10.0; 4]),
    ("garde_imperiale", "line_infantry", "abroad", abroad, [0.0; 4]),
    ("garde_imperiale", "line_infantry", "unknown", open, [0.0; 4]),
    ("digger", "infantry", "inland, unowned", open, [5.0; 4]),
    ("digger", "infantry", "coast, unowned", coast, [15.0; 4]),
    // The city is never on its attacker's land.
    ("digger", "infantry", "own land", own_land, [0.0, 0.0, 0.0, 5.0]),
    ("cossack", "cavalry", "own land", own_land, [5.0, 5.0, 5.0, 0.0]),
    // From beside its land it has it against anything.
    ("cossack", "cavalry", "own land beside", own_land_beside, [5.0; 4]),
    ("cossack", "cavalry", "own land under the foe", own_land_under_the_foe, [5.0; 4]),
    // Striking out of its land it has nothing.
    ("cossack", "cavalry", "own land under it", own_land_under_it, [0.0, 5.0, 5.0, 0.0]),
    ("cossack", "cavalry", "own land two off", own_land_two_off, [0.0; 4]),
    ("malon_raider", "cavalry", "own land four off", own_land_four_off, [5.0, 5.0, 5.0, 0.0]),
    ("malon_raider", "cavalry", "own land five off", own_land_five_off, [0.0; 4]),
    ("berserker", "man_at_arms", "anywhere", open, [10.0, -5.0, 0.0, 10.0]),
    ("hulche", "archer", "wounded foes", wounded_foes, [5.0, 0.0, 0.0, 0.0]),
    ("hulche", "archer", "fresh foes", open, [0.0; 4]),
    ("sabum_kibittum", "warrior", "light cavalry", horseman, [17.0, 17.0, 0.0, 0.0]),
    ("sabum_kibittum", "warrior", "heavy cavalry", war_cart, [17.0, 17.0, 0.0, 0.0]),
    ("sabum_kibittum", "warrior", "foot", open, [0.0; 4]),
    ("hypaspist", "swordsman", "a city", open, [0.0, 0.0, 0.0, 5.0]),
    ("gaesatae", "warrior", "a city", open, [0.0, 0.0, 0.0, 5.0]),
    ("de_zeven_provincien", "frigate", "a city", open, [0.0, 0.0, 0.0, 7.0]),
    ("dromon", "quadrireme", "units", open, [10.0, 10.0, 10.0, 0.0]),
    ("u_boat", "submarine", "ocean", ocean, [10.0, 10.0, 10.0, 0.0]),
    ("u_boat", "submarine", "coastal water", coastal_water, [0.0; 4]),
    ("carolean", "pike_and_shot", "2.5 Movement left", some_movement, [7.5; 4]),
    ("carolean", "pike_and_shot", "none left", open, [0.0; 4]),
    ("carolean", "pike_and_shot", "dug in", dug_in, [9.0; 4]),
    ("carolean", "pike_and_shot", "dug in after a step", dug_in_after_a_step, [0.0; 4]),
    ("conquistador", "musketman", "Missionary on it", missionary_on_it, [10.0; 4]),
    ("conquistador", "musketman", "Apostle beside", apostle_beside, [10.0; 4]),
    ("conquistador", "musketman", "Apostle two off", apostle_two_off, [0.0; 4]),
    ("conquistador", "musketman", "a rival's Apostle", rival_apostle, [0.0; 4]),
    ("huszar", "cavalry", "two allies", two_allies, [6.0; 4]),
    ("huszar", "cavalry", "a lapsed ally", lapsed_ally, [0.0; 4]),
    ("black_army", "courser", "two levied beside", two_levied, [6.0; 4]),
    ("black_army", "courser", "two of its own beside", two_beside, [0.0; 4]),
    ("llanero", "cavalry", "two Llaneros beside", two_llaneros, [4.0; 4]),
    ("llanero", "cavalry", "two others beside", two_beside, [0.0; 4]),
    ("jong", "frigate", "in formation", in_formation, [5.0; 4]),
    ("jong", "frigate", "alone", open, [0.0; 4]),
    // Off the Mountie's own tile, whatever it attacks.
    ("mountie", "cavalry", "park two off", park_two_off, [5.0; 4]),
    ("mountie", "cavalry", "own park two off", own_park_two_off, [10.0; 4]),
    ("mountie", "cavalry", "park three off", park_three_off, [0.0; 4]),
    // Off the tile under attack: one on the Hetairoi's tile is beside its foe,
    // and one behind it is not.
    ("hetairoi", "horseman", "Great General on it", general_on_it, [5.0, 5.0, 5.0, 0.0]),
    ("hetairoi", "horseman", "Great General behind", general_behind, [0.0, 5.0, 5.0, 0.0]),
    // Its aura is two tiles, the Hetairoi's own requirement one.
    ("hetairoi", "horseman", "Great General two off", general_two_off, [0.0; 4]),
    ("hetairoi", "horseman", "Comandante on it", comandante_on_it, [0.0; 4]),
];

/// What Better Balanced Game, the league's rules mod, makes of them.
#[rustfmt::skip]
const LEAGUE_ROWS: &[(&str, &str, &str, Setup, Quotes)] = &[
    ("rough_rider", "cuirassier", "hills", hills, [5.0; 4]),
    ("redcoat", "line_infantry", "abroad", abroad, [5.0; 4]),
    ("garde_imperiale", "line_infantry", "at home", at_home, [5.0; 4]),
    ("digger", "infantry", "inland, unowned", open, [3.0; 4]),
    ("digger", "infantry", "coast, unowned", coast, [8.0; 4]),
    ("berserker", "man_at_arms", "anywhere", open, [10.0, 0.0, 0.0, 10.0]),
    ("hypaspist", "swordsman", "a city", open, [0.0, 0.0, 0.0, 10.0]),
    ("dromon", "quadrireme", "units", open, [5.0, 5.0, 5.0, 0.0]),
    ("conquistador", "musketman", "Missionary on it", missionary_on_it, [5.0; 4]),
    ("black_army", "courser", "two levied beside", two_levied, [4.0; 4]),
    // Untouched by the mod.
    ("highlander", "ranger", "hills", hills, [5.0; 4]),
];

fn open(_: &mut Game, _: u32, _: [u32; 2]) {}

fn hills(game: &mut Game, _: u32, _: [u32; 2]) {
    set(game, &GROUNDS, |tile| tile.hills = true);
}

fn woods(game: &mut Game, _: u32, _: [u32; 2]) {
    set(game, &GROUNDS, |tile| tile.feature = Some("forest".into()));
}

fn rainforest(game: &mut Game, _: u32, _: [u32; 2]) {
    set(game, &GROUNDS, |tile| tile.feature = Some("jungle".into()));
}

fn ocean(game: &mut Game, _: u32, _: [u32; 2]) {
    set(game, &[OURS, THEIRS], |tile| tile.terrain = "ocean".into());
}

fn coastal_water(game: &mut Game, _: u32, _: [u32; 2]) {
    set(game, &[OURS, THEIRS], |tile| tile.terrain = "coast".into());
}

fn coast(game: &mut Game, _: u32, _: [u32; 2]) {
    let beside = [(4, 3), (5, 3), (CITY.0, CITY.1 + 1)];
    set(game, &beside, |tile| tile.terrain = "coast".into());
    for at in GROUNDS {
        assert!(beside.iter().any(|water| game.wdist(at, *water) == 1));
    }
}

const HOME: Pos = (4, 11);

fn on_continents(game: &mut Game, home: usize) {
    for tile in game.map.tiles.values_mut() {
        tile.continent = Some(1);
    }
    set(game, &[HOME], |tile| tile.continent = Some(home));
    game.found_city_for(0, HOME, None);
}

fn abroad(game: &mut Game, _: u32, _: [u32; 2]) {
    on_continents(game, 0);
}

fn at_home(game: &mut Game, _: u32, _: [u32; 2]) {
    on_continents(game, 1);
}

fn foes_at_sea(game: &mut Game, _: u32, _: [u32; 2]) {
    on_continents(game, 1);
    set(game, &[THEIRS, SHOOTER], |tile| {
        tile.terrain = crate::name!("coast");
        tile.continent = None;
    });
}

/// Seat 0 owns a city and `land`, and nothing else.
fn owning(game: &mut Game, land: &[Pos]) {
    let city = game.found_city_for(0, HOME, None);
    for tile in game.map.tiles.values_mut() {
        if tile.owner_city == Some(city) {
            tile.owner_city = None;
        }
    }
    set(game, land, |tile| tile.owner_city = Some(city));
}

fn own_land(game: &mut Game, _: u32, _: [u32; 2]) {
    owning(game, &[OURS, THEIRS]);
}

fn own_land_under_the_foe(game: &mut Game, _: u32, _: [u32; 2]) {
    owning(game, &[THEIRS]);
}

fn own_land_under_it(game: &mut Game, _: u32, _: [u32; 2]) {
    owning(game, &[OURS]);
}

/// Owns two tiles `off` from the tile each side fights over, `OURS` for one
/// and `THEIRS` for the other, and none nearer.
fn owning_off(game: &mut Game, off: i32) {
    let land: Vec<Pos> = [OURS, THEIRS]
        .into_iter()
        .map(|near| {
            let far = if near == OURS { THEIRS } else { OURS };
            game.map
                .tiles
                .keys()
                .copied()
                .find(|pos| game.wdist(*pos, near) == off && game.wdist(*pos, far) >= off)
                .unwrap()
        })
        .collect();
    owning(game, &land);
}

fn own_land_beside(game: &mut Game, _: u32, _: [u32; 2]) {
    owning_off(game, 1);
}

fn own_land_two_off(game: &mut Game, _: u32, _: [u32; 2]) {
    owning_off(game, 2);
}

fn own_land_four_off(game: &mut Game, _: u32, _: [u32; 2]) {
    owning_off(game, 4);
}

fn own_land_five_off(game: &mut Game, _: u32, _: [u32; 2]) {
    owning_off(game, 5);
}

fn wounded_foes(game: &mut Game, _: u32, foes: [u32; 2]) {
    for foe in foes {
        game.units.get_mut(&foe).unwrap().hp = 99;
    }
}

fn horseman(game: &mut Game, _: u32, [foe, _]: [u32; 2]) {
    game.units.get_mut(&foe).unwrap().kind = "horseman".into();
}

fn war_cart(game: &mut Game, _: u32, [foe, _]: [u32; 2]) {
    game.units.get_mut(&foe).unwrap().kind = "war_cart".into();
}

fn some_movement(game: &mut Game, ours: u32, _: [u32; 2]) {
    game.units.get_mut(&ours).unwrap().moves_left = 2.5;
}

/// A Carolean has 3 Movement. No turn has passed, so the digging adds nothing.
fn dug_in(game: &mut Game, ours: u32, _: [u32; 2]) {
    game.units.get_mut(&ours).unwrap().fortified = true;
}

fn dug_in_after_a_step(game: &mut Game, ours: u32, _: [u32; 2]) {
    let unit = game.units.get_mut(&ours).unwrap();
    unit.fortified = true;
    unit.moved = true;
}

const BESIDE: Pos = (3, 4);
const TWO_OFF: Pos = (2, 4);

fn missionary_on_it(game: &mut Game, _: u32, _: [u32; 2]) {
    game.spawn_test_unit("missionary", 0, OURS);
}

fn apostle_beside(game: &mut Game, _: u32, _: [u32; 2]) {
    game.spawn_test_unit("apostle", 0, BESIDE);
}

fn apostle_two_off(game: &mut Game, _: u32, _: [u32; 2]) {
    game.spawn_test_unit("apostle", 0, TWO_OFF);
}

fn rival_apostle(game: &mut Game, _: u32, _: [u32; 2]) {
    game.spawn_test_unit("apostle", 1, BESIDE);
}

fn allied(game: &mut Game, with: &[usize], ends: u32) {
    for &other in with {
        let alliance = AllianceState {
            kind: "research".into(),
            points: 0.0,
            level: 1,
            ends,
        };
        game.players[0].alliances.insert(other, alliance);
    }
}

fn two_allies(game: &mut Game, _: u32, _: [u32; 2]) {
    allied(game, &[7, 8], game.turn + 1);
}

#[cfg(any())]
fn huszars_follow_living_city_states_in_league_games_and_allies_in_stock() {
    for (base, per_ally, per_state) in [
        (BaseRuleset::Civ6, 3.0, 0.0),
        (BaseRuleset::Bbg, 0.0, 2.0),
        (BaseRuleset::CplPractice, 0.0, 2.0),
    ] {
        let mut game = board_of(5);
        game.base_ruleset = base;
        game.rules = crate::rules::Rules::base(base);
        game.players[0].civ = "Hungary".into();
        for (minor, name) in [(3, "Kumasi"), (4, "Geneva")] {
            game.players[minor].is_minor = true;
            game.players[minor].civ = name.into();
        }
        let horse = game.spawn_test_unit("huszar", 0, OURS);
        let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
        let archer = game.spawn_test_unit("archer", 1, SHOOTER);
        let city = game.city_at(CITY).unwrap();
        let exchanges = |g: &Game| {
            [
                g.melee_exchange_strengths(horse, theirs).unwrap().0,
                g.melee_exchange_strengths(theirs, horse).unwrap().1,
                g.ranged_strike_strengths(archer, horse, OURS).unwrap().1,
                g.city_melee_exchange_strengths(horse, city).unwrap().0,
            ]
        };
        let before = exchanges(&game);
        let check = |g: &Game, bonus: f64| {
            assert_eq!(g.ability_strength(&g.units[&horse]), bonus, "{base:?}");
            assert_eq!(exchanges(g), before.map(|s| s + bonus), "{base:?}");
        };
        allied(&mut game, &[2], 100);
        check(&game, per_ally);
        game.players[0].envoys.extend([(3, 2), (4, 4)]);
        check(&game, per_ally + per_state);
        game.players[0].envoys[0].1 = 3;
        check(&game, per_ally + 2.0 * per_state);
        game.players[1].envoys.push((3, 3));
        check(&game, per_ally + per_state);
        game.players[1].envoys[0].1 = 4;
        check(&game, per_ally + per_state);
        game.players[4].alive = false;
        check(&game, per_ally);
    }
}

/// `REQUIREMENT_PLOT_ADJACENT_FRIENDLY_UNIT_TYPE_MATCHES`: an ally's is a
/// friend's.
#[cfg(any())]
fn a_hoplite_stands_by_an_allys_hoplite() {
    let mut game = board_of(3);
    let ours = game.spawn_test_unit("hoplite", 0, OURS);
    let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
    game.spawn_test_unit("hoplite", 2, BESIDE);
    let strength = |game: &Game| game.melee_pair_bases(theirs, ours).unwrap().1;
    let alone = strength(&game);
    let ends = game.turn + 1;
    allied(&mut game, &[2], ends);
    assert_eq!(strength(&game) - alone, 10.0);
}

/// `URBAN_WARFARE_BONUS`: `PLOT_HAS_ANY_DISTRICT` passes over a pillaged one.
#[cfg(any())]
fn urban_warfare_is_for_a_district_that_stands() {
    let mut game = board();
    let ours = game.spawn_test_unit("swordsman", 0, OURS);
    let theirs = game.spawn_test_unit("warrior", 1, THEIRS);
    let veteran = game.units.get_mut(&ours).unwrap();
    veteran.promotions.insert(crate::name!("urban_warfare"));
    let strengths = |game: &Game| {
        let attack = game.melee_pair_bases(ours, theirs).unwrap().0;
        let defence = game.melee_pair_bases(theirs, ours).unwrap().1;
        [attack, defence]
    };
    let open = strengths(&game);
    let campus = Some(crate::name!("campus"));
    set(&mut game, &[OURS, THEIRS], |tile| tile.district = campus);
    assert_eq!(strengths(&game), open.map(|strength| strength + 10.0));
    set(&mut game, &[OURS, THEIRS], |tile| tile.pillaged = true);
    assert_eq!(strengths(&game), open);
}

fn lapsed_ally(game: &mut Game, _: u32, _: [u32; 2]) {
    allied(game, &[7], game.turn);
}

/// Two more of seat 0's units beside ours. They stand behind it, so they
/// flank nothing, and no Support is unlocked.
fn two_more(game: &mut Game, kind: &str) -> [u32; 2] {
    let behind = [(3, 4), (4, 5)];
    behind.map(|at| {
        assert_eq!(game.wdist(at, OURS), 1);
        game.spawn_test_unit(kind, 0, at)
    })
}

fn two_beside(game: &mut Game, _: u32, _: [u32; 2]) {
    two_more(game, "warrior");
}

fn two_levied(game: &mut Game, _: u32, _: [u32; 2]) {
    for uid in two_more(game, "warrior") {
        game.units.get_mut(&uid).unwrap().levied_from = Some(1);
    }
}

fn two_llaneros(game: &mut Game, _: u32, _: [u32; 2]) {
    two_more(game, "llanero");
}

fn in_formation(game: &mut Game, ours: u32, _: [u32; 2]) {
    let escorted = game.spawn_test_unit("settler", 0, OURS);
    game.units.get_mut(&ours).unwrap().linked_to = Some(escorted);
}

fn park(game: &mut Game, off: i32, own: bool) {
    owning_off(game, off);
    let land: Vec<Pos> = game
        .map
        .tiles
        .values()
        .filter(|tile| game.tile_owner(tile.pos) == Some(0))
        .map(|tile| tile.pos)
        .collect();
    set(game, &land, |tile| {
        tile.improvement = Some("national_park".into());
        if !own {
            tile.owner_city = None;
        }
    });
}

fn park_two_off(game: &mut Game, _: u32, _: [u32; 2]) {
    park(game, 2, false);
}

fn own_park_two_off(game: &mut Game, _: u32, _: [u32; 2]) {
    park(game, 2, true);
}

fn park_three_off(game: &mut Game, _: u32, _: [u32; 2]) {
    park(game, 3, true);
}

fn commander(game: &mut Game, leads: Leads, pos: Pos) {
    let commander = GreatCommander {
        owner: 0,
        pos,
        leads,
        unit: None,
        person: None,
    };
    Arc::make_mut(&mut game.great_commanders).push(commander);
}

fn general_on_it(game: &mut Game, _: u32, _: [u32; 2]) {
    commander(game, Leads::Land(1), OURS);
}

fn general_behind(game: &mut Game, _: u32, _: [u32; 2]) {
    commander(game, Leads::Land(1), BESIDE);
}

fn general_two_off(game: &mut Game, _: u32, _: [u32; 2]) {
    commander(game, Leads::Land(1), TWO_OFF);
}

#[cfg(any())]
fn league_hetairoi_follow_their_own_general_on_attack_and_defense() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        // Compare the same fights with and without a General behind the unit.
        // A Horseman has the regular General aura but no Hetairoi ability.
        let gain = |kind, at| -> Quotes {
            let read = |with| {
                quotes_under(crate::rules::Rules::base(base), kind, &|g, _, _| {
                    g.base_ruleset = base;
                    if with {
                        commander(g, Leads::Land(1), at);
                    }
                })
            };
            let before = read(false);
            let after = read(true);
            std::array::from_fn(|i| after[i] - before[i])
        };
        for (at, expected) in [(OURS, 5.0), (BESIDE, 5.0), (TWO_OFF, 0.0)] {
            let heavy = gain("hetairoi", at);
            let light = gain("horseman", at);
            let bonus: Quotes = std::array::from_fn(|i| heavy[i] - light[i]);
            assert_eq!(bonus, [expected; 4], "{base:?} at {at:?}");
        }
        let mut g = board_of(3);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let id = g.spawn_test_unit("hetairoi", 0, OURS);
        allied(&mut g, &[2], 100);
        commander(&mut g, Leads::Land(1), OURS);
        Arc::make_mut(&mut g.great_commanders)[0].owner = 2;
        commander(&mut g, Leads::EveryLandUnit, OURS);
        assert_eq!(g.ability_strength(&g.units[&id]), 0.0);
        commander(&mut g, Leads::Land(2), OURS);
        commander(&mut g, Leads::Land(3), BESIDE);
        assert_eq!(g.ability_strength(&g.units[&id]), 5.0);
    }
}

fn comandante_on_it(game: &mut Game, _: u32, _: [u32; 2]) {
    commander(game, Leads::EveryLandUnit, OURS);
}

#[cfg(any())]
fn a_league_cossack_keeps_local_strength_when_striking_out_of_its_own_territory() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let outgoing = if rules.uses_bbg() { 5.0 } else { 0.0 };
        for (place, setup, expected) in [
            (
                "inside",
                own_land_under_it as Setup,
                [outgoing, 5.0, 5.0, outgoing],
            ),
            ("beside", own_land_beside, [5.0; 4]),
            ("outside", own_land_two_off, [0.0; 4]),
        ] {
            let fight = |kind| {
                quotes_under(crate::rules::Rules::base(rules), kind, &|game, id, foes| {
                    game.base_ruleset = rules;
                    setup(game, id, foes);
                })
            };
            let unique = fight("cossack");
            let plain = fight("cavalry");
            let more: Quotes = std::array::from_fn(|i| unique[i] - plain[i]);
            assert_eq!(more, expected, "{rules:?} {place}");
        }
    }
}

#[cfg(any())]
fn a_unique_unit_has_its_ability_where_the_game_gives_it_and_nowhere_else() {
    for &(kind, plain, place, setup, expected) in ROWS {
        let unique = quotes(kind, &setup);
        let stock = quotes(plain, &setup);
        let more: Quotes = std::array::from_fn(|i| unique[i] - stock[i]);
        assert_eq!(more, expected, "{kind}: {place}");
    }
}

#[cfg(any())]
fn a_league_unit_has_the_leagues_amount() {
    let league = crate::rules::Rules::better_balanced_game();
    for &(kind, plain, place, setup, expected) in LEAGUE_ROWS {
        let unique = quotes_under(league.clone(), kind, &setup);
        let stock = quotes_under(league.clone(), plain, &setup);
        let more: Quotes = std::array::from_fn(|i| unique[i] - stock[i]);
        assert_eq!(more, expected, "{kind}: {place}");
    }
}

#[cfg(any())]
fn every_ability_is_a_unit_of_the_rules_and_in_the_table() {
    let rules = crate::rules::Rules::shipped();
    let mut with: Vec<&str> = rules
        .units
        .iter()
        .filter(|(name, _)| UnitAbility::of_kind(name.as_str()).is_some())
        .map(|(name, _)| name.as_str())
        .collect();
    with.sort_unstable();
    let mut rows: Vec<&str> = ROWS.iter().map(|row| row.0).collect();
    // Only an air duel has it: `a_p51_is_better_against_fighters_only`.
    rows.push("p51_mustang");
    // Only with a promotion: `tegh_is_for_a_nihang_that_is_flanked`.
    rows.push("nihang");
    rows.sort_unstable();
    rows.dedup();
    assert_eq!(with, rows);
    for (name, _) in &rules.units {
        assert_eq!(
            UnitPowerTable::get(&rules).ability_of(*name),
            UnitAbility::of_kind(name.as_str()),
            "{}",
            name.as_str()
        );
    }
}

#[cfg(any())]
fn a_plain_unit_has_nothing_from_any_of_it() {
    let mut game = board();
    let warrior = game.spawn_test_unit("warrior", 0, OURS);
    let foe = game.spawn_test_unit("horseman", 1, THEIRS);
    // Every condition at once.
    hills(&mut game, warrior, [foe, foe]);
    woods(&mut game, warrior, [foe, foe]);
    coast(&mut game, warrior, [foe, foe]);
    wounded_foes(&mut game, warrior, [foe, foe]);
    two_allies(&mut game, warrior, [foe, foe]);
    two_levied(&mut game, warrior, [foe, foe]);
    in_formation(&mut game, warrior, [foe, foe]);
    general_on_it(&mut game, warrior, [foe, foe]);
    let unit = &game.units[&warrior];
    let enemy = &game.units[&foe];
    for (what, strength) in [
        ("its own", game.ability_strength(unit)),
        ("the ground", game.ability_ground_strength(unit, THEIRS)),
        ("attacking", game.ability_matchup(unit, enemy, true)),
        ("defending", game.ability_matchup(unit, enemy, false)),
        ("a city", game.ability_against_district(unit)),
        ("struck", game.ability_struck_in_melee(unit)),
        ("a fighter", game.ability_against_fighter(unit)),
        ("an enemy beside", game.enemy_beside_penalty(unit)),
    ] {
        assert_eq!(strength, 0.0, "{what}");
    }
}

#[cfg(any())]
fn the_ground_is_the_tile_under_attack_for_either_side() {
    let on = |tile: Pos| {
        quotes("khevsureti", &move |game: &mut Game, _, _| {
            set(game, &[tile], |tile| tile.hills = true);
        })
    };
    let flat = quotes("khevsureti", &open);
    let gained = |with: Quotes| [with[0] - flat[0], with[3] - flat[3]];
    assert_eq!(gained(on(OURS)), [0.0, 0.0]);
    assert_eq!(gained(on(THEIRS)), [7.0, 0.0]);
    assert_eq!(gained(on(CITY)), [0.0, 7.0]);
    // Struck on Hills it has those, and the 3 any unit has on them.
    let struck = on(OURS);
    assert_eq!([struck[1] - flat[1], struck[2] - flat[2]], [10.0, 10.0]);
    assert_eq!(on(THEIRS)[1..3], flat[1..3]);
}

/// The land of seat 1, which is seat 0's ally here and not its foe.
#[cfg(any())]
fn an_allys_land_and_units_are_friendly_and_another_players_are_not() {
    let mut game = board();
    game.at_war.clear();
    let theirs = game.city_at(CITY).unwrap();
    let raider = game.spawn_test_unit("malon_raider", 0, OURS);
    let conquistador = game.spawn_test_unit("conquistador", 0, OURS);
    let cossack = game.spawn_test_unit("cossack", 0, OURS);
    game.spawn_test_unit("apostle", 1, BESIDE);
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, THEIRS) == 4 && game.wdist(*pos, OURS) > 4)
        .unwrap();
    set(&mut game, &[far], |tile| tile.owner_city = Some(theirs));
    let has = |game: &Game| {
        [
            game.ability_ground_strength(&game.units[&raider], THEIRS),
            game.ability_ground_strength(&game.units[&raider], OURS),
            game.ability_strength(&game.units[&conquistador]),
        ]
    };
    assert_eq!(has(&game), [0.0; 3]);
    allied(&mut game, &[1], 1_000);
    assert_eq!(has(&game), [5.0, 0.0, 10.0]);
    // A Cossack's own territory is its owner's alone.
    set(&mut game, &[THEIRS], |tile| tile.owner_city = Some(theirs));
    assert_eq!(
        game.ability_ground_strength(&game.units[&cossack], THEIRS),
        0.0
    );
}

/// Finest Hour has the Cossack's rule and Global Coalition its own, for a
/// shot as for a blow.
#[cfg(any())]
fn the_two_home_ground_cards_ask_about_different_tiles() {
    let gained = |card: &str, setup: Setup, ally: bool| {
        let with = |held: bool, kind: &str| {
            quotes(kind, &|game: &mut Game, ours, foes| {
                setup(game, ours, foes);
                if held {
                    game.players[0].policies.insert(Name::new(card));
                }
                if ally {
                    let city = game.city_at(CITY).unwrap();
                    set(game, &[THEIRS], |tile| tile.owner_city = Some(city));
                    allied(game, &[1], 1_000);
                }
            })
        };
        ["warrior", "archer", "catapult"].map(|kind| {
            let (held, bare) = (with(true, kind), with(false, kind));
            std::array::from_fn::<f64, 4, _>(|i| held[i] - bare[i])
        })
    };
    for (card, setup, ally, expected) in [
        (
            "finest_hour",
            own_land as Setup,
            false,
            [5.0, 5.0, 5.0, 0.0],
        ),
        (
            "finest_hour",
            own_land_under_it,
            false,
            [0.0, 5.0, 5.0, 0.0],
        ),
        ("finest_hour", own_land_under_the_foe, false, [5.0; 4]),
        ("finest_hour", own_land_beside, false, [5.0; 4]),
        ("finest_hour", own_land_two_off, false, [0.0; 4]),
        ("finest_hour", open, true, [0.0; 4]),
        (
            "future_counter_domination",
            own_land,
            false,
            [7.0, 7.0, 7.0, 0.0],
        ),
        (
            "future_counter_domination",
            own_land_under_it,
            false,
            [0.0, 7.0, 7.0, 0.0],
        ),
        (
            "future_counter_domination",
            own_land_under_the_foe,
            false,
            [7.0, 0.0, 0.0, 0.0],
        ),
        (
            "future_counter_domination",
            own_land_beside,
            false,
            [0.0; 4],
        ),
        // An ally's land is friendly, its City Center too.
        (
            "future_counter_domination",
            open,
            true,
            [7.0, 0.0, 0.0, 7.0],
        ),
    ] {
        assert_eq!(gained(card, setup, ally), [expected; 3], "{card}");
    }
}

#[cfg(any())]
fn an_allys_balloon_spots_for_a_siege_gun() {
    let mut game = board();
    let gun = game.spawn_test_unit("bombard", 0, OURS);
    let range = game.unit_attack_range(gun);
    game.spawn_test_unit("observation_balloon", 1, BESIDE);
    assert_eq!(game.unit_attack_range(gun), range);
    game.at_war.clear();
    allied(&mut game, &[1], 1_000);
    assert_eq!(game.unit_attack_range(gun), range + 1);
}

/// A unit at sea has its era's Strength for its own, and its ability as on land.
#[cfg(any())]
fn a_unit_caught_at_sea_keeps_its_ability() {
    for (kind, setup, gains) in [
        ("sabum_kibittum", horseman as Setup, 17.0),
        ("berserker", open, -5.0),
        ("carolean", some_movement, 7.5),
        ("redcoat", abroad, 10.0),
        ("cossack", own_land, 5.0),
    ] {
        let mut game = board();
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let foe = game.spawn_test_unit("galley", 1, THEIRS);
        let shooter = game.spawn_test_unit("archer", 1, SHOOTER);
        game.units.get_mut(&ours).unwrap().moves_left = 0.0;
        set(&mut game, &[OURS], |tile| tile.terrain = "coast".into());
        let stock = {
            let mut game = game.clone();
            game.units.get_mut(&ours).unwrap().kind = "warrior".into();
            setup(&mut game, ours, [foe, shooter]);
            game.melee_exchange_strengths(foe, ours).unwrap().1
        };
        setup(&mut game, ours, [foe, shooter]);
        assert_eq!(
            game.melee_exchange_strengths(foe, ours).unwrap().1 - stock,
            gains,
            "{kind}"
        );
    }
}

#[cfg(any())]
fn an_enemys_varu_and_toa_each_take_five_from_the_units_beside_them() {
    let mut game = board();
    let warrior = game.spawn_test_unit("warrior", 0, OURS);
    let penalty = |game: &Game| game.enemy_beside_penalty(&game.units[&warrior]);
    // Where no seat is the Maori or India, nobody has looked.
    game.spawn_test_unit("toa", 1, THEIRS);
    assert_eq!(penalty(&game), 0.0);
    game.players[1].civ = "Maori".into();
    assert_eq!(penalty(&game), 5.0);
    game.spawn_test_unit("toa", 1, (3, 4));
    assert_eq!(penalty(&game), 5.0);
    game.spawn_test_unit("varu", 1, (4, 5));
    assert_eq!(penalty(&game), 10.0);
    // The league's rules mod has 3 for each.
    game.rules = crate::rules::Rules::better_balanced_game();
    assert_eq!(penalty(&game), 6.0);
    game.at_war.remove(&(0, 1));
    assert_eq!(penalty(&game), 0.0);

    // It is in every exchange, whichever side the weakened unit is on.
    let weakened = |civ: &'static str| {
        quotes("warrior", &move |game: &mut Game, _, _| {
            game.players[1].civ = civ.into();
            game.spawn_test_unit("toa", 1, BESIDE);
        })
    };
    let (without, with) = (weakened("Rome"), weakened("Maori"));
    let lost: Quotes = std::array::from_fn(|i| with[i] - without[i]);
    assert_eq!(lost, [-5.0; 4]);
}

/// `NIHANG_FLANKED_BONUS`: two fighting units of other players beside it, at
/// war with it or not. Its own side's units beside its target are Flanking.
#[cfg(any())]
fn tegh_is_for_a_nihang_that_is_flanked() {
    let more = |beside: &'static [(&'static str, usize)]| {
        let with = |promoted: bool| {
            quotes("nihang", &move |game: &mut Game, ours, _| {
                if promoted {
                    let nihang = game.units.get_mut(&ours).unwrap();
                    nihang.promotions.insert(crate::name!("tegh"));
                }
                let mut free = game.nbrs(OURS).into_iter().filter(|pos| *pos != THEIRS);
                for (kind, owner) in beside {
                    let pos = free.next().unwrap();
                    game.spawn_test_unit(kind, *owner, pos);
                }
            })
        };
        let (tegh, none) = (with(true), with(false));
        let more: Quotes = std::array::from_fn(|i| tegh[i] - none[i]);
        more
    };
    // The foe on the next tile is one.
    assert_eq!(more(&[]), [0.0; 4]);
    assert_eq!(more(&[("warrior", 1)]), [7.0; 4]);
    assert_eq!(more(&[("warrior", 1), ("archer", 1)]), [7.0; 4]);
    assert_eq!(more(&[("builder", 1)]), [0.0; 4]);
    assert_eq!(more(&[("warrior", 0), ("warrior", 0)]), [0.0; 4]);

    let mut game = board();
    let nihang = game.spawn_test_unit("nihang", 0, OURS);
    let unit = game.units.get_mut(&nihang).unwrap();
    unit.promotions.insert(crate::name!("tegh"));
    game.spawn_test_unit("warrior", 1, THEIRS);
    game.spawn_test_unit("warrior", 1, (3, 4));
    game.at_war.remove(&(0, 1));
    assert_eq!(game.ability_strength(&game.units[&nihang]), 7.0);
}

#[cfg(any())]
fn a_p51_is_better_against_fighters_only() {
    let mut game = board();
    let mustang = game.spawn_test_unit("p51_mustang", 0, OURS);
    let fighter = game.spawn_test_unit("fighter", 1, THEIRS);
    let bomber = game.spawn_test_unit("bomber", 1, SHOOTER);
    let against =
        |ours: u32, theirs: u32| game.air_matchup_bonus(&game.units[&ours], &game.units[&theirs]);
    assert_eq!(against(mustang, fighter), 5.0);
    assert_eq!(against(mustang, bomber), 0.0);
    assert_eq!(against(fighter, mustang), 0.0);
}

#[cfg(any())]
fn a_carolean_strikes_with_the_movement_it_had_before_the_blow() {
    let mut game = board();
    let ours = game.spawn_test_unit("carolean", 0, OURS);
    let foe = game.spawn_test_unit("infantry", 1, THEIRS);
    game.current = 0;
    let (attack, defence) = game.melee_exchange_strengths(ours, foe).unwrap();
    assert_eq!(attack, 55.0 + 9.0);
    let blow = damage(
        attack,
        defence,
        &game.rules.parameters,
        &mut game.rng.clone(),
    );
    let target = THEIRS;
    game.apply(0, &Action::Attack { unit: ours, target })
        .unwrap();
    assert_eq!(game.units[&foe].hp, 100 - blow);
    assert_eq!(game.units[&ours].moves_left, 0.0);
    // And has none of it to be struck back with.
    let (_, struck) = game.melee_exchange_strengths(foe, ours).unwrap();
    let unhurt = struck + crate::game::wounded_penalty(game.units[&ours].hp);
    assert!((unhurt - 55.0).abs() < 1e-9, "{unhurt}");
}

#[cfg(any())]
fn a_wounded_samurai_fights_as_a_whole_one() {
    let attack = |kind: &str, hp: i32, policy: Option<&str>| {
        let mut game = board();
        game.players[0].policies.extend(policy.map(Name::new));
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let foe = game.spawn_test_unit("warrior", 1, THEIRS);
        game.units.get_mut(&ours).unwrap().hp = hp;
        (
            game.melee_exchange_strengths(ours, foe).unwrap().0,
            game.melee_exchange_strengths(foe, ours).unwrap().1,
        )
    };
    assert_eq!(attack("samurai", 100, None), (48.0, 48.0));
    assert_eq!(attack("samurai", 40, None), (48.0, 48.0));
    let wounds = crate::game::wounded_penalty(40);
    assert_eq!(
        attack("man_at_arms", 40, None),
        (45.0 - wounds, 45.0 - wounds)
    );
    // National Identity halves the penalty, and there is none to halve.
    let card = Some("national_identity");
    let half = 45.0 - wounds / 2.0;
    assert_eq!(attack("man_at_arms", 40, card), (half, half));
    assert_eq!(attack("samurai", 40, card), (48.0, 48.0));
}

#[cfg(any())]
fn impi_flank_twice_as_well_and_hypaspists_support_half_as_well_again() {
    let mut game = board();
    for player in game.players.iter_mut() {
        player.civics.insert(crate::name!("military_tradition"));
    }
    let ours = game.spawn_test_unit("pikeman", 0, OURS);
    game.spawn_test_unit("warrior", 1, THEIRS);
    let behind = game
        .nbrs(THEIRS)
        .into_iter()
        .find(|pos| *pos != OURS && game.wdist(*pos, OURS) == 1)
        .unwrap();
    game.spawn_test_unit("warrior", 0, behind);
    let mut as_kind = |kind: &str| {
        game.units.get_mut(&ours).unwrap().kind = kind.into();
        (
            game.flanking_bonus(ours, THEIRS),
            game.support_bonus(&game.units[&ours]),
        )
    };
    assert_eq!(as_kind("pikeman"), (2.0, 2.0));
    assert_eq!(as_kind("impi"), (4.0, 2.0));
    assert_eq!(as_kind("hypaspist"), (2.0, 3.0));
    // `Percent` adds to a promotion's: Square is another 100.
    game.units.get_mut(&ours).unwrap().kind = "hypaspist".into();
    game.units
        .get_mut(&ours)
        .unwrap()
        .promotions
        .insert("square".into());
    assert_eq!(game.support_bonus(&game.units[&ours]), 5.0);
}

#[cfg(any())]
fn impi_and_p51s_learn_faster() {
    let mut game = board();
    for (kind, learns) in [
        ("pikeman", 100),
        ("impi", 125),
        ("fighter", 100),
        ("p51_mustang", 150),
    ] {
        let uid = game.spawn_test_unit(kind, 0, OURS);
        assert_eq!(game.modified_xp(uid, 100.0), learns, "{kind}");
        game.remove_unit(uid);
    }
}

fn each_league_and_stock(check: impl Fn(&mut Game, bool)) {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = board();
        game.base_ruleset = rules;
        game.rules = crate::rules::Rules::base(rules);
        check(&mut game, rules.uses_bbg());
    }
}

#[cfg(any())]
fn league_oromo_hills_change_the_allowance_and_fight_but_cost_a_full_step() {
    each_league_and_stock(|game, league| {
        game.players[0].civ = "Ethiopia".into();
        set(game, &[THEIRS], |tile| tile.hills = true);
        let id = game.spawn_test_unit("oromo_cavalry", 0, OURS);
        assert_eq!(
            game.unit_step_cost(id, OURS, THEIRS),
            if league { 2.0 } else { 1.0 }
        );
        assert_eq!(game.unit_max_moves_at(id, OURS), 5.0);
        assert_eq!(
            game.unit_max_moves_at(id, THEIRS),
            if league { 6.0 } else { 5.0 }
        );
        let unit = &game.units[&id];
        assert_eq!(game.ability_ground_strength(unit, OURS), 0.0);
        assert_eq!(
            game.ability_ground_strength(unit, THEIRS),
            if league { 4.0 } else { 0.0 }
        );
        // Menelik's old all-unit bonus must not stack with the new Oromo one.
        assert_eq!(
            game.rules.abilities.menelik_hills_combat,
            if league { 0.0 } else { 4.0 }
        );
    });
}

#[cfg(any())]
fn league_okihtcitaw_keeps_its_promotion_and_compares_melee_strength_on_both_sides() {
    each_league_and_stock(|game, league| {
        let scout = game.spawn_unit("okihtcitaw", 0, OURS);
        assert!(game.promotion_pending(scout));
        for (kind, stronger) in [
            ("okihtcitaw", false),
            ("archer", false),
            ("swordsman", true),
        ] {
            let foe = game.spawn_test_unit(kind, 1, THEIRS);
            for attacking in [false, true] {
                assert_eq!(
                    game.ability_matchup(&game.units[&scout], &game.units[&foe], attacking),
                    if league && stronger { 5.0 } else { 0.0 },
                    "{kind}"
                );
            }
            game.remove_unit(foe);
        }
    });
}

#[cfg(any())]
fn league_war_cart_shares_its_allowance_and_singles_out_barbarians() {
    each_league_and_stock(|game, league| {
        let cart = game.spawn_unit("war_cart", 0, OURS);
        let civilian = game.spawn_unit("builder", 0, OURS);
        let warrior = game.spawn_unit("warrior", 1, THEIRS);
        let moves = game.unit_max_moves(cart);
        assert!(moves > game.unit_max_moves(civilian));
        game.apply(
            0,
            &Action::LinkUnits {
                unit: cart,
                with: civilian,
            },
        )
        .unwrap();
        assert_eq!(
            game.unit_max_moves(civilian),
            if league { moves } else { 2.0 }
        );
        for barbarian in [false, true] {
            game.players[1].is_barbarian = barbarian;
            for attacking in [false, true] {
                assert_eq!(
                    game.ability_matchup(&game.units[&cart], &game.units[&warrior], attacking),
                    if league && barbarian { 4.0 } else { 0.0 },
                );
            }
        }
    });
}

#[cfg(any())]
fn only_the_league_corsair_can_cross_ocean_without_research() {
    each_league_and_stock(|game, league| {
        set(game, &[OURS, THEIRS], |tile| tile.terrain = "coast".into());
        set(game, &[BESIDE], |tile| tile.terrain = "ocean".into());
        let corsair = game.spawn_unit("barbary_corsair", 0, OURS);
        let privateer = game.spawn_unit("privateer", 0, THEIRS);
        assert!(game.unit_can_traverse(corsair, THEIRS));
        assert_eq!(game.unit_can_traverse(corsair, BESIDE), league);
        assert!(!game.unit_can_traverse(privateer, BESIDE));
    });
}

#[cfg(any())]
fn the_league_raider_replaces_the_courser_and_trades_its_two_bonuses() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = board();
        game.base_ruleset = rules;
        game.rules = crate::rules::Rules::base(rules);
        game.players[0].civ = "Mapuche".into();
        owning(&mut game, &[OURS]);
        let league = rules.uses_bbg();
        let horse = crate::name!("horseman");
        let courser = crate::name!("courser");
        let raider = crate::name!("malon_raider");
        let upgrade = if league { raider } else { courser };
        assert_eq!(game.player_unit_replacement(0, courser), upgrade);
        assert_eq!(game.player_unit_replacement(1, courser), courser);
        assert_eq!(game.unit_upgrade_target(0, horse), None);
        game.players[0].techs.insert(crate::name!("castles"));
        assert_eq!(game.unit_upgrade_target(0, horse), Some(upgrade));
        let id = game.spawn_unit("malon_raider", 0, OURS);
        assert_eq!(game.promotion_pending(id), league);
        let unit = &game.units[&id];
        assert_eq!(
            game.ability_ground_strength(unit, THEIRS),
            if league { 0. } else { 5. }
        );
        assert_eq!(game.pillage_price(unit), if league { 3. } else { 1. });
        game.units
            .get_mut(&id)
            .unwrap()
            .promotions
            .insert(crate::name!("depredation"));
        assert_eq!(game.pillage_price(&game.units[&id]), 1.);
    }
}

#[cfg(any())]
fn the_league_raider_is_quicker_on_flat_ground_even_in_woods() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = board();
        game.base_ruleset = rules;
        game.rules = crate::rules::Rules::base(rules);
        game.players[0].civ = "Mapuche".into();
        let id = game.spawn_unit("malon_raider", 0, OURS);
        let flat = if rules.uses_bbg() { 6. } else { 4. };
        let hills = if rules.uses_bbg() { 5. } else { 4. };
        assert_eq!(game.unit_turn_moves_model(id), flat);
        set(&mut game, &[OURS], |tile| {
            tile.feature = Some(crate::name!("forest"))
        });
        assert_eq!(game.unit_turn_moves_model(id), flat);
        set(&mut game, &[OURS], |tile| tile.hills = true);
        assert_eq!(game.unit_turn_moves_model(id), hills);
        assert_eq!(game.unit_max_moves_at(id, THEIRS), flat);
        let plain = game.spawn_unit("courser", 1, THEIRS);
        assert_eq!(game.unit_turn_moves_model(plain), 5.);
    }
}

#[cfg(any())]
fn four_units_arrive_with_a_promotion_to_choose() {
    let mut game = board();
    for (kind, waiting) in [
        ("okihtcitaw", true),
        ("nau", true),
        ("janissary", true),
        ("hetairoi", true),
        ("scout", false),
        ("caravel", false),
        ("musketman", false),
        ("horseman", false),
    ] {
        let uid = game.spawn_test_unit(kind, 0, OURS);
        assert_eq!(game.promotion_pending(uid), waiting, "{kind}");
        assert_eq!(game.units[&uid].level, 1, "{kind}");
        game.remove_unit(uid);
    }
}

#[cfg(any())]
fn cossacks_and_voi_chien_may_move_after_they_attack() {
    for (kind, moves_on) in [
        ("cossack", true),
        ("cavalry", false),
        ("voi_chien", true),
        ("crossbowman", false),
    ] {
        let mut game = board();
        let ours = game.spawn_test_unit(kind, 0, OURS);
        game.spawn_test_unit("infantry", 1, THEIRS);
        game.current = 0;
        let (unit, target) = (ours, THEIRS);
        let order = if game.rules.units[kind].ranged_strength > 0.0 {
            Action::Ranged { unit, target }
        } else {
            Action::Attack { unit, target }
        };
        game.apply(0, &order).unwrap();
        assert_eq!(game.units[&ours].moves_left > 0.0, moves_on, "{kind}");
        assert_eq!(game.can_move_step(ours, BESIDE, true), moves_on, "{kind}");
        // One attack a turn all the same.
        assert!(game.apply(0, &order).is_err(), "{kind}");
    }
}

#[cfg(any())]
fn a_mamluk_heals_whatever_it_did() {
    for (kind, heals) in [("mamluk", true), ("knight", false)] {
        let mut game = board();
        game.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 1.0);
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let unit = game.units.get_mut(&ours).unwrap();
        unit.hp = 50;
        unit.moved = true;
        unit.acted = true;
        unit.attacks_left = 0;
        game.begin_turn(0);
        assert_eq!(game.units[&ours].hp > 50, heals, "{kind}");
    }
}

#[cfg(any())]
fn a_mamluk_still_needs_iron_to_heal() {
    // Two Mamluks on a Gathering Storm board stayed wounded at zero Iron.
    // One shared Iron restored both, even the one that moved.
    let mut game = board();
    let iron = crate::name!("iron");
    let resting = game.spawn_test_unit("mamluk", 0, OURS);
    let moving = game.spawn_test_unit("mamluk", 0, BESIDE);
    game.units.get_mut(&resting).unwrap().hp = 35;
    game.units.get_mut(&moving).unwrap().hp = 58;
    for stock in [0.0, 1.0] {
        game.players[0].strategic_resources.insert(iron, stock);
        game.units.get_mut(&resting).unwrap().acted = false;
        let unit = game.units.get_mut(&moving).unwrap();
        unit.acted = true;
        unit.moved = true;
        game.begin_turn(0);
        assert_eq!(game.units[&resting].hp > 35, stock > 0.0);
        assert_eq!(game.units[&moving].hp > 58, stock > 0.0);
        assert_eq!(game.strategic_stockpile(0, iron), stock);
    }
}

#[cfg(any())]
fn a_mandekalu_is_paid_for_a_kill_and_a_rough_rider_on_its_own_continent() {
    let kill = |kind: &str, setup: Setup| {
        let mut game = board();
        let ours = game.spawn_test_unit(kind, 0, OURS);
        let foe = game.spawn_test_unit("warrior", 1, THEIRS);
        setup(&mut game, ours, [foe, foe]);
        let before = (game.players[0].gold, game.players[0].civic_overflow);
        let (attacker, defeated) = (game.units[&ours].clone(), game.units[&foe].clone());
        game.kill_rewards(&attacker, &defeated);
        (
            game.players[0].gold - before.0,
            game.players[0].civic_overflow - before.1,
        )
    };
    // A Warrior's Combat Strength is 20.
    assert_eq!(kill("mandekalu_cavalry", open), (20.0, 0.0));
    assert_eq!(kill("knight", open), (0.0, 0.0));
    assert_eq!(kill("rough_rider", at_home), (0.0, 10.0));
    assert_eq!(kill("rough_rider", abroad), (0.0, 0.0));
    assert_eq!(kill("cuirassier", at_home), (0.0, 0.0));
}

#[cfg(any())]
fn hills_cost_a_khevsureti_one_movement() {
    let mut game = board();
    set(&mut game, &[THEIRS], |tile| tile.hills = true);
    for (kind, cost) in [("khevsureti", 1.0), ("man_at_arms", 2.0)] {
        let uid = game.spawn_test_unit(kind, 0, OURS);
        assert_eq!(game.unit_step_cost(uid, OURS, THEIRS), cost, "{kind}");
        game.remove_unit(uid);
    }
}

/// `TWILIGHT_VALOR_ATTACK_BONUS`: 5 for the attacker of six classes, against a
/// unit and a city alike, and nothing for a unit that is struck.
#[cfg(any())]
fn twilight_valor_arms_the_attacker_and_not_the_defender() {
    fn valor(game: &mut Game, _: u32, _: [u32; 2]) {
        game.players[0].age = "dark".to_string();
        game.players[0]
            .policies
            .insert(crate::name!("twilight_valor"));
    }
    for (kind, attack) in [
        ("warrior", 5.0),
        ("spearman", 5.0),
        ("horseman", 5.0),
        ("knight", 5.0),
        ("galley", 5.0),
        ("scout", 5.0),
        // It shoots, and `CLASS_RECON` is among the six.
        ("skirmisher", 5.0),
        ("nihang", 5.0),
        // Heavy Cavalry by its promotions, but it carries none of the six tags.
        ("war_cart", 0.0),
        ("archer", 0.0),
        ("catapult", 0.0),
    ] {
        let (without, with) = (quotes(kind, &open), quotes(kind, &valor));
        let gained: Vec<f64> = (0..4).map(|i| with[i] - without[i]).collect();
        assert_eq!(gained, [attack, 0.0, 0.0, attack], "{kind}");
    }
}

/// A unit whose strength is worked out here says so on its Civilopedia page,
/// and one its civilization's other leaders do not train names its leader.
#[cfg(any())]
fn the_civilopedia_says_what_every_unit_fights_with() {
    let rules = Rules::shipped();
    let pages = crate::pedia::entries(&rules);
    let facts = |unit: &str, label: &str| -> Vec<String> {
        let key = format!("units/{unit}");
        let page = pages.iter().find(|page| page.key == key).unwrap();
        let known = page.facts.iter().filter(|(known, _)| known == label);
        known.map(|(_, words)| words.clone()).collect()
    };
    for unit in rules.units.keys() {
        if UnitAbility::of_kind(unit).is_some() {
            let said = facts(unit, "Effect");
            let strength = |words: &String| {
                words.starts_with(['+', '-']) && words.contains(" Combat Strength ")
            };
            assert!(said.iter().any(strength), "{unit}: {said:?}");
        }
        let mut led = crate::game::LEADER_UNITS.iter();
        let led = led.any(|row| row.unit == unit.as_str());
        let owner = facts(unit, "Unique to").concat();
        assert_eq!(owner.contains("In Civ 6, only under "), led, "{unit}");
    }
}
