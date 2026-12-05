//! `embassy-finds-the-capital`: a Resident Embassy reveals the host's
//! capital, so a Domination seat sends one to every met rival whose
//! original capital it has never seen, as soon as that rival will take it.
//!
//! ★★★ THE ONE PEACETIME REVEAL WAS SPENT ON THE WRONG RIVAL. Over 30
//! Immortal games of 10-13/14 (90 rival slots) 38 rival capitals were never
//! seen by the end of the game and the rest took a median 70 turns (strong
//! games) from first contact: 64 of 90 rivals already enforced their borders
//! when we met them. Of the 52 capitals that were seen, 12 appeared the very
//! turn a Resident Embassy landed (ordered at t, on the board at t + 1), in
//! all 12 cases where one landed while the capital was unknown; a Delegation
//! reveals nothing. The stock mission cadence (one mission every 8 turns)
//! wasted that reveal three ways:
//! - it asks the rival our board likes best, but the bridge refuses to ask a
//!   leader whose standing toward us is Unfriendly or Denounced, so 880 of
//!   1,038 asks ended `delegation_unfriendly` and 49 were sent;
//! - it never asks `denied_partner`, the plan's Conquest target: the rival
//!   whose capital the campaign needs most;
//! - once that favourite holds an Embassy the cadence falls through to no
//!   mission at all and never asks the next rival (225843Z: China, Neutral at
//!   Diplomatic Service, was never asked).
//!
//! 58 rival capitals were still unknown when Diplomatic Service arrived; 25
//! of those rivals had a turn at peace reading Neutral or warmer with no
//! Embassy yet. Asked then, 7 capitals never seen would have been revealed
//! and 16 more a median 7 turns (mean 12, up to 38) sooner.
//!
//! Under the gene, on a Domination plan with Diplomatic Service known, one
//! Resident Embassy a turn goes to such a rival: met, at peace, holding no
//! Embassy of ours, read by the host as Neutral or warmer toward us (the
//! bridge's own rule; a native board without that reading asks any rival not
//! denouncing either way), and not asked in the last
//! [`EMBASSY_CAPITAL_ASK_TURNS`] turns (the bridge's own per-target retry).
//! The plan's target goes first: an Embassy is no friendship and no promise,
//! so it leaves the war open. The stock cadence keeps everything else.
use super::science_threat_denial::{SCIENCE_THREAT_TECH_LEAD, SCIENCE_THREAT_TECH_LEAD_TURN};
use super::{Action, AdvancedAi, BasicAi, Game, VictoryTarget};
use crate::shared_sort::SharedSort;

/// Turns between two asks of the same rival: the bridge refuses a repeat
/// inside its `PeaceRetryTurns` (5) window anyway.
pub const EMBASSY_CAPITAL_ASK_TURNS: u32 = 5;
/// What the stock cadence holds back above the war treasury floor for an
/// Embassy; the bridge reads the host's own cost before it asks.
const EMBASSY_CAPITAL_GOLD: f64 = 25.0;
/// Spend on a previously unlocated rival before it launches only when the
/// research lead is substantial, using the same units as Science denial.
const EARLY_SPY_EMBASSY_LEAD: usize = SCIENCE_THREAT_TECH_LEAD * 2;
const EARLY_SPY_EMBASSY_CHASE_GAP: usize = SCIENCE_THREAT_TECH_LEAD / 2;

impl AdvancedAi {
    /// Whether `rival` would hear an Embassy ask: the host's reading of its
    /// standing toward us is Neutral or warmer, or, on a board without that
    /// reading, neither side has denounced the other.
    fn embassy_capital_hears(g: &Game, pid: usize, rival: usize) -> bool {
        match g.players[rival].observed_diplomatic_state.get(&pid) {
            Some(state) => matches!(
                state.as_str(),
                "NEUTRAL" | "FRIENDLY" | "DECLARED_FRIEND" | "ALLIED"
            ),
            None => {
                let denounced = |by: usize, of: usize| {
                    g.players[by]
                        .denounced_until
                        .get(&of)
                        .is_some_and(|until| *until > g.turn)
                };
                !denounced(pid, rival) && !denounced(rival, pid)
            }
        }
    }

    /// The armed racer-charting plan can get a Spy a destination before
    /// the first launch. Egypt met the Inca on t116, when they were neutral
    /// and 18 technologies ahead. They became unfriendly on t117 when we
    /// first read Rocketry, before any of their cities were charted.
    fn science_embassy_window(&self, g: &Game, pid: usize) -> Option<usize> {
        let survey = self.denial_charts_the_racer
            && (self.embassy_finds_the_capital || self.embassy_finds_the_capital_2)
            && g.victory_conditions.science
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && g.turn >= g.standard_duration(SCIENCE_THREAT_TECH_LEAD_TURN)
            && g.spies
                .values()
                .any(|spy| spy.owner == pid && spy.captured_by.is_none())
            && !g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && g.is_at_war(pid, rival.id)
            });
        survey.then_some(())?;
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .map(|rival| Self::science_embassy_techs(g, rival.id))
            .max()
    }

    fn science_embassy_techs(g: &Game, rival: usize) -> usize {
        g.observed_public_empire_stats
            .get(&rival)
            .and_then(|stats| stats.techs)
            .unwrap_or(g.players[rival].techs.len())
    }

    fn science_embassy_uncharted_racer(
        g: &Game,
        pid: usize,
        rival: usize,
        field_lead: usize,
    ) -> bool {
        if BasicAi::contact_fleet_city_known(g, pid, rival) {
            return false;
        }
        let techs = Self::science_embassy_techs(g, rival);
        Self::science_denial_stages(g, rival) > Self::science_denial_stages(g, pid)
            || (techs >= g.players[pid].techs.len() + EARLY_SPY_EMBASSY_LEAD
                && techs.saturating_add(EARLY_SPY_EMBASSY_CHASE_GAP) >= field_lead)
    }

    /// The rivals an Embassy would reveal a needed capital for, in the order
    /// they are asked: `target` (the plan's) first, then the one asked least
    /// recently, then by seat. Empty with the gene off, off Domination, or
    /// before Diplomatic Service.
    pub(super) fn embassy_capital_candidates(
        &self,
        g: &Game,
        pid: usize,
        target: Option<usize>,
    ) -> Vec<usize> {
        let science = self.embassy_capital_reads_the_racers(g);
        let religion = self.religion_seat_reveals_the_capitals_active(g, pid);
        let domination = self.active_victory_target(g) == Some(VictoryTarget::Domination);
        let early_science = self.science_embassy_window(g, pid);
        let urgent = |rival| {
            early_science
                .is_some_and(|lead| Self::science_embassy_uncharted_racer(g, pid, rival, lead))
        };
        if !(self.embassy_finds_the_capital || self.embassy_finds_the_capital_2 || religion)
            || !(domination || science || religion || early_science.is_some())
            || !g.players[pid]
                .civics
                .contains(&crate::name!("diplomatic_service"))
        {
            return Vec::new();
        }
        let mut rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && !g.same_team(pid, rival.id)
                    && g.has_met(pid, rival.id)
                    && !g.is_at_war(pid, rival.id)
            })
            .map(|rival| rival.id)
            .filter(|rival| !Self::original_capital_known(g, pid, *rival))
            .filter(|rival| !religion || !BasicAi::contact_fleet_city_known(g, pid, *rival))
            .filter(|rival| domination || science || religion || urgent(*rival))
            .filter(|rival| {
                !g.diplomatic_mission_to(pid, *rival)
                    .is_some_and(|mission| mission.kind == "embassy")
            })
            .filter(|rival| Self::embassy_capital_hears(g, pid, *rival))
            .filter(|rival| {
                self.embassy_capital_asks
                    .get(rival)
                    .is_none_or(|asked| g.turn >= asked + EMBASSY_CAPITAL_ASK_TURNS)
            })
            .collect();
        rivals.sort_by_key_shared(|rival| {
            let urgent = urgent(*rival);
            (
                // A first capital fix can open an uncharted launch region
                // before the rival turns Unfriendly. Preserve the ordinary
                // rankings when there is no such opening.
                !urgent,
                std::cmp::Reverse(if urgent {
                    Self::science_embassy_techs(g, *rival)
                } else if science {
                    g.players[*rival].techs.len()
                } else {
                    0
                }),
                Some(*rival) != target,
                self.embassy_capital_asks.get(rival).copied(),
                *rival,
            )
        });
        rivals
    }

    /// `embassy-finds-the-capital-2`: whether the Embassy runs under this
    /// turn's Science aim. A Spy travels only to a city we have seen, and in
    /// 22 of 30 live Deity technology games of 2026-11-05 the eventual winner's
    /// capital was unknown when Diplomatic Service arrived (12 still at turn
    /// 170, often with none of its cities known: Norway 0 of 12, Cree 0 of 12,
    /// Zulu 0 of 12, Macedon 0 of 12). The one Deity win had 33 idle Spy-turns
    /// with Disrupt Rocketry on the host's menu; the losses a median of about
    /// six, with two thirds of their Spy-turns already in racers' cities that
    /// held no pad. In 9 of the 22 the winner read Neutral or warmer and at
    /// peace on some turn within 40 of Diplomatic Service, when an Embassy
    /// would have been heard.
    pub(super) fn embassy_capital_reads_the_racers(&self, g: &Game) -> bool {
        self.embassy_finds_the_capital_2
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
    }

    /// `embassy-finds-the-capital`: send this turn's Embassy, if any rival
    /// qualifies and the treasury clears the war floor. Returns whether one
    /// was sent, so the stock cadence opens no second session this turn.
    pub(super) fn embassy_finds_the_capital_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        target: Option<usize>,
    ) -> bool {
        let Some(rival) = self
            .embassy_capital_candidates(g, pid, target)
            .into_iter()
            .next()
        else {
            return false;
        };
        let floor = self.war_treasury_floor(g, pid);
        if g.players[pid].gold < floor + EMBASSY_CAPITAL_GOLD {
            crate::think!(self.journal(), Diplomacy, Detail,
                "Embassy to {} waits on the treasury", g.players[rival].civ;
                "embassy-finds-the-capital: {:.0} Gold against a floor of {floor:.0} plus {EMBASSY_CAPITAL_GOLD:.0}",
                g.players[pid].gold);
            return false;
        }
        if g.apply(pid, &Action::SendEmbassy { player: rival })
            .is_err()
        {
            return false;
        }
        self.embassy_capital_asks.insert(rival, g.turn);
        let standing = g.players[rival]
            .observed_diplomatic_state
            .get(&pid)
            .map(|state| state.to_lowercase())
            .unwrap_or_else(|| "not hostile".to_string());
        if self
            .science_embassy_window(g, pid)
            .is_some_and(|lead| Self::science_embassy_uncharted_racer(g, pid, rival, lead))
        {
            crate::think!(self.journal(), Diplomacy, Decision,
                "Opening a Spy destination in {}", g.players[rival].civ;
                "an armed Science survey has no city there; the rival has {} technologies and will hear an Embassy while {standing}",
                Self::science_embassy_techs(g, rival));
        } else if self.embassy_capital_reads_the_racers(g) {
            crate::think!(self.journal(), Diplomacy, Decision,
                "Sending a Resident Embassy to {}", g.players[rival].civ;
                "embassy-finds-the-capital-2: our Spies can reach only a city we have seen and we have never seen their capital; an Embassy reveals it; they know {} technologies and read {standing} toward us",
                g.players[rival].techs.len());
        } else if self.religion_seat_reveals_the_capitals_active(g, pid) {
            crate::think!(self.journal(), Diplomacy, Decision,
                "Sending a Resident Embassy to {}", g.players[rival].civ;
                "religion-seat-reveals-the-capitals: our spreaders need a city to head for and we know none of theirs; an Embassy reveals the capital; they read {standing} toward us");
        } else {
            crate::think!(self.journal(), Diplomacy, Decision,
                "Sending a Resident Embassy to {}", g.players[rival].civ;
                "embassy-finds-the-capital: Domination needs their original capital and we have never seen it; an Embassy reveals it; they read {standing} toward us{}",
                if Some(rival) == target { ", and they are the plan's target" } else { "" });
        }
        true
    }
}

#[cfg(test)]
mod tests;
