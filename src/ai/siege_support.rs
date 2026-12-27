//! Equipment shared by production and the support-unit escort mover.
use crate::{
    game::{Action, Game},
    rules::UnitSpec,
};

pub(super) fn eligible_attacker(spec: &UnitSpec) -> bool {
    spec.class == "military" && matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry")
}

/// Older saves can already have a Scout carrying the Ram. Free it for
/// the existing siege movers when there is infantry to take over. Leave
/// an escort in place if the army has no available carrier.
pub(super) fn release_ineligible_escort(g: &mut Game, pid: usize, uid: u32, peer: u32) {
    let Some(escort) = g.units.get(&peer) else {
        return;
    };
    if escort.owner != pid
        || escort.linked_to != Some(uid)
        || escort.pos != g.units[&uid].pos
        || eligible_attacker(&g.rules.units[escort.kind])
    {
        return;
    }
    if g.units.values().any(|unit| {
        unit.owner == pid
            && unit.linked_to.is_none()
            && eligible_attacker(&g.rules.units[unit.kind])
            && !g.is_embarked(unit)
    }) {
        let _ = g.apply(pid, &Action::UnlinkUnits { unit: uid });
    }
}

/// A ram cannot equip a mounted-only army. Include the current production
/// commitments so support can finish alongside the infantry that will use it.
pub(super) fn has_attackers(g: &Game, pid: usize) -> bool {
    g.units
        .values()
        .any(|unit| unit.owner == pid && eligible_attacker(&g.rules.units[unit.kind]))
        || g.cities
            .values()
            .filter(|city| city.owner == pid)
            .any(|city| {
                matches!(city.queue.first(), Some(crate::game::Item::Unit { unit })
                if eligible_attacker(&g.rules.units[*unit]))
            })
}
