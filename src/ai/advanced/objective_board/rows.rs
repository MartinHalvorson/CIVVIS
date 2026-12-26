//! What the board asks for this turn: every row, and the order they stand in.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

mod defend;
mod field;
mod recon;
mod siege;

pub(in crate::ai::advanced) use siege::breaker_guns_wanted;

/// What every kind of row is written from.
struct Survey<'a> {
    g: &'a Game,
    pid: usize,
    plan: &'a StrategicPlan,
    visible: &'a TileBits,
    /// The units the board may send.
    pool: &'a [u32],
    cities: Vec<(u32, Pos)>,
    /// The district the plan's lane is built on.
    lane: Option<&'static str>,
}

impl Survey<'_> {
    fn near_a_city(&self, at: Pos, radius: i32) -> bool {
        self.cities
            .iter()
            .any(|(_, pos)| self.g.wdist(*pos, at) <= radius)
    }

    /// A city's worth to a row, never under a citizen's.
    fn city_value(&self, cid: u32) -> f64 {
        city_value(self.g, cid, self.lane).max(POP_VALUE)
    }
}

impl AdvancedAi {
    /// The board's rows in the order the army serves them.
    pub(super) fn ranked_rows(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        visible: &TileBits,
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
    ) -> Vec<Objective> {
        let robot_threatened_capital = self.native_duel_robot_pressure(g, pid, visible);
        let siege_pair = self.native_capital_siege_pair(g, pid, visible);
        let screened_capital = robot_threatened_capital.or(siege_pair);
        let mut rows = self.board_rows(g, pid, plan, visible, pool, screened_capital);
        Self::rank_rows(g, &mut rows, facts);
        // `safe-capital-yields-the-falling-city`: after the capital's
        // promotion, before the native screens (which still put a capital
        // they see threatened first). A no-op with the gene off.
        self.safe_capital_yields_the_falling_city(g, pid, &mut rows);
        self.native_duel_robot_screen_first(robot_threatened_capital, &mut rows);
        self.native_siege_pair_screen_first(siege_pair, &mut rows);
        // `duel-capital-keeps-the-guard`: last, so the duel's one deciding
        // city leads the board. A no-op with the gene off.
        let duel_guard = self.duel_capital_guard(g, pid);
        self.duel_capital_guard_first(g, pid, duel_guard, &mut rows);
        rows
    }

    /// Every row of the board this turn, unranked.
    pub(super) fn board_rows(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        visible: &TileBits,
        pool: &[u32],
        screened_capital: Option<u32>,
    ) -> Vec<Objective> {
        let survey = Survey {
            g,
            pid,
            plan,
            visible,
            pool,
            cities: g
                .player_city_ids(pid)
                .into_iter()
                .map(|cid| (cid, g.cities[&cid].pos))
                .collect(),
            lane: lane_district(plan.strategy),
        };
        let arena = g.is_arena();
        self.note_city_health(&survey);
        let mut rows = self.defend_rows(&survey, screened_capital);
        let (sieges, stood_down) = self.siege_rows(&survey);
        rows.extend(sieges);
        if arena {
            rows.extend(siege::flag_row(&survey));
        }
        let destroy = self.destroy_rows(&survey, &rows, &stood_down);
        rows.extend(destroy);
        if !arena {
            rows.extend(self.camp_rows(&survey));
        }
        rows.extend(self.escort_rows(&survey));
        if !arena {
            rows.extend(self.deter_row(&survey));
            rows.extend(recon::sector_rows(&survey));
            rows.extend(self.capital_hunt_row(&survey));
        }
        rows
    }

    /// Escort: every settler and builder outside our borders.
    fn escort_rows(&self, survey: &Survey) -> Vec<Objective> {
        let &Survey {
            g, pid, visible, ..
        } = survey;
        let ours = g.player_unit_ids(pid);
        let mut rows = Vec::new();
        for uid in &ours {
            let unit = &g.units[uid];
            let settler = unit.kind == "settler";
            if !(settler || unit.kind == "builder") || inside_borders(g, pid, unit.pos) {
                continue;
            }
            let premium = if settler { SETTLER_PREMIUM } else { 0.0 };
            let value = g.rules.units[unit.kind].cost + premium;
            let hostile =
                self.hostile_strength_near(g, pid, unit.pos, THREAT_RELIEF_RADIUS, visible) > 0.0;
            let nearest =
                self.nearest_barbarian_distance(g, pid, unit.pos, THREAT_RELIEF_RADIUS + 2);
            // A guard already bound to the settler serves the row.
            let guarded = ours.iter().any(|guard| {
                g.units[guard].linked_to == Some(*uid)
                    && g.rules.units[g.units[guard].kind].class == "military"
            });
            let embarked = g.is_embarked(unit);
            rows.push(Objective {
                requirement: ForceNeed {
                    melee: usize::from(!guarded),
                    ranged: usize::from(hostile),
                    ..ForceNeed::default()
                },
                deadline: (nearest < i32::MAX).then(|| turns_to_close(nearest).max(1)),
                land: !embarked,
                sea: embarked,
                ..Objective::new(
                    ObjectiveKind::Escort,
                    ObjectiveKey::Escort(*uid),
                    unit.pos,
                    value,
                    crate::reasoning::plain(&unit.kind),
                )
            });
        }
        rows
    }

    /// Deter: the strongest bordering major, while we are the weaker.
    fn deter_row(&self, survey: &Survey) -> Option<Objective> {
        let contact = self.deter_contact(survey)?;
        let city = survey.g.cities.get(&contact)?;
        Some(Objective::new(
            ObjectiveKind::Deter,
            ObjectiveKey::Deter(contact),
            city.pos,
            DETER_SHARE * survey.city_value(contact),
            city.name.clone(),
        ))
    }

    /// Our city nearest the strongest bordering major, at peace with every
    /// major and while our power is under [`DETER_POWER_RATIO`] of theirs.
    fn deter_contact(&self, survey: &Survey) -> Option<u32> {
        let &Survey { g, pid, .. } = survey;
        if survey.cities.is_empty() || g.at_war_with_a_major(pid) {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let (theirs, contact) = g
            .cities
            .values()
            .filter(|city| {
                let owner = city.owner;
                owner != pid
                    && g.players[owner].alive
                    && g.players[owner].is_major()
                    && !g.same_team(pid, owner)
                    && g.has_met(pid, owner)
            })
            .filter_map(|city| {
                let (distance, contact) = survey
                    .cities
                    .iter()
                    .map(|(cid, pos)| (g.wdist(*pos, city.pos), *cid))
                    .min()?;
                (distance <= BORDER_PARITY_CONTACT_RADIUS)
                    .then(|| (g.military_power(city.owner), contact))
            })
            .reduce(|best, next| if next.0 > best.0 { next } else { best })?;
        (ours < DETER_POWER_RATIO * theirs).then_some(contact)
    }

    /// `find-the-capital`: the hunt for an unseen rival capital a
    /// Domination plan needs, once that rival's ground is open to us;
    /// `denial-charts-the-racer`: the same hunt in the leading Science
    /// rival's ground for its unseen cities.
    fn capital_hunt_row(&self, survey: &Survey) -> Option<Objective> {
        if !(self.find_the_capital
            || self.denial_charts_the_racer
            || self.duel_scout_charts_the_rival)
        {
            return None;
        }
        let row = self.find_capital_row(survey.g, survey.pid)?;
        if let ObjectiveKey::SpotCapital(_, spotter) = row.key {
            think!(self.journal(), Military, Detail,
                "Regaining {}", row.label;
                "the last known capital is in fog; unit #{spotter} can reach a lookout at {:?}", row.at; row.at);
        } else {
            think!(self.journal(), Military, Detail,
                "Hunting {}", row.label;
                "Domination needs that original capital, or the Science racer's cities, and they have never been seen; the nearest fog in the middle of their known ground is at {:?}", row.at; row.at);
        }
        Some(row)
    }

    /// Rank the rows: value over deadline, an urgent Defend above every
    /// offensive row, and no row above one it depends on.
    fn rank_rows(g: &Game, rows: &mut Vec<Objective>, facts: &BTreeMap<u32, UnitFacts>) {
        // A Defend is urgent when its deadline is inside the relief time of
        // the nearest body that is not already within reach of the city.
        for row in rows.iter_mut() {
            if row.kind != ObjectiveKind::Defend {
                continue;
            }
            let Some(deadline) = row.deadline else {
                continue;
            };
            let relief = facts
                .values()
                .filter(|unit| g.wdist(unit.pos, row.at) > THREAT_RELIEF_RADIUS)
                .map(|unit| unit.travel_turns(g, row.at, THREAT_RELIEF_RADIUS))
                .min()
                .unwrap_or(u32::MAX);
            // `capital-defense-holds` marks a capital under attack urgent at
            // the row's creation; every other row is built not urgent.
            row.urgent = row.urgent || deadline <= relief;
        }
        Self::order_board_rows(rows);
    }

    pub(super) fn order_board_rows(rows: &mut Vec<Objective>) {
        rows.sort_by_shared(|a, b| {
            b.score()
                .chip_cmp(&a.score())
                .then_with(|| a.key.cmp(&b.key))
        });
        // Urgency holds back offense, not a more valuable or earlier-due
        // defense. Select the highest-scoring eligible row so the dependency
        // and urgent-defense constraints cannot make the comparator cyclic.
        let mut pending = std::mem::take(rows);
        while !pending.is_empty() {
            let urgent_defense = pending.iter().any(|row| row.urgent);
            let next = pending.iter().position(|row| {
                !(urgent_defense && row.kind.offensive())
                    && !row.depends_on.is_some_and(|dependency| {
                        pending.iter().any(|other| other.key == dependency)
                    })
            });
            // The generated board is acyclic. Preserve deterministic score
            // order if an invalid dependency cycle ever reaches this layer.
            rows.push(pending.remove(next.unwrap_or(0)));
        }
    }
}

/// Turns a hostile this far off needs to close, at two tiles a turn.
fn turns_to_close(distance: i32) -> u32 {
    (f64::from(distance) / 2.0).ceil() as u32
}
