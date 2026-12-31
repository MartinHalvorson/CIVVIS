//! CIVVIS foundation primitives: axial hex and icosahedral globe geometry,
//! deterministic RNG and fractals, interned names, deterministic/fast maps,
//! compact explored-tile sets, small lists kept on the stack, shared comparator
//! sorting, and the observer reasoning journal.
#![allow(rustdoc::private_intra_doc_links)]

/// The directory this crate was compiled in. See `civvis::engine_compiled_in`.
pub const COMPILED_IN: &str = env!("CARGO_MANIFEST_DIR");

pub mod compare;
pub mod effect_map;
pub mod explored_set;
pub mod fast_map;
pub mod fractal;
pub mod hex;
pub mod idmap;
pub mod math;
pub mod name;
pub mod name_set;
pub mod reasoning;
pub mod residues;
pub mod rng;
pub mod shared_sort;
pub mod small_list;
pub mod specmap;
pub mod sphere;

/// Axial hex coordinate `(q, r)`.
pub type Pos = (i32, i32);
