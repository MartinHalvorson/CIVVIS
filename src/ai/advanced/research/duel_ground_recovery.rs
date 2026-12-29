//! Defer the preparatory air economy while a native duel can fund a nearer ground upgrade.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const MAX_GROUND_RESEARCH_TURNS: f64 = 14.0;
const MIN_RIVAL_POWER_RATIO: f64 = 1.5;

impl AdvancedAi {
    /// Genghis versus Vietnam (native Deity T9 035110Z-cont1, t138): the
    /// recovery plan had two Coursers, 159 Gold, and 24 Horses. One Courser
    /// was on friendly ground. The host offered Military Science for 372
    /// remaining Science at 34.2 per turn, but Square Rigging took the slot
    /// on an 809-Science path just to reach Industrialization. No air unit
    /// was one technology away. Keep commitments already in progress.
    pub(super) fn native_duel_ground_recovery_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        air_goal: Option<&str>,
    ) -> Option<Name> {
        let victory = &g.victory_conditions;
        let general = self.plays_planning_rules();
        if air_goal != Some("industrialization")
            || pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!general
                && (g.difficulty != "deity"
                    || g.game_speed != GameSpeed::Online
                    || g.map_script != MapScript::Pangaea
                    || !victory.domination
                    || !victory.score
                    || victory.science
                    || victory.culture
                    || victory.religious
                    || victory.diplomatic
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || self.active_victory_target(g) != Some(VictoryTarget::Domination)))
            || plan.strategy != GrandStrategy::Recovery
            || g.players[pid].research.is_some()
        {
            return None;
        }

        let our_power = g.military_power(pid);
        if our_power <= 0.0
            || !g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && g.is_at_war(pid, rival.id)
                    && g.military_power(rival.id) >= our_power * MIN_RIVAL_POWER_RATIO
            })
        {
            return None;
        }

        let industry = crate::name!("industrialization");
        g.host_remaining_research_cost(pid, industry)?;
        let industry_cost = Self::war_remaining_research_cost(g, pid, industry);
        let science = Self::seat_science_per_turn(g, pid);
        if !science.is_finite() || science <= 0.0 {
            return None;
        }

        // At least two healthy bodies stand to benefit, and at least one
        // can pay the modeled bill on its current friendly tile. A future
        // host upgrade menu may refine that bill, so this is not an upgrade
        // order or a forecast of income and mobility.
        let available = g.available_techs(pid);
        let mut lines: BTreeMap<Name, (usize, f64, f64)> = BTreeMap::new();
        for unit in g.units.values().filter(|u| u.owner == pid && u.hp >= 50) {
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || !matches!(from.domain.as_deref(), None | Some("land"))
                || g.is_embarked(unit)
            {
                continue;
            }
            let Some(successor) = from.upgrade_to else {
                continue;
            };
            let successor = g.player_unit_replacement(pid, successor);
            let to = &g.rules.units[successor];
            let Some(tech) = to.tech else { continue };
            if !to.buildable
                || !matches!(to.domain.as_deref(), None | Some("land"))
                || to
                    .civic
                    .is_some_and(|civic| !g.players[pid].civics.contains(&civic))
                || g.host_can_research(pid, tech) != Some(true)
                || !available.contains(&tech)
            {
                continue;
            }
            let Some(cost) = g.host_remaining_research_cost(pid, tech) else {
                continue;
            };
            let turns = (cost / science).ceil().max(1.0);
            let max_turns = if general {
                MAX_GROUND_RESEARCH_TURNS.max(g.game_speed.scale(MAX_GROUND_RESEARCH_TURNS))
            } else {
                MAX_GROUND_RESEARCH_TURNS
            };
            if turns > max_turns
                || turns >= f64::from(g.max_turns.saturating_sub(g.turn))
                || 2.0 * cost > industry_cost
            {
                continue;
            }
            let gain = to.strength.max(to.ranged_attack_strength())
                - from.strength.max(from.ranged_attack_strength());
            if gain <= 0.0 {
                continue;
            }
            let line = lines.entry(tech).or_default();
            line.0 += 1;
            line.2 += gain;
            if g.map
                .get(unit.pos)
                .and_then(|tile| tile.owner_city)
                .and_then(|city| g.cities.get(&city))
                .is_some_and(|city| city.owner == pid)
                && g.unit_upgrade_price_in_formation(pid, unit.kind, successor, unit.formation)
                    .is_some_and(|(gold, material)| {
                        g.players[pid].gold >= gold
                            && to.requires_resource.is_none_or(|resource| {
                                g.strategic_stockpile(pid, resource) >= material
                            })
                    })
            {
                line.1 = line.1.max(gain / cost.max(1.0));
            }
        }
        lines
            .into_iter()
            .filter(|(_, (bodies, funded_value, _))| *bodies >= 2 && *funded_value > 0.0)
            .max_by(|(a, (_, a_funded, a_gain)), (b, (_, b_funded, b_gain))| {
                a_funded
                    .total_cmp(b_funded)
                    .then_with(|| a_gain.total_cmp(b_gain))
                    .then_with(|| b.cmp(a))
            })
            .map(|(tech, _)| tech)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostResearchQuote, VictoryConditions};
    use crate::rules::Yields;
    use std::sync::Arc;

    const HOME: Pos = (6, 9);
    const NEAR: Pos = (7, 9);
    const NEUTRAL: Pos = (12, 9);

    fn science() -> Name {
        crate::name!("military_science")
    }

    fn board() -> (Game, AdvancedAi, StrategicPlan, [u32; 2]) {
        let mut g = Game::new(2, 38, 24, 9438, 250, 0);
        for pid in [0, 1] {
            for uid in g.player_unit_ids(pid) {
                g.remove_unit(uid);
            }
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let city = g.found_city_for(0, HOME, None);
        g.found_city_for(1, (22, 9), None);
        let units = [
            g.spawn_test_unit("courser", 0, NEAR),
            g.spawn_test_unit("courser", 0, NEUTRAL),
        ];
        g.map.tiles.get_mut(&NEAR).unwrap().owner_city = Some(city);
        g.map.tiles.get_mut(&NEUTRAL).unwrap().owner_city = None;
        g.at_war.insert((0, 1));
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.observed_military_power = Arc::new(BTreeMap::from([(0, 415.0), (1, 1058.0)]));
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.wdisk(HOME, 6).into_iter().collect());
        g.turn = 138;
        g.players[0].gold = 159.0;
        g.players[0]
            .strategic_resources
            .insert(crate::name!("horses"), 24.0);
        let correction = 34.207 - AdvancedAi::seat_science_per_turn(&g, 0);
        g.observed_yield_adjustments = Arc::new(BTreeMap::from([(
            0,
            Yields {
                science: correction,
                ..Yields::default()
            },
        )]));
        let industry = crate::name!("industrialization");
        let mass = crate::name!("mass_production");
        let rigging = crate::name!("square_rigging");
        let held: Vec<_> = [science(), industry]
            .into_iter()
            .flat_map(|goal| {
                g.rules.tech_ancestors[goal.as_str()]
                    .iter()
                    .map(|tech| Name::new(tech))
            })
            .filter(|&tech| tech != mass && tech != rigging)
            .collect();
        g.players[0].techs.extend(held);
        g.host_research_eligibility = Arc::new(BTreeMap::from([(
            0,
            BTreeMap::from([
                (science(), true),
                (industry, false),
                (mass, true),
                (rigging, true),
            ]),
        )]));
        g.host_research_quotes = Arc::new(BTreeMap::from([(
            0,
            [
                (science(), 372.0, 0.0),
                (industry, 372.0, 0.0),
                (mass, 240.0, 95.0),
                (rigging, 292.0, 0.0),
            ]
            .into_iter()
            .map(|(tech, cost, progress)| {
                (
                    tech,
                    HostResearchQuote {
                        cost: Some(cost),
                        progress: Some(progress),
                    },
                )
            })
            .collect(),
        )]));
        let ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: Some(city),
            desired_cities: 10,
            assessed_turn: g.turn,
        };
        (g, ai, plan, units)
    }

    fn choose(g: &Game, ai: &AdvancedAi, plan: &StrategicPlan) -> Option<Name> {
        ai.native_duel_ground_recovery_goal(g, 0, plan, Some("industrialization"))
    }

    #[cfg(any())]
    fn a_funded_courser_line_gets_the_direct_native_unlock() {
        let (mut g, ai, plan, _) = board();
        assert_eq!(
            AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("industrialization")),
            809.0
        );
        assert_eq!(g.host_remaining_research_cost(0, science()), Some(372.0));
        assert_eq!(choose(&g, &ai, &plan), Some(science()));
        // Both the Courser and Cavalry use Horses. The line needs
        // upgrade Gold even when it consumes no more of the stockpile.
        let (gold, horses) = g
            .unit_upgrade_price_to(0, crate::name!("courser"), crate::name!("cavalry"))
            .unwrap();
        assert!(gold > 0.0);
        assert_eq!(horses, 0.0);
        g.players[0].strategic_resources.clear();
        g.players[0].gold = gold;
        assert_eq!(choose(&g, &ai, &plan), Some(science()));
        g.players[0].gold -= 1.0;
        assert_eq!(choose(&g, &ai, &plan), None);
    }

    #[cfg(any())]
    fn a_runner_without_a_funded_friendly_upgrade_does_not_take_the_slot() {
        let (g, ai, plan, units) = board();
        for case in 0..4 {
            let mut game = g.clone();
            match case {
                0 => game.players[0].gold = 1.0,
                1 => game.units.get_mut(&units[0]).unwrap().pos = NEUTRAL,
                2 => game.units.get_mut(&units[1]).unwrap().hp = 15,
                _ => {
                    game.remove_unit(units[1]);
                }
            }
            assert_eq!(choose(&game, &ai, &plan), None, "case {case}");
        }
    }

    #[cfg(any())]
    fn a_nearby_air_goal_and_research_in_progress_keep_their_slot() {
        let (mut g, ai, mut plan, _) = board();
        assert_eq!(
            ai.native_duel_ground_recovery_goal(&g, 0, &plan, Some("advanced_flight")),
            None
        );
        let mut cheaper = g.clone();
        cheaper.players[0].techs.extend([
            crate::name!("mass_production"),
            crate::name!("square_rigging"),
        ]);
        assert_eq!(choose(&cheaper, &ai, &plan), None);
        g.players[0].research = Some("square_rigging".into());
        assert_eq!(choose(&g, &ai, &plan), None);
        g.players[0].research = None;
        plan.strategy = GrandStrategy::Conquest;
        assert_eq!(choose(&g, &ai, &plan), None);
    }

    #[cfg(any())]
    fn requires_a_native_legal_short_offer_and_a_stronger_war_opponent() {
        let (g, base_ai, plan, _) = board();
        for case in 0..6 {
            let mut game = g.clone();
            let mut ai = base_ai.clone();
            match case {
                0 => game.at_war.clear(),
                1 => {
                    Arc::make_mut(&mut game.observed_military_power).insert(0, 1000.0);
                }
                2 => {
                    Arc::make_mut(&mut game.host_research_eligibility)
                        .get_mut(&0)
                        .unwrap()
                        .insert(science(), false);
                }
                3 => {
                    Arc::make_mut(&mut game.host_research_quotes)
                        .get_mut(&0)
                        .unwrap()
                        .remove(&science());
                }
                4 => {
                    let correction = 12.0 - AdvancedAi::seat_science_per_turn(&game, 0);
                    Arc::make_mut(&mut game.observed_yield_adjustments)
                        .get_mut(&0)
                        .unwrap()
                        .science += correction;
                }
                _ => {
                    game.victory_conditions.religious = true;
                    ai.set_rival_rules_frozen();
                }
            }
            assert_eq!(choose(&game, &ai, &plan), None, "case {case}");
        }
    }

    #[cfg(any())]
    fn planning_rules_ground_recovery_runs_on_any_map_speed_difficulty_and_lane() {
        let (mut g, mut ai, plan, _) = board();
        g.difficulty = "emperor".into();
        g.game_speed = GameSpeed::Standard;
        g.map_script = MapScript::Continents;
        g.victory_conditions = VictoryConditions::default();
        g.players[0].gold = 400.0;
        ai.victory_target = Some(VictoryTarget::Science);
        assert_eq!(choose(&g, &ai, &plan), Some(science()));

        // Frozen rivals keep the exact legacy duel gate.
        ai.set_rival_rules_frozen();
        assert_eq!(choose(&g, &ai, &plan), None);
    }
}
