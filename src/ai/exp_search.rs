//! PRIVATE EXPERIMENT, never to be committed or pushed. What would the measured seat's economy be
//! worth if each new economy build were chosen by playing the choices forward?
//! `CIVVIS_EXP_SEARCH="last_turn,horizon,margin_pct"` turns it on.
//! The rivals stand still in the forecast, so soldiers, walls, encampments and wonders the seat
//! chose are never touched, and none is ever proposed.
use super::{Ai, SiteShortcuts};
use crate::game::{Action, Game, Item};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

struct Idle;
impl Ai for Idle {
    fn take_turn(&mut self, _: &mut Game, _: usize) {}
}

enum Seat { Own(Box<dyn Ai + Send>), Other(Idle) }
impl Ai for Seat {
    fn uses_player_observation(&self) -> bool { match self { Seat::Own(a) => a.uses_player_observation(), Seat::Other(_) => false } }
    fn take_turn(&mut self, g: &mut Game, pid: usize) { match self { Seat::Own(a) => a.take_turn(g, pid), Seat::Other(a) => a.take_turn(g, pid) } }
    fn kept_yields_mode(&self) -> super::player::ViewYields { match self { Seat::Own(a) => a.kept_yields_mode(), Seat::Other(_) => super::player::ViewYields::Kept } }
}

#[derive(Default)]
struct State { heads: BTreeMap<u32, Option<Item>>, turn: u32, asked: u32, changed: u32, tried: u32, gain: f64 }
thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    static HOLDS: RefCell<BTreeMap<u32, Item>> = const { RefCell::new(BTreeMap::new()) };
    static OTHERS: RefCell<Vec<Option<Box<dyn Ai + Send>>>> = const { RefCell::new(Vec::new()) };
    static STATE: RefCell<BTreeMap<usize, State>> = const { RefCell::new(BTreeMap::new()) };
}

fn setting() -> Option<(u32, u32, f64, bool)> {
    static S: std::sync::OnceLock<Option<(u32, u32, f64, bool)>> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        let v = std::env::var("CIVVIS_EXP_SEARCH").ok()?;
        let p: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        (p.len() == 4).then(|| (p[0] as u32, p[1] as u32, p[2], p[3] > 0.0))
    })
}

fn economy(g: &Game, item: &Item) -> bool {
    match item {
        Item::Unit { unit } => matches!(unit.as_str(), "settler" | "builder" | "trader"),
        Item::Building { building } => !g.rules.is_wall(*building),
        Item::District { district, .. } => !matches!(g.district_family(*district).as_str(), "encampment" | "spaceport" | "aerodrome"),
        _ => false,
    }
}

fn same(a: &Item, b: &Item) -> bool {
    match (a, b) {
        (Item::District { district: x, .. }, Item::District { district: y, .. }) => x == y,
        _ => a == b,
    }
}

fn drop_finished(g: &Game, pid: usize, holds: &mut BTreeMap<u32, Item>) {
    holds.retain(|cid, item| g.cities.get(cid).is_some_and(|c| c.owner == pid && c.queue.first() == Some(item)));
}

fn keep_held(g: &mut Game, pid: usize, holds: &mut BTreeMap<u32, Item>) {
    holds.retain(|cid, item| {
        let Some(city) = g.cities.get(cid) else { return false };
        match city.queue.first() {
            Some(head) if head == item => true,
            Some(head) if !economy(g, head) => false,
            _ => g.can_produce(pid, *cid, item) && g.apply(pid, &Action::Produce { city: *cid, item: item.clone() }).is_ok(),
        }
    });
}

fn worth(g: &Game, pid: usize) -> f64 {
    g.player_city_ids(pid).into_iter().map(|cid| {
        let y = g.city_yields(cid);
        y.production + y.science + 0.5 * y.culture + 0.4 * y.gold + 0.3 * y.faith + 0.3 * y.food
    }).sum()
}

fn play(g: &Game, me: &dyn Ai, pid: usize, holds: &BTreeMap<u32, Item>, horizon: u32) -> Option<f64> {
    let mut world = g.clone();
    let mut inner = me.fork()?;
    inner.set_site_shortcuts(me.site_shortcuts());
    let mut seats: Vec<Seat> = OTHERS.with_borrow(|others| (0..world.players.len())
        .map(|seat| others.get(seat).and_then(|a| a.as_ref()).and_then(|a| a.fork()).map_or(Seat::Other(Idle), Seat::Own))
        .collect());
    seats[pid] = Seat::Own(inner);
    let outer = HOLDS.replace(holds.clone());
    let stop = g.turn + horizon;
    if world.apply(pid, &Action::EndTurn).is_err() { HOLDS.set(outer); return None; }
    let mut sum = 0.0;
    super::run_game_until(&mut world, &mut seats, Some(stop), |w: &Game| sum += worth(w, pid));
    HOLDS.set(outer);
    Some(sum + 30.0 * worth(&world, pid))
}

/// Keep a copy of every other seat's agent for this turn's forecasts.
pub(super) fn note_others<A: Ai>(ais: &[A], g: &Game, pid: usize) {
    let Some((last, _, _, rivals)) = setting() else { return };
    if !rivals || INSIDE.get() || g.turn > last || !g.players[pid].is_major() || !g.is_handicap_exempt(pid) { return; }
    OTHERS.set(ais.iter().enumerate().map(|(seat, ai)| if seat == pid { None } else { ai.fork() }).collect());
}

pub(super) fn before(g: &Game, pid: usize) {
    if setting().is_none() || !g.is_handicap_exempt(pid) { return; }
    if !INSIDE.get() {
        STATE.with_borrow_mut(|all| {
            let state = all.entry(pid).or_default();
            if g.turn < state.turn || g.turn <= 1 { *state = State::default(); HOLDS.set(BTreeMap::new()); }
            state.turn = g.turn;
        });
    }
    HOLDS.with_borrow_mut(|holds| drop_finished(g, pid, holds));
}

/// `CIVVIS_EXP_SETTLE="10:2,18:3,28:4,38:5"`: from each turn on, that many cities, walking Settlers and
/// Settlers in production together; the strongest city that can builds the missing one, paid as usual.
/// The last pair is `end:0`.
fn settle(g: &mut Game, pid: usize) {
    static PLAN: std::sync::OnceLock<Vec<(u32, usize)>> = std::sync::OnceLock::new();
    let plan = PLAN.get_or_init(|| {
        std::env::var("CIVVIS_EXP_SETTLE").unwrap_or_default().split(',')
            .filter_map(|v| { let (t, n) = v.split_once(':')?; Some((t.parse().ok()?, n.parse().ok()?)) }).collect()
    });
    let Some(&(_, want)) = plan.iter().rev().find(|(t, _)| g.turn >= *t) else { return };
    if want == 0 || INSIDE.get() || g.current != pid || g.winner.is_some() || !g.is_handicap_exempt(pid) { return; }
    let settler = Item::Unit { unit: crate::name!("settler") };
    let cities = g.player_city_ids(pid);
    let afield = g.player_unit_ids(pid).into_iter().filter(|uid| g.units[uid].kind == "settler").count();
    let making = cities.iter().filter(|cid| g.cities[cid].queue.first() == Some(&settler)).count();
    if cities.len() + afield + making >= want { return; }
    let best = cities.into_iter()
        .filter(|cid| g.cities[cid].queue.first() != Some(&settler) && g.can_produce(pid, *cid, &settler))
        .max_by(|a, b| g.city_yields(*a).production.total_cmp(&g.city_yields(*b).production));
    if let Some(cid) = best {
        let from = g.cities[&cid].queue.first().cloned();
        let ok = g.apply(pid, &Action::Produce { city: cid, item: settler }).is_ok();
        if std::env::var_os("CIVVIS_EXP_LEADER_LOG").is_some() { eprintln!("SETTLE t{} city {cid} {ok} from {from:?}", g.turn); }
    }
}

pub(super) fn after(ai: &super::AdvancedAi, g: &mut Game, pid: usize) {
    settle(g, pid);
    let Some((last, horizon, margin, _)) = setting() else { return };
    if g.current != pid || g.winner.is_some() || !g.is_handicap_exempt(pid) { return; }
    let mut held = HOLDS.take();
    keep_held(g, pid, &mut held);
    HOLDS.set(held.clone());
    if INSIDE.get() { return; }
    let mut state = STATE.with_borrow_mut(|all| std::mem::take(all.entry(pid).or_default()));
    if g.turn <= last {
        for cid in g.player_city_ids(pid) {
            let head = g.cities[&cid].queue.first().cloned();
            let fresh = state.heads.get(&cid) != Some(&head);
            if held.contains_key(&cid) || !fresh || head.as_ref().is_some_and(|h| !economy(g, h)) { state.heads.insert(cid, head); continue; }
            let mut choices: Vec<Item> = Vec::new();
            for item in g.producible_items(pid, cid) {
                if !economy(g, &item) || head.as_ref().is_some_and(|h| same(h, &item)) { continue; }
                if let Item::District { district, pos } = &item {
                    let value = g.district_yields(*district, *pos).total();
                    if let Some(at) = choices.iter().position(|c| same(c, &item)) {
                        if let Item::District { pos: old, .. } = &choices[at] {
                            if value > g.district_yields(*district, *old).total() { choices[at] = item.clone(); }
                        }
                        continue;
                    }
                }
                choices.push(item);
            }
            INSIDE.set(true);
            state.asked += 1;
            let base = play(g, ai, pid, &held, horizon);
            let mut best: Option<(f64, Item)> = None;
            if let Some(base) = base {
                for item in choices {
                    let mut trial = g.clone();
                    if trial.apply(pid, &Action::Produce { city: cid, item: item.clone() }).is_err() { continue; }
                    let mut holds = held.clone();
                    holds.insert(cid, item.clone());
                    state.tried += 1;
                    if let Some(v) = play(&trial, ai, pid, &holds, horizon) {
                        if v > base * (1.0 + margin / 100.0) && best.as_ref().is_none_or(|b| v > b.0) { best = Some((v, item)); }
                    }
                }
                if let Some((v, item)) = best {
                    if g.apply(pid, &Action::Produce { city: cid, item: item.clone() }).is_ok() {
                        state.changed += 1;
                        state.gain += v / base - 1.0;
                        if std::env::var_os("CIVVIS_EXP_LEADER_LOG").is_some() {
                            eprintln!("SEARCH {{\"turn\":{},\"city\":{cid},\"from\":\"{:?}\",\"to\":\"{:?}\",\"gain\":{:.3}}}", g.turn, head, item, v / base - 1.0);
                        }
                        held.insert(cid, item);
                    }
                }
            }
            INSIDE.set(false);
            let head = g.cities[&cid].queue.first().cloned();
            state.heads.insert(cid, head);
        }
        if g.turn == last { eprintln!("SEARCHSUM asked {} tried {} changed {} mean gain {:.3}", state.asked, state.tried, state.changed, state.gain / f64::from(state.changed.max(1))); }
    }
    HOLDS.set(held);
    STATE.with_borrow_mut(|all| { all.insert(pid, state); });
}
