//! Qaraqorum fell at 20 city HP with no walls. A Pike and Shot lost 56 HP
//! finishing a 9-HP Line Infantry that Ulaanbaatar could have killed with
//! its wall gun. Preserve the defender when the same kill needs no melee.

use super::{finishing_damage_at_strengths, Action, FinishingCandidate};
use crate::ai::AdvancedAi;
use crate::game::Game;

pub(super) fn native_capital_wall_finish(
    game: &Game,
    pid: usize,
    target: u32,
    primary: &FinishingCandidate,
) -> Option<Action> {
    if primary.ranged || !primary.kills || primary.attacker_loss < 25 {
        return None;
    }
    let defender = game.units.get(&target)?;
    let owner = &game.players[defender.owner];
    let spec = &game.rules.units[defender.kind];
    if defender.hp <= 0
        || owner.is_minor
        || owner.is_barbarian
        || owner.is_free_city
        || !owner.alive
        || !game.is_at_war(pid, defender.owner)
        || !matches!(spec.domain.as_deref(), None | Some("land"))
        || !spec.is_melee_capable()
        || game.is_embarked(defender)
        || !game.host_observed.contains(&defender.pos)
        || !game.unit_visible_to(target, pid)
    {
        return None;
    }
    let unit = game.units.get(&primary.unit)?;
    let capital = game.cities.values().find(|city| {
        game.wdist(city.pos, defender.pos) <= 3
            && game.wdist(city.pos, unit.pos) <= 4
            && AdvancedAi::native_breached_capital_has_taker(game, pid, city.id)
    })?;
    // Keep the exact target of the old order. A city attack selects a
    // military defender on the tile rather than addressing it by unit ID.
    if game.unit_ids_at(defender.pos).iter().any(|uid| {
        let other = &game.units[uid];
        *uid != target
            && other.owner != pid
            && game.is_at_war(pid, other.owner)
            && game.rules.units[other.kind].class == "military"
    }) {
        return None;
    }

    let mut batteries = game
        .cities
        .values()
        .filter(|city| {
            city.owner == pid
                && game.city_can_strike(city)
                && game.observed_city_ranged_strength.contains_key(&city.id)
        })
        .filter_map(|city| {
            let d = game.wdist(city.pos, defender.pos);
            (d <= 2 && game.wdist(city.pos, capital.pos) <= 4).then_some((d, city.id))
        })
        .collect::<Vec<_>>();
    batteries.sort_unstable();
    batteries.into_iter().find_map(|(_, cid)| {
        let strengths = game.city_unit_strike_strengths(cid, target)?;
        if !strengths.0.is_finite()
            || !strengths.1.is_finite()
            || finishing_damage_at_strengths(strengths, crate::game::BLOW_LOW_SHARE) < defender.hp
        {
            return None;
        }
        let action = Action::CityStrike {
            city: cid,
            target: defender.pos,
        };
        let mut proof = game.speculative_clone();
        proof.apply(pid, &action).ok()?;
        (!proof.units.contains_key(&target)).then_some(action)
    })
}

#[cfg(test)]
mod tests;
