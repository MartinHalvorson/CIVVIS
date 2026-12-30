//! The steps a religious unit on the march will take, and which of them brings it on its way.
//!
//! A spreader with danger around it asks for the way to one city after another until it gets a
//! step that it can take. Late in a turn it often gets none: every safe tile beside it is one
//! that it has left this turn, which the march refuses, whatever the city. Then the city does
//! not matter, and neither does the road to it.
use crate::game::Game;
use crate::Pos;

#[derive(Default)]
pub(in crate::ai::advanced) struct SafeSteps {
    /// The tiles beside the unit that it can enter and that nobody dangerous reaches.
    pub(in crate::ai::advanced) tiles: Vec<Pos>,
    /// Those the march would not go to. While nothing on the board changes it will not later.
    refused: Vec<Pos>,
}

impl SafeSteps {
    pub(in crate::ai::advanced) fn new(tiles: Vec<Pos>) -> Self {
        SafeSteps {
            tiles,
            refused: Vec::new(),
        }
    }

    /// The march would go to none of these, whatever the city.
    pub(in crate::ai::advanced) fn all_refused(&self) -> bool {
        self.refused.len() == self.tiles.len()
    }

    /// The march would not go to the tiles that `others` tells of.
    pub(in crate::ai::advanced) fn refuse_those(&mut self, others: impl Fn(Pos) -> bool) {
        let refused = |tile: &Pos| self.refused.contains(tile) || others(*tile);
        self.refused = self.tiles.iter().copied().filter(refused).collect();
    }

    /// The march would not go to `step`, nor to the tiles that `others` tells of.
    pub(in crate::ai::advanced) fn refuse(&mut self, step: Pos, others: impl Fn(Pos) -> bool) {
        self.refuse_those(|tile| tile == step || others(tile));
    }

    /// The step toward `target`: the road's where that is safe, else the safe tile nearest to
    /// it, if one is nearer than here.
    ///
    /// With every safe tile refused and one of them nearer, that is a refused one wherever the
    /// road starts, and nobody searches for it.
    pub(in crate::ai::advanced) fn toward(
        &self,
        g: &Game,
        uid: u32,
        target: Pos,
        range: i32,
    ) -> Option<Pos> {
        let here = g.wdist(g.units[&uid].pos, target);
        let near = (self.tiles.iter()).map(|tile| (g.wdist(*tile, target), *tile));
        let nearest = near.filter(|(distance, _)| *distance < here).min();
        let nearest = nearest.map(|(_, tile)| tile);
        if nearest.is_some() && self.all_refused() {
            g.forget_road(uid);
            return nearest;
        }
        let road = g.route_step(uid, target, range);
        road.filter(|next| self.tiles.contains(next)).or(nearest)
    }
}

#[cfg(test)]
mod tests;
