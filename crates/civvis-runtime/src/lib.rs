//! CIVVIS runtime and evaluation primitives: deterministic worker pool and
//! panicking-worker cancellation (`parallel`), neural scalar position
//! evaluator (`valuenet::ValueNet`), and pointer-style linear action policy
//! (`valuenet::ActionPolicy`).
#![allow(rustdoc::private_intra_doc_links)]

/// The directory this crate was compiled in. See `civvis::engine_compiled_in`.
pub const COMPILED_IN: &str = env!("CARGO_MANIFEST_DIR");

pub mod parallel;
pub mod pools;
pub mod sha256;
pub mod valuenet;
