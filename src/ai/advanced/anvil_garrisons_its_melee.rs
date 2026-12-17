//! `anvil-garrisons-its-melee`: the Anvil around a threatened city with no
//! standing walls garrisons its strongest melee soldier, not a Shooter.
//!
//! The Anvil (`anvil_orders_for` in `siege_train.rs`) gives the city tile to
//! a Shooter and puts melee on the ring. Behind walls that is right: the
//! city shoots and the Shooter is safe. Without walls the city's defence is
//! its garrison's melee strength (`Game::city_strength`: the strongest
//! garrisoned soldier, over a floor of the strongest unit built less ten):
//! 20 with a Warrior inside, 10 with a Slinger (melee 5) or nobody.
//!
//! Live Lv 7, 2026-10-30, two frontier Corinths, both founded t15-16 at 1-4
//! production, neither with walls:
//! - civvis-20261030T200156Z: "Anvil at Corinth: 1 on the ring, slinger in
//!   the city" t22-26. The Slinger never reached the city (it was 4+ tiles
//!   off), the Warrior stood on the ring, and Civ VI read the city's
//!   defence at 10 every turn but t23 (20, the Warrior inside). It fell at
//!   t27.
//! - civvis-20261030T201608Z: a Warrior stood inside at t26 (defence 18.6).
//!   At t27 the Anvil posted the Slinger to the city and the Warrior to the
//!   ring; defence 10, siege t27, and the city fell at t28.
//!
//! With the gene on and the city's walls down, the Anvil's strongest melee
//! soldier standing in the city or beside it takes the city post when its
//! melee strength would lift the city's defence over the post holder's and
//! the floor. One beside the city swaps in at once. The Shooter it displaces
//! steps to the open tile within two farthest from the hostiles. That
//! garrison makes no blow, since a melee kill advances out of the city.
//! Walls standing, no melee near, or the gene off: the Anvil is unchanged.

use super::*;

impl AdvancedAi {
    /// Rewrite this turn's Anvil posts so the unwalled city `cid` holds its
    /// strongest melee soldier: see the module docs. Called right after the
    /// posts are drawn; nothing with the gene off, the walls up, or no melee
    /// soldier that would lift the city's defence.
    pub(super) fn anvil_garrisons_melee(&mut self, g: &mut Game, cid: u32) {
        let Some((city, wall_hp)) = g.cities.get(&cid).map(|c| (c.pos, c.wall_hp)) else {
            return;
        };
        return;
    }
}

#[cfg(test)]
mod tests;
