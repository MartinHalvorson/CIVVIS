//! RunUpTheScore's own plan ([`AdvancedAi::play_for_points`]): build in peace,
//! take a neighbour's cities in the second half, and spend the last turns on
//! what the count pays for.
//!
//! It is a plan and not a gene, as HammerTime's is (`production_first.rs`): the
//! strategy carries it and no genome draws it. Every other strategy, and a seat
//! merely assigned Score, plays exactly as before.
//!
//! It is in force only where Score is the one victory open
//! ([`AdvancedAi::only_the_count_ends`]). With every victory open all 240 tables
//! (120 maps, each played twice) ended before the limit, half of them by turn
//! 162, and the war was never paid back: 2 games won against 11 for the same
//! seat without the plan.
//!
//! ## Why
//!
//! A Score seat used to play the ordinary game under another label. In a game
//! that only the count can end it finished with 27,300 Gold and 14,800 Faith
//! unspent, on the 11 or 12 cities it had founded by turn 120. By turn 205 it
//! knew every technology and its cities repeated projects, which score nothing.
//!
//! 1. **The last turns buy points** ([`AdvancedAi::points_sprint_left`]). From
//!    [`TALLY_SPRINT_STANDARD_TURNS`] standard turns before the limit the
//!    queues, Gold and Faith go to buildings, districts, wonders and Great
//!    People (`score_sprints_to_the_tally.rs`): 39 points a game more than the
//!    same plan without it (standard error 3) and 129 wins against 111, on 120
//!    maps with every seat played both ways.
//! 2. **A war for cities** ([`AdvancedAi::go_to_war_for_points`]). A city that
//!    has grown up is worth about 50 points, and by turn 150 no free land is
//!    left. From [`POINTS_WAR_SHARE`] of the clock the seat plays the
//!    Domination army, though a conquest cannot win.
//! 3. **One neighbour is never a friend** ([`AdvancedAi::is_kept_as_prey`]).
//!    Seats befriend and ally with everybody they meet, and a friendship bars
//!    the war: conquerors that stalled had no legal target for 100 turns, with
//!    the largest army at the table. Refusing everybody instead brought the
//!    whole table down on the seat (half the score).
//!
//! The war against the same seat at peace, both with the last sprint: 66 of 240
//! games won against 17, and 218 points more (120 maps, each played twice;
//! standard error 66). War from turn 1 gained nothing over peace: it has to be
//! paid for by an economy already built. Wonders and districts kept going through
//! the war added nothing, and neither did taking city-states first. `docs/ELO.md`
//! has the shipped plan's own tables.

use super::score_sprints_to_the_tally::TALLY_SPRINT_STANDARD_TURNS;
use super::*;

/// The share of the turn limit after which the war for cities opens: turn 105
/// of 250. Opened at turn 90 or 120 it scored less (80 maps, and 80 and 120).
pub(crate) const POINTS_WAR_SHARE: f64 = 0.42;

/// What a rival as strong as us adds to the tiles between us when the prey is
/// chosen, and the most its strength can add, in multiples of ours.
const PREY_POWER_TILES: f64 = 10.0;
const PREY_POWER_CAP: f64 = 3.0;

/// The distance read for a rival none of whose cities we have seen.
const PREY_UNSEEN_TILES: i32 = 40;

impl AdvancedAi {
    /// Play RunUpTheScore's plan. See the module. The plan carries
    /// `score-seat-fills-its-district-slots`, which no genome has on: in 40,000
    /// recorded games that drew every rule at random it was worth 56 points to a
    /// Score seat (standard error 3), on top of the 59 of its wonder race.
    pub fn play_for_points(&mut self) {
        self.plays_for_points = true;
        self.enable_score_seat_fills_its_district_slots();
    }

    /// EXPERIMENT: what the seat shops for points with before it names a victory:
    /// `f` spare Faith, `b` Faith and Gold, `a` both and the queues, `e` the
    /// queues alone and never a head that grows the economy.
    pub(super) fn points_shops_with(&self, g: &Game, what: &str) -> bool {
        self.points_shop.is_some_and(|(online, how)| {
            self.plays_for_points
                && self.victory_target == Some(VictoryTarget::Score)
                && !g.is_arena()
                && g.turn >= g.standard_duration(online * 3 / 2)
                && match what {
                    "faith" => how != 'e',
                    "gold" => !matches!(how, 'f' | 'e'),
                    _ => matches!(how, 'a' | 'e'),
                }
        })
    }

    /// EXPERIMENT: a queue the mid-game shopping leaves alone: a civilian at its
    /// head, or a soldier while the empire has fewer of them than cities.
    pub(super) fn points_shop_leaves(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let head = g.cities[&cid].queue.first();
        let home = match head {
            Some(Item::District { district, .. }) => Some(*district),
            Some(Item::Building { building }) => g
                .rules
                .buildings
                .get(building)
                .and_then(|spec| spec.district),
            _ => None,
        };
        let grows = home.is_some_and(|home| {
            matches!(
                g.district_family(home).as_str(),
                "campus" | "industrial_zone" | "commercial_hub" | "harbor"
            )
        });
        if grows && self.points_shop.is_some_and(|(_, how)| how == 'e') {
            return true;
        }
        let Some(Item::Unit { unit } | Item::Formation { unit, .. }) = head else {
            return false;
        };
        let soldier = |kind: &Name| {
            g.rules
                .units
                .get(kind)
                .is_some_and(|spec| spec.class == "military")
        };
        !soldier(unit)
            || g.units
                .values()
                .filter(|other| other.owner == pid && soldier(&other.kind))
                .count()
                < g.player_city_ids(pid).len()
    }

    /// EXPERIMENT: the Standard turn the district claim opens at.
    pub(super) fn points_slot_start(&self, usual: u32) -> u32 {
        self.points_early
            .map_or(usual, |(online, _)| online * 3 / 2)
    }

    /// EXPERIMENT: wonder races beside the usual ones, once those are open.
    pub(super) fn points_extra_wonder_lanes(&self) -> usize {
        self.points_early
            .map_or(0, |(_, more)| usize::from(more > 0))
    }

    /// EXPERIMENT: the Standard turn until which Settlers hold the wonder races.
    pub(super) fn points_wonder_hold(&self, usual: u32) -> u32 {
        self.points_early
            .filter(|(_, more)| *more > 1)
            .map_or(usual, |_| 75)
    }

    /// Whether Score is the one victory open, so the game runs to its limit.
    fn only_the_count_ends(g: &Game) -> bool {
        let open = &g.victory_conditions;
        open.score
            && !(open.science
                || open.culture
                || open.religious
                || open.diplomatic
                || open.domination)
    }

    /// Whether the plan is in force: the strategy carries it, only the count can
    /// end the game, and the seat plays for Score or fights the plan's war.
    fn points_plan_in_force(&self, g: &Game) -> bool {
        self.plays_for_points
            && Self::only_the_count_ends(g)
            && (self.points_war_is_on || self.victory_target == Some(VictoryTarget::Score))
    }

    /// Whether this seat's conquest is for the cities it adds to the count, so it
    /// goes on in a lobby where Domination is off.
    pub(super) fn conquers_for_points(&self) -> bool {
        self.points_war_is_on
    }

    /// See the module: turn the seat to its war once the peaceful half is over.
    /// Runs once a turn, before the turn reads its target.
    pub(super) fn go_to_war_for_points(&mut self, g: &Game) {
        if self.points_war_is_on
            || !self.points_plan_in_force(g)
            || f64::from(g.turn) < POINTS_WAR_SHARE * f64::from(g.max_turns)
            || g.max_turns == 0
        {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Going to war for points";
               "turn {} of {}: a developed city is worth about 50 points and no free land is left",
               g.turn, g.max_turns);
        self.points_war_is_on = true;
        self.retarget(VictoryTarget::Domination);
    }

    /// The victory the points are turned on. In a duel the one a stalled conquest
    /// takes there ([`Self::stalled_duel_lane`]). Else Science: named at turn 75 of
    /// 250 it won 23 of 100 six-player games with every victory open, 32 with
    /// Diplomacy closed and 36 with Religion closed too (160, 120 and 120 seats),
    /// where the seat that never turned won 3 to 5. Diplomacy won 22 where it is
    /// open, Culture 8, 3 and 0.
    fn points_victory(&self, g: &Game, pid: usize) -> Option<VictoryTarget> {
        let open = |victory: &VictoryTarget| g.victory_conditions.is_enabled(victory.as_str());
        self.stalled_duel_lane(g, pid).filter(open).or_else(|| {
            [
                VictoryTarget::Science,
                VictoryTarget::Diplomacy,
                VictoryTarget::Culture,
            ]
            .into_iter()
            .find(open)
        })
    }

    /// EXPERIMENT: from the knob's turn the seat leaves the count for a victory.
    pub(super) fn turn_to_a_victory(&mut self, g: &Game, pid: usize) {
        let Some((share, lane)) = self.points_turn else {
            return;
        };
        let clock = g.max_turns.min(g.game_speed.turn_limit());
        if !self.plays_for_points
            || Self::only_the_count_ends(g)
            || self.victory_target != Some(VictoryTarget::Score)
            || g.is_arena()
            || f64::from(g.turn) < share * f64::from(clock)
        {
            return;
        }
        let open = |victory: &VictoryTarget| g.victory_conditions.is_enabled(victory.as_str());
        let fallback = [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Diplomacy,
        ];
        let named = match lane {
            's' => Some(VictoryTarget::Science),
            'c' => Some(VictoryTarget::Culture),
            'd' => Some(VictoryTarget::Diplomacy),
            'r' => self.points_victory(g, pid),
            _ => Self::victory_clocks(g, pid)
                .into_iter()
                .filter(|road| {
                    !matches!(
                        road.target,
                        VictoryTarget::Score | VictoryTarget::Domination
                    )
                })
                .filter_map(|road| road.finish_turn.map(|turn| (turn, road.target)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, target)| target),
        };
        let Some(victory) = named
            .filter(open)
            .or_else(|| fallback.into_iter().find(open))
        else {
            return;
        };
        think!(self.journal(), Strategy, Strategy, "Turning the points on {}", victory.as_str();
               "named on turn {}", g.turn);
        self.retarget(victory);
    }

    /// Whether `other` is the neighbour the war is meant for, so no friendship
    /// or alliance is signed with it. The nearest rival we have met, a weak one
    /// before a strong one.
    pub(super) fn is_kept_as_prey(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.points_plan_in_force(g) && self.points_prey(g, pid) == Some(other)
    }

    pub(super) fn points_prey(&self, g: &Game, pid: usize) -> Option<usize> {
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && g.has_met(pid, rival.id)
                    && !g.same_team(pid, rival.id)
            })
            .map(|rival| (Self::prey_cost(g, pid, rival.id), rival.id))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, rival)| rival)
    }

    /// Lower is the better prey: the tiles to its nearest city we have seen, and
    /// its army against ours.
    fn prey_cost(g: &Game, pid: usize, rival: usize) -> f64 {
        let explored = &g.players[pid].explored;
        let homes = g.player_city_ids(pid);
        let tiles = g
            .player_city_ids(rival)
            .into_iter()
            .map(|city| g.cities[&city].pos)
            .filter(|pos| explored.contains(pos))
            .flat_map(|pos| {
                homes
                    .iter()
                    .map(move |home| g.wdist(g.cities[home].pos, pos))
            })
            .min()
            .unwrap_or(PREY_UNSEEN_TILES);
        let strength = g.military_power(rival) / g.military_power(pid).max(1.0);
        f64::from(tiles) + PREY_POWER_TILES * strength.min(PREY_POWER_CAP)
    }

    /// The turns left to the count, this one included, once the plan's sprint is
    /// open. `None` before it and for every other strategy.
    pub(super) fn points_sprint_left(&self, g: &Game) -> Option<u32> {
        if !self.points_plan_in_force(g) || g.max_turns == 0 {
            return None;
        }
        let left = g.max_turns.checked_sub(g.turn)?.saturating_add(1);
        (left <= g.standard_duration(TALLY_SPRINT_STANDARD_TURNS) + 1).then_some(left)
    }
}

#[cfg(test)]
mod tests;
