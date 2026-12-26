#![allow(clippy::all, unused)]
use super::*;
use crate::game::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::io::Write;
use std::string::String;
static CALLS: AtomicU64 = AtomicU64::new(0);
static N: AtomicU64 = AtomicU64::new(0);
static SAID: Mutex<BTreeMap<std::string::String, u64>> = Mutex::new(BTreeMap::new());
struct Dice(u64);
impl Dice {
    fn of(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % n.max(1) }
    fn one_in(&mut self, n: usize) -> bool { self.of(n) == 0 }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T { from[self.of(from.len())] }
}
fn said(k: &str, n: u64) { *SAID.lock().unwrap().entry(k.to_string()).or_default() += n; }
fn number(name: &str, other: u64) -> u64 { std::env::var(name).ok().and_then(|m| m.parse().ok()).unwrap_or(other) }
fn every() -> u64 { static E: OnceLock<u64> = OnceLock::new(); *E.get_or_init(|| number("EVERY", 40)) }
fn shown() -> u64 { static E: OnceLock<u64> = OnceLock::new(); *E.get_or_init(|| number("SHOW", 0)) }
/// Writes the line, or stops where it is not the one that was wanted.
fn line(text: std::string::String) {
    static OUT: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new(); static WANT: OnceLock<Option<Vec<std::string::String>>> = OnceLock::new();
    let n = N.fetch_add(1, Relaxed) as usize;
    if let Some(out) = OUT.get_or_init(|| std::env::var_os("OUT").map(|p| Mutex::new(std::fs::File::create(p).unwrap()))) { writeln!(out.lock().unwrap(), "{text}").unwrap(); }
    if let Some(want) = WANT.get_or_init(|| std::env::var_os("WANT").map(|p| std::fs::read_to_string(p).unwrap().lines().map(|l| l.to_string()).collect())) {
        if want.get(n) != Some(&text) { eprintln!("DIFFER line {} want {:?} got {text:?}", n + 1, want.get(n)); std::process::exit(9); }
    }
}
fn shake(h: &mut Game, d: &mut Dice) -> Option<usize> {
    let league = d.one_in(2) && !h.map.tiles.values().any(|t| t.terrain == "unknown"); if league { h.rules = crate::rules::Rules::better_balanced_game(); }
    let (imps, blds, wons): (Vec<Name>, Vec<Name>, Vec<Name>) = (h.rules.improvements.keys().copied().collect(), h.rules.buildings.keys().copied().collect(), h.rules.wonders.keys().copied().collect());
    let (techs, civics, cards, dists, feats, ress): (Vec<Name>, Vec<Name>, Vec<Name>, Vec<Name>, Vec<Name>, Vec<Name>) = (h.rules.techs.keys().copied().collect(), h.rules.civics.keys().copied().collect(), h.rules.policies.keys().copied().collect(), h.rules.districts.keys().copied().collect(), h.rules.features.keys().copied().collect(), h.rules.resources.keys().copied().collect());
    let pantheons: Vec<String> = h.rules.beliefs.pantheon.keys().map(|k| k.to_string()).collect();
    let governors: Vec<(String, Vec<String>)> = h.rules.governors.iter().map(|(n, s)| (n.to_string(), s.promotions.keys().map(|p| p.to_string()).collect())).collect();
    let seats: Vec<usize> = h.players.iter().filter(|p| !p.is_barbarian && h.cities.values().any(|c| c.owner == p.id)).map(|p| p.id).collect();
    if seats.is_empty() { return None; } let seat = d.pick(&seats);
    if d.of(4) < 3 { h.players[seat].civ = d.pick(&["Gaul", "Mali", "Russia", "Canada", "Inca", "Maori", "Nubia", "Khmer", "Maya", "Korea", "Egypt", "Australia", "Netherlands", "Greece", "Vietnam", "England", "Vietnam", "England"]).to_string(); }
    if h.players[seat].civ == "Egypt" && d.one_in(2) { Arc::make_mut(&mut h.observed_leader_types).insert(seat, "LEADER_CLEOPATRA_ALT".to_string()); }
    let most = d.of(4); for t in &techs { if d.of(4) < most { h.players[seat].techs.insert(*t); } else if d.one_in(3) { h.players[seat].techs.remove(t); } }
    let most = d.of(4); for t in &civics { if d.of(4) < most { h.players[seat].civics.insert(*t); } else if d.one_in(3) { h.players[seat].civics.remove(t); } }
    edit(h, d, league);
    for _ in 0..d.of(7) { h.players[seat].policies.insert(d.pick(&cards)); }
    for card in ["rationalism", "free_market", "grand_opera", "simultaneum", "military_research", "wisselbanken", "market_economy", "caravansaries", "triangular_trade", "third_alternative", "integrated_space_cell", "trade_confederation", "collectivism", "ecommerce", "international_waters", "civil_prestige", "gov_democracy", "urban_planning", "discipline", "ilkum", "colonization"] { let card = Name::new(card); if h.rules.policies.contains_key(&card) && d.one_in(4) { h.players[seat].policies.insert(card); } }
    if d.one_in(12) { h.players[seat].anarchy_turns = 2; }
    let governments: Vec<String> = h.rules.governments.keys().map(|g| g.to_string()).collect(); if d.one_in(2) { h.players[seat].government = Some(governments[d.of(governments.len() as _) as usize].clone()); }
    h.players[seat].age = d.pick(&["golden", "heroic", "dark", "normal"]).to_string();
    if d.one_in(2) { for gift in ["library_science", "university_science", "research_lab_science", "workshop_culture", "factory_production"] { if d.one_in(2) { h.players[seat].counters.insert(format!("great_person:{gift}"), 1 + d.of(3) as i64); } } }
    if d.one_in(2) { let _ = h.attach_modifier_to_player(seat, d.pick(&["trial_library", "trial_all", "trial_monument"])); }
    if d.of(4) < 3 { let p = pantheons[d.of(pantheons.len() as _) as usize].clone(); h.players[seat].pantheon = Some(serde_json::from_value(serde_json::json!(p)).unwrap()); }
    h.world_era = d.of(9);
    if d.one_in(2) { let others: Vec<usize> = h.players.iter().filter(|p| p.id != seat && !p.is_barbarian).map(|p| p.id).collect(); for other in others { if d.one_in(2) { let ally = AllianceState { kind: d.pick(&["research", "economic", "cultural", "religious", "military"]).to_string(), points: 0.0, level: 1 + d.of(3) as i32, ends: h.turn + 20 }; h.players[seat].alliances.insert(other, ally.clone()); h.players[other].alliances.insert(seat, ally); } } }
    let cids: Vec<u32> = h.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect();
    let envoys: Vec<usize> = h.players.iter().filter(|p| p.is_city_state()).map(|p| p.id).collect();
    if !envoys.is_empty() && d.one_in(3) { let m = d.pick(&envoys); h.players[m].civ = "Auckland".to_string(); h.players[seat].envoys.push((m, 9)); }
    if d.one_in(2) { for (who, what) in &governors { if !d.one_in(3) { continue; } let (at, turn) = (d.pick(&cids), h.turn.saturating_sub(if d.one_in(5) { 1 } else { 12 })); let disabled_until = if d.one_in(8) { h.turn + 5 } else { 0 }; let promotions = what.iter().filter(|_| d.one_in(2)).cloned().collect(); h.players[seat].governor_roster.insert(who.to_string(), GovernorState { city: Some(at), assigned_turn: turn, disabled_until, promotions }); } }
    for cid in cids {
        let (land, center): (Vec<Pos>, Pos) = (h.cities[&cid].owned_tiles.clone(), h.cities[&cid].pos); if land.is_empty() { continue; }
        { let c = h.cities.get_mut(&cid).unwrap(); if d.one_in(3) { c.pop = 1 + d.of(26) as i32; }
          for _ in 0..d.of(14) { let b = if d.one_in(2) { d.pick(&blds) } else { Name::new(d.pick(&["water_mill", "lighthouse", "seaport", "zoo", "aquarium", "aquatics_center", "grove", "sanctuary", "marae", "monument", "library", "university", "research_lab", "workshop", "factory", "power_plant", "coal_power_plant", "oil_power_plant", "nuclear_power_plant", "madrasa", "alchemical_society", "gilded_vault", "shipyard", "navigation_school", "military_academy", "renaissance_walls", "electronics_factory", "barracks", "stable", "armory", "basilikoi_paideia", "market", "bank", "stock_exchange", "amphitheater", "art_museum", "broadcast_center", "film_studio", "shrine", "temple", "cathedral", "dar_e_mehr", "pagoda", "stupa", "mosque", "synagogue", "wat", "gurdwara", "meeting_house", "stadium", "food_market", "shopping_mall", "ancestral_hall"])) }; if h_has(&h.rules, b) && !c.buildings.contains(&b) { c.buildings.push(b); if d.one_in(6) { c.pillaged_buildings.insert(b); } } }
          for _ in 0..d.of(4) { let w = if d.one_in(2) { d.pick(&wons) } else { Name::new(d.pick(&["petra", "chichen_itza", "st_basils_cathedral", "ruhr_valley", "mausoleum_at_halicarnassus", "huey_teocalli", "etemenanki", "great_bath"])) }; if h.rules.wonders.contains_key(&w) { c.wonders.insert(w, d.pick(&land)); if d.one_in(7) { c.ruined.insert(w); } } }
          c.loyalty = if d.one_in(2) { 100.0 } else { d.of(100) as f64 }; c.encampment_pillaged = d.one_in(6);
          for b in c.buildings.clone() { if d.one_in(2) { c.building_eras.insert(b, d.of(9) as _); } }
          if d.one_in(2) { let m = &mut c.keepsakes.missed; m.library_science = d.of(2) as _; m.university_science = d.of(3) as _; m.research_lab_science = d.of(2) as _; m.workshop_culture = d.of(2) as _; }
          let hosts: Vec<Name> = c.buildings.iter().filter_map(|b| h.rules.buildings[b].district).collect();
          for _ in 0..d.of(9) { let (t, at) = (if !hosts.is_empty() && !d.one_in(4) { let host = d.pick(&hosts); let kin: Vec<Name> = dists.iter().copied().filter(|t| *t == host || h.rules.district_family_of(*t) == host).collect(); if kin.is_empty() { host } else { d.pick(&kin) } } else { d.pick(&dists) }, d.pick(&land)); if at != center && t != crate::name!("city_center") && !c.districts.contains_key(&t) && !c.districts.iter().any(|(_, p)| *p == at) { c.districts.insert(t, at); } } }
        for (t, at) in h.cities[&cid].districts.clone().iter() { if let Some(tile) = h.map.tiles.get_mut(at) { tile.district = Some(*t); tile.improvement = None; tile.pillaged = d.one_in(7); } }
        for at in &land { if h.city_at(*at).is_some() || h.map.tiles[at].district.is_some() { continue; } let tile = h.map.tiles.get_mut(at).unwrap();
            if d.one_in(3) { tile.terrain = Name::new(d.pick(&["coast", "lake", "tundra", "desert", "grassland", "plains", "ocean", "snow"])); }
            if d.one_in(3) { tile.feature = if d.one_in(5) { None } else if d.one_in(3) { Some(d.pick(&feats)) } else { Some(Name::new(d.pick(&["forest", "reef", "geothermal_fissure", "jungle", "marsh", "oasis", "floodplains", "volcanic_soil", "burnt_forest"]))) }; }
            if d.one_in(3) { tile.resource = if d.one_in(6) { None } else { Some(d.pick(&ress)) }; }
            if d.one_in(2) { tile.improvement = Some(if d.one_in(3) { d.pick(&imps) } else { Name::new(d.pick(&["farm", "mine", "pasture", "quarry", "plantation", "camp", "fishing_boats", "lumber_mill", "oil_well", "fishery", "city_park", "seastead", "hacienda", "outback_station", "nazca_line", "wind_farm", "solar_farm", "national_park"])) }).filter(|i| h.rules.improvements.contains_key(i)); tile.pillaged = d.one_in(6); }
            if d.one_in(15) { tile.drought = true; } if d.one_in(20) { tile.disaster_food = 1.0; tile.disaster_production = 1.0; } }
    }
    let (mine, all): (Vec<u32>, Vec<u32>) = (h.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect(), h.cities.values().map(|c| c.id).collect());
    for cid in &mine { if d.one_in(2) { h.players[seat].city_power.insert(*cid, d.of(12) as f64); } for _ in 0..d.of(4) { let dest = d.pick(&all); if dest != *cid { h.routes.push(TradeRoute { origin: *cid, dest, owner: seat, ends: h.turn + 20 }); } } }
    h.memo = Default::default(); h.board_written(); Some(seat)
}
fn h_has(rules: &crate::rules::Rules, b: Name) -> bool { rules.buildings.contains_key(&b) }

/// Rules of the trial's own: effects on buildings that have none of them, and modifiers.
fn edit(h: &mut Game, d: &mut Dice, league: bool) {
    let effects = ["powered_food", "powered_production", "powered_gold", "powered_science", "powered_culture", "powered_faith", "faith_per_era_since_built", "full_loyalty_culture", "golden_age_faith_tourism_pct", "coastal_or_lake_tile_science", "culture_per_population", "electricity_culture", "production_equal_harbor_adjacency", "production_equal_industrial_adjacency", "faith_equal_campus_adjacency", "gold_equal_campus_adjacency", "culture_equal_commercial_adjacency"];
    if d.one_in(2) { return; }
    let blds: Vec<Name> = h.rules.buildings.keys().copied().collect(); let dists: Vec<Name> = h.rules.districts.keys().copied().collect();
    static EXTRA: OnceLock<crate::rules::Rules> = OnceLock::new();
    let extra = EXTRA.get_or_init(|| {
        let mut values = crate::rules::Rules::shipped_values_with(serde_json::json!({"trial_library": {"building_yields": {"library": {"science": 3, "faith": 1}}}, "trial_all": {"building_yields": {"*": {"gold": 1}}}, "trial_monument": {"building_yields": {"monument": {"culture": 2, "food": 1}}}}));
        for (card, effect, worth) in [("urban_planning", "building_yield:*:gold", 1.0), ("discipline", "building_yield:university:science", 2.0), ("ilkum", "building_yield:bank:gold", 3.0), ("colonization", "building_yield:temple:faith", 2.0)] { values.get_mut("policies").unwrap()[card]["effects"][effect] = serde_json::json!(worth); }
        crate::rules::Rules::from_values(values).unwrap()
    });
    let (plain, wild) = (d.one_in(2), d.one_in(2)); let seen = !league && plain;
    let rules = h.edit_rules(); if seen { rules.modifiers = extra.modifiers.clone(); rules.policies = extra.policies.clone(); rules.effect_index = extra.effect_index.clone(); if !wild { rules.policies.get_mut("urban_planning").unwrap().effects.remove("building_yield:*:gold"); rules.effect_index.building_yield_selectors.remove("*"); } }
    for _ in 0..3 { let t = d.pick(&dists); if let Some(t) = rules.districts.get_mut(&t) { t.yields = Yields { production: d.of(3) as f64, science: d.of(3) as f64, gold: d.of(3) as f64, ..Yields::default() }; } }
    for _ in 0..12 { let b = d.pick(&blds); let e = d.pick(&effects); if let Some(b) = rules.buildings.get_mut(&b) { b.effects.insert(e.into(), 1.0 + d.of(5) as f64 * 0.5); } }
    for _ in 0..3 { let t = d.pick(&dists); if let Some(t) = rules.districts.get_mut(&t) { t.effects.insert(d.pick(&["building_food", "building_production", "building_gold", "building_science", "building_culture", "building_faith"]).into(), 1.0 + d.of(3) as f64); } }
}

/// What the other trials never stage: parks, Mounds, the Temple of Artemis, Muscat, faiths, garrisons, weariness, keepsakes.
fn enjoy(h: &mut Game, seat: usize, d: &mut Dice) {
    if d.one_in(2) { h.players[seat].civ = d.pick(&["Maya", "Maori", "Khmer", "India", "Ottomans", "Indonesia", "America", "Australia", "Brazil", "Aztec", "England", "Rome"]).to_string(); }
    let cids: Vec<u32> = h.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect();
    let foes: Vec<usize> = h.players.iter().filter(|p| p.id != seat && !p.is_barbarian).map(|p| p.id).collect();
    let few = d.of(3);
    if few > 0 { for _ in 0..few { let cid = d.pick(&cids); let center = h.cities[&cid].pos; let near = h.wdisk(center, 3); let top = d.pick(&near);
        if let Some(four) = h.national_park_diamond(top) { if four.iter().all(|p| h.map.tiles.index_of(*p).is_some() && h.city_at(*p).is_none() && h.map.tiles[p].district.is_none() && h.map.tiles[p].owner_city.is_none_or(|c| c == cid)) {
            let all_broken = d.one_in(4); for p in four { let t = h.map.tiles.get_mut(&p).unwrap(); t.improvement = Some(Name::new("national_park")); t.owner_city = Some(cid); t.pillaged = all_broken || d.one_in(9); if !h.cities[&cid].owned_tiles.contains(&p) { h.cities.get_mut(&cid).unwrap().owned_tiles.push(p); } } } } } }
    if d.one_in(2) { let cid = d.pick(&cids); let land = h.cities[&cid].owned_tiles.clone(); for at in land { if h.city_at(at).is_none() && h.map.tiles[&at].district.is_none() && d.one_in(3) { h.map.tiles.get_mut(&at).unwrap().improvement = Some(Name::new(d.pick(&["mound", "camp", "pasture", "plantation"]))); } } }
    if d.one_in(3) { for c in h.cities.values_mut() { c.wonders.remove(&Name::new("temple_artemis")); } let every: Vec<u32> = h.cities.keys().copied().collect(); let cid = if d.one_in(4) { d.pick(&every) } else { d.pick(&cids) }; let land = h.cities[&cid].owned_tiles.clone(); if !land.is_empty() { let at = d.pick(&land); h.cities.get_mut(&cid).unwrap().wonders.insert(Name::new("temple_artemis"), at); } }
    if d.one_in(3) { let minors: Vec<usize> = h.players.iter().filter(|p| p.is_city_state()).map(|p| p.id).collect(); if !minors.is_empty() { let m = d.pick(&minors); h.players[m].civ = d.pick(&["Muscat", "Muscat", "Mexico City", "Buenos Aires"]).to_string(); h.players[seat].envoys.push((m, 12)); } }
    if d.one_in(2) { let founder = if d.one_in(3) && !foes.is_empty() { d.pick(&foes) } else { seat }; h.players[founder].religion = Some("Trialism".into()); let all = ["zen_meditation", "work_ethic", "choral_music", "feed_the_world"]; h.players[founder].religion_beliefs = all.iter().filter(|b| d.one_in(2) || **b == "zen_meditation").map(|b| Name::new(b)).collect(); for cid in &cids { if d.of(3) < 2 { let c = h.cities.get_mut(cid).unwrap(); c.pressure.insert("Trialism".into(), 900.0 + d.of(400) as f64); if d.one_in(3) { c.pressure.insert("Otherism".into(), 300.0); } } } }
    for card in ["retainers", "civil_prestige", "liberalism", "new_deal", "sports_media", "music_censorship", "robber_barons", "automated_workforce", "gov_classical_republic"] { let card = Name::new(card); if h.rules.policies.contains_key(&card) && d.one_in(4) { h.players[seat].policies.insert(card); } }
    for cid in &cids { let at = h.cities[cid].pos; if d.one_in(3) { h.spawn_unit(d.pick(&["warrior", "archer", "builder"]), seat, at); }
        let c = h.cities.get_mut(cid).unwrap(); if d.one_in(3) { c.keepsakes.amenities = d.of(4) as _; } if d.one_in(5) { c.queue.insert(0, Item::Project { project: Name::new(d.pick(&["carnival", "bread_and_circuses"])) }); } if d.one_in(6) { c.original_owner = d.pick(&foes); } if d.one_in(6) { c.center_pillaged = true; } if d.one_in(4) { for b in c.buildings.clone() { if d.one_in(4) { c.pillaged_buildings.insert(b); } } } }
    if d.one_in(2) && !foes.is_empty() { let foe = d.pick(&foes); h.players[seat].war_weariness_by_enemy.insert(foe, d.of(5000) as f64); }
    if d.one_in(4) { h.players[seat].bankruptcy_amenity_penalty = d.of(4) as _; }
    if d.one_in(3) { let at = h.cities[&d.pick(&cids)].pos; let wonders: Vec<Name> = h.rules.features.iter().filter(|(_, f)| f.effects.contains_key("city_amenity") || f.effects.contains_key("entertainment_complex_adjacent_amenity")).map(|(n, _)| *n).collect(); if !wonders.is_empty() { for p in h.nbrs(at) { if d.one_in(4) && h.map.tiles.index_of(p).is_some() { h.map.tiles.get_mut(&p).unwrap().feature = Some(d.pick(&wonders)); } } } }
    if d.one_in(6) { h.edit_rules().buildings.get_mut(&Name::new("stadium")).unwrap().regional_range = 0; }
    if d.one_in(3) { let cid = d.pick(&cids); h.players[seat].policies.insert(Name::new("sports_media")); h.players[seat].anarchy_turns = 0; let land = h.cities[&cid].owned_tiles.clone(); let center = h.cities[&cid].pos; let c = h.cities.get_mut(&cid).unwrap(); if !c.buildings.contains(&Name::new("stadium")) { c.buildings.push(Name::new("stadium")); } let at = d.pick(&land); if at != center && !c.districts.contains_key(&Name::new("entertainment_complex")) && !c.districts.iter().any(|(_, p)| *p == at) { c.districts.insert(Name::new("entertainment_complex"), at); let t = h.map.tiles.get_mut(&at).unwrap(); t.district = Some(Name::new("entertainment_complex")); t.improvement = None; t.pillaged = d.one_in(5); } }
    h.sync_governor_cities(seat);
    h.memo = Default::default(); h.board_written();
}
/// Deals, Great Merchants, Amani, city-states with luxuries of their own, what the host counts, and resources asked for a technology.
fn trade(h: &mut Game, seat: usize, d: &mut Dice) {
    if d.one_in(4) { h.players[seat].civ = "Aztec".to_string(); }
    let cids: Vec<u32> = h.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect();
    let all: Vec<Name> = h.rules.resources.iter().filter(|(_, r)| r.class != "strategic" || d.one_in(3)).map(|(n, _)| *n).collect();
    let few: Vec<Name> = (0..2 + d.of(6)).map(|_| d.pick(&all)).collect();
    let minors: Vec<usize> = h.players.iter().filter(|p| p.is_city_state()).map(|p| p.id).collect();
    let foes: Vec<usize> = h.players.iter().filter(|p| p.id != seat && !p.is_barbarian && !p.is_minor).map(|p| p.id).collect();
    if d.one_in(5) { let r = d.pick(&few); h.edit_rules().resources.get_mut(&r).unwrap().tech = Some(Name::new(d.pick(&["computers", "sailing"]))); }
    let every: Vec<(u32, usize)> = h.cities.values().map(|c| (c.id, c.owner)).collect();
    for (cid, owner) in every { let mine = owner == seat; if !mine && !minors.contains(&owner) { continue; } if !mine && d.one_in(4) { continue; }
        let land = h.cities[&cid].owned_tiles.clone(); for at in land { if d.of(6) != 0 { continue; } let r = d.pick(&few); let imp = Name::new(&h.rules.resources[&r].improvement); let t = h.map.tiles.get_mut(&at).unwrap(); t.resource = Some(r); if t.district.is_none() { t.improvement = Some(if d.one_in(6) { Name::new(d.pick(&["mine", "industry", "corporation", "farm"])) } else { imp }).filter(|i| !i.is_empty()); } t.pillaged = d.one_in(6); } }
    for m in &minors { if d.one_in(2) { h.players[seat].envoys.retain(|(at, _)| at != m); h.players[seat].envoys.push((*m, d.of(7) as _)); } if d.one_in(5) { h.players[*m].civ = d.pick(&["Zanzibar", "Buenos Aires"]).to_string(); } }
    if d.one_in(2) && !minors.is_empty() { let m = d.pick(&minors); if let Some(c) = h.cities.values().find(|c| c.owner == m).map(|c| c.id) { let promotions = if d.one_in(4) { BTreeSet::new() } else { BTreeSet::from(["affluence".to_string()]) }; let disabled_until = if d.one_in(6) { h.turn + 3 } else { 0 }; h.players[seat].governor_roster.insert("amani".to_string(), GovernorState { city: Some(c), assigned_turn: 0, disabled_until, promotions }); } }
    if d.one_in(2) { for _ in 0..d.of(3) { let cid = d.pick(&cids); let r = d.pick(&few); let luxury = h.rules.resources[&r].class == "luxury"; let c = h.cities.get_mut(&cid).unwrap(); if luxury { c.keepsakes.send_home(r); } if d.one_in(3) { c.keepsakes.toys = d.of(3) as _; } } }
    if d.of(3) < 2 && !foes.is_empty() { for id in 0..1 + d.of(5) { let foe = d.pick(&foes); let (from, to) = if d.one_in(2) { (seat, foe) } else if d.one_in(8) { (foe, foes[0]) } else { (foe, seat) }; let some = |d: &mut Dice| { let mut i = DealItems::default(); for _ in 0..d.of(3) { i.resources.insert(d.pick(&few).to_string(), 1 + d.of(3) as i32); } i }; let (offer, request) = (some(d), some(d)); h.active_trade_deals.push(ActiveTradeDeal { id: 900 + id as u32, from, to, offer, request, started: h.turn, ends: h.turn + d.of(4) as u32 }); } }
    if d.one_in(3) { h.active_congress_effects.push(CongressEffect { resolution: "luxury_policy".to_string(), outcome: d.pick(&["A", "B"]).to_string(), target: d.pick(&few).to_string(), expires: h.turn + d.of(3) as u32 }); }
    h.sync_governor_cities(seat); h.memo = Default::default(); h.board_written();
    if d.one_in(4) { let told: BTreeMap<Name, i32> = few.iter().filter_map(|r| { let told = d.one_in(2); let n = d.of(3) as i32; told.then_some((*r, n)) }).collect(); h.observe_luxuries(seat, &told); if !foes.is_empty() && d.one_in(3) { let foe = d.pick(&foes); h.active_trade_deals.push(ActiveTradeDeal { id: 990, from: seat, to: foe, offer: { let mut i = DealItems::default(); i.resources.insert(d.pick(&few).to_string(), 1); i }, request: DealItems::default(), started: h.turn, ends: h.turn + 2 }); } h.memo = Default::default(); h.board_written(); }
}
/// Governors, products, the host's fresh water, and pantheons and cards that house.
fn house(h: &mut Game, seat: usize, d: &mut Dice) {
    let cids: Vec<u32> = h.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect();
    if d.one_in(6) { h.players[seat].civ = d.pick(&["Maya", "Khmer", "Australia", "Maori", "Kongo", "India", "Rome"]).to_string(); }
    if d.one_in(4) { let p = d.pick(&["river_goddess", "fertility_rites", "religious_settlements"]).to_string(); if h.rules.beliefs.pantheon.keys().any(|k| k.as_str() == p) { h.players[seat].pantheon = Some(serde_json::from_value(serde_json::json!(p)).unwrap()); } }
    for card in ["insulae", "medina_quarter", "new_deal", "civil_prestige", "triangular_trade"] { if d.one_in(3) && h.rules.policies.keys().any(|k| k.as_str() == card) { h.players[seat].policies.insert(Name::new(card)); } }
    if d.one_in(3) { let g = d.pick(&["monarchy", "democracy", "communism", "classical_republic", "synthetic_technocracy"]); if h.rules.governments.keys().any(|k| k.as_str() == g) { h.players[seat].government = Some(g.to_string()); } }
    if d.one_in(2) { h.game_modes.insert("monopolies".to_owned()); }
    for cid in cids {
        let land = h.cities[&cid].owned_tiles.clone();
        if d.one_in(2) { if let Some(&at) = land.iter().find(|at| h.map.tiles.get(at).is_some_and(|t| t.district.is_none() && t.wonder.is_none())) { let t = h.map.tiles.get_mut(&at).unwrap(); t.resource = Some(Name::new(d.pick(&["cocoa", "honey", "sugar", "silk"]))); t.improvement = Some(Name::new(d.pick(&["industry", "corporation"]))); t.pillaged = d.one_in(8); } }
        for at in land { if d.of(5) != 0 { continue; } let t = h.map.tiles.get_mut(&at).unwrap(); if t.district.is_none() { t.improvement = Some(Name::new(d.pick(&["farm", "pasture", "plantation", "camp", "fishing_boats", "kampung", "polder", "pairidaeza", "chateau", "mekewap", "outback_station", "stepwell", "village", "city_park"]))).filter(|i| h.rules.improvements.contains_key(i)); } t.pillaged = d.one_in(7); }
        let c = h.cities.get_mut(&cid).unwrap(); c.keepsakes.housing = d.of(3) as _; if d.one_in(5) { c.keepsakes.lighthouse_came_first = 1; } if d.one_in(5) { c.keepsakes.sea_came_late = 1; } if d.one_in(9) { c.pressure.clear(); } if d.one_in(8) { c.ruined.insert(crate::name!("palace")); }
        for b in ["shrine", "temple", "granary", "sewer", "lighthouse", "ancient_walls", "walls", "medieval_walls", "renaissance_walls", "university", "barracks", "audience_chamber"] { let b = Name::new(b); if d.one_in(3) && h.rules.buildings.contains_key(&b) && !c.buildings.contains(&b) { c.buildings.push(b); } }
        for b in c.buildings.clone() { if d.one_in(9) { c.pillaged_buildings.insert(b); } }
        let at = c.pos; if d.one_in(5) { let fresh = d.one_in(2); Arc::make_mut(&mut h.observed_fresh_water).insert(at, fresh); }
    }
    h.sync_governor_cities(seat); h.memo = Default::default(); h.board_written();
}
fn compare(g: &Game, seat: usize, label: &str, d: &mut Dice) {
    let n = N.load(Relaxed) + 1; let tell = n == shown();
    let cids: Vec<u32> = g.cities.values().filter(|c| c.owner == seat).map(|c| c.id).collect(); if cids.is_empty() { return; }
    let mut out = std::string::String::new(); let mut parts = [0u64; 9];
    for cid in &cids { let c = &g.cities[cid]; let s = g.city_housing_sources_uncached(c); for (k, (name, x)) in s.named().iter().enumerate() { if *x != 0.0 { parts[k] += 1; } }
        let memo = { let _memo = g.query_memo(); (g.city_housing(c), g.city_amenities(c), g.city_amenity_surplus(c)) };
        out += &format!(" c{cid} {s:?} {memo:?} {:?} {:?}", (0..5).map(|k| g.city_has_active_specialty_districts(c, k)).collect::<Vec<_>>(), g.city_local_amenities(c)); }
    let spots: Vec<Pos> = { let mut spots: Vec<Pos> = cids.iter().flat_map(|c| g.cities[c].owned_tiles.iter().copied()).filter(|at| g.map.tiles.contains_key(at)).collect(); spots.sort(); spots };
    let dists: Vec<Name> = g.rules.districts.keys().copied().collect(); let mut h = 0xcbf2_9ce4_8422_2325_u64; let mut paid = 0u64;
    for at in spots.iter().step_by(3) { for t in &dists { let pay = (g.district_housing(*t, *at), g.district_amenity(*t, *at)); if pay != (0.0, 0.0) { paid += 1; } for b in format!("{pay:?}").bytes() { h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3); } } }
    let water: Vec<(bool, bool)> = spots.iter().step_by(5).map(|&at| g.city_site_water(seat, at)).collect();
    said(&format!("{label} empires"), 1); said(&format!("{label} cities"), cids.len() as u64); said(&format!("{label} districts priced"), paid); for (k, name) in ["water", "buildings", "districts", "improvements", "civics", "great people", "great works", "era", "other"].iter().enumerate() { said(&format!("{label} with {name}"), parts[k]); }
    if tell { for c in &cids { let c = &g.cities[c]; eprintln!("PART {} {} districts {:?} buildings {:?} pillaged {:?} ruined {:?}", c.id, g.players[seat].civ, c.districts.0, c.buildings, c.pillaged_buildings, c.ruined); } }
    line(format!("{label} turn {} seat {seat}{out} districts {h:x} water {water:?}", g.turn));
}
pub(in crate::game) fn one(g: &Game, cid: u32) {
    if crate::BUSY.get() { return; }
    let call = CALLS.fetch_add(1, Relaxed); if call % every() != 0 { return; }
    crate::BUSY.set(true); let seat = g.cities[&cid].owner;
    let mut d = Dice((g.turn as u64) << 40 ^ (cid as u64) << 4 ^ g.seed ^ call.wrapping_mul(0x5851_F42D) ^ 0x9E37_79B9_7F4A_7C15);
    compare(g, seat, "as played", &mut d);
    for _ in 0..number("MADE", 4) { let mut h = g.clone(); if let Some(seat) = shake(&mut h, &mut d) { for _ in 0..3 { if d.one_in(3) { enjoy(&mut h, seat, &mut d); } if d.one_in(3) { trade(&mut h, seat, &mut d); } house(&mut h, seat, &mut d); compare(&h, seat, "made up", &mut d); } } }
    if (call / every()) % 20 == 0 { let text = serde_json::to_string(&*SAID.lock().unwrap()).unwrap(); eprintln!("TRIALS {} {text}", N.load(Relaxed)); }
    crate::BUSY.set(false);
}
