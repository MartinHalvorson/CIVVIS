//! `launch-pad-holds-its-queue`: the empire's unfinished first Spaceport goes
//! back to the head of its city's queue after every ordinary writer and claim,
//! and the Spy trainer looks for another city.
//!
//! `launch-pad-keeps-its-rung` (live) prices the placed pad at the first-pad
//! rung again and resumes it ahead of the delegated governor's economy steps.
//! The claims that run outside those steps still take the queue, and the Spy
//! trainer picks the top-Production city, which is the launch city.
//! `science_denial_trains_spies` counts any district at the head as routine
//! work a Spy may displace, the pad included.
//!
//! Live King, 2026-11-01, the pad city's queue between the pad's placement
//! and its finish:
//! - civvis-20261101T085353Z (Religion): Mbwila placed the pad at t175 and
//!   left it at t180 for a Spy ("science-denial-trains-spies: 3 held and 0
//!   queued against 4 needed; 68 Production a turn here"), then a reactor
//!   conversion, a Modern AT for the air surge and Campus Research Grants.
//!   It was back on the pad only from t195, by the Great Person activation
//!   path, and finished at t206: 32 turns for a 900-point pad at 50-69 a turn.
//!   The Earth Satellite landed at 215 against Khmer's 177.
//! - civvis-20261101T081602Z (Culture): Rome placed the pad at t191 and
//!   trained Spies from t193 on; no Earth Satellite by the loss at 241.
//! - civvis-20261101T091422Z-cont5 (Culture, with `launch-pad-keeps-its-rung`):
//!   Jönköping held 811 of 900 at t203 when it trained a Spy against Rome's
//!   space race; `paused-district-finishes` brought the pad back at t205.
//! - civvis-20261101T063953Z (Culture): Stirling had worked its pad at 34 a
//!   turn from t193 when a Neighborhood took the queue at t215; the pad never
//!   finished.
//!
//! While no pad of ours stands, the city carrying the first one
//! (`unfinished_launch_pad_site`) has that pad put back at the
//! head of its queue. It runs after every ordinary writer and claim and
//! before the surprise-defence, declaration and loyalty handoffs, which keep
//! the last word. Not when the city is the plan's threatened city, was
//! attacked in the last `PAD_HOLD_ATTACK_MEMORY` turns, or can be struck
//! next turn, and not over a head item the host finishes this turn. The Spy
//! trainer skips that city, so the Spy is trained in the next-best one rather
//! than queued in the pad city and never finished. A second pad gains
//! nothing, and the hold ends once a pad stands.
//!
//! A seat presently racing Science also protects paid work on its first
//! placed pad without the wider gene. Native Egypt parked 441 Production
//! and six turns of remaining work for a Spy at Thebes. The satellite's
//! global sight did not arrive until turn 165, 36 turns after the Inca's
//! first launch. An unstarted pad, an emergency, or a known deadline before
//! the pad can even launch the satellite is not a reason to tie up the city.

use super::*;

/// Turns since the pad city was last attacked under which the hold leaves the
/// queue to the defence. The Spy claim's memory.
pub(super) const PAD_HOLD_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether `cid` carries a first pad that the Spy trainers leave alone.
    pub(super) fn launch_pad_holds_city(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let first = Self::city_has_spaceport_commitment(g, cid)
            && if self.launch_pad_holds_its_queue && !self.committed_first_launch_race(g, pid) {
                Self::unfinished_launch_pad_site(g, pid) == Some(cid)
            } else {
                self.launch_pad_hold(g, pid)
                    .is_some_and(|(city, _)| city == cid)
            };
        // Later pads still use their original gate and retained-city rule.
        first || self.every_pad_holds_city(g, pid, cid)
    }

    fn first_launch_pad_item(g: &Game, pid: usize) -> Option<(u32, Item)> {
        let cid = Self::unfinished_launch_pad_site(g, pid)?;
        let city = g.cities.get(&cid)?;
        let queued = city.queue.iter().find(|item| {
            matches!(item, Item::District { district, .. } if g.district_family(*district) == "spaceport")
        });
        let item = queued.cloned().or_else(|| {
            city.owned_tiles.iter().find_map(|pos| {
                let foundation = g.map.tiles.get(pos)?.district_foundation.as_ref()?;
                (g.district_family(foundation.district) == "spaceport").then_some(Item::District {
                    district: foundation.district,
                    pos: *pos,
                })
            })
        })?;
        Some((cid, item))
    }

    fn committed_first_launch_race(&self, g: &Game, pid: usize) -> bool {
        self.victory_planning
            && g.victory_conditions.science
            && !g.players[pid]
                .science_projects
                .contains("launch_earth_satellite")
            && (self.raced_target() == Some(VictoryTarget::Science) || self.space_race_lane(g, pid))
    }

    fn paid_spaceport_foundation(g: &Game, cid: u32, pad: &Item) -> bool {
        let Item::District { district, pos } = pad else {
            return false;
        };
        g.item_invested_production(cid, pad) > 0.0
            && g.map.get(*pos).is_some_and(|tile| {
                tile.owner_city == Some(cid)
                    && tile
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| foundation.district == *district)
            })
    }

    /// If our very first launch cannot happen before an observed deadline,
    /// free the city for other responses, including training a denial Spy.
    fn first_launch_beats_the_deadline(g: &Game, pid: usize, cid: u32, pad: &Item) -> bool {
        let pad_turns = g
            .host_production_turns(cid, pad)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
            .unwrap_or_else(|| Self::science_project_build_turns(g, pid, cid, pad));
        let satellite = Item::Project {
            project: crate::name!("launch_earth_satellite"),
        };
        let first_launch_turns =
            pad_turns.ceil() + Self::science_project_build_turns(g, pid, cid, &satellite).ceil();
        let game_limit = if g.max_turns == 0 {
            f64::INFINITY
        } else {
            f64::from(g.max_turns.saturating_sub(g.turn))
        };
        let horizon = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .filter_map(|rival| Self::science_expedition_clock(g, rival.id))
            .fold(game_limit, f64::min);
        first_launch_turns.is_finite() && first_launch_turns < horizon
    }

    /// Preserve an actual investment in Science, or the wider placement
    /// protection with its opt-in. A Science seat respects its deadline
    /// even with the wider gene armed.
    pub(super) fn launch_pad_hold(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        if self.base.minor || self.base.barb {
            return None;
        }
        let race = self.committed_first_launch_race(g, pid);
        if !race && !self.launch_pad_holds_its_queue {
            return None;
        }
        let (cid, item) = Self::first_launch_pad_item(g, pid)?;
        (g.can_produce(pid, cid, &item)
            && (self.launch_pad_holds_its_queue || Self::paid_spaceport_foundation(g, cid, &item))
            && (!race || Self::first_launch_beats_the_deadline(g, pid, cid, &item)))
        .then_some((cid, item))
    }

    /// See the module: put the first pad back at the head of its city's
    /// queue while the city is free to finish its launch site.
    pub(super) fn claim_launch_pad_holds_its_queue(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((cid, pad)) = self.launch_pad_hold(g, pid) else {
            return;
        };
        let city = &g.cities[&cid];
        let displaced = city.queue.first().cloned();
        if displaced.as_ref() == Some(&pad) {
            return;
        }
        let attacked = city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= PAD_HOLD_ATTACK_MEMORY;
        if plan.threatened_city == Some(cid)
            || attacked
            || Self::imminent_city_attack(g, pid, cid, &g.player_vision_frame(pid))
        {
            return;
        }
        // The head the host finishes this turn keeps its turn.
        if let Some(head) = displaced.as_ref() {
            if g.host_production_turns(cid, head)
                .is_some_and(|turns| turns.is_finite() && turns > 0.0 && turns <= 1.0)
            {
                return;
            }
        }
        let turns = g
            .host_production_turns(cid, &pad)
            .filter(|turns| turns.is_finite() && *turns > 0.0);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: pad.clone(),
            },
        )
        .is_ok()
        {
            let waits = displaced.map_or_else(
                || "an empty queue".to_string(),
                |item| Self::plain_item(&item),
            );
            let turns = turns.map_or_else(|| "unquoted".to_string(), |turns| format!("{turns:.0}"));
            let rule = if self.launch_pad_holds_its_queue {
                "launch-pad-holds-its-queue"
            } else {
                "paid Science launch pad"
            };
            think!(self.journal(), Economy, Decision,
                "{} keeps its Spaceport at the head", g.cities[&cid].name;
                "{rule}: the empire's first pad, {turns} host turn(s) left; {waits} waits");
        }
    }
}

#[cfg(test)]
mod tests;
