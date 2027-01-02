//! SiegeTheDay's own plan ([`AdvancedAi::conquer_to_the_end`]): conquest to the
//! last turn, and a friendship or an alliance only with a rival it is sure it will
//! not want to attack before that pact ends.
//!
//! It is a plan and not a gene, as HammerTime's and RunUpTheScore's are: the
//! strategy carries it and no genome draws it.
//!
//! ## Conquest to the last turn
//!
//! Every other seat assigned Domination gives it up: at turn 75 if it has taken
//! nothing, at about turn 120 in a live game (`stalled_conquest_takes_science.rs`).
//! That wins more games, and with it SiegeTheDay took a city from a rival in about
//! one game in five. The operator, 2027-01-01: "the purpose of siege the day is to
//! conquer other civs. that is the end goal of this strategy". So this seat never
//! turns to another victory. `docs/ELO.md` has what that takes and what it costs.
//!
//! ## Sure
//!
//! A friendship or an alliance bars both sides from declaring war until it ends,
//! 21 turns after it is signed on Online, and every renewal starts the count
//! again. So for each rival the seat asks for the earliest turn on which it could
//! want that war ([`AdvancedAi::earliest_war_on`]). If a pact signed now would
//! still stand then, it signs none.
//!
//! - **Its army has to be [`WAR_POWER`] times theirs**, and it is taken to gain on
//!   them as fast as in its better spells, not as in the middle one. Of the rivals
//!   within 18 tiles whose army was as large as its own, 44% to 60% were weak
//!   enough within those 21 turns.
//! - **Theirs is everybody who would fight**: a rival's allies answer a war on it,
//!   unless a pact keeps them out. The seat could not see those allies before
//!   (`PlayerAside::shown_allies`), and opened a war at 840 against 383 that was one
//!   at 840 against 1,400.
//! - **Whom it could beat today is no friend**, once a pact would reach its first
//!   war: turn 80 of 250, or turn 120 where only conquest and the count can end the
//!   game. Anybody else waits in line: a war keeps the army for about 25 turns, so
//!   until the wars ahead are over the seat is sure, and a friend cannot attack it in
//!   the back meanwhile.
//!
//! Refusing everybody it might beat within those turns, in line or not, took as many
//! cities where every victory is open. In games played to the count it took 2.7
//! against 4.3, and it was wiped out in 18 of 120 against 9: from about turn 150 the
//! rivals it had turned down came for it.

use super::*;

/// The army it wants, in multiples of everybody's it would fight. Wars it opened
/// with that edge gained it 3.4 cities in 35 turns; those it opened with less lost
/// it one (165 wars).
const WAR_POWER: f64 = 1.5;

/// The standard turns in which its army gains one whole army of theirs on them in
/// a fast spell: 25 on Online. One spell of 21 turns in four was as fast.
const FAST_ARMY_GAIN_STANDARD_TURNS: u32 = 38;

/// The standard turns one war keeps the army: 25 on Online, where the middle one
/// of 112 lasted 23.
const WAR_STANDARD_TURNS: u32 = 38;

/// The share of the clock before which it opens no war where a race can end the game
/// before the count, which it does about turn 170 of 250: turn 80. Of 3,305 wars it
/// opened one in twenty came before turn 84, and of 137 opened before turn 80 only 6
/// took a city.
const FIRST_WAR_SHARE: f64 = 0.32;

/// The same where nothing ends the game but conquest and the count: turn 120. There
/// is time to build the army first. Refusing friends for wars from turn 80 on took 3.7
/// cities and won 54 of 320 maps there; from turn 120 on it took 3.9 and won 61.
const FIRST_WAR_SHARE_TO_THE_COUNT: f64 = 0.48;

/// Tiles an army crosses in a turn, and how near a city of theirs it can stand
/// before the war opens.
const MARCH_TILES: f64 = 2.0;
const STAGING_TILES: i32 = 4;

/// The distance read for a rival none of whose cities the seat has seen.
const UNSEEN_TILES: i32 = 40;

/// The standard turns between denouncing a rival and a Formal War on it.
const DENOUNCEMENT_STANDARD_TURNS: u32 = 5;

impl AdvancedAi {
    /// Play SiegeTheDay's plan. See the module.
    pub fn conquer_to_the_end(&mut self) {
        self.conquers_to_the_end = true;
    }

    /// Whether this seat plays that plan.
    pub fn conquers_to_the_end(&self) -> bool {
        self.conquers_to_the_end
    }

    /// Whether the seat plays that plan and the lobby lets it win by conquest.
    fn is_out_to_conquer(&self, g: &Game) -> bool {
        self.conquers_to_the_end && self.active_victory_target(g) == Some(VictoryTarget::Domination)
    }

    /// Whether the seat could want to be at war with `other` before a friendship
    /// or an alliance signed this turn would end, so it signs none. `false` for
    /// every other strategy.
    pub(super) fn war_may_come_before_a_pact_ends(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
    ) -> bool {
        self.is_out_to_conquer(g)
            && self
                .earliest_war_on(g, pid, other)
                .is_some_and(|war| war < f64::from(g.agreement_end()))
    }

    /// Whether the seat holds a war on `target` back because `target`'s allies
    /// would answer it and its army has no edge on them all. Never while `target`
    /// is about to win.
    pub(super) fn allies_outweigh_the_war(&self, g: &Game, pid: usize, target: usize) -> bool {
        if !self.is_out_to_conquer(g)
            || !g.players[target].is_major()
            || g.allies_who_would_answer(pid, target).is_empty()
            || self.urgent_victory_threat(g, target)
        {
            return false;
        }
        let (ours, theirs) = (g.military_power(pid), self.power_against(g, pid, target));
        let held = ours < WAR_POWER * theirs;
        if held {
            think!(self.journal(), Military, Detail,
                   "Holding off war with {}", g.players[target].civ;
                   "its allies would answer: {ours:.0} power against {theirs:.0} together, short of {WAR_POWER} times");
        }
        held
    }

    /// The military power the seat would face in a war on `other`.
    fn power_against(&self, g: &Game, pid: usize, other: usize) -> f64 {
        let allies = g.allies_who_would_answer(pid, other).into_iter();
        let allies: f64 = allies.map(|ally| self.steady_rival_power(g, ally)).sum();
        self.steady_rival_power(g, other).max(1.0) + allies
    }

    /// The earliest turn on which this seat could want its war on `other`. `None`
    /// for whoever is no rival it could attack.
    fn earliest_war_on(&self, g: &Game, pid: usize, other: usize) -> Option<f64> {
        let order = self.order_of_wars(g, pid);
        let place = order.iter().position(|rival| *rival == other)?;
        let now = f64::from(g.turn);
        let turns = |standard: u32| f64::from(g.standard_duration(standard));
        let edge = g.military_power(pid) / self.power_against(g, pid, other);
        let army = (WAR_POWER - edge).max(0.0) * turns(FAST_ARMY_GAIN_STANDARD_TURNS);
        let tiles = Self::tiles_between(g, pid, other);
        let march = f64::from((tiles - STAGING_TILES).max(0)) / MARCH_TILES;
        let wars_ahead = if army > 0.0 {
            let one_war = turns(WAR_STANDARD_TURNS);
            let fighting = order.iter().filter(|rival| g.is_at_war(pid, **rival));
            let fighting = fighting.count();
            let this_war = match self.major_war_since {
                Some(since) if fighting > 0 && !g.is_at_war(pid, other) => {
                    (one_war - (now - f64::from(since))).max(0.0)
                }
                _ => 0.0,
            };
            this_war + one_war * place.saturating_sub(fighting) as f64
        } else {
            0.0
        };
        let ready = now + army.max(march).max(wars_ahead) + turns(DENOUNCEMENT_STANDARD_TURNS);
        Some(ready.max(Self::first_war_share(g) * f64::from(g.game_speed.turn_limit())))
    }

    /// See [`FIRST_WAR_SHARE`] and [`FIRST_WAR_SHARE_TO_THE_COUNT`].
    fn first_war_share(g: &Game) -> f64 {
        let open = &g.victory_conditions;
        if open.science || open.culture || open.religious || open.diplomatic {
            FIRST_WAR_SHARE
        } else {
            FIRST_WAR_SHARE_TO_THE_COUNT
        }
    }

    /// The rivals it has met in the order it would fight them: the wars it is in,
    /// then the ones in reach, then the rest, by the value its campaign goes by.
    fn order_of_wars(&self, g: &Game, pid: usize) -> Vec<usize> {
        let near = |rival: usize| {
            let theirs = g.player_city_ids(rival);
            let mut theirs = theirs.iter().map(|city| g.cities[city].pos);
            theirs.any(|pos| Self::city_within_declaration_range(g, pid, pos))
        };
        let mut wars: Vec<(bool, bool, f64, usize)> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && g.has_met(pid, rival.id)
                    && !g.same_team(pid, rival.id)
                    && !g.shares_the_win(pid, rival.id)
            })
            .map(|rival| {
                let value = self.campaign_target_value_with_culture(g, pid, rival.id, None);
                let at_peace = !g.is_at_war(pid, rival.id);
                (at_peace, !near(rival.id), value, rival.id)
            })
            .collect();
        wars.sort_by_shared(|a, b| {
            (a.0, a.1)
                .cmp(&(b.0, b.1))
                .then(a.2.total_cmp(&b.2))
                .then(a.3.cmp(&b.3))
        });
        wars.into_iter().map(|(_, _, _, rival)| rival).collect()
    }

    /// The tiles between the seat's cities and the nearest one of `rival` it
    /// has seen.
    fn tiles_between(g: &Game, pid: usize, rival: usize) -> i32 {
        let homes = g.player_city_ids(pid);
        let explored = &g.players[pid].explored;
        g.player_city_ids(rival)
            .into_iter()
            .map(|city| g.cities[&city].pos)
            .filter(|pos| explored.contains(pos))
            .flat_map(|pos| {
                homes
                    .iter()
                    .map(move |home| g.wdist(g.cities[home].pos, pos))
            })
            .min()
            .unwrap_or(UNSEEN_TILES)
    }
}

#[cfg(test)]
mod tests;
