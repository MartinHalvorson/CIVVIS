//! A computer with more bonuses than ours that leads the Culture race is fought
//! before it wins.
//!
//! A Culture Victory needs more visiting tourists than any other civilization
//! has at home, and each of us sends them faster to a friend: an alliance or
//! Open Borders adds a quarter to its Tourism here, a trade route either way
//! another quarter. One King rival that kept to Culture against three default
//! seats had both from nearly all of us by turn 105, and won 67 of 80 games
//! around turn 129. The denial layer saw it coming in time and could not act: 38
//! of its 40 warnings ended "barred: we are declared friends".
//!
//! So such a rival gets no new friendship or alliance from its first visitors
//! on, and once a quarter of its race is run it gets war. War cancels the Open
//! Borders and the routes. No siege is sent, so nothing else we were doing
//! stops, and there is no peace while its race stands that far along.
//!
//! Nothing changes on level terms, or where everybody else has the bonuses: one
//! seat among three King rivals won 27 of 150 games with the war and without it,
//! and held a city fewer. `docs/VICTORY_GENES.md`, section 12, has the tables.
//!
//! Part of `adaptive-early-victory`. A live Civilization VI seat keeps the
//! genes it was given.
use super::*;

/// Percent of its Culture race a rival has run when we go to war with it.
const WAR_AT_PERCENT: i64 = 25;

/// Fewer visitors than this are no race yet, whatever the percentage.
const WAR_AT_VISITORS: i64 = 3;

impl AdvancedAi {
    /// Whether `rival` could win by Culture with more bonuses than we have, and
    /// a third civilization without them is there to cut it off too. Teams are
    /// left out: a teammate may be the one that answers it.
    fn stronger_culture_rival(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let bonus = |player: usize| g.handicap_yield_pct(player).production;
        self.adaptive_early_victory
            && g.victory_conditions.culture
            && rival != pid
            && g.players[rival].alive
            && g.players[rival].is_major()
            && g.has_met(pid, rival)
            && bonus(rival) > bonus(pid)
            && g.players.iter().any(|third| {
                third.alive
                    && third.is_major()
                    && third.id != pid
                    && third.id != rival
                    && bonus(third.id) <= bonus(pid)
            })
            && Self::rivals_without_teams(g, pid).is_some()
            && !super::battle_planner::mirrored_board(g, pid)
    }

    /// Whether `rival` gets no friendship or alliance from us: it is such a
    /// rival and the first tourists have visited it. A pact signed later would
    /// still stand when the war is due.
    pub(super) fn culture_leader_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.stronger_culture_rival(g, pid, rival) && g.foreign_tourists(rival) > 0
    }

    /// Percent of the way to a Culture Victory, for a rival far enough along to
    /// be at war with us over it.
    pub(super) fn culture_leader_race(&self, g: &Game, pid: usize, rival: usize) -> Option<i64> {
        if !self.stronger_culture_rival(g, pid, rival) {
            return None;
        }
        let visitors = g.foreign_tourists(rival);
        if visitors < WAR_AT_VISITORS {
            return None;
        }
        let at_home = g
            .players
            .iter()
            .filter(|other| other.alive && other.is_major() && other.id != rival)
            .map(|other| g.domestic_tourists(other.id))
            .max()?
            .max(1);
        let percent = 100 * visitors / at_home;
        (percent >= WAR_AT_PERCENT).then_some(percent)
    }

    /// Declare the war, or denounce first where no war is legal yet. `true` when
    /// either was done: it is the turn's one declaration.
    pub(super) fn culture_leader_war_opening(&mut self, g: &mut Game, pid: usize) -> bool {
        let mut leaders: Vec<(i64, usize)> = (0..g.players.len())
            .filter(|&rival| !g.is_at_war(pid, rival))
            .filter_map(|rival| Some((self.culture_leader_race(g, pid, rival)?, rival)))
            .filter(|&(_, rival)| self.campaign_target_legal(g, pid, rival))
            .collect();
        leaders.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (percent, rival) in leaders {
            let Some(opening) = self.faith_war_opening(g, pid, rival) else {
                let why = format!("its Culture race is {percent}% run; a Formal War follows");
                if self.denounce_the_culture_leader(g, pid, rival, &why) {
                    return true;
                }
                continue;
            };
            if g.apply(pid, &opening).is_err() {
                continue;
            }
            self.culture_leader_war = Some(rival);
            think!(self.journal(), Military, Strategy,
                   "Going to war with {} over its Culture race", g.players[rival].civ;
                   "it is {percent}% run and it has more bonuses than we do; the war ends its Open Borders and its trade routes with us, which bring it our tourists; no siege is sent");
            return true;
        }
        false
    }

    fn denounce_the_culture_leader(
        &self,
        g: &mut Game,
        pid: usize,
        rival: usize,
        why: &str,
    ) -> bool {
        let denounced = g
            .legal_actions_within(pid, ActionFamilies::DIPLOMACY)
            .into_iter()
            .find(|action| matches!(action, Action::Denounce { player } if *player == rival))
            .is_some_and(|denounce| g.apply(pid, &denounce).is_ok());
        if denounced {
            think!(self.journal(), Military, Strategy,
                   "Denouncing {} before the war over its Culture race", g.players[rival].civ;
                   "{why}");
        }
        denounced
    }

    /// Forget the war once it is over, however the peace was made.
    pub(super) fn culture_leader_war_track(&mut self, g: &Game, pid: usize) {
        self.culture_leader_war = self
            .culture_leader_war
            .filter(|&rival| g.is_at_war(pid, rival));
    }

    /// The rival of a war opened here that is still running. It is no front:
    /// no siege belongs to it.
    pub(super) fn culture_leader_at_war(&self, g: &Game, pid: usize) -> Option<usize> {
        self.culture_leader_war
            .filter(|&rival| g.is_at_war(pid, rival))
    }

    /// Whether we make no peace with `rival`: the war was opened here and its
    /// race still stands that far along.
    pub(super) fn culture_leader_war_is_kept(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.culture_leader_at_war(g, pid) == Some(rival)
            && self.culture_leader_race(g, pid, rival).is_some()
    }
}

#[cfg(test)]
mod tests;
