//! An exposed Builder can finish its last improvement without leaving a civilian to capture.

use super::*;

impl AdvancedAi {
    /// Called only where an enabled capture check has already decided to
    /// flee. One charge on a Builder is special: a successful improvement
    /// removes the unit (`Game::do_improve`). A repair leaves the unit on the
    /// tile. Never walk into danger, replace an improvement or take a repair
    /// here. A blocked or refused job leaves the escape available.
    pub(in crate::ai::advanced) fn finish_exposed_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> bool {
        let builder = &g.units[&uid];
        if builder.kind != "builder" || builder.charges != 1 || builder.moves_left <= 0.0 {
            return false;
        }
        let pos = builder.pos;
        let tile = &g.map.tiles[&pos];
        if tile.improvement.is_some()
            || tile
                .owner_city
                .and_then(|cid| g.cities.get(&cid))
                .is_none_or(|city| city.owner != pid)
        {
            return false;
        }
        let Some(improvement) = self
            .worthwhile_improvements(g, pid, pos, strategy)
            .into_iter()
            .next()
        else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Improve {
                unit: uid,
                improvement,
            },
        )
        .is_err()
        {
            return false;
        }
        self.builder_targets.remove(&uid);
        self.note_first_luxury_opened(g, pid, pos, &improvement);
        think!(self.journal(), Expansion, Detail,
               "Builder finishes {} with its last charge", plain(&improvement);
               "the improvement consumes the Builder on this tile, leaving no civilian to capture";
               pos);
        true
    }
}

#[cfg(test)]
mod tests;
