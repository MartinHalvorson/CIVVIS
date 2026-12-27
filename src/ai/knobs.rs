//! SCRATCH, never shipped: every plain constant of the AI times or over a step, drawn for each seat of each game.
//! HX_KNOBS=1.35: a draw a seat. HX_STEP=1: every second seat plays the fixed factors of knob_step.txt (to the power HX_STEP).
use std::cell::{Cell, UnsafeCell};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::LazyLock;
pub const N: usize = 2600;
pub const WEIGHTS_AT: usize = 2500;
type Row = Box<(u64, [f64; N])>;
thread_local! {
    static FACT: UnsafeCell<Vec<Row>> = const { UnsafeCell::new(Vec::new()) };
    static CUR: Cell<*const [f64; N]> = const { Cell::new(std::ptr::null()) };
}
pub static READ: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
fn env(name: &str) -> f64 { std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0.0) }
static KNOBS: LazyLock<f64> = LazyLock::new(|| env("HX_KNOBS"));
static GROUP: LazyLock<f64> = LazyLock::new(|| env("HX_GROUP"));
static STEP: LazyLock<f64> = LazyLock::new(|| env("HX_STEP"));
static FIXED: LazyLock<Vec<f64>> = LazyLock::new(|| {
    let mut v = vec![1.0; N];
    for l in include_str!("knob_step.txt").lines() {
        let mut p = l.split_whitespace();
        if let (Some(i), Some(x)) = (p.next(), p.next()) { v[i.parse::<usize>().unwrap()] = x.parse::<f64>().unwrap().powf(*STEP); }
    }
    v
});
/// The key of a seat, 0 for one that plays the constants as they are.
pub fn key(seed: u64, seat: usize) -> u64 {
    if *KNOBS > 0.0 || (*STEP != 0.0 && (seed as usize + seat) % 2 == 0) { seed * 8 + seat as u64 + 1 } else { 0 }
}
pub fn draw(key: u64, id: usize) -> f64 {
    if key == 0 { return 1.0; }
    if *STEP != 0.0 { return FIXED[id]; }
    if (*GROUP == 1.0 && id >= WEIGHTS_AT) || (*GROUP == 2.0 && id < WEIGHTS_AT) { return 1.0; }
    // Half the constants stay as they are, a quarter goes up and a quarter down.
    match level(key, id) { 1 => *KNOBS, -1 => 1.0 / *KNOBS, _ => 1.0 }
}
/// The draw of one constant for one seat: 1 up, -1 down, 0 as it is.
pub fn level(key: u64, id: usize) -> i32 {
    let mut h = key ^ (id as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15);
    h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd); h ^= h >> 33; h = h.wrapping_mul(0xc4ceb9fe1a85ec53); h ^= h >> 33;
    match h & 3 { 0 => 1, 1 => -1, _ => 0 }
}
pub struct Turn(*const [f64; N]);
impl Drop for Turn { fn drop(&mut self) { CUR.set(self.0); } }
/// The constants of this seat until the guard is dropped.
pub fn enter(key: u64) -> Turn {
    let before = Turn(CUR.get());
    if key == 0 { CUR.set(std::ptr::null()); return before; }
    FACT.with(|c| {
        // One thread, and a row lives in its own box; rows go only when a new game starts at depth 0.
        let rows = unsafe { &mut *c.get() };
        if !rows.iter().any(|r| r.0 == key) {
            if before.0.is_null() { rows.retain(|r| (r.0 - 1) / 8 == (key - 1) / 8); }
            let mut row: Row = Box::new((key, [1.0; N]));
            for id in 0..N { row.1[id] = draw(key, id); }
            rows.push(row);
        }
        CUR.set(&rows.iter().find(|r| r.0 == key).unwrap().1);
    });
    before
}
#[inline]
fn factor(id: usize) -> f64 {
    let p = CUR.get();
    if p.is_null() { return 1.0; }
    if READ[id].load(Relaxed) == 0 { READ[id].store(1, Relaxed); }
    unsafe { (*p)[id] }
}
/// A whole number times its factor; one of 1 to 4 that would not move goes up or down by one.
#[inline]
fn whole(id: usize, v: f64) -> f64 {
    let x = factor(id);
    if x == 1.0 { return v; }
    let to = (v * x).round();
    if to == v && v >= 1.0 { if x > 1.0 { v + 1.0 } else { v - 1.0 } } else { to }
}
#[inline] pub fn f(id: usize, v: f64) -> f64 { v * factor(id) }
#[inline] pub fn f32k(id: usize, v: f32) -> f32 { v * factor(id) as f32 }
#[inline] pub fn u(id: usize, v: u32) -> u32 { whole(id, f64::from(v)) as u32 }
#[inline] pub fn i(id: usize, v: i32) -> i32 { whole(id, f64::from(v)) as i32 }
#[inline] pub fn z(id: usize, v: usize) -> usize { whole(id, v as f64) as usize }
#[inline] pub fn u6(id: usize, v: u64) -> u64 { if CUR.get().is_null() { v } else { whole(id, v as f64) as u64 } }
#[inline] pub fn i6(id: usize, v: i64) -> i64 { if CUR.get().is_null() { v } else { whole(id, v as f64) as i64 } }
/// A clamp that does not panic when a drawn floor passes its ceiling.
pub trait KClamp: Sized + PartialOrd + Copy {
    fn kclamp(self, low: Self, high: Self) -> Self {
        if low > high { return high; }
        if self < low { low } else if self > high { high } else { self }
    }
}
impl<T: Sized + PartialOrd + Copy> KClamp for T {}
pub fn report() {
    if let Ok(p) = std::env::var("HX_KNOBREADS") {
        let t: String = READ.iter().enumerate().map(|(i, n)| format!("{i} {}\n", n.load(Relaxed))).collect();
        let _ = std::fs::write(p, t);
    }
}
