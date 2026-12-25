//! A world played on to its last civilization leaves every seat one lane:
//! conquest, fought as a total war. Nothing but the survivor can end the
//! world, so no seat falls back to a defensive plan or chases a victory race
//! that is already decided: each aims at the nearest rival city, and every
//! idle city trains a soldier while the treasury carries the army.
//!
//! Walls are what stalled those wars. Every late city stands behind 400 of
//! them at strength 120 to 140, and a siege read 0% for a 107-unit army for
//! 117 turns. The bomb is the answer the rules offer, so the war economy
//! builds it (`last_civ_standing/arsenal.rs`), the launch orders spend it
//! where a soldier can follow (`last_civ_standing/strikes.rs`), and the
//! nearest soldiers walk into whatever stands open
//! (`last_civ_standing/takers.rs`). Twelve site worlds played 300 turns past
//! their first result, before and after: worlds that reached a last
//! civilization 0 and 12 (161 turns on, on average), cities taken 20 and 66 a
//! world, nuclear strikes 0 and 290. An earlier build with no soldiers sent
//! into open cities ended 6 of the 12.
//!
//! A war can also end up with nobody to fight: a seat acts on what it has
//! seen, and a city taken out of its sight stays in its memory under the old
//! owner. Soldiers go and look for those. Played on for up to 800 turns, 60
//! worlds of 60 now reach a last civilization, 55 of them within 300; before,
//! one of 12 never did.

use super::*;

/// Land soldiers a seat wants per city once only the survivor can win. The
/// ordinary Conquest target is two.
pub(super) const FINAL_WAR_BODIES_PER_CITY: usize = 4;

/// Turns of deficit the treasury must cover for the final war to keep arming
/// on a negative income.
pub(super) const FINAL_WAR_DEFICIT_RUNWAY: f64 = 20.0;

/// Tiles a nearer city must beat the standing objective by before the
/// campaign leaves it.
pub(super) const FINAL_WAR_OBJECTIVE_SLACK: i32 = 3;

/// Tiles nearer a rival city with uranium counts to a seat that has none.
const URANIUM_LEAN: i32 = 8;

/// Whether `pid` is a civilization fighting a world's final war: the world
/// plays to its last civilization and this seat is one of them.
pub(super) fn fights_the_final_war(g: &Game, pid: usize) -> bool {
    g.plays_to_the_last_civ() && g.players[pid].is_major()
}

/// A rival civilization a final war has to finish.
fn final_war_enemy(g: &Game, pid: usize, owner: usize) -> bool {
    let player = &g.players[owner];
    owner != pid && player.alive && player.is_major() && !g.same_team(pid, owner)
}

thread_local! {
    /// EXPERIMENT ONLY: the levers of the seat taking its turn.
    static LEVERS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// EXPERIMENT ONLY: whether the seat to move plays lever `bit`.
#[allow(dead_code)]
pub(super) fn lever(bit: u32) -> bool {
    LEVERS.with(|levers| levers.get() >> bit & 1 == 1)
}

/// EXPERIMENT ONLY: off for a seat playing the doctrine of before.
pub(super) fn doctrine() -> bool {
    !lever(7)
}

impl AdvancedAi {
    /// EXPERIMENT ONLY.
    pub fn set_final_war_levers(bits: u32) {
        LEVERS.with(|levers| levers.set(bits));
    }

    /// Once "one more turn" has made the survivor the only possible result,
    /// science, culture, faith and votes can win nothing, so every civilization
    /// plays for conquest for the rest of the game.
    pub(super) fn plays_for_the_last_civ(&mut self, g: &Game, pid: usize) {
        if !fights_the_final_war(g, pid) {
            return;
        }
        if self.victory_target != Some(VictoryTarget::Domination) {
            self.retarget(VictoryTarget::Domination);
        }
        // A peace signed before the press holds nobody back.
        self.peace_until = 0;
        self.campaign_retry_after = 0;
    }

    /// Whether the treasury carries `upkeep` more Gold a turn: income stays
    /// at or above zero, or the bank covers the deficit for
    /// [`FINAL_WAR_DEFICIT_RUNWAY`] turns.
    fn final_war_treasury_carries(g: &Game, pid: usize, upkeep: f64) -> bool {
        let player = &g.players[pid];
        let net = player.gold_per_turn - upkeep;
        net >= 0.0 || player.gold >= FINAL_WAR_DEFICIT_RUNWAY * -net
    }

    /// The land army a seat wants: the shipped target, raised in a final war
    /// to [`FINAL_WAR_BODIES_PER_CITY`] a city while the treasury carries it.
    pub(super) fn final_war_army_target(
        &self,
        g: &Game,
        pid: usize,
        city_count: usize,
        shipped: usize,
    ) -> usize {
        if !fights_the_final_war(g, pid) || !Self::final_war_treasury_carries(g, pid, 0.0) {
            return shipped;
        }
        shipped.max(FINAL_WAR_BODIES_PER_CITY * city_count)
    }

    /// Devices of either kind in stock.
    fn final_war_devices(g: &Game, pid: usize) -> i64 {
        ["nuclear_devices", "thermonuclear_devices"]
            .iter()
            .filter_map(|kind| {
                g.players[pid]
                    .counters
                    .get(format!("project_effect:{kind}").as_str())
            })
            .sum::<i64>()
            .max(0)
    }

    /// See `last_civ_standing/arsenal.rs`: every idle queue, before the governors.
    pub(super) fn arm_for_the_final_war(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.final_war_queues(g, pid, plan, false);
    }

    /// See `last_civ_standing/arsenal.rs`: the last word on every queue.
    pub(super) fn final_war_has_the_last_word(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        self.final_war_queues(g, pid, plan, true);
    }

    /// The final war's objective: the nearest city of a living rival
    /// civilization, one we can march to before one across water, and the
    /// standing objective for as long as nothing is nearer by more than
    /// [`FINAL_WAR_OBJECTIVE_SLACK`]. `None` outside a final war.
    ///
    /// The planner otherwise keeps countering whoever leads a victory race,
    /// and the race that ended the game reads 100% for the rest of it.
    /// Measured on the stock site world (seed 22): all three rivals of the
    /// Science winner named the same one of its cities, and a siege read
    /// "0 of 16 units staged" with a unit of its train 33 tiles out; on seed
    /// 14 the strongest empire's 24-unit train stood 15 to 28 tiles from its
    /// objective.
    pub(super) fn final_war_objective(&self, g: &Game, pid: usize) -> Option<(usize, u32)> {
        if !fights_the_final_war(g, pid) {
            return None;
        }
        let ours: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        // A seat with no uranium of its own takes some.
        let wanted: Vec<Name> = ["uranium", "aluminum"]
            .into_iter()
            .take(if lever(3) { 2 } else { 1 })
            .filter(|ore| {
                doctrine()
                    && g.resource_visible_to(pid, Name::new(ore))
                    && g.strategic_resource_rate(pid, ore) <= 0.0
            })
            .map(Name::new)
            .collect();
        let strength = g.military_power(pid).max(1.0);
        let mut by_land: BTreeMap<usize, bool> = BTreeMap::new();
        let mut ranked: Vec<(u8, i32, u32, usize)> = Vec::new();
        for city in g.cities.values() {
            let owner = &g.players[city.owner];
            if city.owner == pid
                || !owner.alive
                || !owner.is_major()
                || g.same_team(pid, city.owner)
            {
                continue;
            }
            let land = *by_land
                .entry(city.owner)
                .or_insert_with(|| self.rival_reachable_by_land(g, pid, city.owner));
            let reach = ours
                .iter()
                .map(|mine| g.wdist(*mine, city.pos))
                .min()
                .unwrap_or(i32::MAX);
            let digs = !wanted.is_empty()
                && city.owned_tiles.iter().any(|pos| {
                    g.map
                        .get(*pos)
                        .is_some_and(|tile| tile.resource.is_some_and(|ore| wanted.contains(&ore)))
                });
            let reach = if digs { reach - URANIUM_LEAN } else { reach };
            // A weak rival is worth a longer march than a strong one.
            let reach = if lever(4) {
                let odds = (g.military_power(city.owner) / strength).min(2.0);
                reach + (6.0 * (odds - 1.0)).round() as i32
            } else {
                reach
            };
            ranked.push((u8::from(!land), reach, city.id, city.owner));
        }
        let best = ranked.iter().copied().min()?;
        let kept = self
            .plan
            .as_ref()
            .and_then(|plan| plan.target_city)
            .and_then(|prior| {
                ranked.iter().copied().find(|entry| {
                    entry.2 == prior
                        && entry.0 == best.0
                        && entry.1 <= best.1.saturating_add(FINAL_WAR_OBJECTIVE_SLACK)
                })
            });
        let (_, _, city, owner) = kept.unwrap_or(best);
        Some((owner, city))
    }
}

mod arsenal;
mod strikes;
mod takers;
mod uranium;
mod wing;

#[cfg(test)]
mod tests;
