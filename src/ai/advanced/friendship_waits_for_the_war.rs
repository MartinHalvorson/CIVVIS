//! SiegeTheDay's own plan ([`AdvancedAi::plan_wars_around_pacts`]): it signs a
//! friendship or an alliance only when that ends before the war it wants on
//! that rival.
//!
//! It is a plan and not a gene, as HammerTime's and RunUpTheScore's are: the
//! strategy carries it and no genome draws it. It acts only while the seat plays
//! for Domination. A seat that has given conquest up befriends as it always did.
//!
//! ## Why
//!
//! A friendship or an alliance bars both sides from declaring war until it ends,
//! 21 turns after it is signed on Online, and every renewal starts the count
//! again. SiegeTheDay signed with everybody it met from about turn 26 and never
//! compared the two dates. With only Domination and Score open, on 97% of the
//! peaceful turns on which it was strong enough and near enough to attack
//! somebody, a pact barred at least one of them (24 games).
//!
//! Refusing everybody is worse: it was wiped out in 27 games of 36, against 1.
//! So the seat works out two turns for each rival and compares them:
//!
//! 1. **When a pact signed now would end** (`Game::agreement_end`).
//! 2. **When it wants the war** ([`AdvancedAi::turn_of_the_war`]): once wars take
//!    cities ([`WARS_PAY_SHARE`]), once its army is [`WAR_POWER`] times theirs at
//!    the pace armies grow, once that army has marched there, and once the wars
//!    ahead of this one are over ([`WAR_STANDARD_TURNS`]).
//!
//! The war first: no pact. The pact first: sign it, because until then a friend
//! cannot attack either. So the first target is let go some twenty turns before
//! its war, and the others are kept as friends until that war is nearly done.
//!
//! A war is wanted only while there is time to fight it. Where other victories are
//! open the seat gives conquest up at turn 75, or about turn 120 in a live game
//! (`stalled_conquest_takes_science.rs`), before its first war could be over, so it
//! refuses nobody there unless it holds a rival's capital. Keeping the plan after
//! that hand-over was tried and won 43 games of 160 where the same seat without it
//! won 44.

use super::*;

mod first_victim;
pub(super) use first_victim::Victim;

/// The share of the clock from which its wars take cities: turn 120 of 250.
/// Before turn 80 only 6 of 137 took one, whatever the odds. Planned for turn 105
/// instead, it won 14 games where 120 won 18 (the same 75 maps).
const WARS_PAY_SHARE: f64 = 0.48;

/// The army it wants, in multiples of theirs. In wars opened at turns 120 to 159
/// it took a city in 36 of 81 at 1.5 to 2 times, in 16 of 40 at 1.2 to 1.5 and
/// in none of 20 below that, where it lost four of its own.
const WAR_POWER: f64 = 1.5;

/// The standard turns in which its army gains one whole army of theirs on them:
/// 100 on Online, the middle of 407 readings over 20 peaceful turns.
const ARMY_GAIN_STANDARD_TURNS: u32 = 150;

/// The standard turns one war keeps the army: 25 on Online, where the middle one
/// of 112 lasted 23.
const WAR_STANDARD_TURNS: u32 = 38;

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
    pub fn plan_wars_around_pacts(&mut self) {
        self.plans_wars_around_pacts = true;
    }

    /// Whether this seat plays that plan.
    pub fn has_war_pact_plan(&self) -> bool {
        self.plans_wars_around_pacts
    }

    /// Whether the seat wants to be at war with `other` before a friendship or an
    /// alliance signed this turn would end, so it signs none. `false` for every
    /// other strategy and once the seat plays for another victory.
    pub(super) fn war_comes_before_a_pact_ends(&self, g: &Game, pid: usize, other: usize) -> bool {
        // The victim is named in every lane that still means to take it.
        if self.plans_wars_around_pacts && self.is_the_victim(other) {
            return true;
        }
        if !self.plans_wars_around_pacts
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
        {
            return false;
        }
        let ends = self.turn_conquest_is_given_up(g, pid);
        self.turn_of_the_war(g, pid, other).is_some_and(|war| {
            let fought = war + f64::from(g.standard_duration(WAR_STANDARD_TURNS));
            war < f64::from(g.agreement_end()) && ends.is_none_or(|end| fought <= f64::from(end))
        })
    }

    /// The turn on which the seat turns to another victory if it has taken no
    /// original capital by then (`stalled_conquest_takes_science.rs`). A war not
    /// over by then is not one it wants. `None` where it plays conquest to the end.
    fn turn_conquest_is_given_up(&self, g: &Game, pid: usize) -> Option<u32> {
        (self.stalled_conquest_takes_science
            && !self.conquest_stays(g)
            && !self.conquers_for_points()
            && !Self::holds_a_rival_capital(g, pid)
            && self.stalled_conquest_lane(g, pid).is_some())
        .then(|| self.stalled_conquest_handover_turn(g))
    }

    /// The turn on which this seat wants its war on `other`, as things stand.
    /// `None` for whoever is no rival it could attack. A war the other one began
    /// changes nothing: before the seat wants it, peace and a friendship are welcome.
    fn turn_of_the_war(&self, g: &Game, pid: usize, other: usize) -> Option<f64> {
        let order = self.order_of_wars(g, pid);
        let place = order.iter().position(|rival| *rival == other)?;
        let now = f64::from(g.turn);
        let turns = |standard: u32| f64::from(g.standard_duration(standard));
        let theirs = self.steady_rival_power(g, other).max(1.0);
        let short = (WAR_POWER - g.military_power(pid) / theirs).max(0.0);
        let army = short * turns(ARMY_GAIN_STANDARD_TURNS);
        let tiles = Self::tiles_between(g, pid, other);
        let march = f64::from((tiles - STAGING_TILES).max(0)) / MARCH_TILES;
        let fighting = order.iter().filter(|rival| g.is_at_war(pid, **rival));
        let fighting = fighting.count();
        let one_war = turns(WAR_STANDARD_TURNS);
        let this_war = match self.major_war_since {
            Some(since) if fighting > 0 && !g.is_at_war(pid, other) => {
                (one_war - (now - f64::from(since))).max(0.0)
            }
            _ => 0.0,
        };
        let queue = this_war + one_war * place.saturating_sub(fighting) as f64;
        let ready = now + army.max(march).max(queue) + turns(DENOUNCEMENT_STANDARD_TURNS);
        Some(ready.max(WARS_PAY_SHARE * f64::from(g.game_speed.turn_limit())))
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
