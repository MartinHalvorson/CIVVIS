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
//! want that war, and whoever that turn comes too early for is no friend.
//!
//! - **Nobody is attacked before its first war**: turn 80 of 250, or turn 120 where
//!   only conquest and the count can end the game. A pact that is over by then
//!   stands in the way of nothing.
//! - **Its army has to be [`WAR_POWER`] times theirs**, and it is taken to gain on
//!   them as fast as it does in one spell in twenty. A rival whose cities it has not
//!   seen is taken to live next door.
//!
//! ## At peace, a friend keeps an ally out of the next war
//!
//! A rival's allies answer a war on it, unless a pact with the attacker keeps them
//! out. So at peace the seat refuses the rival it wants a war on first, and signs with
//! that rival's allies, whose own turn comes after. Refusing them as well left every
//! target with all its allies: in six games in which that took far fewer cities, the
//! seat held its war back for them on 269 turns, against 3.
//!
//! ## At war, a friend stays off its back
//!
//! One war keeps the army for about 25 turns. Of the pacts signed meanwhile with
//! rivals nearby, 2% to 4% stood in the way of a war it was free to open; of those
//! signed at peace with a neighbour it outweighed, about 40% did. So at war it refuses
//! only whom it could beat today, allies and all, and whoever is next as the war nears
//! its end. Judging them as at peace cost a fifth of the cities it takes where every
//! victory is open: it opened more second wars, with less of an edge, and more rivals
//! joined in.
//!
//! `docs/ELO.md` has the games.

use super::*;

/// The army it wants, in multiples of everybody's it would fight. Wars it opened
/// with that edge gained it 3.4 cities in 35 turns; those it opened with less lost
/// it one (165 wars).
const WAR_POWER: f64 = 1.5;

/// The standard turns in which its army gains one whole army of theirs on them at
/// its fastest: 16 on Online. Of 20,000 spells of 21 turns, 3% were as fast in games
/// played to the count and 6% where every victory is open.
const FAST_ARMY_GAIN_STANDARD_TURNS: u32 = 24;

/// The same while it is at war, which takes part of what it gains: 25 on Online.
const FAST_ARMY_GAIN_AT_WAR_STANDARD_TURNS: u32 = 38;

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
    /// or an alliance signed this turn would end, so it signs none. At peace, an
    /// ally of the rival it fights first is no such rival: the pact keeps that ally
    /// out of the war. `false` for every other strategy.
    pub(super) fn war_comes_before_a_pact_ends(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.is_out_to_conquer(g) {
            return false;
        }
        let order = self.order_of_wars(g, pid);
        let Some(place) = order.iter().position(|rival| *rival == other) else {
            return false;
        };
        let ends = f64::from(g.agreement_end());
        let fighting = order.iter().filter(|rival| g.is_at_war(pid, **rival));
        let fighting = fighting.count();
        if fighting > 0 {
            let wars_ahead = place.saturating_sub(fighting);
            return self.earliest_war_after_this_one(g, pid, other, wars_ahead) < ends;
        }
        let soon = |rival: usize| self.earliest_war_from_peace(g, pid, rival) < ends;
        let first = order.into_iter().find(|rival| soon(*rival));
        soon(other)
            && first.is_none_or(|first| first == other || !Self::would_defend(g, other, first))
    }

    /// Whether `ally` stands in an alliance with `rival` that the seat can see.
    fn would_defend(g: &Game, ally: usize, rival: usize) -> bool {
        let rival = &g.players[rival];
        rival.shown_allies.contains(&ally)
            || rival
                .alliances
                .get(&ally)
                .is_some_and(|alliance| alliance.ends > g.turn)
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

    /// The earliest turn on which this seat, at peace with everybody, could want its
    /// war on `other`, by `other`'s own army: its allies can be kept out.
    fn earliest_war_from_peace(&self, g: &Game, pid: usize, other: usize) -> f64 {
        let theirs = self.steady_rival_power(g, other).max(1.0);
        let wait = Self::army_wait(g, pid, theirs, FAST_ARMY_GAIN_STANDARD_TURNS);
        Self::ready_for_war(g, pid, other, wait)
    }

    /// The same while it is at war with somebody: `other`'s allies count, and a
    /// rival it could not beat today waits for this war and the `wars_ahead`.
    fn earliest_war_after_this_one(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        wars_ahead: usize,
    ) -> f64 {
        let theirs = self.power_against(g, pid, other);
        let army = Self::army_wait(g, pid, theirs, FAST_ARMY_GAIN_AT_WAR_STANDARD_TURNS);
        if army <= 0.0 {
            return Self::ready_for_war(g, pid, other, 0.0);
        }
        let one_war = f64::from(g.standard_duration(WAR_STANDARD_TURNS));
        let so_far = g.turn - self.major_war_since.unwrap_or(g.turn).min(g.turn);
        let this_war = (one_war - f64::from(so_far)).max(0.0);
        let wait = army.max(this_war + one_war * wars_ahead as f64);
        Self::ready_for_war(g, pid, other, wait)
    }

    /// The turns until its army is [`WAR_POWER`] times `theirs`, gaining one whole
    /// army of theirs in `standard` standard turns.
    fn army_wait(g: &Game, pid: usize, theirs: f64, standard: u32) -> f64 {
        let edge = g.military_power(pid) / theirs;
        (WAR_POWER - edge).max(0.0) * f64::from(g.standard_duration(standard))
    }

    /// The turn a war on `other` can open when the army needs `wait` turns first,
    /// has to march there and denounces `other`. Never before the first war.
    fn ready_for_war(g: &Game, pid: usize, other: usize, wait: f64) -> f64 {
        let tiles = Self::tiles_between(g, pid, other).unwrap_or(0);
        let march = f64::from((tiles - STAGING_TILES).max(0)) / MARCH_TILES;
        let denounced = f64::from(g.standard_duration(DENOUNCEMENT_STANDARD_TURNS));
        let ready = f64::from(g.turn) + wait.max(march) + denounced;
        ready.max(Self::first_war_share(g) * f64::from(g.game_speed.turn_limit()))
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
    /// has seen, if it has seen any.
    fn tiles_between(g: &Game, pid: usize, rival: usize) -> Option<i32> {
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
    }
}

#[cfg(test)]
mod tests;
