//! Spend a military slot or a spare wildcard on immediate city strength during an assault.

use super::*;

#[derive(PartialEq)]
enum Threat {
    Damage,
    Assault,
    Surrounded,
}

pub(super) struct Breach {
    pub(super) city: u32,
    wall_near_completion: bool,
    siege_at_walls: bool,
    threat: Threat,
}

impl Breach {
    pub(super) fn under_assault(&self) -> bool {
        self.threat != Threat::Damage
    }

    // A column closing in on intact walls can use a spare slot. It
    // cannot cancel a planned wall rush, even in another city.
    pub(super) fn keep_limes(&self, priority: Option<deck::Limes>) -> bool {
        priority == Some(deck::Limes::ForTheCapital)
            || (self.threat == Threat::Surrounded && priority.is_some())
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

    pub(super) fn can_replace(&self, g: &Game, card: &Name, keep_limes: bool) -> bool {
        // Tenochtitlan had 20 HP and three attackers at the gates. The
        // only wildcard went to Inquisition. policy_swap_fits still has to
        // find the wildcard after removing the card, and the treasury
        // checks and ordinary military donors still come first.
        if self.under_assault() {
            match card.as_str() {
                "inquisition" | "ilkum" | "colonization" => return true,
                "urban_planning" => return !self.wall_near_completion,
                "god_king" => {
                    let player = &g.players[g.cities[&self.city].owner];
                    return player.pantheon.is_some() && player.gold_per_turn > 1.0;
                }
                _ => {}
            }
        }
        // Classical Republic can have both Charismatic Leader and
        // Diplomatic League, with the latter taking its only wildcard.
        // Trading the dedicated diplomatic slot cannot create room.
        if self.siege_at_walls && card.as_str() == "diplomatic_league" {
            let pid = g.cities[&self.city].owner;
            let slots = g.gov_slots(pid);
            return slots.wildcard > 0
                && g.players[pid]
                    .policies
                    .iter()
                    .filter(|p| {
                        g.rules
                            .policies
                            .get(*p)
                            .is_some_and(|c| c.slot == "diplomatic")
                    })
                    .count() as i64
                    > slots.diplomatic;
        }
        g.rules.policies[card].slot == "military"
            && match card.as_str() {
                "limes" => {
                    !keep_limes && !self.wall_near_completion && !self.multiple_wall_starts(g)
                }
                "maneuver" | "chivalry" => !self.mounted_reinforcements(g),
                "discipline" | "agoge" | "feudal_contract" | "grande_armee" | "modern_drill"
                | "military_first" | "raid" | "total_war" | "press_gangs" | "military_research"
                | "logistics" => true,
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
        let free_change = g.host_policy_change_window(pid) == Some(true);
        if (!g.players[pid].policies.contains(&card) && !g.policy_available(pid, card))
            || (!g.host_observed.is_empty() && !free_change)
            || !g.at_war_with_a_major(pid)
        {
            return None;
        }
        let mut visible = None;
        let mut breach: Option<Breach> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let walls = g.city_max_wall_hp(city);
            let intact = city.hp >= CITY_MAX_HP && city.wall_hp >= walls;
            if intact && !free_change {
                continue;
            }
            let vision = visible.get_or_insert_with(|| g.player_vision_frame(pid));
            let mut attackers = g.units.values().filter(|u| {
                let enemy = &g.players[u.owner];
                u.owner != pid
                    && enemy.alive
                    && enemy.is_major()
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
            // Utrecht fell to a stronger column with 77 wall HP left at
            // the last free change. Alexandroupoli still had 94 when two
            // Catapults and a wounded Warrior closed in on turn 54. Even
            // a weak capture unit can take the city after the volley.
            let light_damage = intact || (city.hp >= CITY_MAX_HP && city.wall_hp * 2 > walls);
            let mut multiple = false;
            let mut siege = false;
            let mut taker = false;
            let mut stronger = false;
            let mut close = 0;
            let mut at_gate = false;
            for (i, u) in std::iter::once(first).chain(attackers).enumerate() {
                multiple |= i > 0;
                let distance = g.wdist_capped(city.pos, u.pos, 2);
                if distance > 2 {
                    continue;
                }
                close += 1;
                let spec = &g.rules.units[u.kind];
                siege |= spec.siege;
                if spec.is_melee_capable() {
                    taker = true;
                    at_gate |= distance == 1;
                    stronger |= light_damage
                        && crate::game::effective_strength(g.unit_strength(u, false), u.hp)
                            > g.city_strength(cid);
                }
            }
            let siege_at_walls = siege && taker && multiple;
            // Aquileia had full walls at the last free change, with a
            // stronger melee unit at its gates and three more in range.
            // Four turns later the city was gone. A lone scout or a pair
            // passing an intact city is not a reason to preempt the deck.
            if intact && !(close >= 3 && at_gate && stronger) {
                continue;
            }
            if light_damage && !(siege_at_walls || (multiple && stronger)) {
                continue;
            }
            let under_assault = free_change && close >= 2 && (at_gate || siege_at_walls);
            let wall_near_completion = city.queue.first().is_some_and(|item| {
                if !matches!(item, Item::Building { building } if g.rules.is_wall(*building)) {
                    return false;
                }
                let paid = g.item_invested_production(cid, item);
                if paid <= 0.0 {
                    return false;
                }
                let turns = g.host_production_turns(cid, item).unwrap_or_else(|| {
                    let per_turn = g.city_production_for_item(cid, item)
                        * g.item_prod_mult(pid, cid, Some(item));
                    (g.item_cost_for_city(pid, cid, item) - paid) / per_turn
                });
                turns <= f64::from(g.standard_duration(10).max(1))
            });
            // Bastions covers every city. Keep a wall about to finish
            // safe from a swap even when another city needs the wildcard.
            let mut front = Breach {
                city: cid,
                wall_near_completion,
                siege_at_walls,
                threat: if intact {
                    Threat::Surrounded
                } else if under_assault {
                    Threat::Assault
                } else {
                    Threat::Damage
                },
            };
            if let Some(mut earlier) = breach {
                if earlier.under_assault() && !under_assault {
                    std::mem::swap(&mut earlier, &mut front);
                }
                front.wall_near_completion |= earlier.wall_near_completion;
            }
            let done = front.wall_near_completion && (!free_change || front.under_assault());
            breach = Some(front);
            if done {
                break;
            }
        }
        breach
    }
}

#[cfg(test)]
mod tests;
