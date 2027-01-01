//! `unchosen-war-takes-the-first-peace`: a war a major declared on us, while
//! we still hold fewer cities than the plan wants and no siege of ours
//! against it is feasible or under way, is offered white peace on every turn
//! from the first turn the host will sign one.
//!
//! **The finding (live Immortal 2026-10-26 19:10Z to 10-28 05:25Z, 142 games
//! reaching turn 82, 26-35 wars a major declared on us by turn 60).**
//! - The declaration is what retires the game. Our Production share of the
//!   leader is 0.38 the turn before (0.36 in games with no war at the same
//!   turns), then 0.25 ten turns in and 0.24 twenty turns in. 77% of these
//!   games retire by turn 95, against 37% with no major war.
//! - Nothing of ours burns: our Production still grows 30% in those twenty
//!   turns. But the empire turns to the war (military 45% of Production,
//!   buildings and districts 24%, against 20% and 45% at peace) and adds 0.3
//!   cities, while the aggressor, the Production leader in 77-83% of them at
//!   2.4 times our military, grows 77%.
//! - The host signs white peace readily once it may: of our white offers,
//!   0/74 were taken within two turns at war ages 0-7 and 31/44 (70%) at ages
//!   8-11, about half after that.
//! - We offered at a median war age of 5.5, then stopped: 35 of the 428 war
//!   turns at ages 10-30 carried an offer. The aggressor becomes the
//!   campaign ("Campaign aimed at X | already at war; no city objective yet"),
//!   so the gate's second-front and Recovery clauses skip it and the fatigue
//!   clause waits 24 turns. Those wars lasted a median 25 turns among those
//!   ended by turn 85, and 9 of 28 had not ended by then. We held 0.09
//!   foreign cities a game at turn 85.
//!
//! **Who declared.** The live mirror does not replay `Game::wars`
//! (`host_war_losses.rs`), and the ledger the simulator reconciles names the
//! lower seat as declarer, so neither says who started a war on a native
//! board. The seat keeps its own record instead: every frame,
//! [`AdvancedAi::observe_unchosen_wars`] marks a major it last saw at peace
//! that is now at war, unless this seat declared on it within
//! [`UNCHOSEN_WAR_OURS_TURNS`] (read from the frame's own action log by
//! [`AdvancedAi::note_frame_declarations`]). A war already running when the
//! record began is never counted.
//!
//! **A war we can win is kept.** "Feasible" is the war board's own reading
//! (`war_policy_siege_against`): the whole roster meets the bill of a Siege
//! row against them, or of their nearest city. Live, the aggressor stood at
//! or above our power at war age 8 in 19 of 26 of these wars and we took no
//! city from any of them; the 7 weaker aggressors gave up one city in wars
//! lasting a median 67 turns. A 12-game simulator probe without this term,
//! where the rivals are this AI and their wars are more even, read
//! −20.7 ± 13.0 pp wins (0 of 14 seats on) and −0.6 ± 1.3 pp score share.
//!
//! **A siege on paper is not kept against a stronger aggressor**
//! (2026-12-12). The feasibility above reads our whole roster against the
//! bill of one city and never the aggressor's field army, so it kept wars the
//! seat was losing. Below [`UNCHOSEN_SIEGE_KEEP_RATIO`] of the aggressor's
//! military power it no longer withholds the offer. Live, the 46 games from
//! 2026-12-11T04:20Z to 12-12T05:05Z held 23 wars a major declared on us that
//! reached this gate, 1,231 war turns of age 8 or more:
//! - This term alone withheld the offer on 323 of them. Where both powers
//!   were read, ours stood under 0.7 of the aggressor's on 91 (six wars), at
//!   0.7-1.0 on 37, at 1.0-1.5 on 31 and at 1.5 or more on 160.
//! - The 160 are the wars the term was written for: 88 of them fell in
//!   three King games that were won, with nine cities taken.
//! - 86 of the 91 fell in three wars, and in none did we take a city from
//!   the aggressor. Deity civvis-t12-20261212T044137Z: Poland declared at
//!   t183 at 3,987 power against our 535 and refused three offers by t204.
//!   No offer went out on 22 turns between t199 and t232, at 0.16-0.31 of
//!   its power ("whole-roster siege feasibility"), while two cities
//!   revolted; Poland signed the next offer that reached it, at t237.
//!   Immortal 20261212T041605Z: 50 turns against Kongo at 0.4-0.7 in a war
//!   that ran from t51 to the end of the game (Kongo refused every offer it
//!   answered, so there the offer is necessary, not sufficient). Emperor
//!   20261211T190455Z: 14 turns against Rome.
//!
//! On another front the same army may be needed at home. In 184227Z
//! Persia kept a war with Poland at 360 power against 238 when Macedon
//! declared at 939 on turn 61. A theoretical siege kept the peace gate
//! closed until turn 72. Poland signed that turn. When a different major
//! at war already clears the same power threshold by itself, don't count
//! the entire army as available to take this rival's city. An actual siege
//! in progress or mobilizing still keeps its war.
//!
//! **The host's minimum is read off the seat's own record on a live frame**
//! (2026-12-12). A live frame's board is rebuilt from the export and holds no
//! war record, so `Game::peace_available_at` finds no start; a blow of that
//! frame opens one dated the current turn, and the war then reads as too
//! young to settle. In the same 46 games that reading alone withheld the
//! offer on 49 war turns of age 8 or more, in eight wars: in 044137Z on
//! t221-t225, the five turns from the loss of Con Cuông, 38 to 42 turns into
//! Poland's war. On a live frame the gate now asks the seat's own record,
//! which the frame cannot reset: the war is too young under
//! [`PEACE_HOST_MINIMUM_STANDARD`] standard turns of it. Off a live frame
//! the simulator's record is exact and is read as before.
//!
//! **A Religion seat ends it too** (2026-12-17). A Culture seat's unchosen
//! war is offered peace even when the empire holds its planned city count or
//! a siege reads feasible on paper (#7528), because the war itself costs the
//! lane. A Religion seat's lane pays the same way: its offensive spreaders
//! skip every civilization at war with it (`religion_target_war_allowed`,
//! which since #8165 lets them in only once no peaceful rival is left to
//! convert), so a war a rival chose keeps that rival's cities out of the
//! campaign for as long as it lasts.
//! Hotseat rhai5-match-20261217T051110Z (three CIVVIS seats against three
//! RHAI v5.2 rivals, Prince): America declared on HolyRoller at t89, the
//! Religion seat. The gate read "the empire holds the planned city count"
//! from t97 (12 of 12, then 14 of 14), so no offer went out while America's
//! cities stayed out of reach of the corps. The war ended at t130, the first
//! turn an offer went (by the Recovery clause, once America was no longer
//! the plan's target), and America signed it that turn. Khmer's war on the
//! same seat read the same gate from t126. Both exemptions still keep an
//! explicit Conquest counter-war against the rival.
//!
//! **So do Science and Diplomacy seats** (2026-12-30). Neither lane gains
//! from a war a rival chose, yet the city count and the siege on paper still
//! withheld their offers. Whole simulated Deity games with every enemy
//! hearing the turn's offer, the same maps with and without the exemption,
//! two blocks of 750 fresh maps against RHAI and Firaxis rivals:
//! - first block: 12 maps gained, 4 lost; seats eliminated 125 -> 119;
//! - second block: 21 gained, 12 lost; eliminated 24 -> 21;
//! - together: +33 -16 of 1,500, z 2.4.
//!
//! Most games never meet the case, so the gain is about 1 point of wins.
//! Only a seat that plays the planning rules has it; the frozen rivals keep
//! the rule they were measured with.
//!
//! **The offer.** It joins the peace gate's reasons, so every veto after it
//! still holds (the launcher, the faith-war holdout, `faith-war-before-the-flip`,
//! `prey-war-is-kept`), and it never asks a city: the point is to end the war.
//! From [`UNCHOSEN_WAR_PEACE_AGE`] turns of observed war while the host's own
//! minimum has passed.
//!
//! Off, nothing changes.
//!
//! **`peace-waits-for-the-host-minimum`** (2026-11-10). No peace offer of
//! any kind goes to a major whose war on us (as recorded here) is younger
//! than the host's minimum war length, [`PEACE_HOST_MINIMUM_STANDARD`]
//! standard turns (8 at Online). The live bridge sends one peace ask per
//! rival per five turns (`PeaceRetryTurns` in `CivvisControlAgent.lua`), so
//! an "outmatched" offer at war age 3-5, which the host rarely signs, holds
//! the next ask until age 8-10. Live Deity Online culture games of 11-10,
//! 57 wars a major declared on us that drew an ask: the host signed 5 of 56
//! asks at war ages 0-7, 10 of 13 at age 8 and 3 of 19 at ages 9-10, and the
//! seat's first ask came at a median age of 4. In
//! civvis-20261110T224752Z the asks went out at 5, 10 and 15 while Bolivar
//! took Örebro at 11 and Linköping at 14; in 141854Z at 5, 10 and 15 while
//! Shaka took Stockholm at 9 and Helsingborg at 14. With the
//! gene the first ask lands at 8. The record runs under either gene.
//! Off, nothing changes.

use super::*;

/// Observed war turns before the first offer: 0/74 white offers were taken
/// at ages 0-7 and 31/44 at ages 8-11.
pub(super) const UNCHOSEN_WAR_PEACE_AGE: u32 = 8;

/// A siege that reads feasible keeps a war declared on us only while our
/// military power is at least this share of the aggressor's: under it the
/// term withheld the offer on 91 live war turns in six wars, and the three
/// wars holding 86 of them took no city from the aggressor. See the module.
pub(super) const UNCHOSEN_SIEGE_KEEP_RATIO: f64 = 0.7;

/// A war this seat declared within this many turns of seeing it begin is
/// ours: the host can take a frame or a turn to report a declaration.
pub(super) const UNCHOSEN_WAR_OURS_TURNS: u32 = 2;

/// `peace-waits-for-the-host-minimum`: the host's minimum war length in
/// standard turns (`DIPLOMACY_WAR_MIN_TURNS`), 8 at Online.
pub(super) const PEACE_HOST_MINIMUM_STANDARD: u32 = 10;

impl AdvancedAi {
    /// Record which majors began a war on us since the last frame. Read
    /// before the frame plans; see the module. A no-op with the gene off.
    pub(super) fn observe_unchosen_wars(&mut self, g: &Game, pid: usize) {
        if !self.unchosen_war_takes_the_first_peace && !self.peace_waits_for_the_host_minimum {
            return;
        }
        let turn = g.turn;
        self.unchosen_war_declared
            .retain(|_, declared| turn.saturating_sub(*declared) <= UNCHOSEN_WAR_OURS_TURNS);
        for other in g
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major())
        {
            let at_war = g.is_at_war(pid, other.id);
            let was_at_war = self.unchosen_war_seen.insert(other.id, at_war);
            if !at_war {
                self.unchosen_war_since.remove(&other.id);
            } else if was_at_war == Some(false)
                && !self.unchosen_war_declared.contains_key(&other.id)
            {
                self.unchosen_war_since.insert(other.id, turn);
            }
        }
    }

    /// Remember the majors this frame declared war on, from the frame's own
    /// action log after `start`. A no-op with the gene off.
    pub(super) fn note_frame_declarations(&mut self, g: &Game, pid: usize, start: usize) {
        if !self.unchosen_war_takes_the_first_peace && !self.peace_waits_for_the_host_minimum {
            return;
        }
        let declared: Vec<usize> =
            g.log
                .since(start)
                .filter(|(seat, _)| *seat == pid)
                .filter_map(|(_, action)| match action {
                    Action::DeclareWar { player }
                    | Action::DeclareWarWithCasusBelli { player, .. } => Some(*player),
                    _ => None,
                })
                .collect();
        for player in declared {
            self.unchosen_war_declared.insert(player, g.turn);
            self.unchosen_war_since.remove(&player);
        }
    }

    /// The turn `rival` declared the war the peace gate should offer to end,
    /// when it qualifies: see the module. Always `None` with the gene off.
    pub(super) fn unchosen_war_peace_since(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        if !self.unchosen_war_takes_the_first_peace || !g.is_at_war(pid, rival) {
            return None;
        }
        let since = self.unchosen_war_since.get(&rival).copied();
        // A siege on paper is not kept against a stronger aggressor: see the
        // module and `UNCHOSEN_SIEGE_KEEP_RATIO`.
        let ours = g.military_power(pid);
        let theirs = g.military_power(rival);
        let outgunned = ours < theirs * UNCHOSEN_SIEGE_KEEP_RATIO;
        // A live frame's board holds no war record until a blow of the frame
        // opens one at the current turn; the seat's own record is the clock
        // there. See the module.
        let host_frame = pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty();
        let host_minimum = g.standard_duration(PEACE_HOST_MINIMUM_STANDARD);
        // On a Culture seat not running an intentional counter-war against this
        // rival, every turn at war costs Open Borders, Trade Route Tourism,
        // Rock Band eligibility, and War Weariness Amenities; holding desired
        // city count or a paper-feasible roster must not block early peace.
        // A Religion seat's spreaders do not enter a civilization at war with
        // it, so the same war shuts that civilization out of the religious
        // victory: see "A Religion seat ends it too" in the module.
        // Nor does the war serve a Science or Diplomacy seat: see "So do
        // Science and Diplomacy seats" in the module.
        let peaceful_lane = match self.active_victory_target(g) {
            Some(VictoryTarget::Culture | VictoryTarget::Religion) => true,
            Some(VictoryTarget::Science | VictoryTarget::Diplomacy) => self.plays_planning_rules(),
            _ => false,
        } && (plan.strategy != GrandStrategy::Conquest
            || plan.target_player != Some(rival));
        let stronger_front = if since.is_some() && !peaceful_lane && !outgunned {
            g.players.iter().find_map(|other| {
                if other.id == pid
                    || other.id == rival
                    || !other.alive
                    || !other.is_major()
                    || !g.players[pid].met.contains(&other.id)
                    || !g.is_at_war(pid, other.id)
                {
                    return None;
                }
                let power = g.military_power(other.id);
                (ours < power * UNCHOSEN_SIEGE_KEEP_RATIO).then_some((other.id, power))
            })
        } else {
            None
        };
        // Report the first binding predicate, in the same order as the gate.
        // A siege journal describes a different force from the whole-roster
        // feasibility test; it cannot establish why this offer was withheld.
        let blocked = match since {
            None => Some("no observed unchosen declaration"),
            // `lane-takes-the-weak-neighbour`: the seat has left its own
            // victory for this rival's cities.
            _ if self.on_a_neighbour_campaign() && plan.target_player == Some(rival) => {
                Some("the war is our campaign")
            }
            Some(since) if g.turn.saturating_sub(since) < UNCHOSEN_WAR_PEACE_AGE => {
                Some("observed war is younger than eight turns")
            }
            Some(since) if host_frame && g.turn.saturating_sub(since) < host_minimum => {
                Some("host minimum war duration has not passed")
            }
            _ if !host_frame && g.peace_available_at(pid, rival).is_some() => {
                Some("host minimum war duration has not passed")
            }
            _ if self.imminent_counter_city_capture(g, pid, rival, plan) => {
                Some("an imminent counter-capture breach is in reach")
            }
            _ if !peaceful_lane
                && !(self.plays_planning_rules()
                    && outgunned
                    && plan.strategy != GrandStrategy::Conquest
                    && self.active_victory_target(g) != Some(VictoryTarget::Domination))
                && g.player_city_ids(pid).len() >= plan.desired_cities =>
            {
                Some("the empire holds the planned city count")
            }
            _ if !peaceful_lane
                && !outgunned
                && stronger_front.is_none()
                && self.war_policy_siege_against(g, pid, rival).0 =>
            {
                Some("whole-roster siege feasibility")
            }
            _ if self.domination_siege_is_progressing(g, pid, rival, plan) => {
                Some("a Domination siege is progressing")
            }
            _ if self.domination_siege_train_mobilizing(g, pid, rival, plan) => {
                Some("a Domination siege train is mobilizing")
            }
            // `duel-lead-keeps-the-offensive`: the finding above is a war
            // declared by an aggressor at 2.4x our army; a two-civilization
            // war we lead by a quarter is the one rival's whole army losing,
            // and white peace hands it the turns its handicap economy needs.
            _ if self.duel_lead_keeps_the_offensive_at(
                g,
                pid,
                g.military_power(pid),
                g.military_power(rival),
            ) =>
            {
                Some("duel-lead-keeps-the-offensive: we lead the one rival")
            }
            _ => None,
        };
        if self.journal().wants(crate::reasoning::Level::Detail) {
            let reading = match (blocked, stronger_front) {
                (Some(blocked), _) => blocked.to_string(),
                (None, Some((other, power))) if self.war_policy_siege_against(g, pid, rival).0 => format!(
                    "eligible: the army is needed on a second front, {ours:.0} power against {} at {power:.0}; later diplomacy vetoes still apply",
                    g.players[other].civ
                ),
                (None, _) if outgunned && self.war_policy_siege_against(g, pid, rival).0 => format!(
                    "eligible: a siege reads feasible, but {ours:.0} power against their {theirs:.0} is under {UNCHOSEN_SIEGE_KEEP_RATIO} of it, so it does not keep the war; later diplomacy vetoes still apply"
                ),
                (None, _) => "eligible; later diplomacy vetoes still apply".to_string(),
            };
            think!(self.journal(), Diplomacy, Detail,
                   "Early peace gate for {}", g.players[rival].civ;
                   "{}; observed declaration {:?}, turn {}, cities {}/{}",
                   reading,
                   since, g.turn, g.player_city_ids(pid).len(), plan.desired_cities);
        }
        if blocked.is_none() {
            since
        } else {
            None
        }
    }

    /// True when a non-Religion planning seat has already repelled `rival`'s
    /// unchosen invasion (`!outgunned`, no home threat) and stands within 2
    /// tiles of a visible breached, damaged city of `rival` with local melee
    /// superiority to finish the capture before offering white peace.
    fn imminent_counter_city_capture(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.plays_planning_rules()
            || self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || Self::our_cities_falling(g, pid)
            || g.military_power(pid) < g.military_power(rival) * UNCHOSEN_SIEGE_KEEP_RATIO
        {
            return false;
        }
        g.player_city_ids(rival).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            if city.wall_hp > 0 || city.hp > 120 || !g.player_can_see(pid, city.pos) {
                return false;
            }
            let mut has_melee_taker = false;
            let mut our_local_strength = 0.0;
            let mut their_local_strength = 0.0;
            for u in g.units.values() {
                let spec = &g.rules.units[u.kind];
                if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                    continue;
                }
                if u.owner == pid {
                    let dist = g.wdist_capped(u.pos, city.pos, 3);
                    if dist <= 3 {
                        our_local_strength +=
                            g.unit_strength(u, false) * f64::from(u.hp.clamp(0, 100)) / 100.0;
                        if dist <= 2 && u.hp >= 45 && spec.is_melee_capable() && !g.is_embarked(u) {
                            has_melee_taker = true;
                        }
                    }
                } else if u.owner == rival
                    && g.unit_visible_to(u.id, pid)
                    && g.wdist_capped(u.pos, city.pos, 2) <= 2
                {
                    their_local_strength +=
                        g.unit_strength(u, false) * f64::from(u.hp.clamp(0, 100)) / 100.0;
                }
            }
            has_melee_taker && our_local_strength > their_local_strength
        })
    }

    /// `peace-waits-for-the-host-minimum`: the observed age of the war
    /// `rival` declared on us while it is younger than the host's minimum, so
    /// no offer goes out this turn. `None` with the gene off, at peace, for a
    /// war we declared, and for one already running when the record began.
    pub(super) fn young_war_peace_waits(&self, g: &Game, pid: usize, rival: usize) -> Option<u32> {
        if !self.peace_waits_for_the_host_minimum || !g.is_at_war(pid, rival) {
            return None;
        }
        let age = g.turn.saturating_sub(*self.unchosen_war_since.get(&rival)?);
        (age < g.standard_duration(PEACE_HOST_MINIMUM_STANDARD)).then_some(age)
    }
}

#[cfg(test)]
mod tests;
