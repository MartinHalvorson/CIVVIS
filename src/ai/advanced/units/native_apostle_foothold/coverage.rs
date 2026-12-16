//! Leave enough charges for a majority and the response it can draw.
//! On turn 150 of America's 20261215T213826Z campaign, 29 of 36 spreaders
//! were near Russia. China and Ethiopia still needed conversion.

use super::*;

struct Campaign {
    cost: u32,
    majority_priced: bool,
    sites: Vec<Pos>,
}

impl Campaign {
    fn observed(g: &Game, pid: usize, owner: usize, faith: &str) -> Option<Self> {
        let rival = &g.players[owner];
        if owner == pid
            || !rival.alive
            || rival.is_minor
            || rival.is_barbarian
            || rival.is_free_city
            || g.same_team(pid, owner)
            || g.is_at_war(pid, owner)
            || g.civ_follows_religion(owner, faith)
        {
            return None;
        }
        let count = g.observed_public_empire_stats.get(&owner)?.city_count?;
        let spread = g.rules.units.get("apostle")?.religious_spread;
        let mut known = 0;
        let mut held = 0;
        let mut prices = Vec::new();
        let mut sites = Vec::new();
        for city in g.cities.values().filter(|c| c.owner == owner) {
            known += 1;
            // Use the same banner observations as the pressure plan.
            // Requiring line of sight here excludes the very rival the
            // corps has not yet reached. The march checks sight and danger.
            if !g.observed_city_religion_markers.contains(&city.id) {
                continue;
            }
            if g.city_religion(city) == Some(faith) {
                held += 1;
                continue;
            }
            if g.governor_effect(
                owner,
                city.id,
                crate::name!("ignore_foreign_religious_pressure"),
            ) > 0.0
            {
                continue;
            }
            if let Some(rows) = FlipRows::observed(g, city, faith) {
                // An ordinary Apostle, as in the pressure plan. Do not
                // discount a whole campaign for one unit's promotions.
                let needed = rows.charges(spread, 0.25);
                if needed > 0 {
                    prices.push(needed);
                    sites.push(city.pos);
                }
            }
        }
        let owed = (count / 2 + 1).checked_sub(held)?;
        if known > count || owed == 0 || prices.is_empty() {
            return None;
        }
        prices.sort_unstable();
        Some(Self {
            cost: prices.iter().take(owed).sum(),
            majority_priced: prices.len() >= owed,
            sites,
        })
    }

    fn distance(&self, g: &Game, pos: Pos) -> i32 {
        self.sites
            .iter()
            .map(|site| g.wdist(pos, *site))
            .min()
            .unwrap_or(i32::MAX)
    }

    /// Only count closer units, leaving a reserve even if every farther
    /// spreader chooses to march elsewhere in the same frame.
    fn support(&self, g: &Game, uid: u32, faith: &str) -> (usize, u32) {
        let actor = &g.units[&uid];
        let radius = self.distance(g, actor.pos).min(MAX_LOCAL_DISTANCE + 1);
        let mut units = 0;
        let mut charges = 0;
        for other in g.units.values() {
            if other.owner != actor.owner
                || other.id == uid
                || other.hp < 70
                || other.charges < 2
                || other.religion.as_deref() != Some(faith)
                || !matches!(other.kind.as_str(), "apostle" | "missionary")
                || self.distance(g, other.pos) >= radius
            {
                continue;
            }
            let spare = (other.charges - 1) as u32;
            charges += if other.kind == "missionary" {
                spare / 2
            } else {
                spare
            };
            units += 1;
        }
        (units, charges)
    }
}

/// Change only the ranking. The march still checks the first step for
/// threats and the unit remains free to take a conversion at its feet.
pub(super) fn reinforce(
    g: &Game,
    uid: u32,
    faith: &str,
    first: &crate::game::City,
    rest: impl Iterator<Item = Pos>,
) -> Option<(usize, Pos)> {
    let actor = &g.units[&uid];
    if actor.charges < 3 || rest.size_hint().1 == Some(0) || g.players[actor.owner].team.is_some() {
        return None;
    }
    let source = Campaign::observed(g, actor.owner, first.owner, faith)?;
    // The nearby group can convert or fight this turn. Draw from
    // arriving reinforcements, preserving its local assignments.
    // We must see enough cities to price the whole majority before
    // releasing any of its support.
    if !source.majority_priced
        || source.distance(g, actor.pos) < 5
        || g.units.values().any(|unit| {
            unit.owner != actor.owner
                && matches!(unit.kind.as_str(), "apostle" | "inquisitor")
                && unit.religion.as_deref().is_some_and(|r| r != faith)
                && g.wdist(actor.pos, unit.pos) <= 3
        })
    {
        return None;
    }
    let (near, charges) = source.support(g, uid, faith);
    if near < 5 || charges < source.cost + 2 {
        return None;
    }
    let mut underserved = std::collections::BTreeSet::new();
    let mut footholds = std::collections::BTreeSet::new();
    for rival in g.players.iter().filter(|p| p.id != first.owner) {
        let Some(other) = Campaign::observed(g, actor.owner, rival.id, faith) else {
            continue;
        };
        let (nearby, support) = other.support(g, uid, faith);
        if other.majority_priced {
            if 2 * support < other.cost {
                underserved.extend(other.sites);
            }
        } else if nearby == 0 {
            // Sweden could see one of twelve Maya cities on turn 150.
            // A surplus spreader can start there while the others scout.
            // Yield to any campaign with a known path to a majority.
            footholds.extend(other.sites);
        }
    }
    let trip = g.wdist(actor.pos, first.pos);
    let detour = charges >= 2 * source.cost + 2;
    let limit = if underserved.is_empty() {
        if footholds.is_empty() {
            return None;
        }
        underserved = footholds;
        // A first visit that shortens this spreader's trip can leave
        // the five closer units a full majority and two spare charges.
        // In Sweden's turn 165, seven remained with 14 against a cost
        // of 12. The first uncovered city was 26 tiles away versus 29.
        if detour {
            (trip + 12).min(20).max(trip - 1)
        } else {
            trip - 1
        }
    } else if detour {
        (trip + 12).min(20)
    } else {
        return None;
    };
    let _memo = g.query_memo();
    rest.enumerate().find_map(|(index, pos)| {
        let distance = g.wdist(actor.pos, pos);
        if !underserved.contains(&pos) || distance > limit || distance <= 1 {
            return None;
        }
        let step = g.route_step(uid, pos, 1)?;
        (g.can_move(uid, step) && g.wdist(step, pos) < distance).then_some((index, pos))
    })
}
