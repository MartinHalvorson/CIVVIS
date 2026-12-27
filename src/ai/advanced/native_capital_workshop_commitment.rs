//! Keep a short paid native capital Workshop while the nearby Builders can work.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

#[allow(non_snake_case)]
#[inline(always)]
fn MAX_WORKSHOP_TURNS() -> f64 { crate::ai::knobs::f(1004, 5.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_INVESTED_SHARE() -> f64 { crate::ai::knobs::f(1030, 0.25) }
#[allow(non_snake_case)]
#[inline(always)]
fn BUILDER_WALK() -> i32 { crate::ai::knobs::i(174, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_NEARBY_CHARGES() -> i32 { crate::ai::knobs::i(1033, 2) }

#[derive(Clone)]
pub(super) struct NativeCapitalWorkshop {
    city: u32,
    item: Item,
    turns: f64,
    invested: f64,
    charges: i32,
}

impl AdvancedAi {
    /// Bogotá in the native Deity Score loss 20261203T234512Z changed a
    /// paid Workshop to a Builder at t97 and t102, with only five and
    /// three turns left. Multiple Builder charges were already close by.
    /// Record the host's real head before a production pass overwrites it.
    pub(super) fn observe_native_capital_workshop(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<NativeCapitalWorkshop> {
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 3
            || !self.conquest_or_score_seat(g)
            || g.max_turns.saturating_sub(g.turn) <= 30
            || g.players[pid].gold_per_turn < 0.0
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let city = Self::capital_watch_city(g, pid)?;
        let capital = &g.cities[&city];
        if plan.threatened_city == Some(city)
            || self.hint_city_in_reach_of_war(g, pid, city)
            || Self::early_settler_raider_near(g, pid, capital.pos)
        {
            return None;
        }

        let item @ Item::Building { building } = capital.queue.first()? else {
            return None;
        };
        if !g.building_is_family(*building, crate::name!("workshop")) {
            return None;
        }
        let cost = g
            .host_buildable
            .get(&city)?
            .get(&Game::production_block_key(item))?
            .cost?;
        let turns = g.host_production_turns(city, item)?;
        let invested = g.item_invested_production(city, item);
        if !cost.is_finite()
            || cost <= 0.0
            || !turns.is_finite()
            || turns <= 0.0
            || turns > MAX_WORKSHOP_TURNS()
            || invested < cost * MIN_INVESTED_SHARE()
        {
            return None;
        }
        let charges: i32 = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid
                    && unit.kind == "builder"
                    && unit.charges > 0
                    && !g.is_embarked(unit)
                    && g.wdist_capped(unit.pos, capital.pos, BUILDER_WALK()) <= BUILDER_WALK()
            })
            .map(|unit| unit.charges)
            .sum();
        (charges >= MIN_NEARBY_CHARGES()).then(|| NativeCapitalWorkshop {
            city,
            item: item.clone(),
            turns,
            invested,
            charges,
        })
    }

    pub(super) fn keep_native_capital_workshop(
        &self,
        g: &mut Game,
        pid: usize,
        commitment: Option<NativeCapitalWorkshop>,
    ) {
        let Some(hold) = commitment else {
            return;
        };
        let Some(current) = g.cities.get(&hold.city).and_then(|city| city.queue.first()) else {
            return;
        };
        let replace = match current {
            Item::Unit { unit } => *unit == "builder",
            Item::District { district, .. } => {
                matches!(
                    g.district_family(*district).as_str(),
                    "commercial_hub" | "harbor"
                ) && g.active_routes(pid) >= 2
            }
            _ => false,
        };
        if !replace || g.item_invested_production(hold.city, current) > 0.0 {
            return;
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: hold.city,
                item: hold.item,
            },
        )
        .is_ok()
        {
            let city = &g.cities[&hold.city].name;
            let NativeCapitalWorkshop {
                turns,
                invested,
                charges,
                ..
            } = hold;
            think!(self.journal(), Economy, Decision,
                "{city} finishes its paid Workshop before routine expansion";
                "{invested:.0} Production is banked and the host quotes {turns:.0} turns; {charges} nearby Builder charges can work meanwhile");
        }
    }
}

#[cfg(test)]
mod tests;
