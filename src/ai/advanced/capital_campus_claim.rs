//! `capital-campus-before-the-plaza`: the capital's first Campus, then that
//! Campus's Library, claim the idle capital ahead of the Government Plaza
//! and the development shortfall's catch-up; the Plaza goes to the idle city
//! that produces most while the capital builds them.
//!
//! **Why (10-08/09 census, 145 live Emperor Gran Colombia runs).** The
//! capital's first specialty district was a Holy Site in 83 games and a
//! Government Plaza in 58, a Campus in none; the capital's Campus stood at a
//! median turn 86 (79 of 145 by turn 110) and its Library at 92, while the
//! Plaza stood at 46. `capital_campus_first` (`campus-before-harbor-2`) asks
//! for that Campus in `BasicAi::pick_item`, which an idle capital reaches
//! only after `reserve_government_plaza` and `reserve_higher_level_investment`
//! have had it: live civvis-20261009T084337Z put Bogotá (population 5, 11
//! Production, a Campus 5 turns off) on its Plaza at turn 44 and its
//! Warlord's Throne at 52, and opened the Campus at 60 "for
//! research-building-catchup". Our Science ran a median 0.21 of the best
//! rival's at turn 50, 0.26 at 75 and 0.39 at 100, and our technologies
//! 11/17/24 against 16/28/37: the gap opens before turn 75, when the capital
//! is most of the empire.
//!
//! The claim keeps every guard of the Plaza claim it runs beside: the opening
//! (`BasicAi::CAPITAL_CAMPUS_MIN_CITIES` cities), a capital due a Settler, a
//! threatened or recently attacked capital, an empire in economic recovery
//! and an open Prophet race all leave the capital alone, and the Campus or
//! Library must finish within `BasicAi::FIRST_CAMPUS_MAX_TURNS`.

use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::ai::BasicAi;
use crate::game::{Action, Game, Item, MIRRORED_SEAT};
use crate::setup::{GameSpeed, MapScript};
use crate::think;

pub(super) struct NativeBankedLibrary {
    city: u32,
    item: Item,
    saved: f64,
    free_overflow: f64,
}

impl AdvancedAi {
    /// The capital's first Campus, else its Campus's Library, for the
    /// capital's idle queue; `None` with the gene off or behind any guard.
    pub(super) fn capital_campus_claim_item(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item)> {
        if !self.capital_campus_before_the_plaza || self.base.minor || self.base.barb {
            return None;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < BasicAi::CAPITAL_CAMPUS_MIN_CITIES {
            return None;
        }
        // The economic-recovery bar `reserve_government_plaza` uses.
        let recovery_reserve = 100.0 + 25.0 * city_ids.len() as f64;
        if g.players[pid].gold_per_turn < -0.5 && g.players[pid].gold < recovery_reserve {
            return None;
        }
        if self.base.plaza_prophet_race_open(g, pid) {
            return None;
        }
        let capital = city_ids.iter().copied().find(|cid| {
            let city = &g.cities[cid];
            city.is_capital && city.original_owner == pid
        })?;
        let city = &g.cities[&capital];
        if !city.queue.is_empty()
            || plan.threatened_city == Some(capital)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return None;
        }
        let settlers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| g.units[unit].kind == "settler")
            .count()
            + city_ids
                .iter()
                .filter(|cid| {
                    matches!(g.cities[cid].queue.first(),
                        Some(Item::Unit { unit }) if unit == "settler")
                })
                .count();
        if self
            .base
            .settler_due(g, pid, capital, city_ids.len(), settlers)
        {
            return None;
        }
        BasicAi::first_campus_item(g, pid, capital)
            .or_else(|| BasicAi::campus_library_item(g, pid, capital))
            .map(|item| (capital, item))
    }

    /// See [`Self::capital_campus_claim_item`]: claims it. Runs just before
    /// `reserve_government_plaza`.
    pub(super) fn claim_capital_campus(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        let Some((cid, item)) = self.capital_campus_claim_item(g, pid, plan) else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "{} starts {} for capital-campus-before-the-plaza", g.cities[&cid].name, Self::plain_item(&item);
                "the capital's Campus and its Library take its idle queue ahead of the Plaza and the development shortfall; the Plaza goes to the idle city that produces most");
        }
    }

    /// `capital-campus-before-the-plaza`: whether the capital's queue leads
    /// with its Campus or a Campus building, which the Plaza claim treats as
    /// it treats a wonder or a Holy Site there (the Plaza goes elsewhere).
    pub(super) fn capital_builds_its_campus(&self, g: &Game, capital: u32) -> bool {
        self.capital_campus_before_the_plaza
            && match g.cities[&capital].queue.first() {
                Some(Item::District { district, .. }) => g.district_family(*district) == "campus",
                Some(Item::Building { building }) => g
                    .rules
                    .buildings
                    .get(building)
                    .and_then(|spec| spec.district)
                    .is_some_and(|district| g.district_family(district) == "campus"),
                _ => false,
            }
    }

    /// The turn-opening vacancy matters. Native Deity Montezuma's capital
    /// kept 23/45 Production in its first Library from t65 to t132. At t117
    /// the native quote was one turn, two Builders already had local charges,
    /// and the idle capital started another one. On the next frame the Library
    /// only came back as a hint. The previous head was empty, so finishing a
    /// displaced near-done head did not reach it.
    pub(super) fn native_banked_capital_library(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<NativeBankedLibrary> {
        let rules = &g.victory_conditions;
        if !self.capital_campus_before_the_plaza
            || pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || !rules.domination
            || !rules.score
            || rules.science
            || rules.culture
            || rules.religious
            || rules.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || !self.conquest_or_score_seat(g)
            || plan.rush
            || plan.strategy == GrandStrategy::Recovery
            || i64::from(g.turn) + 20 > g.max_turns as i64
            || g.players[pid].gold_per_turn < 1.0
        {
            return None;
        }
        let own_cities = g.player_city_ids(pid);
        if own_cities.len() < BasicAi::CAPITAL_CAMPUS_MIN_CITIES {
            return None;
        }
        let city = own_cities
            .iter()
            .map(|cid| &g.cities[cid])
            .find(|city| city.is_capital && city.original_owner == pid && city.queue.is_empty())?;
        if plan.threatened_city == Some(city.id)
            || city.hp < super::CITY_MAX_HP
            || city.wall_hp < g.city_max_wall_hp(city)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return None;
        }
        let library = BasicAi::campus_library_item(g, pid, city.id)?;
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        // Native T9 had not enabled the broad saved-work experiment. Read
        // the real menu's bank directly, without arming that experiment or
        // treating a simulated prior investment as the host's receipt.
        let host_bank = g.host_saved_work.get(&city.id)?;
        if g.item_invested_production(city.id, &builder) > 0.0
            || host_bank
                .get(&Game::item_progress_key(&builder))
                .is_some_and(|paid| *paid > 0.0)
        {
            return None;
        }
        let turns = g.host_production_turns(city.id, &library)?;
        let cost = g.item_cost_for_city(pid, city.id, &library);
        let saved = *host_bank.get(&Game::item_progress_key(&library))?;
        if !(turns > 0.0 && turns <= 1.0 && cost > 0.0 && (cost * 0.5..=cost).contains(&saved)) {
            return None;
        }
        let rival = g.players.iter().find(|p| {
            p.id != pid && p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city
        })?;
        if !g.has_met(pid, rival.id)
            || g.is_at_war(pid, rival.id)
            || Self::capital_watch_seen(
                g,
                pid,
                city.pos,
                super::capital_walls_before_the_surprise::CAPITAL_DOOR_TILES,
            )
            .next()
            .is_some()
            || g.units
                .values()
                .filter(|u| u.owner == pid && u.kind == "builder" && g.wdist(city.pos, u.pos) <= 5)
                .map(|u| u.charges.max(0))
                .sum::<i32>()
                < 2
        {
            return None;
        }
        let _memo = g.query_memo();
        let science = |seat| {
            g.player_city_ids(seat)
                .into_iter()
                .map(|cid| g.city_yields(cid).science)
                .sum::<f64>()
                + g.player_yield_extras(seat).science
                + g.observed_yield_adjustments
                    .get(&seat)
                    .map_or(0.0, |y| y.science)
        };
        let ours = science(pid);
        let theirs = science(rival.id);
        (ours > 0.0 && theirs.is_finite() && theirs >= 3.0 * ours).then_some(NativeBankedLibrary {
            city: city.id,
            item: library,
            saved,
            free_overflow: city.production.max(0.0),
        })
    }

    /// Finish the confirmed one-turn work over a fresh Builder or no head.
    /// Long projects, hard production commitments and every later defense
    /// handoff keep their existing authority.
    pub(super) fn claim_native_banked_capital_library(
        &self,
        g: &mut Game,
        pid: usize,
        candidate: Option<NativeBankedLibrary>,
    ) {
        let Some(NativeBankedLibrary {
            city: cid,
            item: library,
            saved,
            free_overflow,
        }) = candidate
        else {
            return;
        };
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        if city.owner != pid || !g.can_produce(pid, cid, &library) {
            return;
        }
        let displaced = match city.queue.first() {
            None => None,
            Some(item @ Item::Unit { unit })
                if *unit == "builder" && g.item_invested_production(cid, item) <= free_overflow =>
            {
                Some((Game::item_progress_key(item), city.production))
            }
            _ => return,
        };
        let model_saved = g.item_invested_production(cid, &library);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: library,
            },
        )
        .is_ok()
        {
            let city = g.cities.get_mut(&cid).expect("produced in this city");
            // Produce already withdrew any modeled entry from the bank.
            // Attach only the difference from the native reading, after a
            // successful claim, so an imported receipt is never counted twice.
            city.production += saved - model_saved;
            if let Some((key, overflow)) = displaced {
                // Only the proposed Builder saw this overflow. The native
                // capital starts the Library directly, so give it the same
                // unassigned hammers on the planning board.
                city.production += overflow;
                city.production_progress.remove(&key);
            }
            think!(self.journal(), Economy, Decision,
                "{} finishes its banked Library", g.cities[&cid].name;
                "one native turn left, a local Builder can already work, and our science is trailing");
        }
    }
}

#[cfg(test)]
mod tests;
