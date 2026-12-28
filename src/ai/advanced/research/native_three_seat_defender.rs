//! An affordable new land defender for an observed native strength gap.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::rules::UnitSpec;
use crate::setup::{GameSpeed, MapScript};

const WATCH_TILES: i32 = 6;
const MIN_TIER_GAP: f64 = 20.0;
const MIN_STRENGTH_GAIN: f64 = 12.0;
const MAX_RESEARCH_TURNS: f64 = 11.0;
const MAX_FIELD_TURNS: f64 = 28.0;

#[derive(Clone, Copy)]
pub(super) struct NativeLineDefender {
    pub(super) tech: Name,
    unit: Name,
    current: f64,
    threat: f64,
    research_turns: f64,
    field_turns: f64,
}

impl NativeLineDefender {
    pub(super) fn reason(self) -> String {
        format!(
            "native capital defense: visible hostile land strength {:.0} versus {:.0} in the local training menu; {} needs no strategic resource, with {:.0} turns of research and about {:.0} turns to field",
            self.threat,
            self.current,
            plain(self.unit.as_str()),
            self.research_turns,
            self.field_turns
        )
    }
}

fn land_strength(unit: &UnitSpec) -> Option<f64> {
    (unit.is_land_soldier() && !unit.siege)
        .then(|| unit.strength.max(unit.ranged_attack_strength()))
}

impl AdvancedAi {
    /// Bogotá (native Deity 20261203T225851Z) kept training strength-28 Heavy
    /// Chariots under a major's Musketmen, then Line Infantry. The host had a
    /// paid-down Military Tactics offer while the research slot was idle.
    /// Compare today's explicitly offered defenders to what that one short
    /// research order can unlock. Do not interrupt a paid current tech or
    /// assume access to strategic stock, an upgrade, or an unseen combatant.
    pub(super) fn native_three_seat_defender_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<NativeLineDefender> {
        let victory = &g.victory_conditions;
        let duel_profile = g.difficulty == "deity"
            && g.game_speed == GameSpeed::Online
            && g.map_script == MapScript::Pangaea
            && victory.domination
            && victory.score
            && !victory.science
            && !victory.culture
            && !victory.religious
            && !victory.diplomatic
            && crate::mirror::modeled_major_player_count(g) == 3
            && self.conquest_or_score_seat(g);
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.players[pid].research.is_some()
            || (!self.plays_planning_rules() && !duel_profile)
        {
            return None;
        }
        // The Archers already standing upgrade into Crossbowmen, and every city
        // strikes at their strength.
        if self.plays_planning_rules() && self.standing_archers_machinery_goal(g, pid).is_some() {
            return None;
        }

        let capital = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&capital];
        let player = &g.players[pid];
        let known_threat = Self::capital_watch_seen(g, pid, city.pos, WATCH_TILES)
            .filter(|unit| {
                g.is_at_war(pid, unit.owner)
                    && g.host_observed.contains(&unit.pos)
                    && !g.is_embarked(unit)
            })
            .filter_map(|unit| land_strength(&g.rules.units[unit.kind]))
            .max_by(f64::total_cmp)?;

        let menu = g.host_buildable.get(&capital)?;
        let current = menu
            .keys()
            .filter_map(|key| key.strip_prefix("unit:"))
            .filter_map(|unit| g.rules.units.get(unit))
            .filter_map(land_strength)
            .max_by(f64::total_cmp)?;
        if known_threat - current < MIN_TIER_GAP {
            return None;
        }

        let science = Self::seat_science_per_turn(g, pid);
        let production = g.city_yields(capital).production;
        if !science.is_finite() || science <= 0.0 || !production.is_finite() || production <= 0.0 {
            return None;
        }
        let available = g.available_techs(pid);
        g.rules
            .units
            .iter()
            .filter_map(|(&unit, spec)| {
                let strength = land_strength(spec)?;
                let tech = spec.tech?;
                if strength - current < MIN_STRENGTH_GAIN
                    || !spec.buildable
                    || spec.requires_resource.is_some()
                    || spec.resource_cost > 0.0
                    || spec.resource_maintenance > 0.0
                    || spec
                        .unique_to
                        .as_ref()
                        .is_some_and(|civ| civ != &player.civ)
                    || g.player_unit_replacement(pid, unit) != unit
                    || spec
                        .civic
                        .is_some_and(|civic| !player.civics.contains(&civic))
                    || spec
                        .obsolete_tech
                        .is_some_and(|obsolete| player.techs.contains(&obsolete))
                    || spec
                        .requires_building
                        .is_some_and(|building| !city.buildings.contains(&building))
                    || spec.requires_district.is_some_and(|district| {
                        !city
                            .districts
                            .keys()
                            .any(|built| g.district_family(*built) == district)
                    })
                    || !available.contains(&tech)
                    || g.host_can_research(pid, tech) != Some(true)
                {
                    return None;
                }

                let research_turns = (g.host_remaining_research_cost(pid, tech)? / science)
                    .ceil()
                    .max(1.0);
                let item = Item::Unit { unit };
                let train_rate = production * g.item_prod_mult(pid, capital, Some(&item));
                if !train_rate.is_finite() || train_rate <= 0.0 {
                    return None;
                }
                let training_turns = (g.item_cost_for_city(pid, capital, &item) / train_rate)
                    .ceil()
                    .max(1.0);
                let field_turns = research_turns + training_turns;
                let max_field = if self.plays_planning_rules() {
                    g.game_speed
                        .scale(MAX_FIELD_TURNS * 2.0)
                        .ceil()
                        .max(MAX_FIELD_TURNS)
                } else {
                    MAX_FIELD_TURNS
                };
                // Unscaled: the army six tiles off walks no slower on Marathon.
                (research_turns <= MAX_RESEARCH_TURNS
                    && field_turns <= max_field
                    && field_turns < f64::from(g.max_turns.saturating_sub(g.turn)))
                .then_some((
                    (strength - current) / field_turns,
                    NativeLineDefender {
                        tech,
                        unit,
                        current,
                        threat: known_threat,
                        research_turns,
                        field_turns,
                    },
                ))
            })
            .max_by(|(a, first), (b, second)| {
                a.total_cmp(b)
                    .then_with(|| second.field_turns.total_cmp(&first.field_turns))
                    .then_with(|| second.unit.cmp(&first.unit))
            })
            .map(|(_, defender)| defender)
    }
}

#[cfg(test)]
mod tests;
