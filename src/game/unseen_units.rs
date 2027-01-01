//! A seat plans its moves on the board it sees: a foreign unit out of its sight is not on it
//! (docs/FIDELITY.md, "A unit nobody sees bends no path").
use super::*;

#[cfg(test)]
mod tests;

impl Game {
    /// The foreign units `pid` does not see, out of those standing where `near` says. What
    /// the seat sees is asked once for all of them, and only when a unit stands there.
    fn unseen_units<'a>(
        &'a self,
        pid: usize,
        near: impl Fn(Pos) -> bool + 'a,
    ) -> impl Iterator<Item = &'a Unit> + 'a {
        let sight = std::cell::OnceCell::new();
        self.units.values().filter(move |unit| {
            if unit.owner == pid || !near(unit.pos) {
                return false;
            }
            let (frame, viewers) =
                sight.get_or_init(|| (self.player_vision_frame(pid), self.visibility_viewers(pid)));
            let pos = unit.air_patrol_pos.unwrap_or(unit.pos);
            !self.sees(frame, pos)
                || !(viewers.iter()).any(|viewer| self.unit_detected_by(unit, *viewer))
        })
    }

    /// Whether foreign units that `pid` does not see stand where `near` says.
    fn unseen_units_stand(&self, pid: usize, near: impl Fn(Pos) -> bool) -> bool {
        self.unseen_units(pid, near).next().is_some()
    }

    /// Whether a unit its owner does not see changes where `uid` could walk this turn. The
    /// first tile such a unit closes, or stops a walk on, is a tile of that walk or beside one.
    pub(crate) fn unseen_units_hem_in(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid).filter(|unit| unit.moves_left > 0.0) else {
            return false;
        };
        let walk = self.flow(uid, unit.pos, unit.moves_left);
        self.unseen_units_stand(unit.owner, |pos| {
            walk.iter()
                .any(|(tile, _)| self.wdist_capped(*tile, pos, 1) <= 1)
        })
    }

    /// This board without the foreign units `pid` does not see.
    pub(crate) fn without_unseen_units(&self, pid: usize) -> Game {
        let mut board = self.speculative_clone();
        board.leave_out_units(
            self.unseen_units(pid, |_| true)
                .map(|unit| unit.id)
                .collect(),
        );
        board
    }

    /// The tiles `uid`'s owner sees as reachable this turn (`aeb988`, `a7e050`).
    /// On a fogged planning view unseen units are already absent so no copy is
    /// made; on a whole board, unseen foreign units neither block tiles nor cast
    /// zones of control.
    pub(crate) fn reachable_as_seen(&self, uid: u32) -> Vec<Pos> {
        let Some(owner) = self.units.get(&uid).map(|unit| unit.owner) else {
            return Vec::new();
        };
        if self.unseen_units_hem_in(uid) {
            return self.without_unseen_units(owner).reachable(uid);
        }
        self.reachable(uid)
    }

    /// The way `uid`'s owner would send it to `to` this turn. A unit they do not see bends
    /// it no more than it closes it; who walks into one is stopped there.
    pub(crate) fn path_as_seen(&self, uid: u32, to: Pos) -> Option<Vec<Pos>> {
        let unit = self.units.get(&uid)?;
        let (owner, from) = (unit.owner, unit.pos);
        let apart = self.wdist(from, to);
        let beside_the_way = |pos| {
            let so_far = self.wdist(from, pos);
            so_far <= apart + 3 && so_far + self.wdist(pos, to) <= apart + 3
        };
        if apart > 1 && self.unseen_units_stand(owner, beside_the_way) {
            return self.without_unseen_units(owner).path_to(uid, to);
        }
        self.path_to(uid, to)
    }
}
