//! `defenders-modernize-every-lane`: extend `modernize_science_core`'s
//! solvent core-defender Gold modernization pass to every non-Science lane.
//!
//! `AdvancedAi::modernize_science_core` previously returned immediately for
//! every victory target except `VictoryTarget::Science`, leaving `Culture`,
//! `Diplomacy`, `Religion`, `Adaptive`, and `Domination` seats holding
//! Ancient/Classical Warriors, Heavy Chariots, and Archers well into the
//! Industrial era even while holding surplus Gold above reserve and positive
//! net income.
//!
//! With this opt-in gene on, non-Science seats run the same solvent pre-spend
//! upgrade pass: keeping the `100 + 25 * cities` Gold reserve and requiring
//! `gold_per_turn >= incremental_upkeep`, upgrading up to one core non-siege
//! land defender within 4 hexes of an owned city per turn at peace (and up to
//! two per turn during active major wars), ranked by Combat Strength gained
//! per Gold spent. Never withholds peacetime Gold — only modernizes out of
//! already-available surplus before discretionary spending.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{AdvancedAi, VictoryTarget};
use crate::game::{Action, Game};

const CORE_DEFENDER_RADIUS: i32 = 4;

impl AdvancedAi {
    /// Solvent pre-spend core defender modernization across every non-Science
    /// victory lane. Exact no-op when off or on Science (which already runs
    /// `modernize_science_core`).
    pub(super) fn modernize_core_defenders_all_lanes(&self, g: &mut Game, pid: usize) {
        if !self.defenders_modernize_every_lane
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || self.active_victory_target(g) == Some(VictoryTarget::Science)
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        let reserve = 100.0 + 25.0 * cities.len() as f64;
        let max_upgrades = if at_major_war { 2 } else { 1 };

        for _ in 0..max_upgrades {
            let best = g
                .player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let unit = &g.units[&uid];
                    let from = &g.rules.units[unit.kind];
                    if from.class != "military"
                        || from.siege
                        || matches!(from.domain.as_deref(), Some("sea" | "air"))
                    {
                        return None;
                    }
                    let core = cities
                        .iter()
                        .filter(|cid| {
                            let city = &g.cities[cid];
                            g.wdist(city.pos, unit.pos) <= CORE_DEFENDER_RADIUS
                        })
                        .map(|cid| g.cities[cid].districts.len() + 1)
                        .max()?;
                    let (target, price, _) = g.unit_gold_upgrade_offer(pid, uid)?;
                    let to = &g.rules.units[target];
                    let upkeep = (Game::formation_upkeep(to, unit.formation)
                        - Game::formation_upkeep(from, unit.formation))
                    .max(0.0);
                    let gain = to.strength.max(to.ranged_attack_strength())
                        - from.strength.max(from.ranged_attack_strength());
                    (gain > 0.0
                        && g.players[pid].gold - price >= reserve
                        && g.players[pid].gold_per_turn >= upkeep)
                        .then_some((core, gain / price.max(1.0), std::cmp::Reverse(uid), uid))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then(a.2.cmp(&b.2))
                });
            let Some((_, _, _, uid)) = best else {
                break;
            };
            if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::game::Game;

    fn defender_board() -> (Game, u32, f64) {
        let mut g = Game::new_full(2, 24, 16, 2921, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        g.found_city_for(0, center, None);
        g.players[0].techs.insert(crate::name!("iron_working"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 40.0);
        g.units.retain(|_, u| u.owner != 0 || u.kind == "settler");
        let uid = g.spawn_unit("warrior", 0, center);
        g.players[0].gold = 1000.0;
        g.board_written();
        let (_, price, _) = g.unit_gold_upgrade_offer(0, uid).unwrap();
        g.players[0].gold = price + 130.0;
        g.players[0].gold_per_turn = 10.0;
        (g, uid, price)
    }

    #[test]
    fn defenders_modernize_every_lane_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("defenders-modernize-every-lane", |ai| {
            ai.defenders_modernize_every_lane
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.defenders_modernize_every_lane);
    }

    #[test]
    fn diplomacy_seat_modernizes_obsolete_core_defender_from_surplus() {
        let (mut g, uid, _) = defender_board();
        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        off.modernize_core_defenders_all_lanes(&mut g, 0);
        assert_eq!(g.units[&uid].kind, "warrior");

        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_defenders_modernize_every_lane();
        on.modernize_core_defenders_all_lanes(&mut g, 0);
        assert_eq!(g.units[&uid].kind, "swordsman");
    }

    #[test]
    fn respects_negative_income_and_gold_reserve() {
        let (mut g, uid, price) = defender_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_defenders_modernize_every_lane();

        g.players[0].gold_per_turn = -1.0;
        on.modernize_core_defenders_all_lanes(&mut g, 0);
        assert_eq!(g.units[&uid].kind, "warrior");

        g.players[0].gold_per_turn = 10.0;
        g.players[0].gold = price + 50.0;
        on.modernize_core_defenders_all_lanes(&mut g, 0);
        assert_eq!(g.units[&uid].kind, "warrior");
    }
}
