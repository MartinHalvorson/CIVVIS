//! `route-safety-dodges-hostile-plunder` (opt-in): scores trade-route
//! destinations against visible hostile military units and visible barbarian
//! camps along the route corridor and around the destination city, steering
//! Traders onto safe domestic or allied production routes instead of feeding
//! enemies free plunder Gold.
//!
//! Strictly reads visible/explored board state (`g.player_vision_frame(pid)`
//! and `g.unit_visible_to(uid, pid)`); zero hidden rival information. Off by
//! default (`AdvancedAi::legacy()` and frozen rival chairs stay bit-identical).

use super::*;

const DEST_HAZARD_RADIUS: i32 = 3;
const DEST_HAZARD_PENALTY: f64 = -45.0;
const DEST_HAZARD_CAP: f64 = -110.0;
const CORRIDOR_HAZARD_PENALTY: f64 = -30.0;
const CORRIDOR_HAZARD_CAP: f64 = -90.0;
const TOTAL_HAZARD_CAP: f64 = -160.0;

impl AdvancedAi {
    /// Penalty applied in `trade_route_destination_value_from` when visible
    /// hostile military units or barbarian camps sit near `city` or directly
    /// along the corridor from `origin` to `city`. Zero when off or frozen.
    pub(super) fn safe_trade_route_hazard_penalty(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        city: &crate::game::City,
    ) -> f64 {
        if !self.route_safety_dodges_hostile_plunder || !self.plays_planning_rules() {
            return 0.0;
        }
        let visible = g.player_vision_frame(pid);
        let dest_pos = city.pos;
        let from_pos = origin.and_then(|cid| g.cities.get(&cid)).map(|c| c.pos);
        let span = from_pos.map(|from| g.wdist(from, dest_pos)).unwrap_or(0);

        let mut dest_pen = 0.0_f64;
        let mut corridor_pen = 0.0_f64;

        let mut account_hazard = |h: Pos| {
            let d_dest = g.wdist(h, dest_pos);
            if d_dest <= DEST_HAZARD_RADIUS {
                dest_pen = (dest_pen + DEST_HAZARD_PENALTY).max(DEST_HAZARD_CAP);
                return;
            }
            if let Some(from) = from_pos {
                let d_from = g.wdist(from, h);
                if span >= 2 && d_from >= 1 && d_from + d_dest <= span + 2 {
                    corridor_pen =
                        (corridor_pen + CORRIDOR_HAZARD_PENALTY).max(CORRIDOR_HAZARD_CAP);
                }
            }
        };

        for unit in g.units.values() {
            if unit.owner == pid {
                continue;
            }
            let owner = &g.players[unit.owner];
            if !owner.is_barbarian && !g.is_at_war(pid, unit.owner) {
                continue;
            }
            if g.rules.units[unit.kind].class != "military" {
                continue;
            }
            if !g.sees(&visible, unit.pos) || !g.unit_visible_to(unit.id, pid) {
                continue;
            }
            account_hazard(unit.pos);
        }

        for &camp in g.barb_camps.keys() {
            if g.sees(&visible, camp) {
                account_hazard(camp);
            }
        }

        (dest_pen + corridor_pen).max(TOTAL_HAZARD_CAP)
    }
}

#[cfg(test)]
mod tests;
