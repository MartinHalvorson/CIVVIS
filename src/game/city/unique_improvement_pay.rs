//! What a unique improvement pays beyond its printed yields.
//!
//! `spec.yields` of a Terrace Farm is 1 Food. Beside three Mountains and a
//! river it pays 4 Food and 1 Production, and every other unique improvement
//! has clauses of the same kind: a neighbour, a river, a later civic, the
//! plot's Appeal. The rules are `Game::apply_unique_improvement_tile_yields`,
//! which pays a plot that has the improvement. This asks the same rules about
//! a plot that does not, so a Builder can price the job before it is done.

use super::*;

impl Game {
    /// What `improvement` would add on `pos` for `pid`, over its printed
    /// yields. Zero for an improvement no civilization or city-state owns.
    ///
    /// The Open-Air Museum is left out: its Culture is the empire's rather than
    /// the plot's, and `sweden-builds-open-air-museums` prices it whole.
    pub(crate) fn unique_improvement_clauses(
        &self,
        pid: usize,
        pos: Pos,
        improvement: Name,
    ) -> Yields {
        let mut yields = Yields::default();
        let Some(spec) = self.rules.improvements.get_interned(improvement) else {
            return yields;
        };
        if spec.unique_to.is_none() || improvement == crate::name!("open_air_museum") {
            return yields;
        }
        let Some(tile) = self.map.get(pos) else {
            return yields;
        };
        let mut site = *tile;
        site.improvement = Some(improvement);
        site.pillaged = false;
        if spec.removes_feature {
            site.feature = None;
        }
        with_worked_yield_tables(&self.rules, |tables| {
            let kind = tables.imp_kind(improvement);
            self.apply_unique_improvement_tile_yields(tables, pid, pos, &site, kind, &mut yields);
            self.add_improvement_appeal_yields(tables, pos, improvement, &mut yields);
        });
        yields
    }

    /// The kinds of terrain (Snow, Tundra, Desert, Plains, Grassland) that
    /// `pid`'s cities stand on. Hills count as their flat ground.
    pub(crate) fn kinds_of_terrain_settled(&self, pid: usize) -> usize {
        self.cities.with_ids_for_owner(pid, |cids| {
            let ground = |cid: &u32| self.map.tiles[&self.cities[cid].pos].terrain;
            cids.iter().map(ground).collect::<BTreeSet<_>>().len()
        })
    }

    /// What `improvement` on `pos` pays for the plot's Appeal.
    pub(super) fn add_improvement_appeal_yields(
        &self,
        tables: &WorkedYieldTables,
        pos: Pos,
        improvement: Name,
        yields: &mut Yields,
    ) {
        if let Some((science, culture, gold, faith)) = tables.imp_appeal(improvement) {
            let appeal = self.tile_appeal(pos).max(0) as f64;
            yields.science += science / 100.0 * if science == 0.0 { 0.0 } else { appeal };
            yields.culture += culture / 100.0 * if culture == 0.0 { 0.0 } else { appeal };
            yields.gold += gold * if gold == 0.0 { 0.0 } else { appeal };
            yields.faith += faith * if faith == 0.0 { 0.0 } else { appeal };
        }
    }
}

#[cfg(test)]
mod tests;
