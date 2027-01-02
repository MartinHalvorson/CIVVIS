//! Opening the hidden future tree for Science and Diplomatic victory.
//! `hidden-goal-opens-the-future-tree` uses the visible roads to Smart
//! Materials and Offworld Mission. `diplo-match-point-beelines-the-points`
//! uses the same roads when it calls for Seasteads.
//!
//! ## The rule in the shipped game
//!
//! `DLC/Expansion2/Data/Expansion2_Technologies.xml:249-256`: the six
//! future-era technologies, Offworld Mission and Future Tech carry
//! `HiddenUntilPrereqComplete="true" RandomPrereqs="true"` and no
//! `TechnologyPrereqs` row. The game draws their prerequisites when it is
//! created and shows a node once one of its prerequisites is researched
//! (or the node is boosted). The mod exports a revealed node only
//! when every direct parent is also revealed, with its actual prerequisites (`research_tree`:
//! `t`, `requires`, `can_research`), and the mirror keeps the simulator's own
//! drawn layout for every node it has not been shown.
//!
//! Read off the 53 live Deity games with event logs (38 of them Science
//! lane, 2026-11-22..28): 94 prerequisite links of first-column nodes and 14
//! fully revealed trees:
//! - the six nodes sit in two columns. A first-column node hangs off
//!   Nanotechnology, Nuclear Fusion or Robotics only: the last column of the
//!   Information era, its three 2155-cost technologies. Never off Stealth
//!   Technology or Telecommunications (0 of 94);
//! - a second-column node hangs off first-column nodes only;
//! - Offworld Mission hangs off second-column nodes only: one in 8 of 19
//!   games that revealed it, two in 1, three in 6, four in 4;
//! - Smart Materials was a first-column node in 7 of the 14 and a
//!   second-column node in 7.
//!
//! A column can be empty. At t162 of civvis-t11-20261207T083934Z all
//! six technologies cost 1380 against 1500 for Offworld Mission. Advanced
//! AI and Predictive Systems were already visible behind Nanotechnology.
//! Both were siblings of Smart Materials, which only appeared at Nuclear
//! Fusion. Advanced AI was needed later for Offworld Mission.
//!
//! ## What the seat did
//!
//! `science_endgame_research_goal` names Smart Materials, then Offworld
//! Mission, and the forced goal walks "the cheapest step that leads to it".
//! For a hidden goal "leads to it" is read off the drawn layout, in which
//! almost every late technology is an ancestor, so the cheapest one wins:
//! - civvis-t7-20261124T014442Z: Smart Materials t163, and Advanced AI
//!   (whose one prerequisite it was) revealed and researchable that turn.
//!   Research took Advanced Ballistics, Combined Arms, Nuclear Fission,
//!   Lasers and Nuclear Fusion first; Advanced AI landed at t174 and showed
//!   Offworld Mission behind it on the turn the rival landed.
//! - 221444Z never took Advanced Power Cells (revealed behind Smart
//!   Materials at t159), 133639Z never took Seasteads (researchable from
//!   t177), 162734Z never took Advanced Power Cells (from t176).
//! - Stealth Technology or Telecommunications, which open nothing, were
//!   researched after Nanotechnology and before Offworld Mission in 13 of the
//!   32 Science games that reached Nanotechnology (102059Z, the one Science
//!   win: both, and Smart Materials at t178).
//!
//! ## What the gene does
//!
//! Gaul in civvis-t12-20261215T171031Z reached Nanotechnology at t189 on
//! 19 points. Seasteads was still hidden. The ordinary beeline found no
//! step. Research fell back to Electricity, then Combined Arms, Flight,
//! Radio and Advanced Flight. The game ended on 19.
//!
//! While the board carries the host's tree and the selected goal is
//! still hidden, take the cheapest road to a technology that could reveal it
//! (`hidden_goal_step`):
//! - toward Offworld Mission: a revealed second-column technology first,
//!   then the cheaper of a revealed first-column
//!   technology and an unknown gateway (Nanotechnology, Nuclear Fusion,
//!   Robotics);
//! - toward Smart Materials or Seasteads: the cheaper of a revealed first-column
//!   technology and an unknown gateway. If the host's quoted cost places
//!   the goal in the first occupied column, go straight to a gateway.
//!   Another technology in the same column cannot reveal it.
//!
//! ## Under Better Balanced Game
//!
//! Its prices put the three gateways between the two columns
//! (`future_technology::column_before`). A first-column technology hangs off the
//! tier before them (Composites, Guidance Systems, Lasers, Satellites, Stealth
//! Technology, Telecommunications) and nothing hangs off it. A second-column one
//! hangs off a gateway, and Offworld Mission off the second column. Ten of the
//! sixteen Series 5 seats of ours that learnt Smart Materials went on to one to
//! three first-column technologies before the lasers. In Game 18 Japan took
//! Cybernetics, behind Satellites, for two turns while its expedition was being
//! built. So there:
//! - toward Offworld Mission: a revealed technology behind a gateway first, then
//!   the cheaper unknown gateway. One behind an earlier technology opens nothing;
//! - toward Smart Materials or Seasteads: an unknown gateway or an unknown
//!   technology of the tier before, by the cost of the road for the chance that
//!   the goal shows on it. A revealed technology shows neither.
//!
//! "Cheapest" is the host's remaining cost of the whole road, so a boost in
//! hand counts. Only technologies the host says can be researched now are
//! stepped on. Leave a revealed goal to the ordinary beeline unless the
//! prerequisites of every outstanding Offworld Mission parent are missing
//! from the export and only one fixed gateway is still closed. In a
//! simulated game the drawn layout is the game's own and nothing here
//! runs. Off, nothing moves.

use super::*;

/// What a step opens, for the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HiddenGoalOpening {
    /// A revealed future technology behind another future technology: the
    /// column Offworld Mission hangs off.
    SecondColumn,
    /// A revealed future technology behind the last fixed column.
    FirstColumn,
    /// A technology of the last fixed column, which reveals the first.
    Gateway,
    /// A technology of the fixed column before that one, which reveals the first
    /// under Better Balanced Game.
    EarlyGateway,
}

/// How likely a goal still hidden after Nanotechnology shows at a gateway, and at
/// a technology of the tier before: a column each is as likely, a technology has
/// one or two parents, and most of the earlier six are known by then.
const GATEWAY_CHANCE: f64 = 9.0;
const EARLY_GATEWAY_CHANCE: f64 = 4.0;

/// The step research takes toward a hidden goal, and what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HiddenGoalStep {
    /// A required parent whose own prerequisites were not exported.
    pub incomplete: Option<Name>,
    /// The technology to research now.
    pub step: Name,
    /// The technology the road ends at.
    pub target: Name,
    pub opening: HiddenGoalOpening,
    /// Unknown technologies on the road, the target included.
    pub techs: usize,
}

impl AdvancedAi {
    /// The fixed technologies the randomized columns hang off: the dearest
    /// technologies of the last era the database fixes. Nanotechnology,
    /// Nuclear Fusion and Robotics in the shipped rules.
    pub(super) fn future_tree_gateways(g: &Game) -> Vec<Name> {
        let fixed = || {
            g.rules
                .techs
                .iter()
                .filter(|(_, spec)| !spec.random_prereqs)
        };
        let Some(era) = fixed().map(|(_, spec)| spec.era).max() else {
            return Vec::new();
        };
        let cost = fixed()
            .filter(|(_, spec)| spec.era == era)
            .map(|(_, spec)| spec.cost)
            .fold(f64::NEG_INFINITY, f64::max);
        fixed()
            .filter(|(_, spec)| spec.era == era && spec.cost >= cost)
            .map(|(name, _)| *name)
            .collect()
    }

    /// Where the gateways are dearer than the first randomized column, the fixed
    /// technologies that column hangs off: the dearest of the same era cheaper than
    /// it. Empty in the shipped rules, where it hangs off the gateways.
    pub(super) fn early_gateways(g: &Game) -> Vec<Name> {
        let techs = &g.rules.techs;
        let Some(first) = techs
            .values()
            .filter_map(|spec| spec.random_costs.first().copied())
            .min_by(f64::total_cmp)
        else {
            return Vec::new();
        };
        let Some(gateway) = Self::future_tree_gateways(g)
            .first()
            .map(|name| &techs[*name])
        else {
            return Vec::new();
        };
        if gateway.cost <= first {
            return Vec::new();
        }
        let earlier = || {
            techs.iter().filter(|(_, spec)| {
                !spec.random_prereqs && spec.era == gateway.era && spec.cost < first
            })
        };
        let dearest = earlier().map(|(_, spec)| spec.cost).fold(0.0, f64::max);
        earlier()
            .filter(|(_, spec)| spec.cost >= dearest)
            .map(|(name, _)| *name)
            .collect()
    }

    /// What is left of one technology: the host's quote, else the model's
    /// price at this speed.
    fn hidden_goal_remaining(g: &Game, pid: usize, tech: Name) -> f64 {
        g.host_remaining_research_cost(pid, tech)
            .unwrap_or_else(|| g.tech_cost(tech.as_str()))
    }

    /// The unknown technologies on the road to `target`, itself included.
    /// `None` when the host has not shown every one of them.
    pub(super) fn hidden_goal_road(g: &Game, pid: usize, target: Name) -> Option<Vec<Name>> {
        let known = &g.players[pid].techs;
        let mut road = vec![target];
        if let Some(ancestors) = g.rules.tech_ancestors.get(target.as_str()) {
            road.extend(
                ancestors
                    .iter()
                    .map(|ancestor| Name::new(ancestor))
                    .filter(|ancestor| !known.contains(ancestor)),
            );
        }
        road.iter()
            .all(|tech| g.host_research_prerequisites_revealed(*tech))
            .then_some(road)
    }

    /// The host prices a tech at its actual randomized-column cost, even
    /// before showing the prerequisites. Normalize with Offworld Mission's
    /// same-era quote so the native speed and era adjustment cancel. Require
    /// a revealed first-column quote to corroborate the rounded price. This
    /// distinguishes columns, not the hidden parents of any technology.
    fn hidden_goal_first_column_quoted(
        g: &Game,
        pid: usize,
        goal: Name,
        openers: &[(Name, HiddenGoalOpening)],
    ) -> bool {
        let spec = &g.rules.techs[goal.as_str()];
        let [first, second] = spec.random_costs.as_slice() else {
            return false;
        };
        let endcap = crate::name!("offworld_mission");
        let Some(endcap_spec) = g.rules.techs.get(endcap.as_str()) else {
            return false;
        };
        if endcap_spec.era != spec.era
            || !endcap_spec.random_costs.is_empty()
            || endcap_spec.cost <= 0.0
        {
            return false;
        }
        let Some(quotes) = g.host_research_quotes.get(&pid) else {
            return false;
        };
        let price = |tech| {
            quotes
                .get(&tech)?
                .cost
                .filter(|cost| cost.is_finite() && *cost > 0.0)
        };
        let (Some(goal_price), Some(endcap_price)) = (price(goal), price(endcap)) else {
            return false;
        };
        let era_scale = endcap_price / endcap_spec.cost;
        let first_price = era_scale * first;
        let second_price = era_scale * second;
        let cheap = (goal_price - first_price).abs() <= 1.0;
        let dear = (goal_price - second_price).abs() <= 1.0;
        if cheap == dear {
            return false;
        }
        if cheap {
            return openers.iter().any(|(tech, _)| {
                price(*tech).is_some_and(|cost| (cost - first_price).abs() <= 1.0)
            });
        }
        // The higher price is also the first occupied column when the
        // cheaper one is empty. Require a revealed example directly off
        // the gateways and agreeing prices for every unfinished sibling.
        // Never read an unrevealed prerequisite or the simulator's draw.
        let higher_quote =
            |tech| price(tech).is_some_and(|cost| (cost - second_price).abs() <= 1.0);
        openers.iter().any(|(tech, _)| {
            let node = &g.rules.techs[*tech];
            node.random_costs == spec.random_costs
                && !node.requires.is_empty()
                && node.requires.iter().all(|p| {
                    g.rules
                        .techs
                        .get(p.as_str())
                        .is_some_and(|root| root.random_tree_root)
                })
                && higher_quote(*tech)
        }) && g.rules.techs.iter().all(|(name, node)| {
            !node.random_prereqs
                || node.era != spec.era
                || node.random_costs != spec.random_costs
                || g.players[pid].techs.contains(name)
                || higher_quote(*name)
        })
    }

    /// The control mod exports a row only once the technology and each
    /// direct parent are revealed. Offworld Mission naming a parent with
    /// no row of its own means that parent is already revealed, but a
    /// technology one column further back is not. That first-column tech
    /// needs a fixed gateway. Its siblings cannot reveal it.
    ///
    /// In 093707Z at turn 215 Offworld Mission named Advanced Power Cells,
    /// but its own row did not appear until Robotics revealed Advanced AI.
    /// Cybernetics could be researched then and would not help.
    fn incomplete_launch_parent(g: &Game, pid: usize) -> Option<Name> {
        let goal = crate::name!("offworld_mission");
        if g.host_can_research(pid, goal) != Some(false) {
            return None;
        }
        let mut incomplete = None;
        for &parent in &g.rules.techs[goal].requires {
            if g.players[pid].techs.contains(&parent) {
                continue;
            }
            let node = g.rules.techs.get(parent.as_str())?;
            if !node.random_prereqs
                || node.random_costs.len() != 2
                || g.host_research_prerequisites_revealed(parent)
                || g.host_can_research(pid, parent).is_some()
            {
                return None;
            }
            incomplete.get_or_insert(parent);
        }
        incomplete
    }

    /// Only the selected lane can ask for a hidden step.
    pub(super) fn hidden_goal_step(
        &self,
        g: &Game,
        pid: usize,
        goal: &str,
    ) -> Option<HiddenGoalStep> {
        let enabled = if goal == "seasteads" {
            g.victory_conditions.diplomatic && self.diplo_match_point_tech(g, pid) == Some(goal)
        } else {
            self.hidden_goal_opens_the_future_tree && g.rules.space_race_techs().contains(&goal)
        };
        if !enabled {
            return None;
        }
        self.hidden_goal_step_for(g, pid, goal)
    }

    /// Fallback when a Diplomatic seat's own lane specialization already chose
    /// Seasteads below match point, but the ordinary beeline found no
    /// host-offered step because the simulator's guessed gateway finished
    /// while Seasteads stayed hidden on the host's real Future tree.
    pub(super) fn hidden_seasteads_fallback_step(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<HiddenGoalStep> {
        if !self.diplo_match_point_beelines
            || !g.victory_conditions.diplomatic
            || self.victory_target != Some(VictoryTarget::Diplomacy)
            || self.lane_lost
            || g.players[pid].techs.contains(&crate::name!("seasteads"))
        {
            return None;
        }
        self.hidden_goal_step_for(g, pid, "seasteads")
    }

    fn hidden_goal_step_for(&self, g: &Game, pid: usize, goal: &str) -> Option<HiddenGoalStep> {
        let goal_name = Name::new(goal);
        let spec = g.rules.techs.get(goal)?;
        let known = &g.players[pid].techs;
        if !spec.random_prereqs || spec.repeatable || known.contains(&goal_name) {
            return None;
        }
        // The host shows every fixed technology from turn one. A board with
        // none is a simulated game, whose drawn layout is the real one.
        let host_tree = g.rules.techs.iter().any(|(name, spec)| {
            !spec.random_prereqs && g.host_research_prerequisites_revealed(*name)
        });
        if !host_tree {
            return None;
        }
        let incomplete = if g.host_research_prerequisites_revealed(goal_name) {
            if goal != "offworld_mission" {
                return None;
            }
            Some(Self::incomplete_launch_parent(g, pid)?)
        } else {
            None
        };
        let open: Vec<Name> = g
            .available_techs(pid)
            .into_iter()
            .filter(|tech| g.host_can_research(pid, *tech) == Some(true))
            .collect();
        if open.is_empty() {
            return None;
        }
        let all_gateways = Self::future_tree_gateways(g);
        let mut gateways = all_gateways.clone();
        gateways.retain(|tech| !known.contains(tech));
        let early = Self::early_gateways(g);
        let mut second = Vec::new();
        let mut first = Vec::new();
        if incomplete.is_some() {
            // With two gateways left we don't know which one the missing
            // technology requires. Intervene only when the route is forced.
            if gateways.len() != 1 {
                return None;
            }
        } else {
            let randomized = |tech: &Name| {
                g.rules
                    .techs
                    .get(tech.as_str())
                    .is_some_and(|spec| spec.random_prereqs)
            };
            for (name, node) in g.rules.techs.iter() {
                if !node.random_prereqs
                    || node.repeatable
                    || known.contains(name)
                    || !g.host_research_prerequisites_revealed(*name)
                {
                    continue;
                }
                let behind_a_gateway = || node.requires.iter().any(|p| all_gateways.contains(p));
                if node.requires.iter().any(randomized) || (!early.is_empty() && behind_a_gateway())
                {
                    second.push((*name, HiddenGoalOpening::SecondColumn));
                } else if early.is_empty() {
                    first.push((*name, HiddenGoalOpening::FirstColumn));
                }
            }
            if early.is_empty()
                && !gateways.is_empty()
                && Self::hidden_goal_first_column_quoted(g, pid, goal_name, &first)
            {
                first.clear();
            }
        }
        first.extend(
            gateways
                .into_iter()
                .map(|tech| (tech, HiddenGoalOpening::Gateway)),
        );
        // The node behind both columns (no column cost of its own) is shown
        // by a second-column node; a column node never is.
        let behind_the_columns = spec.random_costs.is_empty();
        let tiers = if behind_the_columns {
            vec![second, first]
        } else {
            first.extend(
                early
                    .iter()
                    .filter(|tech| !known.contains(*tech))
                    .map(|tech| (*tech, HiddenGoalOpening::EarlyGateway)),
            );
            vec![first]
        };
        // Better Balanced Game shows a column node at two kinds of technology. A
        // road is worth the chances of all it passes.
        let chance = |road: &[Name]| {
            if behind_the_columns || early.is_empty() {
                return 1.0;
            }
            road.iter()
                .map(|tech| {
                    if all_gateways.contains(tech) {
                        GATEWAY_CHANCE
                    } else if early.contains(tech) {
                        EARLY_GATEWAY_CHANCE
                    } else {
                        0.0
                    }
                })
                .sum::<f64>()
        };
        let remaining = |tech: &Name| Self::hidden_goal_remaining(g, pid, *tech);
        for tier in tiers {
            let mut best: Option<(f64, HiddenGoalStep)> = None;
            for (target, opening) in tier {
                let Some(road) = Self::hidden_goal_road(g, pid, target) else {
                    continue;
                };
                let Some(step) = road
                    .iter()
                    .copied()
                    .filter(|tech| open.contains(tech))
                    .min_by(|a, b| remaining(a).total_cmp(&remaining(b)).then(a.cmp(b)))
                else {
                    continue;
                };
                let cost = road.iter().map(remaining).sum::<f64>() / chance(&road);
                if best.as_ref().is_none_or(|(seen, old)| {
                    cost < *seen || (cost == *seen && target < old.target)
                }) {
                    best = Some((
                        cost,
                        HiddenGoalStep {
                            incomplete,
                            step,
                            target,
                            opening,
                            techs: road.len(),
                        },
                    ));
                }
            }
            if let Some((_, step)) = best {
                return Some(step);
            }
        }
        None
    }

    /// The journal's reason for a `hidden_goal_step`.
    pub(super) fn hidden_goal_reason(goal: &str, opening: &HiddenGoalStep) -> String {
        let what = match opening.opening {
            HiddenGoalOpening::SecondColumn => {
                "a revealed future technology of the column it hangs off"
            }
            HiddenGoalOpening::FirstColumn => {
                "a revealed future technology, which shows the column behind it"
            }
            HiddenGoalOpening::Gateway => {
                "one of the last fixed technologies, which show the future tree"
            }
            HiddenGoalOpening::EarlyGateway => {
                "a fixed technology that shows the first future column"
            }
        };
        let tag = if goal == "seasteads" {
            "diplo-match-point-beelines-the-points"
        } else {
            "hidden-goal-opens-the-future-tree"
        };
        let missing = if let Some(parent) = opening.incomplete {
            format!(
                "{} requires {} whose prerequisites are not yet visible",
                plain(goal),
                plain(parent.as_str())
            )
        } else {
            format!("{} is not on the visible tree yet", plain(goal))
        };
        format!(
            "{tag}: {missing}; the cheapest road is to {}, {what}, {} technolog{} away",
            plain(opening.target.as_str()),
            opening.techs,
            if opening.techs == 1 { "y" } else { "ies" }
        )
    }
}

#[cfg(test)]
mod tests;
