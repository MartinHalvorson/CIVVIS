//! `air-surge-holds-its-queue`: the airfield or Bomber the air surge put at
//! the head of a city goes back to the head after every ordinary writer and
//! claim, until the package no longer wants it.
//!
//! `air_surge_fast_claim` switches the empire's fastest city to the surge's
//! airfield (then its Bombers) early in the production pass. The ordinary
//! claims run after it and treat that head as routine work, so each turn
//! ends with the claim at the head and the airfield unpaid. The next pass
//! sees no airfield committed and switches the city back: a tug of war in
//! which the surge never builds and never reaches its strike.
//!
//! Live T11 Lv 8 duels, 2026-12-10/11 (bench reviewer mistake
//! `air-surge-aerodrome-thrash-holds-the-duel-war`):
//! - civvis-t11-20261211T001733Z: surge on Madrid from t121. "Aachen switches
//!   to aerodrome for the air surge" 71 times from t129 to t154, each time
//!   undone the same pass by an Industrial Zone workshop or factory, a
//!   backlog Builder, a holdable-land Settler, a bargain wonder or a bought
//!   Trader ("ahead of aerodrome (it keeps its progress)"). The field began
//!   at t155 and the strike phase came at t183. Rival victory at t216.
//! - civvis-t11-20261210T235240Z: surge on Haddington from t84. Buda took
//!   the aerodrome 18 times from t120 to t128 until Pécs started one, then
//!   "Buda switches to bomber for the air surge" 33 times from t133
//!   to t149 against Builders, Trebuchets and a Black Army. Zero cities
//!   taken; Score loss at t251.
//!
//! With the gene on, the surge records the city and item each time it puts
//! one at a head (fastest-city switch or idle start). After the claims and
//! the pad holds, while the package still wants that item (no airfield
//! built or queued anywhere; fewer Bombers committed than the wing goal), the
//! item goes back to the head of that city. It holds nothing in a
//! threatened city, a city attacked in the last `PAD_HOLD_ATTACK_MEMORY`
//! turns, or one that can be struck next turn, and not over a head the host
//! finishes this turn. The defence, declaration and loyalty handoffs after
//! it keep the last word. The record drops when the surge stands down, the
//! city is gone, or the item cannot be built there any more.

use super::launch_pad_holds_its_queue::PAD_HOLD_ATTACK_MEMORY;
use super::*;

impl AdvancedAi {
    /// Remember the item the surge just put at `city`'s head, so the end of
    /// the pass can put it back. Exact no-op while the gene is off.
    pub(super) fn air_surge_record_held_head(&mut self, g: &Game, city: u32, item: &Item) {
        if !self.air_surge_holds_its_queue {
            return;
        }
        if let Some(city) = g.cities.get(&city) {
            self.air_surge_held_head = Some((city.pos, item.clone()));
        }
    }

    /// Whether the surge's package still wants one more of `item`'s kind.
    fn air_surge_still_wants(
        &self,
        g: &Game,
        pid: usize,
        item: &Item,
        status: AirSurgeStatus,
    ) -> bool {
        match item {
            Item::District { .. } => status.aerodromes_committed == 0,
            Item::Unit { .. } | Item::Formation { .. } => {
                status.bombers_committed < self.air_wing_bomber_goal(g, pid)
            }
            _ => false,
        }
    }

    /// See the module: put the surge's airfield or Bomber back at the head
    /// of the city it was given to.
    pub(super) fn claim_air_surge_holds_its_queue(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.air_surge_holds_its_queue || self.base.minor || self.base.barb {
            return;
        }
        let Some(surge) = self.air_surge_plan.clone() else {
            self.air_surge_held_head = None;
            return;
        };
        let Some((center, item)) = self.air_surge_held_head.clone() else {
            return;
        };
        let Some(cid) = g
            .player_city_ids(pid)
            .into_iter()
            .find(|cid| g.cities[cid].pos == center)
        else {
            self.air_surge_held_head = None;
            return;
        };
        let city = &g.cities[&cid];
        let displaced = city.queue.first().cloned();
        if displaced.as_ref() == Some(&item) {
            return;
        }
        if !Self::air_surge_slow_sensitive(g, pid, &item) || !g.can_produce(pid, cid, &item) {
            self.air_surge_held_head = None;
            return;
        }
        let status = self.air_surge_status(g, pid, &surge);
        if !self.air_surge_still_wants(g, pid, &item, status) {
            self.air_surge_held_head = None;
            return;
        }
        let city = &g.cities[&cid];
        let attacked = city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY();
        if plan.threatened_city == Some(cid)
            || attacked
            || Self::imminent_city_attack(g, pid, cid, &g.player_vision_frame(pid))
        {
            return;
        }
        // The head the host finishes this turn keeps its turn.
        if let Some(head) = displaced.as_ref() {
            if g.host_production_turns(cid, head)
                .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            {
                return;
            }
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        self.air_surge_status = self.air_surge_status(g, pid, &surge);
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let waits = displaced.map_or_else(
                || "an empty queue".to_string(),
                |item| Self::plain_item(&item),
            );
            think!(self.journal(), Military, Decision,
                "{} keeps {} at the head for the air surge", g.cities[&cid].name, Self::plain_item(&item);
                "air-surge-holds-its-queue: the package still wants it in the {} phase; {waits} waits",
                surge.phase.as_str());
        }
    }
}

#[cfg(test)]
mod tests;
