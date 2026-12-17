//! `gun-resource-buys-the-tile`: the Domination seat buys the tile of the
//! Niter or Oil its siege guns wait on, or the tile that brings that deposit
//! within a city's reach.
//!
//! Seven live Emperor Domination games of 2026-11-16 (Gilgamesh) spent 274
//! turns with the gun's technology in hand and its resource missing (no
//! income, under one gun's block): 71 Niter turns after Metal Casting, 203
//! Oil turns after Steel. A rival at peace offered a block on 217 of them,
//! but `siege-buys-the-gun-resource`'s asks closed 2 of the 25 the host
//! answered (23 REJECTED, 17 of the 22 Niter or Oil answers from a rival that
//! had denounced us), and over 11-15/16 no Gold-only Niter or Oil ask closed
//! (0 of 8, 200 Gold for 10 Niter among them). Our own cities' purchase menus
//! were a sure source the seat left on the table:
//! - civvis-20261116T035719Z: Metal Casting at turn 75, a Niter deposit
//!   unowned in Akshak's third ring until turn 103, one 50-Gold tile from
//!   its menu ((21,32), Gold 104-213 those turns); the seat drew no Niter
//!   until 121 and fielded its first Bombard at 132.
//! - civvis-20261116T024741Z: Lagash's menu quoted a desert Oil deposit at
//!   125 at 142-144, while the only Oil inside our borders was offshore.
//!
//! Over the seven games a land-deposit buy (direct, or the first of two) was
//! affordable on 28 of the 274 starved turns (Niter 27 of 71, Oil 1 of 203),
//! against none made. It is the Niter half of the problem: the seats' Oil
//! deposits within reach lay offshore (civvis-20261116T023139Z's on Ur's menu
//! at 140 from 186), and only a captured or settled land deposit, or a sale,
//! brings Oil before Plastics.
//!
//! The rule: while a land siege gun we can build needs a revealed strategic
//! resource we draw none of and hold less than one gun's block of
//! (`gun_tile_resources_wanted`), the purchase pass buys, out of the upkeep
//! floor (the threatened city's defender when that reserve is on), the
//! cheapest land deposit of it a city can buy; failing one, the cheapest
//! tile a city can buy beside an unowned land deposit in that city's third
//! ring, so the deposit is on the city's menu the next turn. One tile a
//! turn, and none once a workable land deposit of it lies inside our borders
//! (a sea deposit is not workable before Plastics: civvis-20261116T024741Z
//! owned an offshore Oil deposit from 144 while Lagash's menu quoted a land
//! one).

use super::*;

impl AdvancedAi {
    /// `gun-resource-buys-the-tile`: the reserve the tile buy keeps, given
    /// the purchase pass's `reserve`: the army's upkeep floor (and the
    /// threatened city's defender, `threatened-city-reserve`), never more
    /// than `reserve`. The tile is what the war's guns wait on, as
    /// `aluminum-tile-spends-the-war-chest` reads the Bomber's.
    pub(super) fn gun_resource_tile_reserve(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> f64 {
        let upkeep = super::gold_and_cards::upgrade_floor_from(0.0, g.unit_gold_maintenance(pid));
        self.reserve_for_the_threatened_city(g, pid, plan, upkeep)
            .min(reserve)
    }
}

#[cfg(test)]
mod tests;
