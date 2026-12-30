//! Private probe: random orders. The engine must not panic, and a refused order must change nothing.
use civvis::ai::{AdvancedAi, Ai};
use civvis::game::{Action, Game, GameOptions, GAME_MODES};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

thread_local!(static SAID: RefCell<String> = const { RefCell::new(String::new()) });

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 16 }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
    fn pct(&mut self, p: usize) -> bool { self.below(100) < p }
    fn of<T: Clone>(&mut self, v: &[T]) -> Option<T> { if v.is_empty() { None } else { Some(v[self.below(v.len())].clone()) } }
}
type Pools = BTreeMap<&'static str, Vec<String>>;
fn pools() -> Pools {
    let mut out = Pools::new();
    for (name, file) in [("unitk","units"),("building","buildings"),("wonder","buildings"),("district","districts"),("improvement","improvements"),("tech","techs"),("civic","civics"),("policy","policies"),("government","governments"),("promotion","promotions"),("project","projects"),("resource","resources"),("governor","governors"),("dedication","dedications")] {
        let Ok(raw) = std::fs::read_to_string(format!("data/{file}.json")) else { eprintln!("no {file}"); continue };
        let v: Value = serde_json::from_str(&raw).unwrap();
        out.insert(name, v.as_object().unwrap().keys().cloned().collect());
    }
    let b: Value = serde_json::from_str(&std::fs::read_to_string("data/beliefs.json").unwrap()).unwrap();
    let all: Vec<String> = b.as_object().unwrap().values().filter_map(|c| c.as_object()).flat_map(|c| c.keys().cloned()).collect();
    out.insert("belief", all);
    let g: Value = serde_json::from_str(&std::fs::read_to_string("data/governors.json").unwrap()).unwrap();
    out.insert("govpromo", g.as_object().unwrap().values().filter_map(|v| v["promotions"].as_object()).flat_map(|p| p.keys().cloned()).collect());
    let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    out.insert("currency", s(&["gold", "faith", "favor", "", "x"]));
    out.insert("gp", s(&["scientist","engineer","merchant","general","admiral","prophet","writer","artist","musician","great_scientist"]));
    out.insert("society", s(&["owls_of_minerva","hermetic_order","voidsingers","sanguine_pact"]));
    out.insert("mission", s(&["counterspy","disrupt_rocketry","fabricate_scandal","foment_unrest","gain_sources","great_work_heist","listening_post","neutralize_governor","siphon_funds","steal_tech_boost","sabotage_production","recruit_partisans","breach_dam"]));
    out.insert("casus", s(&["surprise","formal","holy","liberation","reconquest","protectorate","colonial","territorial","golden_age","retribution","ideological"]));
    out.insert("alliance", s(&["research","cultural","economic","military","religious"]));
    out.insert("promise", s(&["settle","spy","convert","dig","troops"]));
    out.insert("choice", s(&["A","B","a:0","b:1","A:science"]));
    out.insert("resolution", s(&["world_leader","luxury_policy","mercenary_companies","trade_policy","world_religion","urban_development","migration_treaty","public_relations"]));
    out.insert("product", s(&["silk","wine","ore"]));
    out
}
const KINDS: &[(&str, &[(&str, &str)])] = &[
("move",&[("unit","U"),("to","P")]),("move_to",&[("unit","U"),("to","P")]),("swap",&[("unit","U"),("other","U")]),("attack",&[("unit","U"),("target","P")]),("ranged",&[("unit","U"),("target","P")]),("found_city",&[("unit","U")]),
("improve",&[("unit","U"),("improvement","improvement")]),("improve_beside",&[("unit","U"),("improvement","improvement"),("pos","P")]),("found_corporation",&[("pos","P")]),("move_product",&[("from","C"),("to","C"),("product","product")]),
("contribute_project",&[("unit","U"),("city","C")]),("contribute_district",&[("unit","U"),("city","C")]),("perform_concert",&[("unit","U")]),("retire_great_person",&[("unit","U")]),("upgrade_unit",&[("unit","U")]),("disband_unit",&[("unit","U")]),
("pillage",&[("unit","U")]),("repair_improvement",&[("unit","U")]),("clear_contamination",&[("unit","U")]),("coastal_raid",&[("unit","U"),("target","P")]),("air_rebase",&[("unit","U"),("to","P")]),("paradrop",&[("unit","U"),("to","P")]),("jump",&[("unit","U"),("to","P")]),
("air_strike",&[("unit","U"),("target","P")]),("air_pillage",&[("unit","U"),("target","P")]),("priority_target",&[("unit","U"),("target","P")]),("air_patrol",&[("unit","U"),("to","P")]),("produce",&[("city","C"),("item","ITEM")]),("produce",&[("city","C"),("item","ITEM")]),("produce",&[("city","C"),("item","ITEM")]),
("buy",&[("city","C"),("unit","unitk"),("formation","SMALL"),("currency","currency")]),("buy_building",&[("city","C"),("building","building"),("currency","currency")]),("buy_district",&[("city","C"),("district","district"),("pos","P"),("currency","currency")]),("buy_plot",&[("city","C"),("pos","P"),("cost","F")]),
("research",&[("tech","tech")]),("civic",&[("civic","civic")]),("declare_war",&[("player","L")]),("declare_war_with_casus_belli",&[("player","L"),("casus_belli","casus")]),("make_peace",&[("player","L")]),("denounce",&[("player","L")]),("send_delegation",&[("player","L")]),("send_embassy",&[("player","L")]),
("propose_defensive_pact",&[("player","L")]),("propose_joint_war",&[("player","L"),("target","L")]),("request_promise",&[("player","L"),("promise","promise")]),("demand_gold",&[("player","L"),("gold","F")]),
("propose_deal",&[("player","L"),("give_gold","F"),("give_gpt","F"),("request_gold","F"),("request_gpt","F"),("open_borders","B"),("friendship","B"),("peace","B"),("alliance","alliance")]),("accept_deal",&[("deal","D")]),("reject_deal",&[("deal","D")]),
("trade",&[("player","L"),("offer","DEAL"),("request","DEAL")]),("trade",&[("player","L"),("offer","DEAL"),("request","DEAL")]),("congress_vote",&[("resolution","resolution"),("choice","choice"),("votes","SMALL")]),("call_special_session",&[("request","SMALL")]),("assign_spy",&[("spy","SMALL"),("city","C")]),("spy_mission",&[("spy","SMALL"),("mission","mission"),("target","P")]),
("promote_spy",&[("spy","SMALL"),("promotion","promotion")]),("choose_dedication",&[("dedication","dedication")]),("fortify",&[("unit","U")]),("promote",&[("unit","U"),("promotion","promotion")]),("upgrade",&[("unit","U"),("to","unitk")]),("combine_units",&[("unit","U"),("with","U")]),("link_units",&[("unit","U"),("with","U")]),("unlink_units",&[("unit","U")]),
("government",&[("government","government")]),("slot_policy",&[("policy","policy")]),("unslot_policy",&[("policy","policy")]),("trade_route",&[("unit","U"),("city","C")]),("plunder_trade_route",&[("unit","U")]),("transfer_trader",&[("unit","U"),("city","C")]),("send_envoy",&[("player","L")]),("levy_military",&[("player","L")]),
("recruit_great_person",&[("kind","gp")]),("patronize_great_person",&[("kind","gp"),("currency","currency")]),("choose_pantheon",&[("belief","belief")]),("choose_secret_society",&[("society","society")]),("assign_governor",&[("city","C")]),("appoint_governor",&[("governor","governor"),("city","C")]),("reassign_governor",&[("governor","governor"),("city","C")]),("promote_governor",&[("governor","governor"),("promotion","govpromo")]),
("found_religion",&[("follower","belief"),("founder","belief")]),("spread",&[("unit","U")]),("theological_attack",&[("unit","U"),("target","P")]),("condemn_heretic",&[("unit","U"),("target_unit","U")]),("heal_religious",&[("unit","U")]),("remove_heresy",&[("unit","U")]),("launch_inquisition",&[("unit","U")]),("evangelize_belief",&[("unit","U"),("belief","belief")]),("convert_barbarians",&[("unit","U")]),
("city_strike",&[("city","C"),("target","P")]),("wmd_strike",&[("city","C"),("target","P"),("thermonuclear","B")]),("aim_mass_driver",&[("site","P"),("ore","resource")]),("mass_driver_strike",&[("target","P")]),("build_railroad",&[("unit","U")]),("swap_tile",&[("city","C"),("pos","P")]),("build_road",&[("unit","U")]),("pillage_road",&[("unit","U")]),("repair_road",&[("unit","U")]),("remove_improvement",&[("unit","U")]),("encampment_strike",&[("city","C"),("target","P")]),("district_strike",&[("city","C"),("source","P"),("target","P")]),
("keep_city",&[("city","C")]),("raze_city",&[("city","C")]),("liberate_city",&[("city","C")]),("restore_city",&[("city","C")]),("refuse_city",&[("city","C")]),
];
fn one(key: Value, amount: i32) -> Value { let mut m = Map::new(); m.insert(key.as_str().unwrap().to_string(), json!(amount)); Value::Object(m) }
struct Table { own_units: Vec<u32>, units: Vec<u32>, own_cities: Vec<u32>, cities: Vec<u32>, players: usize, deals: Vec<u32>, w: i32, h: i32, tiles: Vec<(i32, i32)> }
fn table(g: &Game, pid: usize) -> Table {
    Table { own_units: g.player_unit_ids(pid), units: g.units.keys().copied().collect(), own_cities: g.player_city_ids(pid), cities: g.cities.keys().copied().collect(), players: g.players.len(),
        deals: g.pending_deals.iter().map(|deal| deal.id).collect(), w: g.map.width, h: g.map.height, tiles: g.map.tiles.keys().copied().collect() }
}
fn name(d: &mut Dice, p: &Pools, pool: &str) -> Value { if d.pct(3) { return json!("nonsense"); } p.get(pool).and_then(|v| d.of(v)).map_or(json!("nonsense"), |n| json!(n)) }
fn pos(d: &mut Dice, g: &Game, t: &Table, near: Option<(i32, i32)>) -> Value {
    let p = if let (true, Some((q, r))) = (d.pct(65), near) { (q + d.below(9) as i32 - 4, r + d.below(9) as i32 - 4) }
        else if d.pct(80) { d.of(&t.tiles).unwrap_or((0, 0)) }
        else { *[(-1, -1), (t.w * 3, t.h * 3), (9999, -9999), (i32::MAX, i32::MIN), (i32::MIN, i32::MAX), (0, i32::MAX)].get(d.below(6)).unwrap() };
    let _ = g; json!([p.0, p.1])
}
fn draw(d: &mut Dice, g: &Game, t: &Table, p: &Pools) -> Value {
    let (kind, fields) = KINDS[d.below(KINDS.len())];
    let mut o = Map::new(); o.insert("type".into(), json!(kind));
    let mut near = None;
    for (field, what) in fields {
        let v = match *what {
            "U" => { let u = if d.pct(75) { d.of(&t.own_units) } else if d.pct(70) { d.of(&t.units) } else { None }.unwrap_or_else(|| [0, 1, u32::MAX, 999_999][d.below(4)]); if near.is_none() { near = g.units.get(&u).map(|u| u.pos); } json!(u) }
            "C" => { let c = if d.pct(75) { d.of(&t.own_cities) } else if d.pct(75) { d.of(&t.cities) } else { None }.unwrap_or_else(|| [0, 1, u32::MAX, 999_999][d.below(4)]); if near.is_none() { near = g.cities.get(&c).map(|c| c.pos); } json!(c) }
            "P" => { if near.is_none() && d.pct(60) { near = d.of(&t.own_cities).and_then(|c| g.cities.get(&c)).map(|c| c.pos); } pos(d, g, t, near) }
            "L" => json!(if d.pct(92) { d.below(t.players) } else { [t.players, 63, 64, 255, usize::MAX][d.below(5)] }),
            "D" => json!(d.of(&t.deals).filter(|_| d.pct(80)).unwrap_or(77)),
            "F" => json!([0.0, 1.0, 10.0, 100.0, 1e4, -5.0, 1e300, -1e300, 0.3][d.below(9)]),
            "B" => json!(d.pct(30)),
            "SMALL" => json!(if d.pct(90) { d.below(6) as u32 } else { [255u32, 100][d.below(2)] }),
            "ITEM" => { let at = pos(d, g, t, near); match d.below(8) {
                0 => json!({"unit": name(d, p, "unitk")}), 1 => json!({"unit": name(d, p, "unitk"), "formation": d.below(4)}), 2 => json!({"building": name(d, p, "building")}), 3 | 4 => json!({"district": name(d, p, "district"), "pos": at}),
                5 => json!({"wonder": name(d, p, "wonder"), "pos": at}), 6 => json!({"project": name(d, p, "project")}), _ => if d.pct(50) { json!({"repair": name(d, p, "district"), "pos": at}) } else { json!({"product": name(d, p, "resource")}) } } }
            "DEAL" => { let mut m = Map::new(); for _ in 0..d.below(3) { match d.below(8) {
                0 => { m.insert("gold".into(), json!([1.0, 50.0, 1e4, -20.0, 1e300][d.below(5)])); } 1 => { m.insert("gold_per_turn".into(), json!([1.0, 5.0, 500.0, -3.0][d.below(4)])); } 2 => { m.insert("diplomatic_favor".into(), json!([1.0, 20.0, 1e5, -9.0][d.below(4)])); }
                3 | 4 => { m.insert("resources".into(), one(name(d, p, "resource"), [1, 2, 50, -1, i32::MAX][d.below(5)])); } 5 => { m.insert("great_works".into(), one(json!(["writing","art","music","relic","artifact","x"][d.below(6)]), [1, 3, -1][d.below(3)])); }
                6 => { let c: Vec<u32> = (0..1 + d.below(2)).filter_map(|_| if d.pct(60) { d.of(&t.own_cities) } else { d.of(&t.cities) }).collect(); m.insert("cities".into(), json!(c)); } _ => { m.insert("open_borders".into(), json!(true)); } } } Value::Object(m) }
            pool => name(d, p, pool),
        };
        o.insert((*field).into(), v);
    }
    Value::Object(o)
}
fn bytes(g: &Game) -> Vec<u8> { let mut b = Vec::new(); civvis::protocol::write_save(g, None, &mut b).unwrap(); b }
fn what_changed(a: &[u8], b: &[u8]) -> String {
    let (x, y): (Value, Value) = (serde_json::from_slice(a).unwrap(), serde_json::from_slice(b).unwrap());
    fn go(a: &Value, b: &Value, path: String, out: &mut Vec<String>) { if a == b || out.len() > 3 { return; } match (a, b) {
        (Value::Object(x), Value::Object(y)) => { for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) { go(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), format!("{path}.{k}"), out); } }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => { for (i, (p, q)) in x.iter().zip(y).enumerate() { go(p, q, format!("{path}[{i}]"), out); } }
        _ => out.push(format!("{path}: {:.50} -> {:.50}", a.to_string(), b.to_string())) } }
    let mut out = Vec::new(); go(&x["game"], &y["game"], String::new(), &mut out); out.join("; ")
}
type Found = BTreeMap<String, (usize, String)>;
fn note(f: &mut Found, key: String, example: String) { let e = f.entry(key).or_insert((0, example)); e.0 += 1; }
fn enrich(w: &mut Game, pid: usize, d: &mut Dice, p: &Pools) {
    use civvis::name::Name;
    for who in 0..w.players.len() { if who == pid || (w.players[who].is_major() && d.pct(40)) {
        if std::env::var("PLAIN").is_err() { for t in &p["tech"] { if w.rules.techs.contains_key(&**t) { w.players[who].techs.insert(Name::new(t)); } } for c in &p["civic"] { if w.rules.civics.contains_key(&**c) { w.players[who].civics.insert(Name::new(c)); } } }
        w.players[who].gold = 60_000.0; w.players[who].faith = 60_000.0; w.players[who].diplomatic_favor = 400.0; } }
    for k in ["nuclear_devices", "thermonuclear_devices"] { w.players[pid].counters.insert(format!("project_effect:{k}").into(), 2); }
    for a in w.legal_actions(pid) { if matches!(a, Action::DeclareWar { .. }) && d.pct(50) { let _ = w.apply(pid, &a); } }
    let foes: Vec<u32> = w.cities.values().filter(|c| c.owner != pid && w.is_at_war(pid, c.owner)).map(|c| c.id).collect();
    for c in &foes { if d.pct(50) { w.cities.get_mut(c).unwrap().hp = 1; } }
    let spots: Vec<(i32, i32)> = w.player_city_ids(pid).iter().chain(foes.iter()).filter_map(|c| w.cities.get(c)).map(|c| c.pos).collect();
    let air = ["biplane", "fighter", "bomber", "jet_fighter", "jet_bomber"];
    for c in w.player_city_ids(pid) { let at = w.cities[&c].pos; w.spawn_unit(d.of(&air).unwrap(), pid, at); }
    let land = ["military_engineer", "military_engineer", "military_engineer", "builder", "rock_band", "apostle", "inquisitor", "missionary", "guru", "warrior_monk", "military_engineer", "giant_death_robot", "medic", "spec_ops", "helicopter", "tank", "infantry", "infantry", "builder", "artillery", "archaeologist", "naturalist", "settler", "modern_armor", "missile_cruiser", "nuclear_submarine", "destroyer"];
    for _ in 0..40 {
        let Some(c) = d.of(&spots) else { return }; let at = (c.0 + d.below(5) as i32 - 2, c.1 + d.below(5) as i32 - 2); let Some(tile) = w.map.tiles.get(&at) else { continue };
        let k = d.of(&land).unwrap(); if !w.rules.units.contains_key(k) { continue; } let spec = &w.rules.units[k]; let sea = spec.domain.as_deref() == Some("sea");
        let wet = ["ocean", "coast", "lake"].contains(&tile.terrain.as_str()); if wet != sea || tile.terrain.as_str().contains("mountain") || w.city_at(at).is_some() || !w.unit_ids_at(at).is_empty() { continue; }
        let id = w.spawn_unit(k, pid, at); if let Some(faith) = w.players[pid].religion.clone() { if ["apostle", "inquisitor", "missionary", "guru"].contains(&k) { if let Some(u) = w.units.get_mut(&id) { u.religion = Some(faith.clone()); } } }
    }
}
/// `v` with its `n`th text (nested ones counted) made a name nobody knows; None past the last.
fn nonsense(v: &Value, n: &mut i32, top: bool) -> Option<Value> {
    match v {
        Value::String(_) => { *n -= 1; (*n < 0).then(|| json!("nonsense")) }
        Value::Object(o) => { for (k, x) in o { if top && k == "type" { continue; } if let Some(y) = nonsense(x, n, false) { let mut o = o.clone(); o[k] = y; return Some(Value::Object(o)); } } None }
        _ => None,
    }
}
fn kind_of(a: &Action) -> String { serde_json::to_value(a).unwrap()["type"].as_str().unwrap().to_string() }
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let num = |i: usize| args[i].parse::<usize>().unwrap();
    let (first, games, jobs, orders) = (num(1) as u64, num(2), num(3), num(4));
    std::panic::set_hook(Box::new(|info| { let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default(); let m = info.payload().downcast_ref::<String>().cloned().or_else(|| info.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(); SAID.with(|s| *s.borrow_mut() = format!("{at} {m:.600}")); }));
    let pools = pools();
    let rows = civvis::parallel::map(games, jobs, |i| {
        let seed = first + i as u64;
        if std::env::var("ONLY").is_ok_and(|o| o.parse::<usize>().unwrap() != i) { return (Found::new(), BTreeMap::new()); }
        let mut found = Found::new(); let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut o = GameOptions::new([4, 6][i % 2], [60, 74][i % 2], [38, 46][i % 2], seed, 250, 6);
        if let Ok(r) = std::env::var("RULES") { let r: Vec<&str> = r.split(',').collect(); o.base_ruleset = civvis::setup::BaseRuleset::from_id(r[i % r.len()]).unwrap(); }
        o.difficulty = ["prince", "emperor", "deity"][i % 3].into(); o.randomize_civs = true; o.start_era = if std::env::var("PLAIN").is_ok() { [0, 1, 2, 3, 2, 1][i / 2 % 6] } else { [7, 8, 6, 7, 5, 8][i / 2 % 6] };
        if i % 4 == 0 || std::env::var("MODES").is_ok() { o.game_modes = GAME_MODES.iter().map(|m| m.to_string()).collect(); }
        let mut g = Game::new_with(o); let mut ais = AdvancedAi::fleet(&g); g.set_fog_memory(true); g.set_war_ledger(true);
        let mut d = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
        let mut skip = false;
        'play: while g.winner.is_none() && g.turn <= 240 {
            let pid = g.current;
            if std::env::var("OFFERS").is_ok() && g.players[pid].is_major() && g.players[pid].alive {
                // Orders a computer seat takes the moment they are offered: each tried where it is.
                const RARE: &[&str] = &["aim_mass_driver", "assign_governor", "build_road", "choose_pantheon", "choose_secret_society", "clear_contamination", "contribute_district", "contribute_project", "convert_barbarians", "disband_unit", "district_strike", "found_corporation", "heal_religious", "mass_driver_strike", "move_product", "perform_concert", "propose_defensive_pact", "recruit_great_person", "refuse_city", "restore_city", "keep_city", "liberate_city", "send_delegation", "theological_attack", "found_religion", "make_peace", "repair_road", "call_special_session", "encampment_strike", "accept_deal", "reject_deal", "choose_dedication", "condemn_heretic", "coastal_raid", "remove_heresy"];
                let turn = g.turn; let mut by: BTreeMap<String, Vec<Action>> = BTreeMap::new();
                for a in g.legal_actions(pid) { let k = kind_of(&a); if RARE.contains(&k.as_str()) { by.entry(k).or_default().push(a); } }
                for (kind, of) in by {
                    if tally.get(&kind).is_some_and(|t| t.1 >= 10) { continue; }
                    for _ in 0..2 {
                        let a = d.of(&of).unwrap(); let js = serde_json::to_value(&a).unwrap(); let mut w = g.clone();
                        let e = tally.entry(kind.clone()).or_default(); e.0 += 1;
                        match catch_unwind(AssertUnwindSafe(|| w.apply(pid, &a))) {
                            Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("PANIC-LEGAL {kind} {said}"), format!("seed {seed} t{turn} p{pid} {js}")); continue; }
                            Ok(Err(why)) => { let why: String = why.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect(); note(&mut found, format!("OFFERED-REFUSED {kind} {why:.80}"), format!("seed {seed} t{turn} p{pid} {js}")); if bytes(&w) != bytes(&g) { note(&mut found, format!("REFUSED CHANGED {kind}"), format!("seed {seed} t{turn} p{pid} {js}")); } continue; }
                            Ok(Ok(())) => e.1 += 1,
                        }
                        // The same order again, at once: taken or refused, never a crash.
                        let mut twice = w.clone(); let before = bytes(&w);
                        match catch_unwind(AssertUnwindSafe(|| twice.apply(pid, &a))) {
                            Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("PANIC-TWICE {kind} {said}"), format!("seed {seed} t{turn} p{pid} {js}")); }
                            Ok(Err(_)) => if bytes(&twice) != before { note(&mut found, format!("TWICE REFUSED CHANGED {kind}"), format!("seed {seed} t{turn} p{pid} {js}")); },
                            Ok(Ok(())) => note(&mut found, format!("TAKEN TWICE {kind}"), format!("seed {seed} t{turn} p{pid} {js}")),
                        }
                        let mut after = ais.clone();
                        let r = catch_unwind(AssertUnwindSafe(|| { for _ in 0..2 * w.players.len() { if w.winner.is_some() { break; } let at = w.current; after[at].take_turn(&mut w, at); if w.winner.is_none() && w.current == at { w.apply(at, &Action::EndTurn).unwrap(); } } let s = civvis::protocol::save_value(&w).unwrap(); let again = civvis::protocol::save_value(&civvis::protocol::game_from_save(s.clone()).unwrap()).unwrap(); if s != again { note(&mut found, format!("SAVE UNLIKE after {kind}"), format!("seed {seed} t{turn} p{pid} {js}")); } }));
                        if r.is_err() { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("LATER {kind} {said}"), format!("seed {seed} t{turn} p{pid} {js}")); }
                    }
                }
            } else if g.players[pid].is_major() && g.players[pid].alive && g.turn > 3 && !skip && d.pct(7) {
                skip = true;
                let turn = g.turn; let mut w = g.clone(); if d.pct(80) { match catch_unwind(AssertUnwindSafe(|| enrich(&mut w, pid, &mut d, &pools))) { Ok(()) => {} Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("ENRICH {said}"), format!("seed {seed} t{turn}")); w = g.clone(); } } } let mut base = w.clone(); let mut refused: Vec<Action> = Vec::new();
                let check = |base: &Game, refused: &mut Vec<Action>, found: &mut Found| {
                    if refused.is_empty() { return; }
                    let s0 = bytes(base); let mut b = base.clone();
                    for a in refused.iter() { let _ = catch_unwind(AssertUnwindSafe(|| b.apply(pid, a))); }
                    if bytes(&b) != s0 { let mut b = base.clone(); let mut s = s0; for a in refused.iter() { let r = b.apply(pid, a); let n = bytes(&b); if n != s { let js = serde_json::to_value(a).unwrap(); let c = what_changed(&s, &n); let c0: String = c.split(':').next().unwrap_or("").chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect(); note(found, format!("CHANGED {} {c0}", js["type"]), format!("seed {seed} t{turn} p{pid} {js} said {r:?} :: {c}")); s = n; } } }
                    refused.clear();
                };
                if std::env::var("NONSENSE").is_ok() {
                    for round in 0..orders / 20 {
                        if w.current != pid || w.winner.is_some() || !w.players[pid].alive { break; }
                        let offers = w.legal_actions(pid); let t = table(&w, pid); let mut tried: BTreeMap<String, usize> = BTreeMap::new(); let mut c = w.clone();
                        let mut list: Vec<Value> = offers.iter().map(|a| serde_json::to_value(a).unwrap()).collect(); for _ in 0..600 { list.push(draw(&mut d, &w, &t, &pools)); }
                        for js in &list { for nth in 0..4 {
                            let mut n = nth; let Some(bad) = nonsense(js, &mut n, true) else { break };
                            let who = js["unit"].as_u64().and_then(|u| w.units.get(&(u as u32))).map(|u| u.kind.to_string()).unwrap_or_default(); let place = js["city"].as_u64().or(js["item"]["city"].as_u64()).unwrap_or(0);
                            let e = tried.entry(format!("{} {who} {place} {nth} {:?}", js["type"], js["item"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()))).or_default(); *e += 1; if *e > 2 { continue; }
                            let Ok(a) = serde_json::from_value::<Action>(bad.clone()) else { continue }; let kind = kind_of(&a); let e = tally.entry(kind.clone()).or_default(); e.0 += 1;
                            match catch_unwind(AssertUnwindSafe(|| c.apply(pid, &a))) {
                                Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("PANIC {kind} {said}"), format!("seed {seed} t{turn} p{pid} {bad}")); c = w.clone(); }
                                Ok(Ok(())) => { note(&mut found, format!("TOOK NONSENSE {kind}"), format!("seed {seed} t{turn} p{pid} {bad}")); c = w.clone(); }
                                Ok(Err(_)) => {} } } }
                        if bytes(&c) != bytes(&w) { note(&mut found, "NONSENSE CHANGED THE WORLD".into(), format!("seed {seed} t{turn} p{pid} round {round} {}", what_changed(&bytes(&w), &bytes(&c)))); }
                        for _ in 0..15 { let o = w.legal_actions(pid); let by: std::collections::BTreeSet<String> = o.iter().map(kind_of).filter(|k| k != "end_turn").collect(); let by: Vec<String> = by.into_iter().collect(); let Some(k) = d.of(&by) else { break }; let of: Vec<Action> = o.into_iter().filter(|a| kind_of(a) == k).collect(); let a = d.of(&of).unwrap(); let _ = w.apply(pid, &a); if w.current != pid || w.winner.is_some() { break; } }
                    }
                    continue 'play;
                }
                for _ in 0..orders {
                    if w.current != pid || w.winner.is_some() || !w.players[pid].alive { break; }
                    let offers = w.legal_actions(pid); let t = table(&w, pid);
                    let mut kinds: BTreeMap<String, Vec<&Action>> = BTreeMap::new(); for a in &offers { if *a != Action::EndTurn { kinds.entry(kind_of(a)).or_default().push(a); } }
                    if kinds.is_empty() { break; }
                    // The kind taken least so far, most of the time.
                    let mut by: Vec<(usize, String)> = kinds.keys().map(|k| (tally.get(k).map_or(0, |t| t.1), k.clone())).collect(); by.sort();
                    let kind = by[if d.pct(60) { d.below(3.min(by.len())) } else { d.below(by.len()) }].1.clone();
                    let real = (*d.of(&kinds[&kind]).unwrap()).clone(); let js = serde_json::to_value(&real).unwrap();
                    // A dozen spoiled copies of it, then the order itself.
                    for _ in 0..12 {
                        let mut a = js.clone(); let keys: Vec<String> = a.as_object().unwrap().keys().filter(|k| *k != "type").cloned().collect(); let Some(k) = d.of(&keys) else { break };
                        let mut set = false;
                        for _ in 0..60 { let other = draw(&mut d, &w, &t, &pools); if let Some(v) = other.get(&k) { if std::mem::discriminant(v) == std::mem::discriminant(&a[&k]) { a[&k] = v.clone(); set = true; break; } } }
                        if !set { continue; }
                        let Ok(a) = serde_json::from_value::<Action>(a.clone()) else { continue };
                        let e = tally.entry(kind.clone()).or_default(); e.0 += 1;
                        let mut c = base.clone();
                        match catch_unwind(AssertUnwindSafe(|| c.apply(pid, &a))) {
                            Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("PANIC {kind} {said}"), format!("seed {seed} t{turn} p{pid} {}", serde_json::to_value(&a).unwrap())); }
                            Ok(Err(_)) => refused.push(a),
                            Ok(Ok(())) => {}
                        }
                    }
                    check(&base, &mut refused, &mut found);
                    let r = catch_unwind(AssertUnwindSafe(|| w.apply(pid, &real)));
                    let e = tally.entry(kind.clone()).or_default(); e.0 += 1;
                    match r {
                        Err(_) => { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("PANIC-LEGAL {kind} {said}"), format!("seed {seed} t{turn} p{pid} {js}")); w = base.clone(); }
                        Ok(Err(why)) => { let why: String = why.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect(); note(&mut found, format!("OFFERED-REFUSED {kind} {why:.80}"), format!("seed {seed} t{turn} p{pid} {js}")); refused.push(real); check(&base, &mut refused, &mut found); w = base.clone(); }
                        Ok(Ok(())) => { e.1 += 1; base = w.clone(); }
                    }
                }
                let mut after = ais.clone();
                let r = catch_unwind(AssertUnwindSafe(|| { for _ in 0..2 * w.players.len() { if w.winner.is_some() { break; } let at = w.current; after[at].take_turn(&mut w, at); if w.winner.is_none() && w.current == at { w.apply(at, &Action::EndTurn).unwrap(); } } let s = civvis::protocol::save_value(&w).unwrap(); let again = civvis::protocol::save_value(&civvis::protocol::game_from_save(s.clone()).unwrap()).unwrap(); if s != again { let (x, y) = (serde_json::to_vec(&s).unwrap(), serde_json::to_vec(&again).unwrap()); panic!("UNLIKE t{} {}", w.turn, what_changed(&x, &y)); } }));
                if r.is_err() { let said = SAID.with(|s| s.borrow().clone()); note(&mut found, format!("LATER {said}"), format!("seed {seed} t{turn} p{pid}")); }
            }
            skip = false;
            ais[pid].take_turn(&mut g, pid);
            if g.winner.is_none() && g.current == pid { g.apply(pid, &Action::EndTurn).unwrap(); }
        }
        (found, tally)
    });
    let mut found = Found::new(); let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (f, t) in rows { for (k, (n, x)) in f { found.entry(k).or_insert((0, x)).0 += n; } for (k, (a, b)) in t { let e = tally.entry(k).or_default(); e.0 += a; e.1 += b; } }
    println!("orders {} taken {}", tally.values().map(|t| t.0).sum::<usize>(), tally.values().map(|t| t.1).sum::<usize>());
    println!("taken by kind: {}", tally.iter().map(|(k, t)| format!("{k} {}", t.1)).collect::<Vec<_>>().join(", "));
    let all: std::collections::BTreeSet<&str> = KINDS.iter().map(|k| k.0).collect();
    println!("never taken: {}", all.iter().filter(|k| tally.get(**k).is_none_or(|t| t.1 == 0)).copied().collect::<Vec<_>>().join(" "));
    for (k, (n, x)) in &found { println!("{n}\t{k}\n\t\t{x}"); }
}
