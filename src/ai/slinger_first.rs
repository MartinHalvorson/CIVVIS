//! An opt-in first-slot support unit, independent of later recon replacement.
use super::BasicAi;
use crate::game::{Action, Game, Item};
use crate::think;

impl BasicAi {
    /// A first-slot Slinger can leave a large empire without a Scout
    /// until after its second city. On a quiet start with no contacts
    /// give the Scout the next slot while our Slinger covers home.
    pub(super) fn scout_after_support(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.opening_ranged_support
            || g.turn > g.standard_duration(20)
            || g.is_arena()
            || g.players[pid].team.is_some()
            || g.player_city_ids(pid).len() != 1
        {
            return false;
        }
        let mut rivals = 0;
        for player in &g.players {
            if player.id == pid || player.is_minor || player.is_barbarian || player.is_free_city {
                continue;
            }
            if g.has_met(pid, player.id) {
                return false;
            }
            rivals += 1;
        }
        let home = g.cities[&cid].pos;
        rivals >= 3
            && !g
                .barb_camps
                .keys()
                .any(|pos| g.players[pid].turn_visible.contains(pos) && g.wdist(home, *pos) <= 5)
            && g.player_unit_ids(pid).into_iter().any(|uid| {
                let u = &g.units[&uid];
                u.kind == "slinger" && !g.is_embarked(u) && g.wdist(home, u.pos) <= 5
            })
    }

    pub(super) fn play_slinger_first_opening(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        if !self.opening_ranged_support || self.minor || self.barb || self.book_pos != 0 {
            return false;
        }
        let city = &g.cities[&cid];
        if !city.is_capital || city.owner != pid || !city.queue.is_empty() {
            return false;
        }
        if g.player_city_ids(pid).len() != 1 {
            return false;
        }
        let home = city.pos;
        let units = g.player_unit_ids(pid);
        // Support a nearby land defender; a lone Slinger is not a substitute
        // for the first melee body. Do not duplicate support already fielded.
        let supported = units.iter().any(|uid| {
            let unit = &g.units[uid];
            let spec = &g.rules.units[&unit.kind];
            spec.class == "military"
                && spec.domain.as_deref().unwrap_or("land") == "land"
                && spec.promotion_class != "recon"
                && !g.is_embarked(unit)
                && spec.is_melee_capable()
                && g.wdist(home, unit.pos) <= 5
        });
        let has_ranged = units.iter().any(|uid| {
            let spec = &g.rules.units[&g.units[uid].kind];
            spec.class == "military" && spec.has_ranged_attack()
        });
        let item = Item::Unit {
            unit: crate::name!("slinger"),
        };
        if !supported || has_ranged || !g.can_produce(pid, cid, &item) {
            return false;
        }
        if g.apply(pid, &Action::Produce { city: cid, item }).is_err() {
            return false;
        }
        self.book_pos = 1;
        think!(self.journal, Cities, Decision,
               "{} opens with a Slinger", g.cities[&cid].name;
               "opening-ranged-support: a nearby melee defender gains ranged support before the first Settler; this replaces one opening slot without changing later recon settings");
        true
    }
}

#[cfg(test)]
mod tests;
