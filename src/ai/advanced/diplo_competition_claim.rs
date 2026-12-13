//! `diplo-seat-claims-the-competition`: a seat assigned the Diplomatic lane
//! keeps one scored competition's project in production while the
//! competition runs.
//!
//! **Why (live Deity Rome, 6-player Continents, Online, 2026-11-13).** First
//! place in a scored competition pays Diplomatic Victory points: two for an
//! Aid Request, one for the World Games or the International Space Station
//! (`Game::competition_victory_points`). The day's Diplomatic seats ended on
//! 11, 16, 17, 19 and 16 of twenty.
//! - The seat only became a member of these competitions today (the World
//!   Congress vote is the join, and the tracker's type was exported as a row
//!   number; control-mod fixes #5285 and #5288). The first World Games it was
//!   in, `civvis-20261113T204218Z`, ended with one rival on 60 points and
//!   every other member on 0. One Training Athletes project is 50.
//! - In `211246Z` the seat was the ONLY member of an Aid Request from t120.
//!   One Send Aid project is 200. For eleven turns the planner named the
//!   project as two cities' next item (`produce_next PROJECT_SEND_AID`, 30
//!   hints) and no city ever built it: under `lane-delegates-production-2`
//!   an assigned lane's routine queues belong to the baseline governor,
//!   which took a Builder, a Trebuchet, an Ironclad and a Harbor instead.
//!   `host_competition_score_value`, the only place the competition is
//!   priced, is not what fills the queue. It is the Statue of Liberty's
//!   story again (`diplo_wonder_claim.rs`), so it gets the same answer.
//!
//! **What the gene does.** For an assigned Diplomatic seat that has not lost
//! its lane, with no competition project already at the head of any of its
//! queues: the unthreatened city that can finish one before its competition
//! ends (the most first-place points, then the soonest finish, then the most
//! Production; `diplo_wonder_claim::diplo_wonder_ranks_before`) claims it:
//! an idle queue, or one over a head the wonder claim's own rule lets wait
//! and that no other claim holds, the Diplomatic-point wonder and the
//! Statue's Harbor among them. The project is repeatable, so the claim is
//! made again when it completes: one city, for as long as the competition
//! runs. The strategic governor's rescoring leaves the claimed project alone
//! ([`AdvancedAi::diplo_competition_holds`]).
//!
//! Only the three projects that cost nothing but Production: Send Aid,
//! Training Athletes, Training Astronauts. The Climate Accords are scored by
//! decommissioning our own power plants and are left to the routine queue.
//!
//! Off, or for a seat not assigned Diplomacy, nothing changes. Grep the
//! journal for `diplo-seat-claims-the-competition:`.
//!
//! **`racer-seat-claims-the-competition`: the seat that actually races the
//! Congress.** T11 Lv 8, 2026-12-04/05: all fifteen Deity seats in a game
//! with the Diplomatic victory on were assigned Science (13) or Religion (2),
//! racing the Congress (`science-seat-races-the-congress`), so the claim
//! above never acted in one of them, though the gene was in seven of their
//! genomes. Their Diplomatic points are their wins (Diplomatic 4 of 4 wins),
//! and the losses ended 2-4 short: `010743Z` 18 at t163 with an Aid Request
//! two Send Aid projects from first place (+2) at t103 and a World Games one
//! project from it (+1); `163641Z` 16 at t179 with an Aid Request four
//! projects away (+2) and a World Games two away (+1); `221804Z` 16 with a
//! World Games three away. One project is 100 Production at this speed.
//!
//! With the gene, and only while the game's Diplomatic victory is on, a seat
//! assigned Science, Culture or Religion makes the same claim, under two more
//! conditions so the lane keeps its Production when the points are already
//! ours or out of reach: the seat is behind in that competition, or no member
//! has scored (`HostCompetition::ours < leader`, the leader counting us),
//! and the projects that take first place can all be finished before the
//! competition ends. Losing the lane does not stop it: a lost Science race is
//! when the seat most needs the points. Grep the journal for
//! `racer-seat-claims-the-competition:`.
//!
//! **`handed-lane-keeps-the-competition`: the racer keeps its claim when it
//! is handed the Diplomatic lane.** `diplomatic-lead-takes-the-lane` retargets
//! a Science, Culture or Religious seat that leads the Congress to Diplomacy
//! for good, and from that turn the claim reads the Diplomatic seat's gene
//! above, which is off. Live 2026-12-11..13, 18 games had the handover: 11
//! made competition claims before it and none made one after it, over the 9
//! to 74 turns each game ran on. Four of the 18 were lost to a rival's
//! Science victory still short of twenty: `civvis-t12-20261213T072004Z`
//! (Immortal, handed over t119) on 19, `civvis-t12-20261212T200228Z`
//! (Emperor, t139; it claimed Send Aid at t89) on 16,
//! `civvis-t12-20261212T172554Z` (Deity, t153) on 16 and
//! `civvis-t11-20261211T210627Z` (Immortal, t159) on 18. Arming the
//! Diplomatic seat's gene instead was screened on the live genome (24 games,
//! seed 99392900): win +11.0 pp (z +1.17), but techs at the Standard-turn-150
//! mark -1.38 (z -2.12), because an assigned Diplomatic seat claims every
//! competition from the first one (PR #7322, closed).
//!
//! With the gene, and with `racer-seat-claims-the-competition` on, a seat
//! that `diplomatic-lead-takes-the-lane` handed the Diplomatic lane
//! ([`AdvancedAi::took_the_diplomatic_lane`]) makes the racer's claim under
//! the racer's rule: a competition it trails and can still win. An assigned
//! Diplomatic seat is untouched. Off, nothing changes. Grep the journal for
//! `handed-lane-keeps-the-competition:`.

use super::*;

/// The fewest cities a seat holds before one of them is lent to a
/// competition (the wonder claim's own floor).
pub(super) const DIPLO_COMPETITION_MIN_CITIES: usize = 3;

/// The competition projects the claim takes: Production in, score out, and
/// nothing of ours given up.
const DIPLO_COMPETITION_PROJECTS: [&str; 3] = ["send_aid", "train_athletes", "train_astronauts"];

/// Whether `item` is one of the claim's competition projects.
fn competition_project(item: &Item) -> bool {
    matches!(item, Item::Project { project }
        if DIPLO_COMPETITION_PROJECTS.contains(&project.as_str()))
}

impl AdvancedAi {
    /// Whether the gene acts for this seat this turn: an assigned Diplomatic
    /// seat that has not lost its lane, or (`racer-seat-claims-the-competition`)
    /// a Science, Culture or Religious seat in a game whose Diplomatic victory
    /// is on, or (`handed-lane-keeps-the-competition`) such a seat handed the
    /// Diplomatic lane.
    fn diplo_competition_claim_on(&self, g: &Game) -> bool {
        self.competition_claim_races(g).is_some()
    }

    /// How the claim acts for this seat this turn: `Some(false)` takes every
    /// competition (`diplo-seat-claims-the-competition`), `Some(true)` only
    /// one the seat trails and can still win (the racer's rule), `None` not
    /// at all.
    fn competition_claim_races(&self, g: &Game) -> Option<bool> {
        match self.active_victory_target(g) {
            Some(VictoryTarget::Diplomacy) => {
                if self.diplo_seat_claims_the_competition && !self.lane_lost {
                    Some(false)
                } else {
                    self.handed_lane_competition_on(g).then_some(true)
                }
            }
            Some(VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Religion) => {
                self.racer_competition_claim_on(g).then_some(true)
            }
            _ => None,
        }
    }

    /// `racer-seat-claims-the-competition`: the gene is on and the game's
    /// Diplomatic victory can be won.
    fn racer_competition_claim_on(&self, g: &Game) -> bool {
        self.racer_seat_claims_the_competition && g.victory_conditions.diplomatic
    }

    /// `handed-lane-keeps-the-competition`: the gene is on, the racer's claim
    /// is on, and `diplomatic-lead-takes-the-lane` handed this seat the
    /// Diplomatic lane.
    fn handed_lane_competition_on(&self, g: &Game) -> bool {
        self.handed_lane_keeps_the_competition
            && self.took_the_diplomatic_lane
            && self.racer_competition_claim_on(g)
    }

    /// `racer-seat-claims-the-competition`: whether a racer seat takes this
    /// competition: behind in it (or no member has scored), with the projects
    /// that take first place all finishable in the turns it has left.
    fn racer_competition_open(
        competition: &crate::game::HostCompetition,
        per_project: f64,
        turns_each: f64,
        left: f64,
    ) -> bool {
        if per_project <= 0.0 || !turns_each.is_finite() {
            return false;
        }
        let behind = competition.ours < competition.leader || competition.leader <= 0.0;
        let projects =
            ((competition.leader - competition.ours).max(0.0) / per_project).floor() + 1.0;
        behind && projects * turns_each.max(1.0) <= left
    }

    /// The competition project `cid` would claim: the item, the points first
    /// place in its competition pays, and its build turns. `None` with the
    /// gene off, for another target, a threatened or struck city, a seat of
    /// fewer than [`DIPLO_COMPETITION_MIN_CITIES`], or no project it can
    /// finish before its competition ends.
    pub(super) fn diplo_competition_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64, f64)> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.diplo_competition_claim_on(g) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || g.player_city_ids(pid).len() < DIPLO_COMPETITION_MIN_CITIES
        {
            return None;
        }
        let production = g.city_yields(cid).production.max(0.5);
        let racer = self.competition_claim_races(g) == Some(true);
        g.producible_items(pid, cid)
            .into_iter()
            .filter(competition_project)
            .filter_map(|item| {
                let Item::Project { project } = &item else {
                    return None;
                };
                let spec = g.rules.projects.get(project)?;
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let remaining = g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item);
                    remaining.max(0.0) / production
                });
                // `racer-seat-claims-the-competition`: a racer seat takes only
                // a competition it trails and can still win.
                let racer = racer.then(|| {
                    let cost = g.item_cost_for_city(pid, cid, &item);
                    (cost / production).ceil()
                });
                // The competition it serves that pays the most, with the
                // turns that one has left.
                let (points, left) = spec
                    .host_competition_kinds()
                    .filter_map(|kind| {
                        let competition = g.host_competition(pid, kind)?;
                        let points = Game::competition_victory_points(kind) as f64;
                        let left = competition.ends.saturating_sub(g.turn) as f64;
                        let open = racer.is_none_or(|turns_each| {
                            Self::racer_competition_open(
                                &competition,
                                spec.competition_score,
                                turns_each,
                                left,
                            )
                        });
                        (points > 0.0 && open).then_some((points, left))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))?;
                (turns.is_finite() && turns <= left).then_some((item, points, turns))
            })
            .max_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| b.2.total_cmp(&a.2))
                    .then_with(|| format!("{:?}", b.0).cmp(&format!("{:?}", a.0)))
            })
    }

    /// Whether `item` at the head of `cid` is a competition project this gene
    /// would keep: still legal (its competition still runs), in an
    /// unthreatened city of ours.
    pub(super) fn diplo_competition_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.diplo_competition_claim_on(g) || !competition_project(item) {
            return false;
        }
        g.cities
            .get(&cid)
            .is_some_and(|city| city.owner == pid && plan.threatened_city != Some(cid))
            && g.can_produce(pid, cid, item)
    }

    /// See the module: one competition project in production, in the city
    /// that finishes it soonest. Exact no-op with the gene off or for another
    /// target.
    pub(super) fn claim_diplo_competition(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.diplo_competition_claim_on(g) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.first().is_some_and(competition_project))
        {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let mut best: Option<(f64, f64, f64, u32, Item)> = None;
        for cid in city_ids {
            let Some((item, points, turns)) = self.diplo_competition_item(g, pid, cid, plan) else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if self.early_settler_floor_holds(g, pid, cid, plan)
                    || self.bound_granary_holds(g, pid, cid, plan, head)
                    || self.capital_monument_holds(g, pid, cid, plan, head)
                    || self.deterrence_unit_holds(g, pid, head)
                    || self.idle_route_trader_holds(g, pid, cid, plan, head)
                    || self.backlog_builder_holds(g, pid, cid, plan, head)
                    || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                    || self.diplo_wonder_holds(g, pid, cid, plan, head)
                    || self.statue_harbor_holds(g, pid, cid, plan, head)
                    || Self::queued_wall_breaker(g, head)
                    || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
                {
                    continue;
                }
            }
            let production = g.city_yields(cid).production;
            if best
                .as_ref()
                .is_none_or(|(old_points, old_production, old_turns, old_city, _)| {
                    super::diplo_wonder_claim::diplo_wonder_ranks_before(
                        (points, turns, production, cid),
                        (*old_points, *old_turns, *old_production, *old_city),
                    )
                })
            {
                best = Some((points, production, turns, cid, item));
            }
        }
        let Some((points, production, turns, cid, item)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                   "{name} claims {} for the competition", Self::plain_item(&item);
                   "{}: first place pays {points:.0} of the twenty points, \
                    {production:.0} Production, {turns:.1} turns, ahead of {}",
                   match (self.active_victory_target(g), self.competition_claim_races(g)) {
                       (Some(VictoryTarget::Diplomacy), Some(false)) => {
                           "diplo-seat-claims-the-competition"
                       }
                       (Some(VictoryTarget::Diplomacy), _) => "handed-lane-keeps-the-competition",
                       _ => "racer-seat-claims-the-competition",
                   },
                   head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                       "{} (it keeps its progress)", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
