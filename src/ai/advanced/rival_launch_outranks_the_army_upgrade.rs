//! `rival-launch-outranks-the-army-upgrade`: once a rival major has landed a
//! space project, a Science seat without Rocketry researches toward Rocketry
//! ahead of the wartime army modernization chain, so its first Spaceport is
//! not waiting on a tank.
//!
//! **Why (Indefinite Benchmarking Tourney, 2026-11-28/29).** The reviewer named
//! `spaceport-late-while-trailing-science` in 7 of 40 games. In every one the
//! first Spaceport was ordered 2-5 turns after Rocketry, so the order itself
//! was on time; Rocketry was late. In five games it came 4-10 turns after
//! Radio. In the other two the "modernize the standing army at war" arm held
//! the research slot after a rival had started landing:
//! - civvis-t7-20261128T160210Z (Lv 6): Replaceable Parts, Printing, Military
//!   Science, Rifling, Steel, Advanced Ballistics, Refining, Combustion,
//!   Plastics and Synthetic Materials took t144-t163, while Mapuche had landed
//!   its first project by t149. Chemistry followed at t166 and Rocketry at t168,
//!   35 turns after Radio. The Spaceport was ordered t171 and stood t182, and
//!   the rival won on Technology at t207 with our launches at 2 of 4.
//! - civvis-t7-20261129T032013Z (Lv 8): Brazil had landed projects from t131.
//!   Siege Tactics to Combustion took t136-t148, Plastics and Synthetic
//!   Materials t155-t164, and Rocketry came at t165, 35 turns after Radio. The
//!   Spaceport was ordered t167 and never finished before Brazil's t178 win.
//!
//! The arm sits right behind `first-launch-keeps-research` (they never meet:
//! that one needs Rocketry known) and ahead of the Education and wartime
//! modernization arms. Every earlier arm keeps its place: walls, opening
//! defenders, barbarian emergencies, committed breakthroughs, siege packages,
//! fuel and named production technology. It holds through Recovery, which is
//! when 160210Z ran its modernization chain. Off, it answers `None`.

use super::*;

impl AdvancedAi {
    /// The rival that has landed the most space projects, and how many, when
    /// at least one major other than `pid` has landed one.
    pub(super) fn rival_launch_leader(g: &Game, pid: usize) -> Option<(usize, usize)> {
        g.players
            .iter()
            .filter(|rival| {
                rival.id != pid && rival.alive && !rival.is_minor && !rival.is_barbarian
            })
            .map(|rival| (rival.id, Self::science_denial_stages(g, rival.id)))
            .filter(|(_, landed)| *landed > 0)
            .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
    }

    /// `Some("rocketry")` while the gene is on, this seat races for Science
    /// with the space race open, Rocketry is unknown, and a rival has landed a
    /// space project. `None` otherwise.
    pub(super) fn rival_launch_rocketry_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        let rocketry = crate::name!("rocketry");
        if !self.rival_launch_outranks_the_army_upgrade
            || self.space_race_excluded()
            || !g.victory_conditions.science
            || self.raced_target() != Some(VictoryTarget::Science)
            || !g.rules.techs.contains_key(&rocketry)
            || g.players[pid].techs.contains(&rocketry)
        {
            return None;
        }
        Self::rival_launch_leader(g, pid).map(|_| "rocketry")
    }

    /// The journal reason for a research step this gene chose.
    pub(super) fn rival_launch_research_reason(&self, g: &Game, pid: usize, step: &str) -> String {
        let (civ, landed) = Self::rival_launch_leader(g, pid)
            .map(|(rival, landed)| (g.players[rival].civ.clone(), landed))
            .unwrap_or_default();
        format!(
            "rival-launch-outranks-the-army-upgrade: the {step} step toward rocketry; {civ} has \
             landed {landed} space project(s), and our first Spaceport waits on Rocketry, not \
             on the army upgrade"
        )
    }
}

#[cfg(test)]
mod tests;
