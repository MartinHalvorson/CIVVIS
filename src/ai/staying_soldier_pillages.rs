//! A soldier that ends its turn on an enemy district or improvement pillages
//! it first.
//!
//! **The finding (filmed free-for-all games, 2026-12-25 and 26).** In seven
//! games, 21 seats of ours, our land soldiers began a turn of war standing on
//! an enemy district or improvement 234 times and pillaged it 22 times. On
//! about 40 of the others the soldier stayed where it stood: a Cuirassier at
//! 68 health on a Campus four tiles from any enemy, Line Infantry two turns
//! running on a Farm. `advanced/war_pillage.rs` had passed it over, because
//! the battle planner had already placed it or because the tile read as
//! dangerous. But the soldier was staying, and the danger is the same whether
//! or not it pillages.
//!
//! So the question is asked where every controller ends a unit's turn,
//! `BasicAi::fortify_or_stop`. The pillage pays its yield at once, takes the
//! district from the enemy, and costs the soldier one turn's rest. A tile that
//! only heals is left for a soldier who needs it.
//!
//! Set with victory planning, as the war-pillage pass is; the frozen
//! controllers, city-states and barbarians never read it.
use super::BasicAi;
use crate::game::{Action, Game, Unit};
use crate::think;

/// Health up to which a tile that only heals is worth pillaging: the ceiling
/// of the war-pillage pass.
const HEALS_UP_TO_HP: i32 = 85;

impl BasicAi {
    /// Pillage the enemy tile `uid` is about to end its turn on.
    pub(super) fn pillages_where_it_stays(&self, g: &mut Game, pid: usize, uid: u32) {
        if !self.staying_soldier_pillages || !Self::stands_on_a_prize(g, pid, &g.units[&uid]) {
            return;
        }
        let (kind, at, hp) = {
            let unit = &g.units[&uid];
            (unit.kind, unit.pos, unit.hp)
        };
        if g.apply(pid, &Action::Pillage { unit: uid }).is_ok() {
            think!(self.journal, Military, Decision,
                   "{} pillages the tile it stays on", crate::reasoning::plain(&kind);
                   "staying-soldier-pillages: {hp} hp, and it ends its turn here either way"; at);
        }
    }

    /// Whether `unit` can pillage a major's tile under it, in a war with that
    /// major, for more than health it does not need.
    fn stands_on_a_prize(g: &Game, pid: usize, unit: &Unit) -> bool {
        let Some(tile) = g.map.get(unit.pos) else {
            return false;
        };
        let owner = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner);
        let only_heals = tile
            .improvement
            .as_ref()
            .and_then(|improvement| g.rules.improvements.get(improvement))
            .is_some_and(|spec| spec.plunder_type.as_deref() == Some("heal"));
        owner.is_some_and(|owner| g.players[owner].is_major())
            && (!only_heals || unit.hp <= HEALS_UP_TO_HP)
            && g.can_unit_pillage(pid, unit)
    }
}

#[cfg(test)]
mod tests;
