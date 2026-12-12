//! `pillaged-districts-repair-first`: a city with a pillaged district or
//! building repairs it before anything the routine claims put at its head,
//! once no hostile soldier stands within [`REPAIR_SAFE_TILES`] of the site.
//!
//! **Why (live 6p Immortal and Emperor, 2026-10-31/11-01).**
//! - Pillaged districts sit dead. Across 63 lane seats since 10-31 03:30Z, 26
//!   had a pillaged district: 77 spells, a median 10 turns and a quarter 20 or
//!   more, and 19 never repaired by t150. Campuses led (22), then Government
//!   Plazas, Diplomatic Quarters, Holy Sites and Industrial Zones.
//! - The repair is cheap and highly valued, but it never gets the queue. The
//!   strategic scorer prices a district repair at 1,500 and BasicAi's
//!   `pick_item` ranks repairs first, yet the claim genes run before either:
//!   they fill the idle queue, or take its head, with their own item. Live
//!   civvis-20261101T024926Z (Kristina, Religion): Stockholm's Holy Site was
//!   pillaged at t30 with the seat on 18 of 30 Prophet points. Its queue went
//!   idle at t31, 40, 44, 53, 57 and 62, and each time a claim took it: the
//!   Granary (`granary-claims-the-bound-queue`), a Settler
//!   (`early-settler-floor`), a Campus, a Library, a Diplomatic Quarter. The
//!   site stayed pillaged and the points frozen until the race closed at t66,
//!   with no religion. The repair was offered every turn; Eridu's in another
//!   seat cost 7 Production, one turn.
//!
//! **What the gene does.** After every other claim and before the commitment
//! pass, each city of ours with a repair on its producible list (the engine
//! offers a district repair only on our own pillaged district tile with no
//! enemy standing on it) takes the cheapest, a district before its
//! buildings, when no hostile soldier is within [`REPAIR_SAFE_TILES`] of the
//! site. A head the Theater claim's rule lets defer keeps its progress; a
//! head finishing this turn, or a soldier while a major is at war with us,
//! keeps the queue. A head that is already a repair is left alone.
//!
//! Off, nothing changes.
//!
//! **`stuck-repair-yields-the-queue`** (opt-in, reads this claim): a repair
//! the claim asks for turn after turn without it ever standing at the head
//! is one the host does not start, and the city sat idle behind it. Live
//! Qin `civvis-t7-20261122T095414Z` (Lv 7, level on techs with the leaders
//! at t200): Xi'an's pillaged district at (12,21) was asked on 19 turns
//! running from t198 ("repairs first: repairs to the district ... ahead of an
//! idle queue", 4 Production, "about 1 turn"); the host answered each produce
//! `DISTRICT_GOVERNMENT` with `producing=nothing`, so the capital built
//! nothing until the Netherlands' Science victory at t216. Runs of 7-11 turns
//! recur elsewhere (Paris's Factory and a district, Aduatuca's Arena,
//! Noviodunum's district). With the gene, a repair asked on
//! [`STUCK_REPAIR_TURNS`] consecutive turns (or twice its own turns plus two,
//! if longer) stands aside for [`STUCK_REPAIR_YIELD_TURNS`]: the claim skips
//! it and the strategic scorer does not offer it, so the city builds
//! something else, then the repair is tried again.
//!
//! A repair the host is producing is not stuck. Civilization VI repairs a
//! district by producing the district at its plot (a building by producing
//! the building), and the mirror reads that head back as the district at the
//! repair's plot or the building, so this claim re-asks it every turn. Such a
//! head ends the run and is never withheld (live Mali
//! `civvis-t7-20261122T120728Z`: Kangaba's head read `DISTRICT_CAMPUS` t132-134
//! over its pillaged Campus, the gene set the repair aside at t134, and the
//! host finished it at t135).
//!
//! ## Version 2 (`pillaged-districts-repair-first-2`)
//!
//! Carries version 1. Version 1 leaves every soldier at the head alone while
//! a major is at war with us, whatever the repair costs and wherever the
//! enemy is. Live Deity `civvis-t12-20261212T044137Z` (Vietnam): Poland
//! declared at t183 with 7 times our army, could not take a walled city and
//! pillaged around four of them instead, up to 30 districts and buildings;
//! Science fell from 165 a turn at t184 to 67 at t216. At t205 the capital
//! stood on a 16-turn Helicopter while its University, Market, Workshop and
//! Factory lay pillaged. Over the 12-11 and 12-12 live games, cities of ours
//! spent 1,184 city-turns at war with a soldier at the head, a pillaged
//! district or building on the list and no sighted enemy within two tiles of
//! it, in 30 games with five such turns or more; on 771 of those turns the
//! soldier still had more than three turns to go.
//!
//! So at war a repair also passes a soldier at the head when
//! ([`AdvancedAi::repair_passes_a_slow_soldier`]):
//! - the repair takes at most [`WAR_REPAIR_TURNS`] turns and the soldier
//!   still needs at least [`WAR_SOLDIER_TURNS`];
//! - the city was not attacked in the last [`WAR_REPAIR_ATTACK_MEMORY`]
//!   turns and no hostile soldier stands within [`WAR_REPAIR_CITY_TILES`] of
//!   its center.
//!
//! The soldier keeps its progress behind the repair. Off, version 1 as is.

use super::*;

/// Consecutive turns a repair may be asked, never started, before it yields.
pub(super) const STUCK_REPAIR_TURNS: u32 = 4;

/// How long a stuck repair stands aside before it is asked again.
pub(super) const STUCK_REPAIR_YIELD_TURNS: u32 = 10;

/// `stuck-repair-yields-the-queue`: one repair site's asking run.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct StuckRepair {
    /// The first turn of the current run of consecutive asks.
    pub(super) run_from: u32,
    /// The last turn it was asked.
    pub(super) last: u32,
    /// Withheld before this turn.
    pub(super) until: u32,
}

/// A hostile soldier this close to the pillaged site holds its repair: it
/// would pillage the site again.
pub(super) const REPAIR_SAFE_TILES: i32 = 2;

/// Version 2: the most turns a repair may take to pass a soldier at war.
pub(super) const WAR_REPAIR_TURNS: f64 = 3.0;

/// Version 2: the fewest turns the soldier must still need to wait for it.
pub(super) const WAR_SOLDIER_TURNS: f64 = 4.0;

/// Version 2: a hostile soldier this close to the City Center keeps our
/// soldier at the head.
pub(super) const WAR_REPAIR_CITY_TILES: i32 = 4;

/// Version 2: a city attacked within this many turns keeps its soldier.
pub(super) const WAR_REPAIR_ATTACK_MEMORY: u32 = 3;

impl AdvancedAi {
    /// Whether a hostile land or naval soldier stands within
    /// [`REPAIR_SAFE_TILES`] of `pos`: a barbarian, or a major at war with us.
    pub(super) fn repair_site_threatened(g: &Game, pid: usize, pos: Pos) -> bool {
        Self::hostile_soldier_within(g, pid, pos, REPAIR_SAFE_TILES)
    }

    /// Whether a barbarian soldier, or one of a major at war with us, stands
    /// within `tiles` of `pos`.
    fn hostile_soldier_within(g: &Game, pid: usize, pos: Pos, tiles: i32) -> bool {
        g.units.values().any(|unit| {
            unit.owner != pid
                && g.rules.units[unit.kind].class == "military"
                && g.wdist(unit.pos, pos) <= tiles
                && g.players.get(unit.owner).is_some_and(|owner| {
                    owner.is_barbarian || (!owner.is_minor && g.is_at_war(pid, unit.owner))
                })
        })
    }

    /// `pillaged-districts-repair-first-2`: whether `repair` passes the
    /// soldier `head` of `cid` while a major is at war with us. See the
    /// module.
    fn repair_passes_a_slow_soldier(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        repair: &Item,
        head: &Item,
    ) -> bool {
        if !self.pillaged_districts_repair_first_2 {
            return false;
        }
        let Item::Unit { unit } = head else {
            return false;
        };
        if !g
            .rules
            .units
            .get(unit)
            .is_some_and(|spec| spec.class == "military")
        {
            return false;
        }
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production;
        if production <= 0.0 {
            return false;
        }
        let turns = |item: &Item| {
            let left = g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
            (left / production).ceil().max(1.0)
        };
        turns(repair) <= WAR_REPAIR_TURNS
            && turns(head) >= WAR_SOLDIER_TURNS
            && !(city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= WAR_REPAIR_ATTACK_MEMORY)
            && !Self::hostile_soldier_within(g, pid, city.pos, WAR_REPAIR_CITY_TILES)
    }

    /// The repair `cid` should produce now. `None` with the gene off, with
    /// no repair on offer, when every site has a hostile soldier near it, or
    /// when the head is already a repair.
    pub(super) fn pillaged_repair_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !self.pillaged_districts_repair_first && !self.pillaged_districts_repair_first_2 {
            return None;
        }
        if matches!(g.cities[&cid].queue.first(), Some(Item::Repair { .. })) {
            return None;
        }
        g.producible_items(pid, cid)
            .into_iter()
            .filter(|item| match item {
                Item::Repair { pos, .. } => !Self::repair_site_threatened(g, pid, *pos),
                _ => false,
            })
            .min_by(|left, right| {
                let rank = |item: &Item| match item {
                    Item::Repair { repair, .. } if *repair == "district" => 0,
                    _ => 1,
                };
                rank(left)
                    .cmp(&rank(right))
                    .then_with(|| {
                        g.item_cost_for_city(pid, cid, left)
                            .total_cmp(&g.item_cost_for_city(pid, cid, right))
                    })
                    .then_with(|| format!("{left:?}").cmp(&format!("{right:?}")))
            })
    }

    /// `stuck-repair-yields-the-queue`: whether `item`, a repair in `cid`,
    /// stands aside this turn. False with the gene off or for any other item.
    pub(super) fn stuck_repair_withheld(&self, g: &Game, cid: u32, item: &Item) -> bool {
        if !self.stuck_repair_yields_the_queue {
            return false;
        }
        let Item::Repair { pos, .. } = item else {
            return false;
        };
        if Self::host_is_repairing(g, cid, item) {
            return false;
        }
        self.stuck_repairs
            .borrow()
            .get(&(cid, *pos))
            .is_some_and(|watch| g.turn < watch.until)
    }

    /// Whether the city's head is `repair` already under way on the host.
    /// Civilization VI repairs a pillaged district by producing the district
    /// at its plot and a pillaged building by producing the building, and the
    /// mirror reads that head back as [`Item::District`] at the repair's plot
    /// or [`Item::Building`] of the repaired building, not as a repair (live
    /// `civvis-t7-20261122T120728Z`: Kangaba's head read `DISTRICT_CAMPUS`
    /// t132-134 over its pillaged Campus, repaired at t135).
    fn host_is_repairing(g: &Game, cid: u32, repair: &Item) -> bool {
        let Item::Repair { repair: what, pos } = repair else {
            return false;
        };
        match g.cities.get(&cid).and_then(|city| city.queue.first()) {
            Some(Item::District { pos: at, .. }) => *what == "district" && at == pos,
            Some(Item::Building { building }) => building == what,
            _ => false,
        }
    }

    /// `stuck-repair-yields-the-queue`: count this turn's ask of `repair` in
    /// `cid`; true when it has now been asked long enough without starting
    /// that it yields (and is then withheld).
    fn stuck_repair_yields(&self, g: &Game, pid: usize, cid: u32, repair: &Item) -> bool {
        if !self.stuck_repair_yields_the_queue {
            return false;
        }
        let Item::Repair { pos, .. } = repair else {
            return false;
        };
        // A repair the host is already producing has started: its run ends.
        if Self::host_is_repairing(g, cid, repair) {
            self.stuck_repairs.borrow_mut().remove(&(cid, *pos));
            return false;
        }
        let turn = g.turn;
        let own_turns = (g.item_cost_for_city(pid, cid, repair)
            / g.city_yields(cid).production.max(0.5))
        .ceil();
        let limit = (STUCK_REPAIR_TURNS as f64).max(2.0 * own_turns + 2.0);
        let mut watches = self.stuck_repairs.borrow_mut();
        let watch = watches.entry((cid, *pos)).or_default();
        if watch.last + 1 < turn || watch.last > turn {
            watch.run_from = turn;
        }
        watch.last = turn;
        if f64::from(turn - watch.run_from + 1) >= limit {
            watch.until = turn + STUCK_REPAIR_YIELD_TURNS;
            watch.run_from = turn + STUCK_REPAIR_YIELD_TURNS;
            return true;
        }
        false
    }

    /// See the module. Exact no-op with the gene off.
    pub(super) fn claim_pillaged_repairs(&self, g: &mut Game, pid: usize) {
        if !self.pillaged_districts_repair_first && !self.pillaged_districts_repair_first_2 {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        for cid in g.player_city_ids(pid) {
            let Some(repair) = self.pillaged_repair_item(g, pid, cid) else {
                continue;
            };
            // `stuck-repair-yields-the-queue`: a repair standing aside, or one
            // asked long enough without starting, leaves the queue alone.
            if self.stuck_repair_withheld(g, cid, &repair) {
                continue;
            }
            if self.stuck_repair_yields(g, pid, cid, &repair) {
                think!(self.journal(), Cities, Decision,
                       "{} gives a stuck repair the queue back: {}", g.cities[&cid].name,
                       Self::plain_item(&repair);
                       "stuck-repair-yields-the-queue: asked {} turns running and never started, so \
                        it stands aside for {} turns", STUCK_REPAIR_TURNS, STUCK_REPAIR_YIELD_TURNS);
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            let mut passes_a_soldier = false;
            if let Some(item) = &head {
                if !Self::culture_theater_may_defer(g, pid, cid, item, at_major_war) {
                    if !self.repair_passes_a_slow_soldier(g, pid, cid, &repair, item) {
                        continue;
                    }
                    passes_a_soldier = true;
                }
            }
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: repair.clone(),
                },
            )
            .is_ok()
            {
                let ahead = head.map_or_else(
                    || "an idle queue".to_string(),
                    |item| format!("{} (it keeps its progress)", Self::plain_item(&item)),
                );
                if passes_a_soldier {
                    think!(self.journal(), Cities, Decision,
                           "{name} repairs first: {}", Self::plain_item(&repair);
                           "pillaged-districts-repair-first-2: ahead of {ahead}; at war, but no \
                            enemy is near the city");
                } else {
                    think!(self.journal(), Cities, Decision,
                           "{name} repairs first: {}", Self::plain_item(&repair);
                           "pillaged-districts-repair-first: ahead of {ahead}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
