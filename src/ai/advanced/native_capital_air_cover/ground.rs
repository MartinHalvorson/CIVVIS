//! Reserve one affordable ground interceptor before the wartime air surge.
//! Ngulu Mapu could train a six-turn Mobile SAM before Saladin first reached
//! its walls with three Jet Bombers. Its empty queue went to another Bomber.

use super::super::battle_planner::DangerField;
use super::{Action, AdvancedAi, Game, Item, Pos, PATROL_RUNWAY};
use crate::{name, think};

const MAX_GROUND_COVER_TURNS: f64 = 6.0;
const MAX_HELD_GROUND_COVER_TURNS: f64 = 8.0;
const MIN_GROUND_AA_STRENGTH: f64 = 90.0;

fn ground_cover(spec: &crate::rules::UnitSpec) -> bool {
    !matches!(spec.domain.as_deref(), Some("air" | "sea"))
        && spec.anti_air_strength >= MIN_GROUND_AA_STRENGTH
}

pub(super) fn is_ground_cover_item(g: &Game, item: &Item) -> bool {
    ground_cover_item(g, item)
}

fn ground_cover_item(g: &Game, item: &Item) -> bool {
    matches!(item, Item::Unit { unit } if {
        let spec = &g.rules.units[*unit];
        spec.class == "support" && ground_cover(spec) && spec.requires_resource.is_none()
    })
}

impl AdvancedAi {
    /// Capture the host's literal queue head before the bridge clears
    /// unowned production in its clone. A resumed paid Bomber must not
    /// become a new interceptor reservation just because it was cleared.
    pub fn observe_native_capital_ground_queue(
        &mut self,
        g: &Game,
        pid: usize,
        host_occupied: impl FnOnce(u32) -> bool,
    ) {
        self.native_capital_ground_queue_observation = if (self.plays_planning_rules()
            && pid == crate::game::MIRRORED_SEAT
            && !g.host_observed.is_empty())
            || (g.difficulty == "deity" && DangerField::native_duel_city_trade(g, pid))
        {
            Self::capital_watch_city(g, pid).map(|cid| (g.turn, cid, host_occupied(cid)))
        } else {
            None
        };
    }

    /// Keep the authoritative queue visible to ordinary scoring as well as
    /// the interceptor reservation. If the bridge drops a paid host Bomber,
    /// generic city production can try to start a SAM in the apparent vacancy.
    pub fn native_capital_ground_cover_paid_host_queue(&self, g: &Game, pid: usize) -> Option<u32> {
        let cid = self.wartime_air_cover_capital(g, pid)?;
        let head = g.cities[&cid].queue.first()?;
        (g.item_invested_production(cid, head) > 0.0).then_some(cid)
    }

    fn wartime_air_cover_capital(&self, g: &Game, pid: usize) -> Option<u32> {
        self.native_capital_bomber_contact_for(g, pid, true)
    }

    fn ground_cover_turn_cap(&self, g: &Game, base: f64) -> f64 {
        if self.plays_planning_rules() {
            base.max(g.game_speed.scale(base))
        } else {
            base
        }
    }

    /// An unembarked ground interceptor on one of the tiles a stock AA unit
    /// covers. The second value distinguishes support from a Robot that
    /// already carries its own air defense but can still fight on the ground.
    fn native_capital_ground_cover(g: &Game, pid: usize, cid: u32) -> Option<(u32, bool)> {
        let home = g.cities[&cid].pos;
        g.wdisk(home, 1)
            .into_iter()
            .flat_map(|pos| g.unit_ids_at(pos))
            .filter_map(|uid| {
                let u = &g.units[uid];
                let spec = &g.rules.units[u.kind];
                (u.owner == pid && u.hp >= 50 && ground_cover(spec) && !g.is_embarked(u))
                    .then_some((spec.anti_air_strength, u.hp, *uid, spec.class == "support"))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)))
            .map(|(_, _, uid, support)| (uid, support))
    }

    fn capital_has_ground_screen(g: &Game, pid: usize, home: Pos) -> bool {
        g.wdisk(home, 2)
            .into_iter()
            .flat_map(|pos| g.unit_ids_at(pos))
            .any(|uid| {
                let u = &g.units[uid];
                let spec = &g.rules.units[u.kind];
                u.owner == pid
                    && u.hp >= 50
                    && spec.class == "military"
                    && spec.is_melee_capable()
                    && !spec.siege
                    && !matches!(spec.domain.as_deref(), Some("air" | "sea"))
                    && !g.is_embarked(u)
            })
    }

    fn native_capital_ground_cover_turns(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        max_turns: f64,
    ) -> Option<f64> {
        if !ground_cover_item(g, item) || !g.can_produce(pid, cid, item) {
            return None;
        }
        let turns = g.host_production_turns(cid, item)?;
        (0.0 < turns
            && turns <= max_turns
            && turns + PATROL_RUNWAY < f64::from(g.max_turns.saturating_sub(g.turn)))
        .then_some(turns)
    }

    pub(in crate::ai::advanced) fn reserve_native_capital_ground_cover(
        &self,
        g: &mut Game,
        pid: usize,
        confirmed_defense_city: Option<u32>,
    ) -> bool {
        let Some(cid) = self.wartime_air_cover_capital(g, pid) else {
            return false;
        };
        let city = &g.cities[&cid];
        // A crashed treasury, a ground-defense claim, and an already working
        // cover are different problems. None leaves a free air-defense queue.
        if confirmed_defense_city == Some(cid)
            || !city.queue.is_empty()
            || self.native_capital_ground_queue_observation == Some((g.turn, cid, true))
            || city.hp < 100
            || city.wall_hp <= 0
            || !Self::capital_has_ground_screen(g, pid, city.pos)
            || Self::native_capital_local_fighter(g, pid, cid).is_some()
            || Self::native_capital_ground_cover(g, pid, cid).is_some()
        {
            return false;
        }
        let available_income =
            g.players[pid].gold_per_turn - Self::committed_queue_upkeep(g, pid, Some(cid));
        let max_turns = self.ground_cover_turn_cap(g, MAX_GROUND_COVER_TURNS);
        let offer = g
            .producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| {
                let Item::Unit { unit } = item else {
                    return None;
                };
                let turns = Self::native_capital_ground_cover_turns(g, pid, cid, &item, max_turns)?;
                if available_income < Self::item_added_upkeep(g, &item)
                    || !Self::native_capital_interceptor_runway(g, pid, cid, &item, turns, true)
                {
                    return None;
                }
                Some((turns, g.rules.units[unit].anti_air_strength, unit, item))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(b.1.total_cmp(&a.1))
                    .then(a.2.cmp(&b.2))
            });
        let Some((turns, _, _, item)) = offer else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} starts {} against the bomber wing", g.cities[&cid].name, Self::plain_item(&item);
            "two visible rival bombers can reach this screened capital; the host quotes {turns:.0} turns for one affordable ground interceptor";
            g.cities[&cid].pos);
        self.expedite_native_capital_ground_cover(g, pid, cid, &item, turns);
        true
    }

    pub(in crate::ai::advanced) fn native_capital_ground_cover_queue_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        if !ground_cover_item(g, item)
            || g.cities.get(&cid).and_then(|city| city.queue.first()) != Some(item)
            || self.wartime_air_cover_capital(g, pid) != Some(cid)
            || Self::native_capital_ground_cover(g, pid, cid).is_some()
            || Self::native_capital_local_fighter(g, pid, cid).is_some()
        {
            return false;
        }
        let max_turns = self.ground_cover_turn_cap(g, MAX_HELD_GROUND_COVER_TURNS);
        Self::native_capital_ground_cover_turns(g, pid, cid, item, max_turns).is_some_and(|turns| {
            Self::native_capital_interceptor_runway(g, pid, cid, item, turns, false)
        })
    }

    pub(in crate::ai::advanced) fn expedite_held_native_capital_ground_cover(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
    ) {
        let Some(item) = g.cities[&cid].queue.first().cloned() else {
            return;
        };
        if self.native_capital_ground_cover_queue_holds(g, pid, cid, &item) {
            if let Some(turns) = g.host_production_turns(cid, &item) {
                self.expedite_native_capital_ground_cover(g, pid, cid, &item, turns);
            }
        }
    }

    /// The six-turn quote at t181 was too close to the bombing at t186.
    /// The same frame offered a free policy change and the late-support card.
    /// Keep the income and ground-force cards. Only borrow a science slot
    /// when the new deck is legal and actually accelerates this queue.
    fn expedite_native_capital_ground_cover(
        &self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        item: &Item,
        turns: f64,
    ) {
        let cover = name!("defense_of_motherland");
        let science = name!("rationalism");
        if turns <= 3.0
            || g.players[pid].government.as_deref() != Some("communism")
            || g.host_policy_change_window(pid) != Some(true)
            || !g.players[pid].policies.contains(&science)
            || g.players[pid].policies.contains(&cover)
            || !g.available_policies(pid).contains(&cover)
        {
            return;
        }
        let release = Action::UnslotPolicy { policy: science };
        let slot = Action::SlotPolicy { policy: cover };
        let before = g.item_prod_mult(pid, cid, Some(item));
        let mut proof = g.speculative_clone();
        if proof.apply(pid, &release).is_err() || proof.apply(pid, &slot).is_err() {
            return;
        }
        let after = proof.item_prod_mult(pid, cid, Some(item));
        if after <= before || g.apply(pid, &release).is_err() {
            return;
        }
        if g.apply(pid, &slot).is_err() {
            let _ = g.apply(pid, &Action::SlotPolicy { policy: science });
            return;
        }
        think!(self.journal(), Military, Decision,
            "{} uses the free policy change to speed {}", g.cities[&cid].name, Self::plain_item(item);
            "Defense of the Motherland replaces Rationalism and raises modeled production from {before:.2}x to {after:.2}x without changing army upkeep";
            g.cities[&cid].pos);
    }

    /// The best qualifying support already covers the capital. Leave it in
    /// range instead of attaching it to a moving ground formation. A Robot
    /// counts as cover, but keeps its ordinary combat assignment.
    pub(in crate::ai::advanced) fn native_capital_ground_post(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<u32> {
        let cid = self.wartime_air_cover_capital(g, pid)?;
        let (uid, support) = Self::native_capital_ground_cover(g, pid, cid)?;
        (support && g.units[&uid].linked_to.is_none()).then_some(uid)
    }
}

#[cfg(test)]
mod tests;
