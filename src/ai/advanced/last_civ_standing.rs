//! A world played on to its last civilization leaves every seat one lane:
//! conquest, fought as a total war. Nothing but one civilization owning every
//! city can end the world, so no seat falls back to a defensive plan or chases
//! a victory race that is already decided: each aims at the nearest rival
//! city, and every idle city trains a soldier while the treasury carries the
//! army. The last civilization goes on to the city-states' cities and the Free
//! Cities the same way.
//!
//! Walls are what stalled those wars. Every late city stands behind 400 of
//! them at strength 120 to 140, and a siege read 0% for a 107-unit army for
//! 117 turns. The rules offer two answers. The bomb: the war economy builds it
//! (`last_civ_standing/arsenal.rs`), keeps the uranium for it
//! (`last_civ_standing/uranium.rs`), and the launch orders spend it where
//! soldiers can follow (`last_civ_standing/strikes.rs`). And a wing of
//! Bombers flown together at one city (`last_civ_standing/wing.rs`). The
//! nearest soldiers walk into whatever stands open
//! (`last_civ_standing/takers.rs`). Where mountains and cliffs let no soldier
//! in, a Giant Death Robot jumps (`last_civ_standing/sealed.rs`).
//!
//! Measured on the site's stock table of six, 300 turns past the first result.
//! Three seats of each world playing this and three the doctrine of November:
//! 140 of 160 worlds ended, 132 of them won by this one, with 30 nuclear
//! strikes a seat against 7. Worlds where every seat plays it or a close
//! variant: 302 of 320 ended, half of them within 151 turns. Before, with
//! Emergencies still putting their members at peace, 28 of 160 did.
//!
//! Since the survivor has to own every city (2026-12-26): 279 of 280 worlds
//! ended within 500 turns, on continents, islands, in duels and with 12
//! city-states, and an even duel without uranium after 1,793. From the fall of
//! the last rival it took 10 turns in the middle and 74 at most.
//!
//! Tried and dropped, each worse than without it: turning Production into Gold
//! before the treasury empties, city queues cleared of all peacetime
//! buildings, and holding a device until four soldiers stand by. A survivor
//! with no rival left does turn to Gold (`last_civ_standing/purse.rs`).
//!
//! A war can also end up with nobody to fight: a seat acts on what it has
//! seen, and a city taken out of its sight stays in its memory under the old
//! owner. Soldiers go and look for those. When they first did (#9046), 60
//! worlds of 60 played on for up to 800 turns reached a last civilization;
//! before, one of 12 never did.

use super::*;

/// Land soldiers a seat wants per city once only the survivor can win. The
/// ordinary Conquest target is two.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FINAL_WAR_BODIES_PER_CITY() -> usize { crate::ai::knobs::z(678, 4) }

/// Turns of deficit the treasury must cover for the final war to keep arming
/// on a negative income.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FINAL_WAR_DEFICIT_RUNWAY() -> f64 { crate::ai::knobs::f(680, 20.0) }

/// Tiles a nearer city must beat the standing objective by before the
/// campaign leaves it.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FINAL_WAR_OBJECTIVE_SLACK() -> i32 { crate::ai::knobs::i(681, 3) }

/// Tiles nearer a rival city with uranium counts to a seat that has none.
#[allow(non_snake_case)]
#[inline(always)]
fn URANIUM_LEAN() -> i32 { crate::ai::knobs::i(1795, 8) }

/// Whether `pid` is a civilization fighting a world's final war: the world
/// plays to its last civilization and this seat is one of them.
pub(super) fn fights_the_final_war(g: &Game, pid: usize) -> bool {
    g.plays_to_the_last_civ() && g.players[pid].is_major()
}

/// Somebody whose cities a final war has to take: a rival civilization, a
/// city-state once those are in the war, or the Free Cities.
fn final_war_enemy(g: &Game, pid: usize, owner: usize) -> bool {
    let player = &g.players[owner];
    player.alive
        && (g.fight_to_the_last(pid, owner) || player.is_free_city && g.is_at_war(pid, owner))
}

impl AdvancedAi {
    /// Once "last civ standing" has made the survivor the only possible result,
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
        net >= 0.0 || player.gold >= FINAL_WAR_DEFICIT_RUNWAY() * -net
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
        shipped.max(FINAL_WAR_BODIES_PER_CITY() * city_count)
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
    /// civilization, one we can march to before one across water and that
    /// before one nobody can walk up to, and the standing objective for as
    /// long as nothing is nearer by more than [`FINAL_WAR_OBJECTIVE_SLACK`].
    /// `None` outside a final war.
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
        let wants_uranium = g.resource_visible_to(pid, crate::name!("uranium"))
            && g.strategic_resource_rate(pid, "uranium") <= 0.0;
        let mut by_land: BTreeMap<usize, bool> = BTreeMap::new();
        let mut ranked: Vec<(u8, i32, u32, usize)> = Vec::new();
        for city in g.cities.values() {
            if !final_war_enemy(g, pid, city.owner) {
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
            let digs = wants_uranium
                && city.owned_tiles.iter().any(|pos| {
                    g.map
                        .get(*pos)
                        .is_some_and(|tile| tile.resource == Some(crate::name!("uranium")))
                });
            let reach = if digs { reach - URANIUM_LEAN() } else { reach };
            // The army waits for nothing at the foot of a cliff.
            let sealed = Self::sealed_ground(g, pid, city.pos).is_some();
            let way = if sealed { 2 } else { u8::from(!land) };
            ranked.push((way, reach, city.id, city.owner));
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
                        && entry.1 <= best.1.saturating_add(FINAL_WAR_OBJECTIVE_SLACK())
                })
            });
        let (_, _, city, owner) = kept.unwrap_or(best);
        Some((owner, city))
    }
}

mod arsenal;
mod purse;
mod sealed;
mod strikes;
mod takers;
mod uranium;
mod wing;

#[cfg(test)]
mod tests;
