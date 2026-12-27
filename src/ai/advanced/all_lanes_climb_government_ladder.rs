//! `all-lanes-climb-government-ladder`: break the mid-game Monarchy stall by
//! (1) extending the Tier-3 (8-slot) government climb (`Communism`,
//! `Democracy`, `Fascism`) past the 50% turn mark to every non-Religious lane,
//! and (2) letting six-slot builder/economy lanes whose priority list ranks
//! Merchant Republic above their current government (`monarchy` / `theocracy`)
//! climb sideways to `exploration` before Ideology lands.
//!
//! **Why (Series 3 Games 1 & 2 live evidence, plus `government_ladder.rs`).**
//! - In Series 3 Games 1 and 2, all four non-Religious CIVVIS seats
//!   (`TouristTrap` Culture, `MoonshotMaven` Science, `SwingVote` Diplomacy,
//!   `SiegeTheDay` Domination) remained in 6-slot `Monarchy` through turns
//!   159-164.
//! - `government_ladder.rs` and `research.rs` only grant the extended 0.75
//!   turn window and 1.45x Culture-growth budget (`science_tier3`) to the
//!   Science lane; Culture (`Democracy`), Domination (`Fascism`/`Communism`),
//!   Diplomacy (`Democracy`), Expansion, and Recovery drop off the ladder at
//!   50% of `max_turns` whenever no rival already holds an 8-slot government.
//! - Meanwhile, `Divine Right` (`Monarchy`, 6 slots) is cheaper than
//!   `Exploration` (`Merchant Republic`, 6 slots), so every lane adopts
//!   Monarchy first and then sees `capacity("merchant_republic") - ours == 0`,
//!   missing +15% Production toward all districts, +10% Gold in cities with
//!   Governors, and a second Economic policy slot for 60-90 mid-game turns.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Whether this 6-to-7-slot seat should keep climbing to an 8-slot Tier-3
    /// government (`Communism`, `Democracy`, `Fascism`) past the 50% turn
    /// window with Culture growth projection.
    ///
    /// Off: only the Science lane (`science_tier3`).
    /// On: every non-Religious lane (committed Religion seats keep Theocracy).
    pub(super) fn tier3_government_climb_active(
        &self,
        ours: i64,
        objective: GrandStrategy,
    ) -> bool {
        if !(6..8).contains(&ours) {
            return false;
        }
        let science_tier3 = objective == GrandStrategy::Science
            || self.victory_target == Some(VictoryTarget::Science);
        if !self.all_lanes_climb_government_ladder {
            return science_tier3;
        }
        objective != GrandStrategy::Religion && self.victory_target != Some(VictoryTarget::Religion)
    }

    /// Which strategy's government priority list guides the Tier-3 climb.
    /// Off: Science overrides transient postures on Science seats; other lanes
    /// use `objective`. On: any committed non-Religious victory target also
    /// keeps its lane's preferred Tier-3 government through transient
    /// Expansion/Recovery postures.
    pub(super) fn tier3_ladder_objective(
        &self,
        ours: i64,
        objective: GrandStrategy,
    ) -> GrandStrategy {
        let science_tier3 = (6..8).contains(&ours)
            && (objective == GrandStrategy::Science
                || self.victory_target == Some(VictoryTarget::Science));
        if !self.all_lanes_climb_government_ladder {
            return if science_tier3 {
                GrandStrategy::Science
            } else {
                objective
            };
        }
        if (6..8).contains(&ours) {
            match self.victory_target {
                Some(VictoryTarget::Science) => return GrandStrategy::Science,
                Some(VictoryTarget::Culture) => return GrandStrategy::Culture,
                Some(VictoryTarget::Domination) => return GrandStrategy::Conquest,
                Some(VictoryTarget::Diplomacy) => return GrandStrategy::Diplomacy,
                _ => {}
            }
        }
        objective
    }

    /// Whether `goal` is a preferred 8-slot Tier-3 government civic that gets
    /// the post-`Ideology` 2.0x budget grace once `Ideology` is already owned.
    pub(super) fn is_preferred_tier3_civic(
        &self,
        goal: Name,
        ladder_objective: GrandStrategy,
    ) -> bool {
        if !self.all_lanes_climb_government_ladder {
            return goal == crate::name!("class_struggle");
        }
        match ladder_objective {
            GrandStrategy::Science => goal == crate::name!("class_struggle"),
            GrandStrategy::Culture | GrandStrategy::Diplomacy => goal == crate::name!("suffrage"),
            GrandStrategy::Conquest => {
                goal == crate::name!("totalitarianism") || goal == crate::name!("class_struggle")
            }
            _ => matches!(
                goal.as_str(),
                "class_struggle" | "suffrage" | "totalitarianism"
            ),
        }
    }

    /// Lateral climb to `exploration` (`Merchant Republic`) for any 6-slot
    /// non-Religious seat whose priority list ranks `merchant_republic` above
    /// its current 6-slot government (`monarchy` or `theocracy`), before
    /// `ideology` is owned (once `ideology` is known, finish the 8-slot Tier-3
    /// government directly instead of detouring).
    pub(super) fn all_lanes_merchant_republic_rung(
        &self,
        g: &Game,
        pid: usize,
        ladder_objective: GrandStrategy,
    ) -> Option<&'static str> {
        if !self.all_lanes_climb_government_ladder {
            return None;
        }
        let player = &g.players[pid];
        if player.civics.contains(&crate::name!("exploration"))
            || player.civics.contains(&crate::name!("ideology"))
        {
            return None;
        }
        let government = player.government.as_deref()?;
        let priorities = Self::government_priorities(ladder_objective, false);
        let rank = |name: &str| priorities.iter().position(|listed| *listed == name);
        let (Some(ours), Some(merchant)) = (rank(government), rank("merchant_republic")) else {
            return None;
        };
        if ours <= merchant {
            return None;
        }
        let capacity = |name: &str| {
            g.rules.governments.get(name).map_or(0, |spec| {
                spec.slots.military
                    + spec.slots.economic
                    + spec.slots.diplomatic
                    + spec.slots.wildcard
            })
        };
        if capacity(government) != capacity("merchant_republic") {
            return None;
        }
        g.rules
            .civics
            .get("exploration")
            .is_some()
            .then_some("exploration")
    }

    /// Standalone cost-budgeted government ladder route for
    /// `all-lanes-climb-government-ladder`. Climbs sideways to Merchant
    /// Republic before Ideology when ranked higher than Monarchy/Theocracy,
    /// extends Tier-3 8-slot climbs to every non-Religious lane past the 50%
    /// turn mark, and breaks equal-cost Tier-3 ties by the lane's government
    /// priority order so Conquest picks Totalitarianism/Fascism and Culture /
    /// Diplomacy pick Suffrage/Democracy.
    pub(super) fn all_lanes_government_ladder_route(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        let capacity = |name: &str| Self::government_route_capacity(g, name);
        let player = &g.players[pid];
        let ours = player.government.as_deref().map_or(0, &capacity);
        let behind = g
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .any(|rival| rival.government.as_deref().map_or(0, &capacity) > ours);
        let tier3_climb = self.tier3_government_climb_active(ours, objective);
        let window = if behind || tier3_climb {
            GOVERNMENT_LADDER_BEHIND_WINDOW
        } else {
            GOVERNMENT_LADDER_WINDOW
        };
        if g.turn as f64 > g.max_turns.max(1) as f64 * window {
            return None;
        }
        let ladder_objective = self.tier3_ladder_objective(ours, objective);
        let priorities = Self::government_priorities(ladder_objective, false);
        let culture_match = Self::culture_government_match(g, pid, ladder_objective);
        let culture: f64 = g
            .player_city_ids(pid)
            .iter()
            .map(|cid| g.city_yields(*cid).culture)
            .sum();
        let research_turns = g
            .max_turns
            .saturating_sub(g.turn)
            .saturating_sub(g.standard_duration(government_ladder::GOVERNMENT_USE_STANDARD_TURNS));
        let budget =
            culture.max(0.0) * f64::from(research_turns) * if tier3_climb { 1.45 } else { 1.0 };
        if let Some(civic) = self.all_lanes_merchant_republic_rung(g, pid, ladder_objective) {
            let cost = Self::government_route_cost(g, pid, Name::new(civic));
            if research_turns > 0 && cost <= budget {
                return Some(civic);
            }
        }
        let has_ideology = player.civics.contains(&crate::name!("ideology"));
        g.rules
            .governments
            .iter()
            .filter(|(name, _)| {
                priorities.contains(&name.as_str())
                    || culture_match.as_deref() == Some(name.as_str())
            })
            .filter_map(|(name, spec)| {
                let extra = capacity(name)
                    .checked_sub(ours)
                    .filter(|extra| *extra > 0)?;
                let goal = spec.civic?;
                if player.civics.contains(&goal) || !g.rules.civics.contains_key(&goal) {
                    return None;
                }
                let cost = Self::government_route_cost(g, pid, goal);
                let affordable = cost <= budget
                    || (tier3_climb
                        && has_ideology
                        && self.is_preferred_tier3_civic(goal, ladder_objective)
                        && cost <= culture.max(1.0) * f64::from(research_turns) * 2.0);
                let rank = priorities
                    .iter()
                    .position(|listed| *listed == name.as_str())
                    .unwrap_or(usize::MAX);
                (research_turns > 0 && affordable).then_some((
                    cost / extra as f64,
                    cost,
                    rank,
                    goal,
                ))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.cmp(&b.2))
                    .then(a.3.cmp(&b.3))
            })
            .map(|(_, _, _, goal)| goal.as_str())
    }

    /// Cost-ordered government rung for `all-lanes-climb-government-ladder`
    /// when `government_ladder_rung` is called directly.
    pub(super) fn all_lanes_government_ladder_rung(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Option<&'static str> {
        let capacity = |name: &str| Self::government_route_capacity(g, name);
        let ours = g.players[pid].government.as_deref().map_or(0, capacity);
        let behind = g
            .players
            .iter()
            .filter(|rival| rival.id != pid && rival.alive && rival.is_major())
            .any(|rival| rival.government.as_deref().map_or(0, capacity) > ours);
        let tier3_climb = self.tier3_government_climb_active(ours, objective);
        let window = if behind || tier3_climb {
            GOVERNMENT_LADDER_BEHIND_WINDOW
        } else {
            GOVERNMENT_LADDER_WINDOW
        };
        if g.turn as f64 > g.max_turns.max(1) as f64 * window {
            return None;
        }
        if let Some(civic) = self.science_merchant_republic_rung(g, pid, objective) {
            return Some(civic);
        }
        let ladder_objective = self.tier3_ladder_objective(ours, objective);
        if let Some(civic) = self.all_lanes_merchant_republic_rung(g, pid, ladder_objective) {
            return Some(civic);
        }
        let priorities = Self::government_priorities(ladder_objective, false);
        let culture_match = Self::culture_government_match(g, pid, ladder_objective);
        g.rules
            .governments
            .iter()
            .filter(|(name, _)| {
                priorities.contains(&name.as_str())
                    || culture_match.as_deref() == Some(name.as_str())
            })
            .filter(|(name, _)| capacity(name.as_str()) > ours)
            .filter_map(|(name, spec)| {
                let civic = spec.civic.as_ref()?;
                if g.players[pid].civics.contains(civic)
                    || g.rules.civics.get(civic.as_str()).is_none()
                {
                    return None;
                }
                let rank = priorities
                    .iter()
                    .position(|listed| *listed == name.as_str())
                    .unwrap_or(usize::MAX);
                Some((civic, rank))
            })
            .min_by(|(a, ra), (b, rb)| {
                g.rules.civics[a.as_str()]
                    .cost
                    .partial_cmp(&g.rules.civics[b.as_str()].cost)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| ra.cmp(rb))
                    .then_with(|| a.as_str().cmp(b.as_str()))
            })
            .map(|(civic, _)| civic.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn midgame_monarchy_board(turn: u32, with_exploration: bool, with_ideology: bool) -> Game {
        let mut g = Game::new_full(2, 40, 24, 79_201, 250, 0, false);
        g.current = 0;
        g.turn = turn;
        let cap = g.player_city_ids(0);
        if cap.is_empty() {
            let pos = g
                .player_unit_ids(0)
                .into_iter()
                .next()
                .map(|u| g.units[&u].pos)
                .unwrap_or_else(|| crate::hex::offset_to_axial(8, 8));
            g.found_city_for(0, pos, None);
        }
        // Provide realistic mid-game Culture via Theater Squares so budget
        // checks reflect an active empire (~30+ Culture/turn).
        let cid = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cid, "theater_square");
        g.cities.get_mut(&cid).unwrap().buildings.extend([
            crate::name!("monument"),
            crate::name!("amphitheater"),
            crate::name!("art_museum"),
            crate::name!("broadcast_center"),
        ]);
        g.cities.get_mut(&cid).unwrap().pop = 14;
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(14, 8), None);
        crate::game::install_test_district(&mut g, c2, "theater_square");
        g.cities
            .get_mut(&c2)
            .unwrap()
            .buildings
            .extend([crate::name!("monument"), crate::name!("amphitheater")]);
        g.cities.get_mut(&c2).unwrap().pop = 10;

        let mut known = vec![
            "code_of_laws",
            "foreign_trade",
            "early_empire",
            "craftsmanship",
            "state_workforce",
            "political_philosophy",
            "games_recreation",
            "defensive_tactics",
            "drama_poetry",
            "mysticism",
            "theology",
            "recorded_history",
            "civil_service",
            "divine_right",
            "feudalism",
            "medieval_faires",
            "guilds",
            "humanism",
            "diplomatic_service",
            "mercantilism",
            "the_enlightenment",
            "colonialism",
            "natural_history",
            "civil_engineering",
            "nationalism",
            "opera_ballet",
            "urbanization",
            "scorched_earth",
            "mass_media",
            "mobilization",
        ];
        if with_exploration {
            known.extend([
                "military_tradition",
                "military_training",
                "mercenaries",
                "exploration",
            ]);
        }
        if with_ideology {
            known.push("ideology");
        }
        g.players[0].civics = known.into_iter().map(Name::new).collect();
        g.players[0].government = Some("monarchy".into());
        g.players[0].civic = None;
        for rival in g.players.iter_mut().skip(1) {
            rival.government = Some("monarchy".into());
        }
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_climb_government_ladder);
        assert!(!AdvancedAi::legacy().all_lanes_climb_government_ladder);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_climb_government_ladder();
        assert!(ai.all_lanes_climb_government_ladder);
        ai.disable_all_lanes_climb_government_ladder();
        assert!(!ai.all_lanes_climb_government_ladder);
    }

    /// Past 50% of max_turns (t140/250), a Culture seat on Monarchy with
    /// Exploration owned drops off the ladder when the gene is off, and climbs
    /// to Suffrage (Democracy, 8 slots) when the gene is on.
    #[test]
    fn culture_and_domination_climb_to_tier3_past_halfway() {
        let g = midgame_monarchy_board(140, true, true);

        let mut culture_off = AdvancedAi::targeting(VictoryTarget::Culture);
        culture_off.enable_government_ladder_3();
        assert_eq!(
            culture_off.government_ladder_route(&g, 0, GrandStrategy::Culture),
            None,
            "off: Culture drops off past 50% turn mark"
        );

        let mut culture_on = AdvancedAi::targeting(VictoryTarget::Culture);
        culture_on.enable_government_ladder_3();
        culture_on.enable_all_lanes_climb_government_ladder();
        assert_eq!(
            culture_on.government_ladder_route(&g, 0, GrandStrategy::Culture),
            Some("suffrage"),
            "on: Culture climbs to Democracy (Suffrage)"
        );

        let mut dom_on = AdvancedAi::targeting(VictoryTarget::Domination);
        dom_on.enable_government_ladder_3();
        dom_on.enable_all_lanes_climb_government_ladder();
        let dom_goal = dom_on.government_ladder_route(&g, 0, GrandStrategy::Conquest);
        assert_eq!(
            dom_goal,
            Some("totalitarianism"),
            "on: Domination breaks equal-cost Tier-3 tie in favor of Totalitarianism (Fascism)"
        );
        // Standalone check: works even when government-ladder-2 and -3 are off
        // (matching the live genome where both are disabled).
        let mut standalone = AdvancedAi::targeting(VictoryTarget::Culture);
        standalone.enable_all_lanes_climb_government_ladder();
        assert_eq!(
            standalone.government_ladder_goal(&g, 0, GrandStrategy::Culture),
            Some("suffrage"),
            "standalone: climbs to Democracy without requiring government-ladder-3"
        );
    }

    /// Before Ideology, a Culture or Diplomacy seat on Monarchy climbs
    /// sideways to Exploration (Merchant Republic) under both ladder v2 and v3;
    /// once Ideology is known, it goes directly to Tier-3.
    #[test]
    fn builder_lanes_climb_to_merchant_republic_before_ideology() {
        let g = midgame_monarchy_board(100, false, false);
        let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
        culture.enable_government_ladder_3();
        culture.enable_all_lanes_climb_government_ladder();
        assert_eq!(
            culture.government_ladder_route(&g, 0, GrandStrategy::Culture),
            Some("exploration")
        );

        let mut culture_v2 = AdvancedAi::targeting(VictoryTarget::Culture);
        culture_v2.enable_government_ladder_2();
        culture_v2.enable_all_lanes_climb_government_ladder();
        assert_eq!(
            culture_v2.government_ladder_rung(&g, 0, GrandStrategy::Culture),
            Some("exploration")
        );

        // Once Ideology is owned, skip the Exploration detour and finish Tier-3.
        let with_ideo = midgame_monarchy_board(140, false, true);
        assert_eq!(
            culture.government_ladder_route(&with_ideo, 0, GrandStrategy::Culture),
            Some("suffrage")
        );

        // A Religion seat in Theocracy is never pulled out of Theocracy.
        let mut rel_board = midgame_monarchy_board(100, false, false);
        rel_board.players[0].government = Some("theocracy".into());
        let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
        rel.enable_government_ladder_3();
        rel.enable_all_lanes_climb_government_ladder();
        assert_eq!(
            rel.government_ladder_route(&rel_board, 0, GrandStrategy::Religion),
            None
        );
    }
}
