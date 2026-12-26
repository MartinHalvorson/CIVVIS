//! `anvil-spares-the-one-blow`: the Anvil around a threatened city never
//! leaves the City Center empty while it has a land soldier, and never posts
//! a soldier off the city where one blow at the top of its roll removes it.
//!
//! The Anvil (`anvil_orders_for` in `siege_train.rs`) gives the city tile to
//! a wounded member or a Shooter and puts melee on the front tiles facing the
//! enemy. A force with no Shooter leaves the city tile to nobody, and the
//! front is the most exposed ground there is. A garrison is not a combat
//! target (blows on a City Center land on the city), so the soldier inside
//! cannot be removed by a blow; on the ring it can.
//!
//! Live Lv 8 Deity Korea, 2026-11-05: across 89 games, 135 of 824 of our
//! units killed in an enemy phase had started that turn inside one of our
//! cities and stepped out; 42 of them under an Anvil at that city, 15 with
//! the journal reading "Anvil at <city>: 1 on the ring, nobody in the city".
//! civvis-20261105T033244Z t151: Sangju's only soldier, a full-health
//! Warrior, was posted from the City Center to the ring beside a Cavalry,
//! with a Tank and a Machine Gun three tiles off; it fortified there and a
//! Machine Gun killed it in the enemy phase, leaving the city bare.
//!
//! With the gene on, after the posts are drawn:
//! 1. If no post holds the City Center and no soldier of ours outside the
//!    force stands in it, the force's land soldier standing in the city, or
//!    else the nearest one that can reach it this turn, takes the city post.
//! 2. A soldier posted off the city where the danger field's top-of-roll
//!    reading meets its health takes, instead, the tile it stands on or an
//!    open tile within two of the city that is not posted — the one with the
//!    least such danger, nearest the city — when that reading is lower.
//!
//! Off, the Anvil's posts are unchanged.
//!
//! `spared-soldiers-come-to-the-capital` narrows step 2 at our original
//! capital: a soldier standing more than two tiles out is not offered its own
//! tile. See `advanced/spared_soldiers_come_to_the_capital.rs`.
//! `duel-capital-calls-the-garrisons` does the same in a duel at war, and
//! calls in a soldier holding a quiet city of ours too. See
//! `advanced/duel_capital_calls_the_garrisons.rs`.

use super::battle_planner::DangerField;
use super::spared_soldiers_come_to_the_capital::CAPITAL_STAND_OFF;
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use std::cmp::Reverse;

/// A land soldier the Anvil may post: military, on land and not embarked,
/// unlinked, and able to fight.
fn land_soldier(g: &Game, pid: usize, uid: u32) -> bool {
    let Some(unit) = g.units.get(&uid) else {
        return false;
    };
    let spec = &g.rules.units[unit.kind];
    unit.owner == pid
        && spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && unit.linked_to.is_none()
        && !g.is_embarked(unit)
        && (spec.is_melee_capable() || spec.has_ranged_attack())
}

/// A tile a soldier of ours may be posted on: passable land holding nobody
/// but our own.
fn open_post(g: &Game, pid: usize, pos: Pos) -> bool {
    g.map
        .get(pos)
        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        && g.unit_ids_at(pos).iter().all(|id| g.units[id].owner == pid)
}

/// What the rewrite did, for the journal: the soldier given the empty city
/// tile, each soldier moved off a one-blow post `(unit, from, to)`, and each
/// soldier `stand_off` refused its own tile `(unit, where it stands, its
/// order)`.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Spared {
    pub filled: Option<u32>,
    pub moved: Vec<(u32, Pos, Pos)>,
    pub called_in: Vec<(u32, Pos, Pos)>,
}

/// Rewrite `orders` (the Anvil's posts for `city`) as the module docs say.
/// With `stand_off` (`spared-soldiers-come-to-the-capital`), a soldier
/// standing farther than that from the city, outside our other cities, is not
/// offered its own tile. The live step calls
/// [`spare_the_one_blow_calling`]; the tests read this one.
#[cfg(test)]
pub(super) fn spare_the_one_blow(
    g: &Game,
    pid: usize,
    city: Pos,
    members: &[u32],
    orders: &mut BTreeMap<u32, Pos>,
    field: &mut DangerField,
    stand_off: Option<i32>,
) -> Spared {
    spare_the_one_blow_calling(g, pid, city, members, orders, field, stand_off, None)
}

/// [`spare_the_one_blow`], and with `garrisons_called`
/// (`duel-capital-calls-the-garrisons`) a soldier standing off in another
/// city of ours is not offered its own tile either, unless that city is one
/// of the set (in its own fight).
#[allow(clippy::too_many_arguments)]
pub(super) fn spare_the_one_blow_calling(
    g: &Game,
    pid: usize,
    city: Pos,
    members: &[u32],
    orders: &mut BTreeMap<u32, Pos>,
    field: &mut DangerField,
    stand_off: Option<i32>,
    garrisons_called: Option<&BTreeSet<Pos>>,
) -> Spared {
    let mut spared = Spared::default();
    let soldiers: Vec<u32> = members
        .iter()
        .copied()
        .filter(|uid| land_soldier(g, pid, *uid))
        .collect();
    // 1. The City Center is never left to nobody.
    let held = orders.values().any(|post| *post == city);
    let kept_by_another = g
        .unit_ids_at(city)
        .iter()
        .any(|id| !members.contains(id) && land_soldier(g, pid, *id));
    if !held && !kept_by_another {
        let pick = soldiers
            .iter()
            .copied()
            .filter(|uid| g.units[uid].pos == city || g.reachable(*uid).contains(&city))
            .min_by_key(|uid| {
                let unit = &g.units[uid];
                (
                    g.wdist(unit.pos, city),
                    Reverse(
                        (crate::game::effective_strength(g.unit_strength(unit, true), unit.hp)
                            * 100.0) as i64,
                    ),
                    *uid,
                )
            });
        if let Some(pick) = pick {
            orders.insert(pick, city);
            spared.filled = Some(pick);
        }
    }
    // 2. No post off the city where one blow at the top of the roll removes
    //    the soldier.
    let posted: Vec<(u32, Pos)> = orders
        .iter()
        .filter(|(uid, post)| **post != city && soldiers.contains(uid))
        .map(|(uid, post)| (*uid, *post))
        .collect();
    for (uid, post) in posted {
        let hp = f64::from(g.units[&uid].hp);
        let at_post = field.upper_danger(post, uid);
        if at_post < hp {
            continue;
        }
        let here = g.units[&uid].pos;
        let taken: BTreeSet<Pos> = orders
            .iter()
            .filter(|(other, _)| **other != uid)
            .map(|(_, pos)| *pos)
            .collect();
        let mut options: Vec<Pos> = g
            .wdisk(city, 2)
            .into_iter()
            .filter(|pos| *pos != city && !taken.contains(pos) && open_post(g, pid, *pos))
            .collect();
        // `spared-soldiers-come-to-the-capital`: a soldier farther out than
        // `stand_off` is not offered its own tile, unless it holds the City
        // Center of another city of ours. `duel-capital-calls-the-garrisons`:
        // only a city in its own fight keeps it.
        let holds_a_city = g
            .city_at(here)
            .is_some_and(|cid| g.cities[&cid].owner == pid);
        let keeps_its_city =
            holds_a_city && garrisons_called.is_none_or(|kept| kept.contains(&here));
        let stands_off =
            stand_off.is_some_and(|limit| g.wdist(here, city) > limit) && !keeps_its_city;
        if here != city && !taken.contains(&here) && !options.contains(&here) && !stands_off {
            options.push(here);
        }
        let best = options
            .into_iter()
            .map(|pos| (field.upper_danger(pos, uid), pos))
            .min_by(|(left, a), (right, b)| {
                (left >= &hp)
                    .cmp(&(right >= &hp))
                    .then_with(|| left.chip_cmp(right))
                    .then_with(|| (*a != here).cmp(&(*b != here)))
                    .then_with(|| g.wdist(*a, city).cmp(&g.wdist(*b, city)))
                    .then_with(|| a.cmp(b))
            });
        if let Some((danger, to)) = best {
            if to != post && danger < at_post {
                orders.insert(uid, to);
                spared.moved.push((uid, post, to));
            }
        }
        if stands_off {
            spared.called_in.push((uid, here, orders[&uid]));
        }
    }
    spared
}

impl AdvancedAi {
    /// Whether the one-blow rewrite runs: `anvil-spares-the-one-blow`, or
    /// `spared-soldiers-come-to-every-city-2`, which carries the rewrite with
    /// its limit because the two help only together.
    pub(super) fn anvil_rewrite_on(&self) -> bool {
        self.anvil_spares_the_one_blow || self.spared_soldiers_come_to_every_city_2
    }

    /// `anvil-spares-the-one-blow`: rewrite this turn's Anvil posts for city
    /// `cid`. Called right after the posts are drawn; nothing with the gene
    /// off.
    pub(super) fn anvil_spares_the_one_blow_step(
        &mut self,
        g: &Game,
        pid: usize,
        cid: u32,
        members: &[u32],
    ) {
        if !self.anvil_rewrite_on() {
            return;
        }
        let Some(city) = g.cities.get(&cid).map(|c| c.pos) else {
            return;
        };
        let mut field = DangerField::with_reach(g, pid, self.strike_reach);
        let mut orders = std::mem::take(&mut self.anvil_orders);
        // `spared-soldiers-come-to-the-capital`: `None` with the gene off or
        // away from our original capital; `spared-soldiers-come-to-every-city`
        // gives every city of ours the same limit. `duel-capital-calls-the-garrisons`:
        // `None` with the gene off and outside a duel at war.
        let called = self.duel_garrisons_called(g, pid, cid);
        let stand_off = if called.is_some() {
            Some(CAPITAL_STAND_OFF)
        } else {
            self.capital_stand_off(g, pid, cid)
        };
        let spared = spare_the_one_blow_calling(
            g,
            pid,
            city,
            members,
            &mut orders,
            &mut field,
            stand_off,
            called.as_ref(),
        );
        self.anvil_orders = orders;
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let name = g.cities[&cid].name.clone();
        if let Some(uid) = spared.filled {
            let kind = g.units[&uid].kind.to_string();
            think!(self.journal(), Military, Decision,
                "Anvil at {name}: the {kind} keeps the city tile";
                "anvil-spares-the-one-blow: no member was posted inside, and a garrison takes no blow — the city does";
                city);
        }
        for (uid, from, to) in spared.moved {
            let kind = g.units[&uid].kind.to_string();
            think!(self.journal(), Military, Decision,
                "Anvil at {name}: the {kind} posted at {from:?} takes {to:?}";
                "anvil-spares-the-one-blow: one blow at the top of its roll removes it at the post";
                to);
        }
        for (uid, here, to) in spared.called_in {
            let kind = g.units[&uid].kind.to_string();
            let out = g.wdist(here, city);
            if called.is_some() {
                let from = g.city_at(here).map_or(String::new(), |other| {
                    format!(" from {}", g.cities[&other].name)
                });
                think!(self.journal(), Military, Decision,
                    "Anvil at {name}: the {kind} {out} tiles out{from} comes in to {to:?}";
                    "duel-capital-calls-the-garrisons: in a two-player game at war the original capital's fall ends the game; no member keeps a tile past {CAPITAL_STAND_OFF} out, nor a quiet city of ours";
                    to);
                continue;
            }
            if self.stand_off_gene(g, pid, cid) == Some("spared-soldiers-come-to-every-city") {
                think!(self.journal(), Military, Decision,
                    "Anvil at {name}: the {kind} {out} tiles out comes in to {to:?}";
                    "spared-soldiers-come-to-every-city: no city of ours leaves a posted soldier standing off past {CAPITAL_STAND_OFF} tiles";
                    to);
                continue;
            }
            if self.stand_off_gene(g, pid, cid) == Some("spared-soldiers-come-to-every-city-2") {
                think!(self.journal(), Military, Decision,
                    "Anvil at {name}: the {kind} {out} tiles out comes in to {to:?}";
                    "spared-soldiers-come-to-every-city-2: the one-blow rewrite runs and no city of ours leaves a posted soldier standing off past {CAPITAL_STAND_OFF} tiles";
                    to);
                continue;
            }
            think!(self.journal(), Military, Decision,
                "Anvil at {name}: the {kind} {out} tiles out comes in to {to:?}";
                "spared-soldiers-come-to-the-capital: our original capital does not leave a posted soldier standing off past {CAPITAL_STAND_OFF} tiles";
                to);
        }
    }
}

#[cfg(test)]
mod tests;
