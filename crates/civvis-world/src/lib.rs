//! CIVVIS world representation: tile state, dense copy-on-write tile grid,
//! cylinder/flat/Möbius/icosahedral/portal topologies, tile bitsets, and
//! fog-of-war tile memory.
#![allow(rustdoc::private_intra_doc_links)]

pub(crate) use civvis_foundation::{fast_map, hex, name, shared_sort, sphere, Pos};
pub(crate) use civvis_rules::setup;

/// The directory this crate was compiled in. See `civvis::engine_compiled_in`.
pub const COMPILED_IN: &str = env!("CARGO_MANIFEST_DIR");

pub mod world;

impl civvis_rules::rules::RuleTile for world::Tile {
    #[inline(always)]
    fn terrain(&self) -> name::Name {
        self.terrain
    }

    #[inline(always)]
    fn hills(&self) -> bool {
        self.hills
    }

    #[inline(always)]
    fn feature(&self) -> Option<name::Name> {
        self.feature
    }

    #[inline(always)]
    fn resource(&self) -> Option<name::Name> {
        self.resource
    }

    #[inline(always)]
    fn improvement(&self) -> Option<name::Name> {
        self.improvement
    }

    #[inline(always)]
    fn assumed_traversable(&self) -> bool {
        self.assumed_traversable
    }
}

impl civvis_rules::setup::WorldTopology for world::WorldMap {
    #[inline(always)]
    fn map_topology(&self) -> setup::MapTopology {
        match self.topology {
            world::Topology::Mobius => setup::MapTopology::Mobius,
            world::Topology::Portals { .. } => setup::MapTopology::Portals,
            _ => setup::MapTopology::of_solid(self.sphere().map(|sphere| sphere.solid())),
        }
    }
}
