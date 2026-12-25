//! `every-pad-holds-its-queue`: each unfinished Spaceport the Science plan
//! keeps goes back to the head of its city's queue after every ordinary
//! writer and claim, so the second and third pads stand when the laser
//! stations unlock.
//!
//! `launch-pad-holds-its-queue` holds the empire's first pad and ends once a
//! pad stands ("a second pad gains nothing"). That was true of the launches,
//! which run one at a time. It is not true of the flight: every laser station
//! adds a light year a turn, each pad city builds its own, and the pads the
//! plan asks for from the Earth Satellite on (`science_spaceport_target`) are
//! there for that. Their queues are taken by the same claims that took the
//! first pad's.
//!
//! Live Deity, Science lane, the pad city's queue between the pad's start and
//! its finish (`runs/<tag>/events.jsonl.gz`, replayed through `civvis_orders`):
//! - civvis-t7-20261123T123605Z: Trier's pad was wanted from t150 (the Earth
//!   Satellite started t149). t150 "Trier claims its coal power plant for the
//!   region's industry ... ahead of spaceport (it keeps its progress)", t158
//!   and t166 "Trier builds a Neighborhood ... ahead of spaceport". The pad
//!   was placed at t174 and had not finished when the game ended at t192.
//!   Offworld Mission came at t189 with one pad able to build lasers.
//! - 095636Z: Quirigua's pad placed t139, back at the head at t154 with 779
//!   of 900, standing t156: 17 turns at 64-88 Production a turn.
//! - 110117Z: Angkor Thom's pad placed t148, resumed at t159 with 268 of 900,
//!   standing t167: 19 turns at 72-88 a turn.
//! - Across 38 games the second pad stood at a median t186; the laser phase
//!   of the one Science win (102059Z) ran on three pads and added seven
//!   stations in four turns.
//!
//! While the seat races for Science, every city whose unfinished Spaceport is
//! one the plan retains (`science_spaceport_retained_cities`: no more than
//! the target, the better producers first) has that pad put back at the head
//! of its queue. It runs with the first pad's hold, after every ordinary
//! writer and claim and before the surprise-defence, declaration and loyalty
//! handoffs, which keep the last word. The first pad's guards apply: not the
//! plan's threatened city, not a city attacked in the last
//! `PAD_HOLD_ATTACK_MEMORY` turns or one that can be struck next turn, and
//! not over a head the host finishes this turn.
//!
//! A later pad the plan chose and a claim displaced in the same decision was
//! never ordered at all: `Produce` replaces the queue, so nothing is left to
//! put back (Trier above, 24 turns). So once a first pad is begun, a retained
//! city with no pad begun starts one in this slot too. The number of pads and
//! their cities stay the plan's, and the first pad's start stays with the
//! space-race pass and `first-pad-in-the-forge`.
//!
//! A later pad is only worth its queue where it can finish while the flight
//! still needs it: one the city would take more than [`LATER_PAD_MAX_TURNS`]
//! turns over (the host's quote, else the model's) is left to the stock
//! claims. 014442Z's second city made 36 Production a turn, 25 turns of pad.
//! Off, nothing moves.

use super::launch_pad_holds_its_queue::PAD_HOLD_ATTACK_MEMORY;
use super::*;

/// The most turns a later pad may still need for the gene to hold or start
/// it. The audit's median pad took 14.5 turns in a city making 56 Production;
/// the pads of the laser phases read above took 8 to 15.
pub(super) const LATER_PAD_MAX_TURNS: f64 = 20.0;

impl AdvancedAi {
    /// Whether the seat is in the space race this hold serves: assigned or
    /// driving Science, or committed to the endgame by its own launches.
    fn every_pad_hold_races(&self, g: &Game, pid: usize) -> bool {
        g.victory_conditions.science
            && (self.raced_target() == Some(VictoryTarget::Science)
                || self.science_endgame_lane_committed(g, pid))
    }

    /// The unfinished Spaceport of `cid`: the one in its queue, else its
    /// foundation on one of the city's tiles.
    fn unfinished_pad_item(g: &Game, cid: u32) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        let queued = city.queue.iter().find(|item| {
            matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "spaceport")
        });
        queued.cloned().or_else(|| {
            city.owned_tiles.iter().find_map(|pos| {
                let foundation = g.map.tiles.get(pos)?.district_foundation.as_ref()?;
                (g.district_family(foundation.district) == "spaceport").then_some(Item::District {
                    district: foundation.district,
                    pos: *pos,
                })
            })
        })
    }

    /// The Spaceport a city with none begun would start: its first legal
    /// site, as the space-race pass picks it.
    fn open_pad_item(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        g.producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if g.district_family(district) == "spaceport" => {
                    Some((pos, district))
                }
                _ => None,
            })
            .min()
            .map(|(pos, district)| Item::District { district, pos })
    }

    /// Turns the city still needs for `pad`: the host's quote, else the
    /// model's remaining cost at the city's rate.
    fn pad_build_turns(g: &Game, pid: usize, cid: u32, pad: &Item) -> f64 {
        g.host_production_turns(cid, pad)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
            .unwrap_or_else(|| Self::science_project_build_turns(g, pid, cid, pad))
    }

    /// Whether `cid` is a city whose pad this gene holds or starts, before
    /// the queue's own guards; the Spy trainers leave that city's queue
    /// alone. `false` with the gene off.
    pub(super) fn every_pad_holds_city(&self, g: &Game, pid: usize, cid: u32) -> bool {
        self.every_pad_holds_its_queue
            && !Self::city_has_spaceport(g, cid)
            && self
                .every_pad_holds(g, pid)
                .iter()
                .any(|(held, _)| *held == cid)
    }

    /// The pads the gene holds: each retained city's unfinished Spaceport,
    /// and, once a first pad is begun, the pad a retained city has not begun.
    /// A later pad too slow to matter is left out. Empty with the gene off
    /// or outside the race.
    pub(super) fn every_pad_holds(&self, g: &Game, pid: usize) -> Vec<(u32, Item)> {
        if !self.every_pad_holds_its_queue
            || self.base.minor
            || self.base.barb
            || !self.every_pad_hold_races(g, pid)
        {
            return Vec::new();
        }
        let commitments = Self::science_spaceport_commitments(g, pid);
        self.science_spaceport_retained_cities(g, pid)
            .into_iter()
            .filter(|cid| !Self::city_has_spaceport(g, *cid))
            .filter_map(|cid| {
                let begun_here = Self::city_has_spaceport_commitment(g, cid);
                let later = commitments > usize::from(begun_here);
                let pad = Self::unfinished_pad_item(g, cid)
                    .or_else(|| later.then(|| Self::open_pad_item(g, pid, cid)).flatten())?;
                if !g.can_produce(pid, cid, &pad)
                    || (later && Self::pad_build_turns(g, pid, cid, &pad) > LATER_PAD_MAX_TURNS)
                {
                    return None;
                }
                Some((cid, pad))
            })
            .collect()
    }

    /// Scratch: while a launch technology is missing, finished research cities
    /// run Campus Research Grants. GRANT_MODE 1 leaves soldiers alone, 2 does
    /// not, 0 is off.
    pub(super) fn scratch_grants(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        static MODE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        let mode = *MODE.get_or_init(|| {
            std::env::var("GRANT_MODE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        });
        let techs = &g.players[pid].techs;
        // The rival chairs run this code too: only the measured seat changes.
        if mode == 0
            || !g.is_handicap_exempt(pid)
            || self.base.minor
            || self.base.barb
            || !self.every_pad_hold_races(g, pid)
            || !techs.contains(&crate::name!("rocketry"))
            || techs.contains(&crate::name!("offworld_mission"))
        {
            return;
        }
        let grants = Item::Project {
            project: crate::name!("campus_research_grants"),
        };
        let ours = g.player_city_ids(pid);
        for cid in ours {
            let city = &g.cities[&cid];
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY;
            if plan.threatened_city == Some(cid) || attacked || !g.can_produce(pid, cid, &grants) {
                continue;
            }
            let keep = match city.queue.first() {
                None => false,
                Some(Item::Project { project }) => {
                    let name = project.as_str();
                    name.starts_with("launch_")
                        || name == "exoplanet_expedition"
                        || name.contains("laser")
                        || name.starts_with("repair")
                        || name == "campus_research_grants"
                        || name == "industrial_zone_logistics"
                }
                Some(Item::District { district, .. }) => {
                    let family = g.district_family(*district);
                    family == "spaceport" || family == "campus"
                }
                Some(Item::Building { building }) => {
                    let base = Self::base_building(g, building);
                    matches!(base, "library" | "university" | "research_lab" | "royal_society")
                        || base.contains("power_plant")
                }
                Some(Item::Wonder { .. }) => false,
                Some(Item::Unit { .. }) => mode < 2,
                Some(_) => true,
            };
            let ends_now = city.queue.first().is_some_and(|head| {
                g.item_remaining_cost_for_city(pid, cid, head) <= g.city_yields(cid).production
            });
            if keep || ends_now {
                continue;
            }
            let _ = g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: grants.clone(),
                },
            );
        }
    }

    /// See the module: put every retained pad back at the head of its city's
    /// queue. Exact no-op while the gene is off.
    pub(super) fn claim_every_pad_holds_its_queue(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        for (cid, pad) in self.every_pad_holds(g, pid) {
            let city = &g.cities[&cid];
            let displaced = city.queue.first().cloned();
            if displaced.as_ref() == Some(&pad) {
                continue;
            }
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY;
            if plan.threatened_city == Some(cid)
                || attacked
                || Self::imminent_city_attack(g, pid, cid, &g.player_vision_frame(pid))
            {
                continue;
            }
            // The head the host finishes this turn keeps its turn.
            if displaced.as_ref().is_some_and(|head| {
                g.host_production_turns(cid, head)
                    .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            }) {
                continue;
            }
            let turns = g
                .host_production_turns(cid, &pad)
                .filter(|turns| turns.is_finite() && *turns > 0.0);
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: pad,
                },
            )
            .is_ok()
            {
                let waits = displaced.map_or_else(
                    || "an empty queue".to_string(),
                    |item| Self::plain_item(&item),
                );
                let turns =
                    turns.map_or_else(|| "unquoted".to_string(), |turns| format!("{turns:.0}"));
                think!(self.journal(), Economy, Decision,
                    "{} keeps its Spaceport at the head", g.cities[&cid].name;
                    "every-pad-holds-its-queue: a pad the laser stations will need, {turns} host turn(s) left; {waits} waits");
            }
        }
    }
}

#[cfg(test)]
mod tests;
