//! Credit a useful sole native capital defender while a land battery assembles.

use crate::game::{City, Game, Unit};

/// Follow the ordinary ungarrisoned fallback in `Game::city_strength`. This
/// is a conservative qualification, not a replacement for the host quote.
const MIN_POST_GAIN: f64 = 5.0;
const HEAVY_BATTERY_MARGIN: f64 = 15.0;

fn formation_bonus(unit: &Unit) -> f64 {
    match unit.formation {
        1 => 10.0,
        2 => 17.0,
        _ => 0.0,
    }
}

pub(super) fn land_siege_justifies_holding(
    g: &Game,
    pid: usize,
    capital: &City,
    guard: &Unit,
    any_at_war_rival: bool,
) -> bool {
    let guard_spec = &g.rules.units[guard.kind];
    let Some(&defense) = g.observed_city_strength.get(&capital.id) else {
        return false;
    };
    if guard.pos != capital.pos
        || guard.hp < 70
        || guard_spec.has_ranged_attack()
        || !defense.is_finite()
        || defense <= 0.0
    {
        return false;
    }
    let live_best = g
        .units
        .values()
        .filter(|unit| unit.owner == pid && unit.hp > 0 && g.rules.units[unit.kind].arms_cities())
        .map(|unit| g.rules.units[unit.kind].strength)
        .fold(20.0, f64::max);
    let strongest = g.players[pid]
        .counters
        .get("strongest_unit_built")
        .map_or(live_best, |v| live_best.max(*v as f64));
    if guard_spec.strength + formation_bonus(guard) < (strongest - 10.0) + MIN_POST_GAIN {
        return false;
    }
    // Ngulu Mapu t141 lost five native defense points while its 100 wall
    // and 200 city HP were unchanged. Adjacent ranged contact fired that
    // turn, while the observed heavy battery closed over the next two.
    // This is a staging radius, not a claim the siege unit can fire now.
    let (mut close_contact, mut heavy_battery) = (false, false);
    for unit in g.units.values().filter(|unit| {
        let hostile = if any_at_war_rival {
            unit.owner != pid && g.is_at_war(pid, unit.owner)
        } else {
            unit.owner == 1
        };
        hostile
            && unit.hp > 0
            && g.host_observed.contains(&unit.pos)
            && g.unit_visible_to(unit.id, pid)
    }) {
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military"
            || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
            || g.map
                .get(unit.pos)
                .is_none_or(|tile| g.rules.is_water(tile))
        {
            continue;
        }
        let bonus = formation_bonus(unit);
        if spec.siege {
            let staging_radius = spec.range + 2;
            let distance = g.wdist_capped(unit.pos, capital.pos, staging_radius);
            heavy_battery |= distance > 0
                && distance <= staging_radius
                && spec.bombard_strength + bonus >= defense + HEAVY_BATTERY_MARGIN;
        } else if g.wdist_capped(unit.pos, capital.pos, 1) == 1 {
            // A ranged land unit next to the center can strip walls too. It
            // need not be the melee unit ultimately sent to capture it.
            close_contact |= spec.strength.max(spec.ranged_strength) + bonus >= defense;
        }
        if close_contact && heavy_battery {
            return true;
        }
    }
    false
}
