//! Resolve the 4v4 East-West roles before assigning the map's major sites.
use super::*;

impl GameOptions {
    /// Each side's first two players are the back line. The low bit of the
    /// independent map seed chooses which team starts in the west.
    pub(super) fn first_team_west(&self) -> Option<bool> {
        (self.map_script == MapScript::EastWest
            && self.map_topology == MapTopology::Flat
            && self.players == 8
            && self.teams == [0, 1, 1, 0, 1, 0, 0, 1].map(Some)
            && self.width >= 74
            && self.height >= 46)
            .then_some(self.seed & 1 == 0)
    }
}

/// A general bias shuffle could move a coastal leader to the front or
/// leave one team with both halves of the continent.
pub(super) fn assign_lines(
    rules: &Rules,
    map: &WorldMap,
    starts: &mut [Pos],
    majors: &[String],
    rng: &mut Rng,
) {
    for [a, b] in [[0, 3], [1, 2], [4, 7], [5, 6]] {
        let mut pair = [starts[a], starts[b]];
        let civs = [majors[a].clone(), majors[b].clone()];
        mapgen::assign_starts_by_bias(rules, map, &mut pair, &civs, rng);
        [starts[a], starts[b]] = pair;
    }
}
