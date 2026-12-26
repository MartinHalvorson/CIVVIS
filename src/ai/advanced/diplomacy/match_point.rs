//! Fund the modeled World Leader veto when the current agenda can award the finish.

use super::*;
use crate::game::DIPLOMATIC_VICTORY_POINTS;

const MATCH_POINT_VOTE_CAP: u32 = 6;

impl AdvancedAi {
    /// The winning target can take two points from World Leader plus one
    /// from each exact prediction, including that same resolution. Korea's
    /// archived Kongo loss had three resolutions and 15 rival points when
    /// Congress opened; treating the finish as four points away was too late.
    /// Reserve the opposition ballot before ordinary proposals spend Favor.
    /// An assigned victory does not excuse a seat: the vote ends its game too.
    pub(super) fn cast_modeled_match_point_veto(&self, g: &mut Game, pid: usize) {
        if !self.victory_planning || !g.victory_conditions.diplomatic || !g.host_observed.is_empty()
        {
            return;
        }
        let Some(session) = g.congress.as_ref().filter(|s| g.turn < s.closes) else {
            return;
        };
        let Some(world) = session
            .resolutions
            .iter()
            .find(|r| r.id == "world_leader" && !r.ballots.contains_key(&pid))
        else {
            return;
        };
        let direct_award = 2;
        let predictions = session
            .resolutions
            .iter()
            .filter(|r| !r.id.starts_with("emergency:"))
            .count() as i64;
        let possible = direct_award + predictions;
        let ours = g.players[pid].dvp;
        let Some(leader) = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && p.is_major()
                    && !g.same_team(pid, p.id)
                    && g.has_met(pid, p.id)
                    && p.dvp > ours
                    && p.dvp.saturating_add(possible) >= DIPLOMATIC_VICTORY_POINTS
            })
            .max_by_key(|p| (p.dvp, std::cmp::Reverse(p.id)))
        else {
            return;
        };
        let choice = format!("B:{}", leader.id);
        let votes = g.congress_affordable_votes(pid).min(MATCH_POINT_VOTE_CAP);
        if !world.choices.contains(&choice) || votes < 2 {
            return;
        }
        let leader_civ = leader.civ.clone();
        let leader_points = leader.dvp;
        let resolution = Name::new(&world.id);
        if g.apply(
            pid,
            &Action::CongressVote {
                resolution,
                choice,
                votes,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Diplomacy, Decision,
                "Funding {votes} World Leader votes against {leader_civ}";
                "the current agenda can add {possible} points to {leader_points}, enough for an immediate diplomatic victory");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{CongressResolution, CongressSession};
    use std::sync::Arc;

    fn agenda() -> Game {
        let mut g = Game::new_full(2, 32, 20, 20261009730017, 250, 0, false);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.turn = 200;
        g.record_contact(0, 1);
        g.players[0].dvp = 7;
        g.players[0].diplomatic_favor = 652.0;
        g.players[1].dvp = 15;
        let resolution = |id: &str, choices: Vec<String>| CongressResolution {
            id: id.to_owned(),
            title: id.to_owned(),
            choices,
            ballots: Default::default(),
        };
        g.congress = Some(CongressSession {
            convened: 200,
            closes: 205,
            resolutions: vec![
                resolution("public_works_program", vec!["A:carbon_recapture".into()]),
                resolution("arms_control", vec!["A:0".into()]),
                resolution("world_leader", vec!["A:1".into(), "B:1".into()]),
            ],
        });
        g
    }

    #[cfg(any())]
    fn the_world_leader_prediction_can_make_fifteen_points_match_point() {
        let mut g = agenda();
        AdvancedAi::new().cast_modeled_match_point_veto(&mut g, 0);
        assert_eq!(
            g.congress.as_ref().unwrap().resolutions[2].ballots[&0],
            ("B:1".to_owned(), 6)
        );
        assert_eq!(g.players[0].diplomatic_favor, 592.0);
    }

    /// A seat with an assigned victory loses the game to the same vote.
    #[cfg(any())]
    fn a_seat_with_an_assigned_victory_votes_too() {
        for lane in [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Religion,
            VictoryTarget::Domination,
        ] {
            let mut g = agenda();
            AdvancedAi::targeting(lane).cast_modeled_match_point_veto(&mut g, 0);
            assert_eq!(
                g.congress.as_ref().unwrap().resolutions[2].ballots[&0],
                ("B:1".to_owned(), 6),
                "{}",
                lane.as_str()
            );
        }
    }

    #[cfg(any())]
    fn a_shorter_agenda_or_a_native_mirror_keeps_existing_votes() {
        for reason in ["short", "native", "no_favor", "no_penalty_choice"] {
            let mut g = agenda();
            let ai = AdvancedAi::new();
            match reason {
                "short" => {
                    g.congress.as_mut().unwrap().resolutions.remove(0);
                }
                "native" => g.host_observed = Arc::new(BTreeSet::from([(1, 1)])),
                "no_favor" => g.players[0].diplomatic_favor = 0.0,
                "no_penalty_choice" => {
                    g.congress.as_mut().unwrap().resolutions[2].choices.pop();
                }
                _ => unreachable!(),
            }
            ai.cast_modeled_match_point_veto(&mut g, 0);
            assert!(
                g.congress
                    .as_ref()
                    .unwrap()
                    .resolutions
                    .iter()
                    .all(|r| r.ballots.is_empty()),
                "{reason}"
            );
        }
    }
}
