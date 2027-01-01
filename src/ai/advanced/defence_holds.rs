//! `defence-holds-under-fire`: while a city is under fire, the walls or land
//! defender in its queue are not displaced by a civilian build.
//!
//! **Why (10-30/31).** The defence pass (`redirect_unsafe_city_queue_for_defense`)
//! queues walls or a defender in a threatened city, but the strategic scorer
//! values a queued wall at 19-36, so the general production pass switches the
//! city back to whatever outbids it by its margin. The live journals repeat
//! "pauses amphitheater for walls" 36 times and "switches to amphitheater,
//! displacing walls" 50 times, and Acropolis, Government Plaza, Theater
//! Square, Industrial Zone and Campus likewise. Of the 10 cities lost unwalled
//! at t45-100 on 6p Immortal seats since 10-30 12Z (Masonry known in all
//! 10), 8 had their walls displaced in the turns before they fell. In 5 the
//! displacer was a civilian building: an Amphitheater four times (149-236 on
//! a Great Person's activation path) and a Workshop once. Pharsalos
//! (070824Z-cont1) held Star Fort walls one turn, t140, and an Amphitheater
//! the next.
//!
//! **What it does.** In the general pass, a defensive commitment
//! (`active_queue_is_defensive`: walls, a wall or encampment repair, a land
//! soldier) is not displaced by a non-defensive candidate while the city is
//! under fire: damaged (city or walls), or with a visible land soldier of a
//! civilization we are at war with within [`DEFENCE_HOLD_TILES`]. A defender
//! may still replace walls and the reverse; a vetoed commitment still gives
//! way. Off, nothing changes.

use super::*;

/// How close a visible enemy land soldier must stand for the hold.
pub(crate) const DEFENCE_HOLD_TILES: i32 = 4;

impl AdvancedAi {
    /// On the live board, distinguish a defender about to arrive from a new
    /// order. Series 5 Game 2, Curitiba t143, had 323/325 paid on Mechanized
    /// Infantry and an adjacent enemy. Modern Armor needed four turns, but
    /// its power vetoed the Infantry and a three-turn Machine Gun took over.
    /// The host prices units with GetUnitProgress and GetTurnsLeft in
    /// Base/Assets/UI/Panels/ProductionPanel.lua:2127,2138.
    ///
    /// Waive only the obsolescence veto, and only when this is the sole
    /// defense the host can deliver in one turn. Keep the normal choice
    /// when another combat unit or fortification is just as quick, or its
    /// time is unknown. Shaat's wall repair and Aksu's Bomber both took
    /// one turn in the same replay.
    pub(super) fn sole_native_defender_due(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        self.defence_holds_under_fire
            && g.cities[&cid].queue.first() == Some(item)
            && g.host_production_turns(cid, item) == Some(1.0)
            && g.item_invested_production(cid, item) > 0.0
            && Self::active_queue_answers_siege(g, item)
            && g.producible_items(pid, cid).iter().all(|other| {
                let defense = match other {
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        g.rules.units[unit].class == "military"
                    }
                    _ => {
                        Self::active_queue_answers_siege(g, other)
                            || Self::repairs_the_city_center(g, cid, other)
                    }
                };
                other == item
                    || !defense
                    || g.host_production_turns(cid, other)
                        .is_some_and(|t| t.is_finite() && t > 1.0)
            })
    }

    /// Whether `current`, the city's defensive commitment, holds against the
    /// non-defensive `candidate`. `false` with the gene off.
    ///
    /// On planning seats (`plays_planning_rules()`), an economic district or
    /// building repair (or a Recon unit) does not count as a siege-answering
    /// replacement while the city is under fire — only Walls, a land combat
    /// defender, a fortified-district repair, or a ruined City Center repair
    /// may displace the current defense. Stops same-frame `advanced_production`
    /// (`repairs to the district`) <-> `redirect_unsafe_city_queue_for_defense`
    /// (`cavalry`) ping-pong observed on Game 4 `p5` The Hague t239 while
    /// keeping frozen/legacy rivals bit-identical.
    /// Whether an active pre-war, border, war-front, raided-city, or
    /// post-peace wall claim currently wants Walls in `cid`, so routine
    /// `advanced_production` rescoring does not immediately displace `walls`
    /// at score `0` back to a civilian build on the next frame (observed on
    /// live Series 3 Game 8 `p4` Manaus t102: `frontier-walls-before-the-surprise`
    /// queued Walls for a 2.1x Cree soldier within 8 tiles, and `advanced_production`
    /// immediately switched back to Industrial Zone on the same turn).
    fn active_wall_claim_holds(&self, g: &Game, pid: usize, cid: u32, current: &Item) -> bool {
        if !self.plays_planning_rules() {
            return false;
        }
        let Item::Building { building } = current else {
            return false;
        };
        if !g.rules.is_wall(*building) {
            return false;
        }
        self.frontier_walls_threat(g, pid, cid).is_some()
            || (self.border_cities_wall_against_the_stronger
                && Self::border_walls_threat(g, pid, cid).is_some())
            || self.war_front_walls_threat(g, pid, cid).is_some()
            || self.raided_city_struck_on(g, pid, cid).is_some()
            || (g
                .cities
                .get(&cid)
                .is_some_and(|city| g.city_max_wall_hp(city) == 0)
                && self.post_peace_defense_hold_threat(g, pid).is_some())
            || self.frontier_wall_still_wanted(g, pid, cid)
    }

    pub(super) fn defence_holds_under_fire(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        current: &Item,
        candidate: &Item,
    ) -> bool {
        let candidate_defensive = if self.plays_planning_rules() {
            Self::active_queue_answers_siege(g, candidate)
                || Self::repairs_the_city_center(g, cid, candidate)
        } else {
            Self::active_queue_is_defensive(g, candidate)
        };
        if candidate_defensive {
            return false;
        }
        (self.defence_holds_under_fire
            && Self::active_queue_is_defensive(g, current)
            && self.city_under_fire_for_the_hold(g, pid, cid))
            || self.active_wall_claim_holds(g, pid, cid, current)
    }

    /// The city is damaged, its walls are, or a visible land soldier of a
    /// civilization at war with us stands within [`DEFENCE_HOLD_TILES`].
    pub(super) fn city_under_fire_for_the_hold(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.hp < CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city) {
            return true;
        }
        g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner != pid
                && unit.hp > 0
                && spec.class == "military"
                && matches!(spec.domain.as_deref(), None | Some("land"))
                && g.is_at_war(pid, unit.owner)
                && g.wdist(unit.pos, city.pos) <= DEFENCE_HOLD_TILES
                && self.battlefront_unit_visible(g, pid, unit.id)
        })
    }
}

#[cfg(test)]
mod tests;
