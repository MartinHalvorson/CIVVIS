use super::*;

const HOME: Pos = (8, 12);

/// A level grass world. Player 0 plays `civ`, as `leader` where one is named,
/// from a city at `HOME`, beside one city-state six Envoys strong for them.
/// Nobody else is near and nobody has a unit.
fn seat(civ: &str, leader: Option<&str>) -> (Game, u32, usize) {
    let mut g = Game::new_full(2, 60, 24, 94_911, 200, 1, false);
    let units: Vec<u32> = g.units.keys().copied().collect();
    for unit in units {
        g.remove_unit(unit);
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let minor = g.players.iter().position(|p| p.is_city_state()).unwrap();
    let state = g.player_city_ids(minor)[0];
    for pos in everywhere {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
        if tile.owner_city != Some(state) {
            tile.district = None;
        }
    }
    g.map.clear_rivers();
    play_as(&mut g, civ, leader);
    let home = g.place_city(0, HOME, None);
    g.players[0].envoys = vec![(minor, 6)];
    g.players[0].gold = 10_000.0;
    (g, home, minor)
}

fn play_as(g: &mut Game, civ: &str, leader: Option<&str>) {
    g.players[0].civ = civ.to_string();
    let observed = &mut Arc::make_mut(&mut g.host).observed_leader_types;
    match leader {
        Some(leader) => Arc::make_mut(observed).insert(0, leader.to_string()),
        None => Arc::make_mut(observed).remove(&0),
    };
}

fn beside(g: &Game, pos: Pos) -> Pos {
    g.nbrs(pos)
        .into_iter()
        .find(|at| g.city_at(*at).is_none() && g.unit_ids_at(*at).is_empty())
        .unwrap()
}

/// Faith and Culture a killed Man-at-Arms pays player 0.
fn a_kill_pays(civ: &str, leader: Option<&str>) -> (f64, f64) {
    let (mut g, ..) = seat(civ, leader);
    let at = beside(&g, HOME);
    let killer = g.spawn_unit("warrior", 0, at);
    let killer = g.units[&killer].clone();
    let mut dead = killer.clone();
    dead.owner = 1;
    dead.kind = crate::name!("man_at_arms");
    let before = (g.players[0].faith, g.players[0].civic_overflow);
    g.kill_rewards(&killer, &dead);
    let paid = g.one_time_yield(22.5);
    assert!(paid > 0.0);
    (
        (g.players[0].faith - before.0) / paid,
        (g.players[0].civic_overflow - before.1) / paid,
    )
}

#[cfg(any())]
fn a_kill_pays_tamar_faith_and_gorgo_culture() {
    assert_eq!(a_kill_pays("Georgia", None), (1.0, 0.0));
    assert_eq!(a_kill_pays("Greece", Some("LEADER_GORGO")), (0.0, 1.0));
    assert_eq!(a_kill_pays("Greece", None), (0.0, 0.0));
    assert_eq!(a_kill_pays("Rome", None), (0.0, 0.0));
}

/// By the league's rules Tamar has all of the 45 and Alexander 40% of it.
#[cfg(any())]
fn a_kill_pays_more_in_the_league() {
    for (civ, faith, science) in [("Georgia", 45.0, 0.0), ("Macedon", 0.0, 18.0)] {
        let (mut g, ..) = seat(civ, None);
        let abilities = &mut g.edit_rules().abilities;
        abilities.trait_leader_faith_kills = 100.0;
        abilities.bbg_science_on_kills = 40.0;
        let before = (g.players[0].faith, g.players[0].research_overflow);
        g.pay_leader_for_a_kill(0, 45.0);
        let paid = (g.players[0].faith, g.players[0].research_overflow);
        assert_eq!(paid.0 - before.0, g.one_time_yield(faith), "{civ}");
        assert_eq!(paid.1 - before.1, g.one_time_yield(science), "{civ}");
    }
}

#[cfg(any())]
fn league_tamar_earns_one_faith_per_active_envoy_without_needing_a_religion() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, _, minor) = seat("Georgia", None);
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        let income = if rules.uses_bbg() { 6.0 } else { 0.0 };
        assert_eq!(g.player_policy_yields(0).faith, income);
        play_as(&mut g, "Georgia", Some("LEADER_TRAJAN"));
        assert_eq!(g.player_policy_yields(0).faith, 0.0);
        play_as(&mut g, "Georgia", Some("LEADER_TAMAR"));
        g.players[0]
            .counters
            .insert("emergency_gold_per_envoy".into(), 1);
        let paid = g.player_policy_yields(0);
        assert_eq!((paid.gold, paid.faith), (6.0, income));
        g.players[minor].alive = false;
        assert_eq!(g.player_policy_yields(0), Yields::default());
    }
}

#[cfg(any())]
fn a_levy_brings_the_raven_king_two_envoys() {
    for (civ, envoys) in [("Hungary", 8), ("Rome", 6)] {
        let (mut g, _, minor) = seat(civ, None);
        let at = beside(&g, g.cities[&g.player_city_ids(minor)[0]].pos);
        let hired = g.spawn_unit("warrior", minor, at);
        g.do_levy_military(0, minor).unwrap();
        assert_eq!(g.units[&hired].owner, 0);
        assert_eq!(g.envoys_at(0, minor), envoys, "{civ}");
    }
}

#[cfg(any())]
fn the_raven_king_upgrades_what_he_levied_for_a_quarter() {
    let bill = |civ: &str, levied: bool, card: Option<&str>| {
        let (mut g, _, minor) = seat(civ, None);
        if let Some(card) = card {
            g.players[0].policies.insert(Name::new(card));
        }
        let at = beside(&g, HOME);
        let unit = g.spawn_unit("warrior", 0, at);
        g.units.get_mut(&unit).unwrap().levied_from = levied.then_some(minor);
        g.unit_upgrade_bill(&g.units[&unit], crate::name!("swordsman"))
            .unwrap()
    };
    let (gold, iron) = bill("Hungary", false, None);
    assert_eq!(bill("Egypt", true, None), (gold, iron));
    let quarter = |gold: f64| (gold / 4.0 / 5.0).floor() * 5.0;
    let (levied_gold, levied_iron) = bill("Hungary", true, None);
    // The full price was itself rounded down to a multiple of 5.
    assert!((levied_gold - quarter(gold)).abs() <= 5.0, "{levied_gold}");
    assert!(iron > 0.0);
    assert_eq!(levied_iron, (iron / 4.0).floor());
    // A card's half comes off first, and the quarter is of what it left.
    let (carded, _) = bill("Hungary", false, Some("professional_army"));
    assert!(carded < gold);
    let (both, _) = bill("Hungary", true, Some("professional_army"));
    assert!(
        both > 0.0 && (both - quarter(carded)).abs() <= 5.0,
        "{both}"
    );
}

#[cfg(any())]
fn philips_inquisitors_have_a_fourth_charge_and_leave_no_heresy() {
    for (civ, charges, left) in [("Spain", 4, 0.0), ("Rome", 3, 100.0)] {
        let (mut g, home, _) = seat(civ, None);
        g.players[0].religion = Some("Ours".to_string());
        let pressure = &mut g.cities.get_mut(&home).unwrap().pressure;
        pressure.insert("Rival".to_string(), 400.0);
        let inquisitor = g.spawn_unit("inquisitor", 0, HOME);
        assert_eq!(g.units[&inquisitor].charges, charges, "{civ}");
        g.units.get_mut(&inquisitor).unwrap().religion = Some("Ours".to_string());
        g.do_remove_heresy(0, inquisitor).unwrap();
        assert_eq!(g.cities[&home].pressure["Rival"], left, "{civ}");
        assert_eq!(g.cities[&home].pressure["Ours"], 150.0, "{civ}");
    }
}

#[cfg(any())]
fn an_inquisitor_has_the_charges_every_religious_unit_is_given() {
    let (mut g, home, _) = seat("Rome", None);
    let charges = |g: &mut Game| {
        let unit = g.spawn_unit("inquisitor", 0, HOME);
        let charges = g.units[&unit].charges;
        g.remove_unit(unit);
        charges
    };
    assert_eq!(charges(&mut g), 3);
    let holy_site = beside(&g, HOME);
    g.map.tiles.get_mut(&holy_site).unwrap().district = Some(crate::name!("holy_site"));
    let city = g.cities.get_mut(&home).unwrap();
    city.districts.insert(crate::name!("holy_site"), holy_site);
    city.buildings.push(crate::name!("mosque"));
    assert_eq!(charges(&mut g), 4);
    g.players[0].age = "golden".to_string();
    g.players[0]
        .dedications
        .insert("exodus_of_the_evangelists".to_string());
    assert_eq!(charges(&mut g), 6);
}

#[cfg(any())]
fn a_janissary_takes_a_citizen_from_a_city_of_three_that_suleiman_founded() {
    let after = |unit: &str, pop: i32, founder: usize| {
        let (mut g, home, _) = seat("Ottomans", None);
        let city = g.cities.get_mut(&home).unwrap();
        city.pop = pop;
        city.original_owner = founder;
        g.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 100.0);
        let unit = Name::new(unit);
        assert!(g.complete_item(0, home, &Item::Unit { unit }));
        g.cities[&home].pop
    };
    assert_eq!(after("janissary", 6, 0), 5);
    assert_eq!(after("janissary", 3, 0), 2);
    assert_eq!(after("janissary", 2, 0), 2, "a city of two keeps both");
    assert_eq!(after("janissary", 6, 1), 6, "a conquered city");
    assert_eq!(after("warrior", 6, 0), 6);
}

#[cfg(any())]
fn the_maori_start_with_sailing_and_shipbuilding() {
    let (mut g, ..) = seat("Maori", None);
    g.players[0].techs.clear();
    g.players[1].civ = "Rome".to_string();
    g.players[1].techs.clear();
    g.maori_know_the_sea();
    let known: Vec<&str> = g.players[0]
        .techs
        .iter()
        .map(|tech| tech.as_str())
        .collect();
    assert_eq!(known.len(), 2, "{known:?}");
    assert!(known.contains(&"sailing") && known.contains(&"shipbuilding"));
    assert!(g.players[1].techs.is_empty());
}

#[cfg(any())]
fn a_maori_unit_on_a_pa_heals_after_it_has_acted() {
    let healed = |civ: &str, pa: bool, pillaged: bool| {
        let (mut g, ..) = seat(civ, None);
        let at = beside(&g, HOME);
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.improvement = pa.then(|| crate::name!("maori_pa"));
        tile.pillaged = pillaged;
        let unit = g.spawn_unit("warrior", 0, at);
        let unit_state = g.units.get_mut(&unit).unwrap();
        unit_state.hp = 40;
        unit_state.acted = true;
        g.begin_turn(0);
        g.units[&unit].hp > 40
    };
    assert!(healed("Maori", true, false));
    assert!(!healed("Maori", true, true));
    assert!(!healed("Maori", false, false));
    assert!(!healed("Rome", true, false));
}

#[cfg(any())]
fn trajans_cities_have_a_monument_and_caesars_do_not() {
    for (leader, monument) in [
        (None, true),
        (Some("LEADER_TRAJAN"), true),
        (Some("LEADER_JULIUS_CAESAR"), false),
    ] {
        let (mut g, ..) = seat("Rome", leader);
        let city = g.found_city_for(0, (30, 12), None);
        let has = g.cities[&city]
            .buildings
            .contains(&crate::name!("monument"));
        assert_eq!(has, monument, "{leader:?}");
    }
}

#[cfg(any())]
fn only_pericles_is_surrounded_by_glory() {
    let culture = |leader: Option<&str>| {
        let (g, home, _) = seat("Greece", leader);
        g.city_yields(home).culture + g.player_yield_extras(0).culture
    };
    let gorgo = culture(Some("LEADER_GORGO"));
    assert!(gorgo > 0.0);
    for pericles in [None, Some("LEADER_PERICLES")] {
        let share = culture(pericles) / gorgo;
        assert!((share - 1.05).abs() < 1e-9, "{pericles:?} {share}");
    }
}

/// Player 0's home builds `wonder` beside it and a Builder stands on the site,
/// a desert plot where the Pyramids can stand.
fn wonder_site(civ: &str, leader: Option<&str>, wonder: &str) -> (Game, u32, u32, Item) {
    let (mut g, home, _) = seat(civ, leader);
    let pos = beside(&g, HOME);
    g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("desert");
    g.players[0].techs.insert(crate::name!("masonry"));
    let item = Item::Wonder {
        wonder: Name::new(wonder),
        pos,
    };
    g.cities.get_mut(&home).unwrap().queue = vec![item.clone()];
    let builder = g.spawn_unit("builder", 0, pos);
    (g, home, builder, item)
}

#[cfg(any())]
fn qins_builders_pay_for_ancient_and_classical_wonders_alone() {
    for (civ, leader, wonder, pays) in [
        ("China", None, "pyramids", true),
        ("China", Some("LEADER_QIN"), "pyramids", true),
        ("China", Some("LEADER_QIN"), "colosseum", true),
        ("China", Some("LEADER_QIN"), "alhambra", false),
        ("China", Some("LEADER_YONGLE"), "pyramids", false),
        ("Rome", None, "pyramids", false),
    ] {
        let (g, city, unit, _) = wonder_site(civ, leader, wonder);
        let action = Action::ContributeDistrict { unit, city };
        let offered = g.legal_actions(0).contains(&action);
        assert_eq!(offered, pays, "{civ} {leader:?} {wonder}");
    }
}

#[cfg(any())]
fn a_charge_pays_fifteen_percent_and_the_last_one_finishes_the_wonder() {
    let (mut g, city, unit, item) = wonder_site("China", None, "pyramids");
    let action = Action::ContributeDistrict { unit, city };
    let cost = g.item_cost_for_city(0, city, &item);
    let charges = g.units[&unit].charges;
    g.apply(0, &action).unwrap();
    assert!((g.cities[&city].production - cost * 0.15).abs() < 1e-9);
    assert_eq!(g.units[&unit].charges, charges - 1);
    assert!(!g.legal_actions(0).contains(&action), "one charge a turn");

    g.units.get_mut(&unit).unwrap().moves_left = 2.0;
    g.cities.get_mut(&city).unwrap().production = cost - 1.0;
    g.apply(0, &action).unwrap();
    assert!(g.cities[&city]
        .wonders
        .contains_key(&crate::name!("pyramids")));
    assert!((g.cities[&city].production - (cost * 0.15 - 1.0)).abs() < 1e-9);
}

#[cfg(any())]
fn only_qins_builders_have_the_fourth_charge() {
    let charges = |civ: &str, leader: Option<&str>| {
        let (g, ..) = seat(civ, leader);
        g.builder_charges(0)
    };
    let ordinary = charges("Rome", None);
    assert_eq!(charges("China", None), ordinary + 1);
    assert_eq!(charges("China", Some("LEADER_QIN")), ordinary + 1);
    assert_eq!(charges("China", Some("LEADER_WU_ZETIAN")), ordinary);
}
