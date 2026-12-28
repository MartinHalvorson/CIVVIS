//! Final spacing for generated Premier starts. An imported BBM board bypasses this step.
use super::*;
use crate::setup::{BaseRuleset, PREMIER_MAPS, PREMIER_TEAMS};

#[cfg(test)]
mod tests;

impl GameOptions {
    pub(super) fn premier_minor_spacing(&self) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self.map_topology == MapTopology::Flat
            && self.players == PREMIER_TEAMS.len()
            && self.teams == PREMIER_TEAMS.map(Some)
            && PREMIER_MAPS.contains(&self.map_script.id())
    }
}

impl Game {
    /// The normal map generator can relax the major-to-minor buffer, even
    /// while meeting the minimum for founding a city. The Premier rule is
    /// measured from the major's initial settler, before the first move.
    pub(super) fn premier_minor_site(
        &self,
        preferred: Pos,
        majors: &[Pos],
        pending: &[Pos],
    ) -> Pos {
        let clear = |pos| majors.iter().all(|&at| self.wdist(pos, at) > 6);
        if clear(preferred) {
            return preferred;
        }
        let origin = &self.map.tiles[&preferred];
        self.map
            .tiles
            .values()
            .filter(|tile| {
                tile.improvement.is_none()
                    && tile.owner_city.is_none()
                    && self.terrain_allows_founding(tile)
                    && clear(tile.pos)
                    && self
                        .cities
                        .values()
                        .all(|city| self.wdist(tile.pos, city.pos) >= 4)
                    && pending.iter().all(|&pos| self.wdist(tile.pos, pos) >= 4)
            })
            // Prefer a small move from the site selected by start bias.
            // Coordinates settle ties independently of map iteration order.
            .min_by_key(|tile| {
                (
                    self.wdist(tile.pos, preferred),
                    tile.continent != origin.continent,
                    tile.terrain != origin.terrain,
                    tile.pos,
                )
            })
            // Preserve the roster if the whole map is too crowded. The
            // start review still reports the actual distance and holds it.
            .map_or(preferred, |tile| tile.pos)
    }
}
