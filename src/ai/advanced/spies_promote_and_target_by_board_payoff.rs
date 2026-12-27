//! `spies-promote-and-target-by-board-payoff`: choose Spy promotions and
//! offensive Spy mission priorities from live public board payoffs instead of
//! static per-strategy tables.
//!
//! **Why this matters.**
//! 1. In `diplomacy.rs`, `PromoteSpy` uses one static list per `GrandStrategy`
//!    even for our `home_defender` counterspy (giving a Spaceport/Capital
//!    defender `technologist` or `cat_burglar` instead of `surveillance`,
//!    `seduction`, `quartermaster`, or `polygraph` — `surveillance` is omitted
//!    from Science/Diplomacy/Conquest lists altogether!), and picks
//!    `technologist` first even when we already lead the world in Techs.
//! 2. In `SpyMission` scoring, `listening_post` (100% success rate, zero
//!    capture risk, `+3/+6 Combat Strength` across our ENTIRE army against
//!    an active war opponent!) is hardcoded at `75.0` (dead last!), while
//!    `foment_unrest` ignores whether the city's public Loyalty is actually
//!    near flipping (`<= 55` vs `100`), `sabotage_production` ignores whether
//!    the stationed city holds a Spaceport, and `steal_tech_boost` ignores
//!    whether the target actually leads us in public tech count.
//!
//! Reads only own state, public scoreboards/tech counts, and the stationed
//! city's visible districts & Loyalty. Opt-in
//! (`spies_promote_and_target_by_board_payoff = false`) and gated on
//! `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

impl AdvancedAi {
    /// Score one candidate Spy promotion (`Action::PromoteSpy`) for `spy_id`
    /// given whether it serves as our home counterspy and the live public board.
    pub(super) fn score_board_spy_promotion(
        &self,
        g: &Game,
        pid: usize,
        spy_id: u32,
        is_home_defender: bool,
        strategy: GrandStrategy,
        promotion: &str,
    ) -> f64 {
        let total_spies = g.spies.values().filter(|s| s.owner == pid).count();
        let spy_level = g.spies.get(&spy_id).map_or(1, |s| s.level);
        let own_techs = g.players[pid].techs.len();
        let any_tech_leader = g.players.iter().any(|p| {
            p.alive
                && p.id != pid
                && p.is_major()
                && g.has_met(pid, p.id)
                && p.techs.len() > own_techs
        });
        let any_rival_spaceport = g.cities.values().any(|c| {
            c.owner != pid
                && g.players[c.owner].alive
                && g.players[c.owner].is_major()
                && g.has_met(pid, c.owner)
                && g.players[pid].explored.contains(&c.pos)
                && g.city_has_district_family(c, crate::name!("spaceport"))
        });
        let open_gw_slot = ["writing", "art", "music"]
            .into_iter()
            .any(|kind| g.can_house_additional_great_work(pid, kind));
        let at_major_war = g.at_war_with_a_major(pid);
        let gold_tight = g.players[pid].gold < 400.0 || g.players[pid].gold_per_turn < 45.0;

        if is_home_defender {
            return match promotion {
                "surveillance" => 420.0,
                "seduction" => 400.0,
                "quartermaster" => {
                    if total_spies >= 2 {
                        390.0 + (total_spies.min(5) as f64) * 18.0
                    } else {
                        220.0
                    }
                }
                "polygraph" => 355.0,
                "linguist" => 240.0,
                "ace_driver" => 170.0,
                _ => 90.0,
            };
        }

        match promotion {
            // Universally strong offensive promotions.
            "linguist" => 330.0,
            "ace_driver" => {
                if spy_level >= 2 {
                    310.0
                } else {
                    235.0
                }
            }
            "disguise" => 230.0,
            "quartermaster" => {
                if total_spies >= 3 {
                    250.0
                } else {
                    140.0
                }
            }

            // Victory-denial & lane-matched offensive specialists.
            "rocket_scientist" => {
                if any_rival_spaceport {
                    385.0
                } else if strategy == GrandStrategy::Science {
                    245.0
                } else {
                    155.0
                }
            }
            "cat_burglar" => {
                if !open_gw_slot {
                    95.0
                } else if strategy == GrandStrategy::Culture {
                    375.0
                } else {
                    210.0
                }
            }
            "con_artist" => {
                if gold_tight {
                    345.0
                } else {
                    290.0
                }
            }
            "technologist" => {
                if any_tech_leader {
                    if strategy == GrandStrategy::Science {
                        355.0
                    } else {
                        270.0
                    }
                } else {
                    120.0
                }
            }
            "smear_campaign" => {
                if strategy == GrandStrategy::Diplomacy {
                    365.0
                } else {
                    185.0
                }
            }
            "demolitions" => {
                if any_rival_spaceport || at_major_war || strategy == GrandStrategy::Conquest {
                    305.0
                } else {
                    175.0
                }
            }
            "license_to_kill" => {
                if at_major_war || strategy == GrandStrategy::Conquest {
                    275.0
                } else {
                    150.0
                }
            }
            "guerrilla_leader" | "covert_action" => {
                if at_major_war || strategy == GrandStrategy::Conquest {
                    240.0
                } else {
                    135.0
                }
            }
            "surveillance" | "seduction" | "polygraph" => 155.0,
            _ => 110.0,
        }
    }

    /// Pick the best legal `Action::PromoteSpy` on the current board. Returns
    /// `None` when the gene is off or `plays_planning_rules()` is false, so
    /// the baseline static promotion table runs unchanged.
    pub(super) fn board_spy_promotion_choice(
        &self,
        g: &Game,
        pid: usize,
        spy_id: u32,
        is_home_defender: bool,
        strategy: GrandStrategy,
        legal: &[Action],
    ) -> Option<Action> {
        if !self.spies_promote_and_target_by_board_payoff || !self.plays_planning_rules() {
            return None;
        }
        legal
            .iter()
            .filter_map(|action| {
                let Action::PromoteSpy { promotion, .. } = action else {
                    return None;
                };
                let score = self.score_board_spy_promotion(
                    g,
                    pid,
                    spy_id,
                    is_home_defender,
                    strategy,
                    promotion,
                );
                Some((score, promotion.as_str(), action))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(a.1)))
            .map(|(_, _, action)| action.clone())
    }

    /// Additional mission priority inside `diplomacy.rs` offensive Spy mission
    /// selection based on active-war Diplomatic Visibility (`listening_post`),
    /// public city Loyalty (`foment_unrest`), stationed Spaceport/Gold
    /// buildings, public tech gap, and open Great Work slots. Zero with gene off.
    pub(super) fn board_spy_mission_bonus(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        defender: usize,
        mission: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.spies_promote_and_target_by_board_payoff || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(city) = g.cities.get(&city_id) else {
            return 0.0;
        };
        let at_war = g.is_at_war(pid, defender);

        match mission {
            "listening_post" => {
                // +1/+2 Diplomatic Visibility = +3/+6 Combat Strength across
                // every unit fighting `defender`, at 100% success and zero risk.
                let vis = g.diplomatic_visibility(pid, defender);
                if at_war && vis < 3.0 {
                    if strategy == GrandStrategy::Conquest {
                        290.0
                    } else {
                        245.0
                    }
                } else {
                    0.0
                }
            }
            "foment_unrest" => {
                if city.loyalty <= 55.0 {
                    185.0 + if at_war { 55.0 } else { 0.0 }
                } else if city.loyalty >= 95.0 {
                    -95.0
                } else {
                    0.0
                }
            }
            "sabotage_production" => {
                if g.city_has_district_family(city, crate::name!("spaceport")) {
                    170.0
                } else if at_war {
                    65.0
                } else {
                    0.0
                }
            }
            "siphon_funds" => {
                let gold_tight = g.players[pid].gold < 400.0 || g.players[pid].gold_per_turn < 40.0;
                let rich_hub = city.buildings.iter().any(|b| {
                    matches!(b.as_str(), "bank" | "stock_exchange")
                        && !city.pillaged_buildings.contains(b)
                });
                let mut bonus = 0.0;
                if gold_tight {
                    bonus += 85.0;
                }
                if rich_hub {
                    bonus += 55.0;
                }
                bonus
            }
            "steal_tech_boost" => {
                let own_techs = g.players[pid].techs.len();
                let rival_techs = g.players[defender].techs.len();
                if rival_techs > own_techs {
                    75.0
                } else {
                    -115.0
                }
            }
            "great_work_heist" => {
                let open_slot = ["writing", "art", "music"]
                    .into_iter()
                    .any(|kind| g.can_house_additional_great_work(pid, kind));
                if !open_slot {
                    -145.0
                } else {
                    0.0
                }
            }
            "breach_dam" => {
                if at_war {
                    100.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
