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

pub use civvis_foundation::{
    effect_map, explored_set, fractal, hex, idmap, name, name_set, reasoning, rng, shared_sort,
    specmap, sphere, think, Pos,
};
pub(crate) use civvis_foundation::{fast_map, small_list};
pub use civvis_mapgen::{historical_terrain, mapgen, trafalgar};
pub use civvis_rules::{
    city_states, civ6, great_person_words, historical_scenarios, leader_roster, mods, pedia, rules,
    setup, shown_names, validate,
};
pub use civvis_world::world;

/// Whether every crate of the engine was compiled in `checkout`, the
/// `CARGO_MANIFEST_DIR` of the program that asks.
///
/// ⚠ Two worktrees that build into one `--target-dir` can swap engines. Cargo
/// names a workspace's artifacts alike in every worktree and tells a stale one
/// by its files' times alone, so when the second worktree's files are older
/// than the first one's build, the second program links the first one's engine
/// (2026-12-24). An A/B built that way plays one engine twice.
pub fn engine_compiled_in(checkout: &str) -> bool {
    all_compiled_in(
        checkout,
        env!("CARGO_MANIFEST_DIR"),
        &[
            civvis_mapgen::COMPILED_IN,
            civvis_world::COMPILED_IN,
            civvis_rules::COMPILED_IN,
            civvis_foundation::COMPILED_IN,
        ],
    )
}

/// `parts` are the crates under `crates/`, two directories below the checkout.
fn all_compiled_in(checkout: &str, engine: &str, parts: &[&str]) -> bool {
    let checkout = std::path::Path::new(checkout);
    std::path::Path::new(engine) == checkout
        && parts
            .iter()
            .all(|part| std::path::Path::new(part).ancestors().nth(2) == Some(checkout))
}

#[cfg(test)]
mod compiled_in_tests {
    use super::*;

    #[test]
    fn one_crate_from_another_checkout_is_enough_to_say_no() {
        let base = [
            "/b/crates/civvis-mapgen",
            "/b/crates/civvis-world",
            "/b/crates/civvis-rules",
            "/b/crates/civvis-foundation",
        ];
        assert!(all_compiled_in("/b", "/b", &base));
        assert!(!all_compiled_in("/b", "/a", &base));
        for index in 0..base.len() {
            let mut borrowed = base;
            borrowed[index] = borrowed[index].strip_prefix("/b").unwrap();
            let owned = format!("/a{}", borrowed[index]);
            borrowed[index] = owned.as_str();
            assert!(!all_compiled_in("/b", "/b", &borrowed));
        }
    }

    #[test]
    fn these_tests_run_on_this_checkouts_own_engine() {
        assert!(
            engine_compiled_in(env!("CARGO_MANIFEST_DIR")),
            "part of the engine was compiled in another checkout: use a --target-dir of its own"
        );
    }
}

pub mod action_space;
pub mod actionlog;
pub mod ai;
pub mod belief;
pub mod chaos_monkey;
pub mod doctrine;
pub mod elo;
pub mod evolve;
pub mod game;
/// Rival chairs that fight like the live host: the harness switch
/// `--rival-host-tactics` and the census that reads any opponent's tactics.
pub mod host_tactics;
pub mod mirror;
pub mod obs;
pub mod odds;
pub mod parallel;
mod per_rules;
pub mod protocol;
/// Rival declaration pace, RHAI army scaling, and diplomatic mood harness
/// shared by `gene_screen` and `decision_corpus`.
pub mod rival_war_pace;
pub mod routes;
#[rustfmt::skip]
pub mod obs_tensor;
#[cfg(any(test, target_arch = "wasm32"))]
mod pools;
pub mod server;
pub mod simultaneous;
pub mod skirmish;
pub mod strategic;
pub mod strategies;
pub mod trade_decider;
pub mod valuenet;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[test]
fn every_firaxis_improvement_type_has_a_ruleset_entry_or_named_alias() {
    // This is the game-data type inventory rather than a hand-picked list
    // of common Builder actions. Use the actual native board translator:
    // an alias listed only in this test can pass while the live board drops it.
    let type_names: Vec<String> =
        serde_json::from_str(include_str!("../data/civ6_type_names.json")).unwrap();
    let improvement_types: Vec<_> = type_names
        .iter()
        .filter(|name| name.starts_with("IMPROVEMENT_"))
        .collect();
    assert_eq!(
        improvement_types.len(),
        72,
        "the audited Firaxis type inventory changed"
    );

    let rules = rules::Rules::embedded();
    for type_name in improvement_types {
        let improvement = mirror::civvis_improvement_name(type_name);
        assert!(
            rules.improvements.contains_key(improvement.as_str()),
            "{type_name} has no CIVVIS improvement entry ({improvement})"
        );
    }

    // The scenario and Secret Society markers are real serialized map
    // objects, but must not leak into the ordinary Builder menu.
    for improvement in [
        "ancient_tower_defense",
        "ancient_trap_defense",
        "buried_treasure",
        "floating_treasure",
        "grieving_gift",
        "improvised_trap",
        "modern_tower_defense",
        "modern_trap_defense",
        "popped_goody",
        "supply_drop",
        "vampire_castle",
    ] {
        assert!(
            rules.improvements[improvement].unbuildable,
            "scenario-only {improvement} must not become a standard Builder action"
        );
    }
}

thread_local! { static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
pub(crate) fn logged<R>(f: impl FnOnce() -> R) -> R { DEPTH.set(DEPTH.get() + 1); let r = f(); DEPTH.set(DEPTH.get() - 1); r }
pub(crate) fn loud() -> bool { DEPTH.get() == 0 }
pub(crate) trait Show { fn show(&self) -> String; }
macro_rules! shown { ($($t:ty),*) => { $(impl Show for $t { fn show(&self) -> String { format!("{:?}", self) } })* } }
shown!(usize, i32, i64, u32, f64, bool, str, String, civvis_foundation::name::Name);
impl Show for crate::game::City { fn show(&self) -> String { format!("c{}", self.id) } }
impl Show for crate::game::Game { fn show(&self) -> String { "view".to_string() } }
impl<T: Show + ?Sized> Show for &T { fn show(&self) -> String { (**self).show() } }
impl<T: Show> Show for Option<T> { fn show(&self) -> String { self.as_ref().map_or("-".to_string(), |x| x.show()) } }
impl<T: Show> Show for Vec<T> { fn show(&self) -> String { format!("[{}]", self.iter().map(|x| x.show()).collect::<Vec<_>>().join(" ")) } }
impl<T: Show> Show for std::sync::Arc<T> { fn show(&self) -> String { (**self).show() } }
impl<T: Show> Show for std::collections::BTreeSet<T> { fn show(&self) -> String { format!("{{{}}}", self.iter().map(|x| x.show()).collect::<Vec<_>>().join(" ")) } }
impl<A: Show, B: Show> Show for (A, B) { fn show(&self) -> String { format!("({} {})", self.0.show(), self.1.show()) } }
impl<A: Show, B: Show> Show for std::collections::BTreeMap<A, B> { fn show(&self) -> String { format!("{{{}}}", self.iter().map(|x| x.0.show()).collect::<Vec<_>>().join(" ")) } }
impl Show for crate::game::Action { fn show(&self) -> String { format!("{:?}", self) } }
impl Show for crate::game::QuickDeal { fn show(&self) -> String { format!("{:?}", self) } }
