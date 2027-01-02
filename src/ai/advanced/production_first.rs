//! `production-first`: the opening of the CivMaxxer agent. Grow Production
//! through the early and middle game, then turn it on a victory.
//!
//! Operator, 2026-12-22: *"add and develop a new civvis ai strategy to our mix
//! for maximizing early and middle game production. we should try to grow
//! production over the medium to long term as high as possible and really try
//! to produce everything fairly efficiently. towards the end of the game we
//! will want to focus on specific victory conditions certainly, but prod
//! maxxing earlier on."*
//!
//! Production is the yield that buys the others, so the opening treats a build
//! as an investment and asks one question of it: how many turns until it has
//! paid for itself? It runs to turn 120 of an Online game and does four
//! things the shared controller does not:
//!
//! - **Queues by payback** ([`AdvancedAi::claim_production_first_queues`]). A
//!   safe city with an empty queue builds whatever returns its cost soonest,
//!   every yield read in Production ([`returns`]), when that is within
//!   [`QUEUE_PAYBACK`]. A Factory is credited with every city it would newly
//!   supply. Settlers are asked for first, by the claims that already do, and
//!   a city with nothing worth the wait falls to the ordinary governor.
//!   Science and Culture count for half as much through turn 50, when a
//!   Campus stands where a Settler or a Workshop could
//!   ([`AdvancedAi::production_first_learning`]).
//! - **Builders by payback** ([`AdvancedAi::claim_production_first_builder`]).
//!   One is trained, ahead of any Settler, when the tiles citizens already
//!   work bare would return it within [`BUILDER_PAYBACK`]. It then does the
//!   run of jobs that adds the most a turn, walking included ([`crews`]).
//! - **Research follows the workshops** ([`RESEARCH`],
//!   [`AdvancedAi::production_first_tech_goal`]). Once Construction is in:
//!   Apprenticeship, Education, Industrialization. Leaving Construction's
//!   Lumber Mills until after Apprenticeship measured worse.
//! - **Citizens lean on Production** ([`AdvancedAi::production_first_citizens`]),
//!   mildly: twice the lean gained nothing.
//!
//! When the opening closes the seat turns to Science
//! ([`AdvancedAi::production_first_names_its_victory`]), the victory that
//! Production buys most directly, unless a lane was assigned to it or it opened
//! on Religion, Culture or Diplomacy (`adaptive-early-victory`). Its queues
//! still go by payback, with Science and Culture counted double; Builders,
//! citizens and research go back to the shared controller.
//!
//! **A seat assigned Diplomacy does not play it**
//! ([`AdvancedAi::production_first_stands_aside`]). Its queues and research
//! went ahead of the Statue of Liberty's Harbor, and the seat won 203 of 432
//! simulated Deity games with this rule and 247 of the same games without it.
//!
//! **ProdMaxxer plays it as a plan of its own**
//! ([`AdvancedAi::play_industry_first`]). The gene is in the default genome, and
//! there a seat with no assigned lane opens on a race on turn 1 and keeps it, so
//! industry is only how it gets there. ProdMaxxer opens on no race: it builds
//! until the opening closes and names its victory then: on turn 120 Online, or on
//! turn 75 above Prince among several rivals (a live seat at a large table
//! without Barbarians alone). With two, three, four or six
//! civilizations it may name one at turn 75 and play for it beside the industry:
//! the one that decides a duel, Diplomacy among three, four or six with every
//! victory open, or Culture among four at Prince
//! ([`AdvancedAi::industry_feeds`]). Its queues and citizens then stay with the
//! industry to the end of the game.
//!
//! What it measured, and what was tried and dropped, is in
//! `docs/PRODUCTION_FIRST.md`; `production_curve` is the instrument.

use super::*;
pub(super) use crews::Job;
use returns::Works;

mod crews;
mod returns;
#[cfg(test)]
mod tests;
mod zone_layout;

/// The share of a game's clock the opening lasts: turn 120 of an Online game.
/// ProdMaxxer's may be shorter ([`AdvancedAi::production_first_share`]).
const OPENING_SHARE: f64 = 0.48;
/// The share of the clock, turn 50 of an Online game, during which Science and
/// Culture count at [`EARLY_LEARNING`] rather than [`returns::LEARNING`].
const EARLY_SHARE: f64 = 0.2;
/// A point of Science or Culture in Production while the cities are few: a
/// Campus ahead of them costs a Settler.
const EARLY_LEARNING: f64 = 0.3;
/// The same once the seat has turned to Science, which wins on both.
const LATE_LEARNING: f64 = 1.2;
/// Extra appetite for Production in every city's citizen governor.
const CITIZENS_LEAN: f64 = 0.4;
/// The longest payback a queue takes, in turns at Standard costs.
const QUEUE_PAYBACK: f64 = 80.0;
/// The longest payback a Builder takes, in turns at Standard costs.
const BUILDER_PAYBACK: f64 = 40.0;
/// What the opening studies, in order, once Construction is in.
const RESEARCH: [&str; 3] = ["apprenticeship", "education", "industrialization"];
/// Turns after a hit on a city during which its queue is its defenders'.
const ATTACK_MEMORY: u32 = 4;

/// The share of the clock, turn 75 Online, from which ProdMaxxer may play for a
/// victory beside the rest of its opening.
const BESIDE_SHARE: f64 = 0.3;

/// The highest difficulty, Emperor, at which ProdMaxxer names Diplomacy.
const INDUSTRY_CONGRESS_ORDER: usize = 5;

/// What ProdMaxxer turns its industry on, the first the lobby allows. Science
/// is what Production buys most directly. A Prophet is long gone by then.
const LATE_VICTORIES: [VictoryTarget; 4] = [
    VictoryTarget::Science,
    VictoryTarget::Culture,
    VictoryTarget::Diplomacy,
    VictoryTarget::Score,
];

impl AdvancedAi {
    /// Play ProdMaxxer's plan: industry through the opening with no race
    /// chosen, then a victory. A plan rather than a gene, so a genome drawn or
    /// flipped around it still says truly which genes the seat carries.
    pub fn play_industry_first(&mut self) {
        self.plays_industry_first = true;
    }

    /// Whether this seat grows its industry first, by the gene or by the plan.
    fn grows_industry_first(&self) -> bool {
        self.production_first || self.plays_industry_first
    }

    /// The share of the clock behind a seat that plays this opening, or `None`
    /// for one that does not.
    fn production_first_elapsed(&self, g: &Game) -> Option<f64> {
        if self.production_first_stands_aside() {
            return None;
        }
        let clock = g.max_turns.min(g.game_speed.turn_limit());
        (self.grows_industry_first() && !g.is_arena() && !self.base.minor && !self.base.barb)
            .then(|| f64::from(g.turn) / f64::from(clock.max(1)))
    }

    /// Whether this seat was assigned Diplomacy. It wins on the Statue of
    /// Liberty's points, and the opening brought the Statue's Harbor at a
    /// median of turn 123 where it had been turn 97 (Deity, Online, 432 paired
    /// games of 2026-12-23). A seat that chose Diplomacy for itself keeps the
    /// opening: it won 66 of 199 games with it and 60 of 181 without (Prince
    /// to Deity, 2026-12-24). ProdMaxxer names Diplomacy itself and is never
    /// assigned it.
    fn production_first_stands_aside(&self) -> bool {
        self.victory_target == Some(VictoryTarget::Diplomacy)
            && !self.chose_its_lane
            && !self.plays_industry_first
    }

    /// The share of the clock this seat's opening lasts. Above Prince a race is
    /// over sooner: at Immortal half the Science victories came by turn 127, where
    /// ProdMaxxer turned to Science on turn 120. Among several rivals there its
    /// opening closes on turn 75, unless it plays for another victory beside it
    /// ([`Self::industry_feeds`]). From King to Deity it won 175 of 1,200 games so
    /// and 96 on the same maps at turn 120. With Science named on turn 75 and the
    /// citizens still on Production it won 143 (`docs/PRODUCTION_FIRST.md`).
    ///
    /// A live seat does so at a large table without Barbarians alone, the filmed
    /// one of ten: 49 of 1,444 seats won so and 30 of 1,436 at turn 120, with
    /// every seat bound by the live rules.
    fn production_first_share(&self, g: &Game, pid: usize) -> f64 {
        if self.industry_closes_sooner(g, pid) {
            BESIDE_SHARE
        } else {
            OPENING_SHARE
        }
    }

    /// Whether ProdMaxxer's opening closes on turn 75; see
    /// [`Self::production_first_share`].
    fn industry_closes_sooner(&self, g: &Game, pid: usize) -> bool {
        self.plays_industry_first
            && !Self::on_level_terms(g)
            && (!self.plays_as_a_live_seat(g, pid) || self.large_no_barbarians_planning_game(g))
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
            && self.industry_feeds(g, pid).is_none()
    }

    /// `industry-races-from-the-start`: at a large table without Barbarians, above
    /// Prince, ProdMaxxer names its victory on turn 1, while its industry goes on to
    /// turn 75 as before.
    ///
    /// The default genome's seats play this opening too, and name Science on turn 1
    /// (`adaptive-early-victory`). ProdMaxxer named nothing until turn 75, and until
    /// then every rule that asks for a victory target stood aside. On 352 maps of the
    /// filmed table of ten it made 67 Production on turn 50 and 315 on turn 100 where
    /// JackOfAllTrades made 75 and 391, and won 3.9 of 100 seats to Jack's 8.8.
    fn industry_races_from_turn_one(&self, g: &Game, pid: usize) -> bool {
        self.industry_races_from_the_start
            && self.large_no_barbarians_planning_game(g)
            && self.industry_closes_sooner(g, pid)
    }

    /// Whether the opening is still being played.
    pub(super) fn production_first_open(&self, g: &Game, pid: usize) -> bool {
        self.production_first_elapsed(g)
            .is_some_and(|gone| gone < self.production_first_share(g, pid))
    }

    /// What the queue claim counts a point of Science or Culture at, or `None`
    /// when queues are the ordinary governor's. The claim outlives the opening
    /// in a seat that has turned to Science, and in ProdMaxxer on the victory
    /// it named at turn 75.
    fn production_first_learning(&self, g: &Game, pid: usize) -> Option<f64> {
        match self.production_first_elapsed(g)? {
            gone if gone < EARLY_SHARE => Some(EARLY_LEARNING),
            gone if gone < self.production_first_share(g, pid) => Some(returns::LEARNING),
            _ => (self.victory_target == Some(VictoryTarget::Science)
                || self.industry_outlives_the_opening(g, pid))
            .then_some(LATE_LEARNING),
        }
    }

    /// Lean every city's citizens on Production while the opening lasts, and
    /// give them back to the ordinary governor when it closes. ProdMaxxer keeps
    /// the lean on a victory it named at turn 75.
    pub(super) fn production_first_citizens(&self, g: &mut Game, pid: usize) {
        if !self.grows_industry_first() {
            return;
        }
        let mut lean = crate::game::CityDirective::default();
        lean.emphasis.production = CITIZENS_LEAN;
        let want: std::collections::BTreeMap<_, _> =
            if self.production_first_open(g, pid) || self.industry_outlives_the_opening(g, pid) {
                g.player_city_ids(pid)
                    .into_iter()
                    .map(|cid| (cid, lean))
                    .collect()
            } else {
                Default::default()
            };
        if g.players[pid].city_directives != want {
            g.players[pid].city_directives = want;
            g.board_written();
        }
    }

    /// The technology the opening studies toward, or `None` where the
    /// ordinary order stands.
    pub(super) fn production_first_tech_goal(&self, g: &Game, pid: usize) -> Option<Name> {
        let techs = &g.players[pid].techs;
        if !self.production_first_open(g, pid) || !techs.contains(&crate::name!("construction")) {
            return None;
        }
        RESEARCH
            .into_iter()
            .map(Name::new)
            .find(|tech| !techs.contains(tech))
    }

    /// The victory ProdMaxxer has begun on while its industry goes on, or `None`
    /// where it waits for turn 120 and Science. On the same maps:
    /// - In a duel the victory a stalled conquest takes there
    ///   ([`Self::stalled_duel_lane`]): at Prince it won 63 of 108 duels this way, 58
    ///   of 98 when it gave the industry back on turn 75, and 9 of 87 by Science.
    /// - Diplomacy where the World Congress is won first
    ///   ([`Self::industry_feeds_the_congress`]).
    /// - Else, among four civilizations at Prince, Culture: 76 of 300 won against 15
    ///   for Science, and with Diplomacy closed 62 against 36. Among three with
    ///   Diplomacy closed it won 82 and Science 75, among six 35 of 250 and 45, so
    ///   those tables wait.
    ///
    /// Turning to Culture on turn 120 comes too late, with hardly a Theater Square
    /// by then. Not on a live Civilization VI board, nor for a bench seat told to
    /// play as on one.
    fn industry_feeds(&self, g: &Game, pid: usize) -> Option<VictoryTarget> {
        if !self.plays_industry_first
            || self.plays_as_a_live_seat(g, pid)
            || !self
                .production_first_elapsed(g)
                .is_some_and(|gone| gone >= BESIDE_SHARE)
        {
            return None;
        }
        if Self::rivals_without_teams(g, pid) == Some(1) {
            return self.stalled_duel_lane(g, pid);
        }
        if self.industry_feeds_the_congress(g, pid) {
            return Some(VictoryTarget::Diplomacy);
        }
        (Self::rivals_without_teams(g, pid) == Some(3)
            && Self::on_level_terms(g)
            && g.victory_conditions.culture)
            .then_some(VictoryTarget::Culture)
    }

    /// Whether ProdMaxxer names Diplomacy, with every victory open. Its leader
    /// bids all the Favor it can spare (#10525), so the World Congress is won
    /// first at these tables:
    /// - three civilizations up to Emperor: at Prince 133 of 300 won against 41 for
    ///   Science, at King 208 of 600 against 124, at Emperor 109 of 300 against 61.
    ///   At Immortal it gained nothing.
    /// - four above Prince, up to Emperor: at King 91 of 300 against 31, at Emperor
    ///   57 of 300 against 32. On level terms Domination seats leave for Diplomacy too
    ///   ([`Self::a_race_given_up_goes_to_diplomacy`]), as Science seats did then,
    ///   and there it won no more than Culture.
    /// - six on level terms: at Prince 50 of 300 against 18 for Science. Culture won
    ///   31 where Diplomacy won 50, on 299 of those maps. Five were not measured.
    ///
    /// Prince was measured, the levels below it were not.
    fn industry_feeds_the_congress(&self, g: &Game, pid: usize) -> bool {
        let rules = &g.victory_conditions;
        rules.diplomatic
            && rules.religious
            && rules.culture
            && g.difficulty_spec().order <= INDUSTRY_CONGRESS_ORDER
            && match Self::rivals_without_teams(g, pid) {
                Some(2) => true,
                Some(3) => !Self::on_level_terms(g),
                Some(5) => Self::on_level_terms(g),
                _ => false,
            }
    }

    /// Whether ProdMaxxer plays for that victory, so that its queues and citizens
    /// stay with the industry to the end of the game: 98 of 437 seats on Culture
    /// won with this and 73 of 480 that gave both back on turn 120, on the main it
    /// was first measured on.
    fn industry_outlives_the_opening(&self, g: &Game, pid: usize) -> bool {
        self.victory_target.is_some() && self.victory_target == self.industry_feeds(g, pid)
    }

    /// The victory a seat's industry turns to: Science, or for ProdMaxxer, which
    /// opened on no race to fall back on, the first victory the lobby allows.
    fn production_first_victory(&self, g: &Game) -> Option<VictoryTarget> {
        let choices = if self.plays_industry_first {
            &LATE_VICTORIES[..]
        } else {
            &LATE_VICTORIES[..1]
        };
        choices
            .iter()
            .copied()
            .find(|victory| g.victory_conditions.is_enabled(victory.as_str()))
    }

    /// The opening is over: a seat with no lane yet turns to Science. An
    /// assigned lane and a counter-campaign are left alone, and so is the lane
    /// a seat opened on: with six players at Prince and Diplomacy closed,
    /// seats that kept Religion or Culture won 33 of 118 games and seats that
    /// turned 9 of 60; with every victory open, seats that kept Diplomacy won
    /// 47 of 244 and seats that turned 18 of 253.
    pub(super) fn production_first_names_its_victory(&mut self, g: &Game, pid: usize) {
        let named = self.industry_feeds(g, pid);
        if !self.grows_industry_first()
            || (self.production_first_open(g, pid)
                && named.is_none()
                && !self.industry_races_from_turn_one(g, pid))
            || self.base.minor
            || self.base.barb
            || (self.victory_target.is_some() && !self.chose_its_lane)
            || matches!(
                self.victory_target,
                Some(VictoryTarget::Religion | VictoryTarget::Culture | VictoryTarget::Diplomacy)
            )
            || self.forced_target_player.is_some()
            || g.is_arena()
        {
            return;
        }
        let Some(victory) = named.or_else(|| self.production_first_victory(g)) else {
            return;
        };
        self.chose_its_lane = false;
        if self.victory_target != Some(victory) {
            think!(self.journal(), Strategy, Strategy, "Turning the industry on {}", victory.as_str();
                   "production-first: named on turn {}", g.turn);
            self.retarget(victory);
        }
    }

    /// Train a Builder when the bare tiles citizens already work would pay it
    /// back in time: one a turn, in the city that trains it soonest. Asked
    /// before the Settler claims, which costs no cities now that a Builder's
    /// charges are not walked away.
    pub(super) fn claim_production_first_builder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.production_first_open(g, pid) {
            return;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let choice = {
            let _memo = g.query_memo();
            // The charges in hand and in training take the best tiles.
            let covered = BasicAi::builder_charge_cover(g, pid).max(0) as usize;
            let charges = g.builder_charges(pid).max(1) as usize;
            let gain: f64 = returns::builder_jobs(g, pid)
                .into_iter()
                .skip(covered)
                .take(charges)
                .sum();
            let limit = g.game_speed.scale(BUILDER_PAYBACK);
            g.player_city_ids(pid)
                .into_iter()
                .filter(|cid| gain > 0.0 && Self::production_first_city_free(g, *cid, plan))
                .filter(|cid| g.can_produce(pid, *cid, &builder))
                .filter_map(|cid| {
                    let cost = g.item_remaining_cost_for_city(pid, cid, &builder);
                    let turns = self.production_build_turns(g, pid, cid, &builder);
                    (cost / gain + turns <= limit).then_some((turns, cid))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        };
        if let Some((_, city)) = choice {
            let _ = g.apply(
                pid,
                &Action::Produce {
                    city,
                    item: builder,
                },
            );
        }
    }

    /// Every safe city with an empty queue builds what pays for itself
    /// soonest.
    pub(super) fn claim_production_first_queues(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some(learning) = self.production_first_learning(g, pid) else {
            return;
        };
        for city in g.player_city_ids(pid) {
            if !Self::production_first_city_free(g, city, plan) {
                continue;
            }
            if let Some(item) = Self::production_first_choice(g, pid, city, learning) {
                let _ = g.apply(pid, &Action::Produce { city, item });
            }
        }
    }

    /// The build in `cid` with the shortest payback inside [`QUEUE_PAYBACK`].
    fn production_first_choice(g: &Game, pid: usize, cid: u32, learning: f64) -> Option<Item> {
        let _memo = g.query_memo();
        let works = Works::read(g, pid, learning);
        let made = g.city_yields(cid).production;
        let limit = g.game_speed.scale(QUEUE_PAYBACK);
        g.producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| {
                let payback = returns::item_return(g, pid, cid, &item, &works)?.payback(made);
                (payback <= limit).then_some((payback, item))
            })
            // The list's own order breaks a tie.
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item)| item)
    }

    /// A city with an empty queue and no fight on its hands.
    fn production_first_city_free(g: &Game, cid: u32, plan: &StrategicPlan) -> bool {
        let city = &g.cities[&cid];
        city.queue.is_empty()
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= ATTACK_MEMORY)
    }
}
