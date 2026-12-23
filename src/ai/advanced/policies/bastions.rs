//! Spend a military slot on immediate city strength during a breach.

use super::*;

pub(super) struct Breach {
    pub(super) city: u32,
    wall_near_completion: bool,
    /// `bastions-before-the-breach`: no city is damaged yet.
    pub(super) early: bool,
}

impl Breach {
    pub(super) fn expected(city: u32) -> Self {
        Self {
            city,
            wall_near_completion: false,
            early: true,
        }
    }

    // Emergency wall orders come *after* the policy pass. On Islands
    // five cities, including Washington, started their first walls at
    // once in response to the attack on unwalled Charleston. Protect that
    // response when it can also get the threatened city its first walls.
    // After a breach, building elsewhere cannot restore those defences.
    fn multiple_wall_starts(&self, g: &Game) -> bool {
        let pid = g.cities[&self.city].owner;
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        if g.city_max_wall_hp(&g.cities[&self.city]) > 0 || !g.can_produce(pid, self.city, &walls) {
            return false;
        }
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            cid != self.city && g.city_max_wall_hp(city) == 0 && g.can_produce(pid, cid, &walls)
        })
    }

    fn mounted_reinforcements(&self, g: &Game) -> bool {
        let city = &g.cities[&self.city];
        city.hp >= CITY_MAX_HP
            && city.wall_hp * 2 > g.city_max_wall_hp(city)
            && g.player_city_ids(city.owner).into_iter().any(|cid| {
                let other = &g.cities[&cid];
                other.production > 0.0
                    && matches!(other.queue.first(),
                    Some(Item::Unit{unit}) if g.rules.units[unit].cavalry)
            })
    }

    pub(super) fn can_replace(&self, g: &Game, card: &Name, capital_limes: bool) -> bool {
        if self.early
            && AdvancedAi::bastions_may_displace_early(g, g.cities[&self.city].owner, card)
        {
            return true;
        }
        g.rules.policies[card].slot == "military"
            && match card.as_str() {
                "limes" => {
                    !capital_limes && !self.wall_near_completion && !self.multiple_wall_starts(g)
                }
                "maneuver" | "chivalry" => !self.mounted_reinforcements(g),
                "discipline" | "agoge" | "feudal_contract" | "grande_armee" | "military_first"
                | "raid" | "total_war" | "press_gangs" | "military_research" | "logistics" => true,
                _ => false,
            }
    }
}

impl AdvancedAi {
    // Lagash was still under attack on turn 59 with two gold and
    // negative income. Check after the routine passes, when Conscription
    // may already hold another military slot.
    pub(super) fn unpaid_army_needs_the_slot(g: &Game, pid: usize) -> bool {
        g.players[pid].gold_per_turn < 0.0
            && [crate::name!("conscription"), crate::name!("levee_en_masse")]
                .iter()
                .any(|&pay| !g.players[pid].policies.contains(&pay) && g.policy_available(pid, pay))
    }

    /// Nippur lost its walls on turn 56. The only wildcard went to Limes
    /// for the last five production on undamaged Kish's walls. Babylon took
    /// Nippur before another free change, with Bastions still on the menu.
    pub(super) fn bastions_window(g: &Game, pid: usize) -> Option<Breach> {
        let card = crate::name!("bastions");
        if (!g.players[pid].policies.contains(&card) && !g.policy_available(pid, card))
            || (!g.host_observed.is_empty() && g.host_policy_change_window(pid) != Some(true))
            || !Self::at_war_with_a_major(g, pid)
        {
            return None;
        }
        let mut visible = None;
        let mut breach = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let walls = g.city_max_wall_hp(city);
            if city.hp >= CITY_MAX_HP && city.wall_hp >= walls {
                continue;
            }
            let vision = visible.get_or_insert_with(|| g.player_vision_frame(pid));
            let mut attackers = g.units.values().filter(|u| {
                let enemy = &g.players[u.owner];
                u.owner != pid
                    && enemy.alive
                    && !enemy.is_minor
                    && !enemy.is_free_city
                    && !enemy.is_barbarian
                    && g.is_at_war(pid, u.owner)
                    && g.wdist_capped(city.pos, u.pos, 3) <= 3
                    && g.sees(vision, u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && !g.is_embarked(u)
                    && g.rules.units[u.kind].class == "military"
            });
            let Some(first) = attackers.next() else {
                continue;
            };
            // Utrecht had lost only 23 of 100 wall HP in the last free
            // window on turn 118, and was gone two turns later. React to
            // lighter damage only with multiple attackers and a stronger
            // capture unit close enough to exploit the breach.
            if city.hp >= CITY_MAX_HP && city.wall_hp * 2 > walls {
                let Some(second) = attackers.next() else {
                    continue;
                };
                let defense = g.city_strength(cid);
                if ![first, second].into_iter().chain(attackers).any(|u| {
                    g.wdist_capped(city.pos, u.pos, 2) <= 2
                        && g.rules.units[u.kind].is_melee_capable()
                        && crate::game::effective_strength(g.unit_strength(u, false), u.hp)
                            > defense
                }) {
                    continue;
                }
            }
            let wall_near_completion = city.queue.first().is_some_and(|item| {
                if !matches!(item, Item::Building { building } if g.rules.buildings[building].outer_defense > 0)
                {
                    return false;
                }
                let paid = g.item_invested_production(cid, item);
                if paid <= 0.0 {
                    return false;
                }
                let turns = g.host_production_turns(cid, item).unwrap_or_else(|| {
                    let per_turn = g.city_yields(cid).production * g.item_prod_mult(pid, cid, Some(item));
                    (g.item_cost_for_city(pid, cid, item) - paid) / per_turn
                });
                turns <= f64::from(g.standard_duration(10).max(1))
            });
            breach = Some(Breach {
                city: cid,
                wall_near_completion,
                early: false,
            });
            if wall_near_completion {
                break;
            }
        }
        breach
    }
}

#[cfg(test)]
mod tests;
