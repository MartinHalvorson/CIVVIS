//! CIVVIS, the CIV VI Simulator — the engine: one pure-Rust crate
//! carrying the `data/` ruleset JSON, the action protocol, the mechanics, the
//! agents, and the GUI server. The Python reference implementation it was
//! ported from was removed on 2026-07-21 (`docs/ROADMAP.md`, v0.6), so there is
//! no second implementation to agree with; this one is deterministic per seed.
#![recursion_limit = "512"]
// ⭐ THIS CRATE DOCUMENTS ITS PRIVATE ITEMS ON PURPOSE. The reasoning lives in
// doc comments on the functions that carry it, and a public `enable_*` toggle
// links the private field it sets so a reader — or an IDE — can jump straight
// there. `rustdoc` warns because such a link cannot be followed in *published*
// docs; nothing here is published, and rewriting 78 of them into dead code
// spans would cost the navigation to buy nothing. A link that names something
// no longer in the crate is a different matter and still warns:
// `unresolved_intra_doc_links` stays on, and is what caught the envelope
// cache's argument for a mechanism deleted in #2163 (#2556).
#![allow(rustdoc::private_intra_doc_links)]

// ⭐ EVERY NATIVE BINARY ALLOCATES THROUGH mimalloc, NOT THE PLATFORM.
//
// The simulator clones whole boards to search, so allocation is not incidental
// work here — it is the inner loop's tax. `docs/SIMULATOR_PERFORMANCE.md` puts
// allocator and libc memory primitives at a **16.84%** roll-up, with macOS's own
// `_xzm_free` the largest single leaf in the profile at 3.66% self.
//
// One line in the library covers all twelve binaries, which is the point:
// `#[global_allocator]` is chosen by the final artifact, so stating it per
// binary means twelve chances for the next `[[bin]]` to be added without it and
// measure the platform allocator while every document says otherwise. Setting
// it in a library is normally rude because it overrides the choice of whoever
// links you — nobody links this one. The crate docs above say so in their first
// sentence: the Python implementation was removed, this is the only one, and
// nothing here is published.
//
// ⚠ Gated to native. `mimalloc` vendors a C library with no wasm32 target, and
// `Cargo.toml` gates the dependency itself to match; both halves are needed,
// because a `cfg`-ed out `static` still leaves an unbuildable crate in the
// dependency graph for `cargo check --target wasm32-unknown-unknown`.
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

// The browser build has no mimalloc to use. Its small blocks come from
// per-size pools laid over the target's own allocator (`pools.rs`), which is
// sound for exactly the build it is switched on for: one thread.
#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
#[global_allocator]
static GLOBAL: pools::Pooled<std::alloc::System> = pools::Pooled::new(std::alloc::System);

/// Measurement build only: which of the changes under test are on (`SW_ARMS`).
pub fn sw_arm(name: &str) -> bool {
    static ON: std::sync::OnceLock<[bool; 4]> = std::sync::OnceLock::new();
    let on = ON.get_or_init(|| {
        let arms = std::env::var("SW_ARMS").unwrap_or_default();
        let has = |name: &str| arms.split(',').any(|on| on == name);
        [has("view"), has("fert"), has("land"), has("landcost")]
    });
    match name {
        "view" => on[0],
        "fert" => on[1],
        "land" => on[2] || on[3],
        _ => on[3],
    }
}

pub mod action_space;
pub mod actionlog;
pub mod ai;
pub mod belief;
pub mod chaos_monkey;
pub mod city_states;
pub mod civ6;
pub mod doctrine;
pub mod effect_map;
pub mod elo;
pub mod evolve;
pub mod explored_set;
pub(crate) mod fast_map;
pub mod fractal;
pub mod game;
pub mod hex;
pub mod historical_scenarios;
pub mod historical_terrain;
/// Rival chairs that fight like the live host: the harness switch
/// `--rival-host-tactics` and the census that reads any opponent's tactics.
pub mod host_tactics;
pub mod idmap;
pub mod leader_roster;
pub mod mapgen;
pub mod mirror;
pub mod name;
pub mod obs;
pub mod odds;
pub mod parallel;
pub mod protocol;
pub mod routes;
#[rustfmt::skip]
pub mod obs_tensor;
pub mod mods;
pub mod pedia;
#[cfg(any(test, target_arch = "wasm32"))]
mod pools;
pub mod reasoning;
pub mod rng;
pub mod rules;
pub mod server;
pub mod setup;
pub mod shared_sort;
pub mod simultaneous;
pub mod skirmish;
pub mod specmap;
pub mod sphere;
pub mod strategic;
pub mod strategies;
pub mod trade_decider;
pub mod trafalgar;
pub mod validate;
pub mod valuenet;
pub mod world;

pub type Pos = (i32, i32);

#[cfg(test)]
mod tests;
