//! `launcher-war-serves-every-lane`: a Culture or Diplomatic seat fights the
//! space racer past its Moon, as a Domination seat already does.
//!
//! The launcher war (`launcher-war-ignores-the-edge`, `war-raids-the-pads`,
//! `launcher-war-skips-the-reserve`, `no-peace-with-a-launcher`; see
//! `advanced/launcher_war.rs`) opens from the declaration step, and that step
//! returns at once unless the plan is Conquest. On a Domination seat
//! `domination_military_counter` hands the plan a Conquest counter against a
//! launch clock. On every other lane the counter comes from
//! `denial_response_for_pressure`, and with `counter-in-lane` (live) a Science
//! threat is answered with GrandStrategy::Science: we race the racer. A seat
//! two or three projects behind cannot win that race. The launcher war's
//! genes, all armed live, could not fire on a Culture or Diplomatic seat.
//!
//! Live Lv 7 Immortal, 2026-10-30. Nine Culture/Diplomatic seats lost to a
//! Science Victory, and none opened a war on the racer between its Moon and
//! its launch:
//! - 224544Z (Culture, the best Lv 7 culture seat: 906 tourism and 162
//!   visitors at t200). The Ottomans landed the Moon at 161, Mars at 179, and
//!   launched at 197. Our power was at least 0.8x theirs on 35 of those 36
//!   turns (median 1.8x). From 179 the plan read "Grand strategy: science |
//!   countering Ottomans, its science race reads 84%", and Winnipeg started
//!   our own Moon Landing. Lost at 204.
//! - 160045Z (Culture). Poland: Moon 179, launch 220. Our power was at least
//!   0.97x on all 41 turns. Lost at 226.
//! - 162440Z (Culture). Babylon: Moon 184, launch 196. 1.16-1.41x on 12/12.
//! - 173341Z and 190332Z (Diplomatic) both lost with 18 of 20 points. Georgia
//!   (Moon 158, launch 191) and the Aztecs (Moon 148, launch 162) were fought
//!   from 0.8x on 21/33 and 7/14 turns. A few turns of delay were the game.
//!
//! Off Domination, a rival the launcher war would open on (past its Moon,
//! short of the launch, a pad of its seen, our power at least 1.4x its
//! steady power on a Diplomatic seat and 1.2x on any other lane, no city of
//! ours falling, neither friend nor ally) becomes
//! the counter in place of any counter that is not already a war: an in-lane
//! race, or none. A Conquest counter already chosen keeps its rival, so
//! `counter-culture-by-conquest` against a nearer culture finish stands.
//! Only the leading racer, the most launches landed, is fought; the lower
//! seat breaks a tie (with `launcher-war-fights-the-faster-racer`, the racer
//! knowing more techs). The declaration's own
//! gates (one war at a time, legality, reach) still hold. The plan's first
//! objective is the pad city (`science-suppression-hits-the-pads`). Needs
//! `launcher-war-ignores-the-edge`.

use super::*;

/// Our military, as a share of the racer's steady power, a Diplomatic
/// seat's launcher war needs. A war's grievances cost Favor, and the claims
/// in the 10-16 point band are bought with it. Live 022405Z declared at 1.43x
/// on the racer that won.
pub(crate) const DIPLOMATIC_LAUNCHER_EDGE: f64 = 1.4;
/// The same for the other lanes but Domination, which keeps
/// `LAUNCHER_WAR_EDGE` (0.8).
pub(crate) const LANE_LAUNCHER_EDGE: f64 = 1.2;

impl AdvancedAi {
    /// The edge this seat's launcher counter needs over the racer's steady
    /// power: [`DIPLOMATIC_LAUNCHER_EDGE`] on a Diplomatic seat, else
    /// [`LANE_LAUNCHER_EDGE`].
    pub(super) fn lane_launcher_edge(&self, g: &Game) -> f64 {
        if self.active_victory_target(g) == Some(VictoryTarget::Diplomacy) {
            DIPLOMATIC_LAUNCHER_EDGE
        } else {
            LANE_LAUNCHER_EDGE
        }
    }

    /// `launcher-war-fights-the-faster-racer`: the key that breaks a tie
    /// between racers with the same projects landed, the racer who knows more
    /// techs first. `0` with the gene off, so the lower seat breaks the tie
    /// as before.
    ///
    /// Live Emperor civvis-20261101T043921Z, turn 180: Georgia (seat 3, 60
    /// techs, 267 Science) and Hungary (seat 5, 64 techs, 387 Science) each
    /// had their Moon landed, and the lower seat named Georgia. Hungary, at
    /// half our power, landed Mars at 203, knew Offworld Mission first, and
    /// its laser stations brought the Exoplanet home at 224, ten turns ahead
    /// of ours, which launched first (214).
    fn faster_racer_key(&self, g: &Game, rival: usize) -> usize {
        if self.launcher_war_fights_the_faster_racer {
            g.players[rival].techs.len()
        } else {
            0
        }
    }

    /// Why no launcher war names a racer holding the lead with two projects
    /// landed: the first gate it fails, journaled at Detail. Nothing changes
    /// but the journal. Live: in 13 Science losses since 154548Z the counter
    /// named the eventual winner in 8 and the war on it opened in none, and
    /// 050026Z (5.2x Scythia's power at 175, its Moon landed) left no line
    /// naming the gate that held it.
    fn journal_launcher_gate(&self, g: &Game, pid: usize, lead: usize) {
        if lead < super::launcher_war::LAUNCHER_WAR_STAGES
            || !self.journal().wants(crate::reasoning::Level::Detail)
        {
            return;
        }
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && !g.shares_the_win(pid, rival.id)
                && g.has_met(pid, rival.id)
                && Self::science_denial_stages(g, rival.id) == lead
        }) {
            let ours = g.military_power(pid);
            let theirs = self.steady_rival_power(g, rival.id).max(1.0);
            let edge = self.lane_launcher_edge(g);
            let gate = if !self.campaign_target_legal(g, pid, rival.id) {
                "it is no legal target: a friend, an ally, or a road cut".to_string()
            } else if rival.science_projects.contains("exoplanet_expedition") {
                "its Exoplanet has launched".to_string()
            } else if Self::standing_pads(g, pid, rival.id).is_empty() {
                "no pad of theirs is seen standing".to_string()
            } else if Self::our_cities_falling(g, pid) {
                "a city of ours is falling".to_string()
            } else if ours < edge * theirs {
                format!("{ours:.0} power against their steady {theirs:.0}, under {edge:.1} times")
            } else if !self.conquest_denial_actionable(g, pid, rival.id, GrandStrategy::Conquest) {
                "the Conquest counter is not actionable: no land road or no reach".to_string()
            } else {
                continue;
            };
            think!(self.journal(), Military, Detail,
                   "No launcher war on {}", rival.civ;
                   "launcher-war-serves-every-lane: {} space projects landed; {}", lead, gate);
        }
    }

    /// Whether the war on `target` is the launcher war this gene names, which
    /// `one_war_holds_declaration` lets open beside a war already burning.
    /// Live 022405Z named Rome, the eventual winner, at 3.3x its power at
    /// turn 145; a war on Poland held the declaration to 157, eight turns
    /// before Rome launched. `false` with the gene off.
    pub(crate) fn launcher_lane_war(&self, g: &Game, pid: usize, target: usize) -> bool {
        self.launcher_lane_counter(g, pid)
            .is_some_and(|(rival, _)| rival == target)
    }

    /// See the module. `None` with the gene off, on a Domination seat, or
    /// when no racer passes [`Self::launcher_war_opens`] and the Conquest
    /// counter's actionable check.
    pub(super) fn launcher_lane_counter(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(usize, GrandStrategy)> {
        if !self.launcher_war_serves_every_lane
            || !self.deny_leaders
            || !g.victory_conditions.science
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
        {
            return None;
        }
        // Only the leading racer is fought: a war on a racer behind it
        // stops nothing the leader launches. Live 011801Z-cont1: Rome landed
        // the Mars base at 187 and won at 205 with us on 19 of 20 points; its
        // pads stood out of the war's reach, and the gate read Mali, stalled
        // at two projects, in its place.
        let lead = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !g.shares_the_win(pid, rival.id)
            })
            .map(|rival| Self::science_denial_stages(g, rival.id))
            .max()
            .unwrap_or(0);
        let counter = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && Self::science_denial_stages(g, rival.id) == lead
            })
            // A friend or an ally cannot be declared on (190332Z's ally
            // Korea started projects at turn 160).
            .filter(|rival| self.campaign_target_legal(g, pid, rival.id))
            .filter(|rival| self.launcher_war_opens(g, pid, rival.id))
            // Off Domination the war pays for itself only well past the
            // racer's power: a pad raider goes only where it stays out of
            // half its health in blows. Live 025738Z declared at 0.83x on a
            // neighbour, raided no pad in 17 turns, and its Favor per turn
            // fell from 22 to 9.
            .filter(|rival| {
                g.military_power(pid)
                    >= self.lane_launcher_edge(g) * self.steady_rival_power(g, rival.id).max(1.0)
            })
            .filter(|rival| {
                self.conquest_denial_actionable(g, pid, rival.id, GrandStrategy::Conquest)
            })
            .max_by_key(|rival| {
                (
                    Self::science_denial_stages(g, rival.id),
                    self.faster_racer_key(g, rival.id),
                    std::cmp::Reverse(rival.id),
                )
            })
            .map(|rival| rival.id);
        let Some(counter) = counter else {
            self.journal_launcher_gate(g, pid, lead);
            return None;
        };
        // `religion-seat-spares-the-launcher`: the war is not opened. One
        // already running keeps its name.
        if !g.is_at_war(pid, counter) && self.launcher_is_spared(g, pid, counter) {
            return None;
        }
        // A Science seat races in lane while it keeps pace: the war is only
        // its counter once the racer is ahead of our own launches.
        if self.active_victory_target(g) == Some(VictoryTarget::Science)
            && Self::science_denial_stages(g, pid) >= Self::science_denial_stages(g, counter)
        {
            return None;
        }
        if self.journal().wants(crate::reasoning::Level::Detail) {
            think!(self.journal(), Military, Detail,
                   "Countering {}'s launch with war", g.players[counter].civ;
                   "launcher-war-serves-every-lane: {} space projects landed and a pad standing; {:.0} power against their steady {:.0}, and racing them in lane cannot land the Exoplanet first",
                   Self::science_denial_stages(g, counter), g.military_power(pid),
                   self.steady_rival_power(g, counter));
        }
        Some((counter, GrandStrategy::Conquest))
    }
}

#[cfg(test)]
mod tests;
