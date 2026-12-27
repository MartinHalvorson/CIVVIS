//! `congress-denies-runaway-space-and-gp`: use World Congress ballots to
//! halve runaway Space Race projects (`public_works_program` Outcome B), ban
//! runaway Great Person classes (`patronage` Outcome B), and score the three
//! previously unscored Gathering Storm resolutions (`espionage_pact`,
//! `sovereignty`, `public_relations`).
//!
//! **Why.** In `diplomacy.rs`:
//! - `public_works_program` scored `("A", false) => 65.0` above `("B", false)
//!   => 25.0`, causing non-Science seats to vote `+100%` Production for rival
//!   Space projects instead of `-50%` Production whenever rival queues are
//!   hidden (always true in live Civ VI).
//! - `patronage` hardcoded `-100.0` for Outcome B, never denying Great
//!   Scientists/Engineers to a Space runaway or Great Artists/Musicians to a
//!   Culture threat.
//! - `espionage_pact`, `sovereignty`, and `public_relations` all fell through
//!   to `_ => 0.0`, wasting both strategic leverage and `+1` DVP ballot wins.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Override score for World Congress resolutions covered by
    /// `congress-denies-runaway-space-and-gp`. Returns `None` while off or
    /// when the default handler should run.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn congress_denial_and_missing_res_score(
        &self,
        g: &Game,
        pid: usize,
        resolution: &crate::game::CongressResolution,
        strategy: GrandStrategy,
        counter_target: Option<usize>,
        outcome: &str,
        target: &str,
        target_player: Option<usize>,
    ) -> Option<f64> {
        if !self.congress_denies_runaway_space_and_gp || !self.plays_planning_rules() {
            return None;
        }

        let own_space_projects = g.players[pid].science_projects.len();
        let own_has_spaceport = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.city_has_district_family(&g.cities[&cid], crate::name!("spaceport")));
        let player_sci = |who: usize| {
            g.player_city_ids(who)
                .into_iter()
                .map(|cid| g.city_yields(cid).science)
                .sum::<f64>()
        };
        let own_sci = player_sci(pid).max(1.0);
        let space_runaway_rival = g.players.iter().any(|p| {
            p.id != pid
                && p.alive
                && p.is_major()
                && !g.same_team(pid, p.id)
                && g.has_met(pid, p.id)
                && (p.science_projects.len() > own_space_projects
                    || (!p.science_projects.is_empty() && own_space_projects == 0)
                    || (g.world_era >= 5 && player_sci(p.id) >= own_sci * 1.25))
        });
        let is_science_seat = strategy == GrandStrategy::Science
            || self.active_victory_target(g) == Some(VictoryTarget::Science);
        let is_culture_seat = strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);

        match resolution.id.as_str() {
            "public_works_program" => {
                let target_name = Name::new(target);
                if !Game::is_space_project(&target_name) {
                    return None;
                }
                let own_queued = g.player_city_ids(pid).into_iter().any(|cid| {
                    g.cities[&cid].queue.iter().any(
                        |item| matches!(item, Item::Project { project } if *project == target_name),
                    )
                });
                if own_queued || (is_science_seat && !space_runaway_rival) {
                    return None;
                }
                if space_runaway_rival {
                    return Some(match outcome {
                        "B" => 360.0,
                        "A" => -180.0,
                        _ => 0.0,
                    });
                }
                None
            }
            "patronage" => {
                if outcome != "B" {
                    return None;
                }
                if !is_science_seat
                    && space_runaway_rival
                    && matches!(target, "scientist" | "engineer")
                {
                    return Some(if target == "scientist" { 315.0 } else { 295.0 });
                }
                if !is_culture_seat
                    && g.world_era >= 4
                    && !self.culture_open_borders_threats(g, pid).is_empty()
                    && matches!(target, "musician" | "artist" | "writer")
                {
                    return Some(305.0);
                }
                None
            }
            "espionage_pact" => {
                let score = match (outcome, target) {
                    // Science seats running a Spaceport ban Disrupt Rocketry.
                    ("B", "disrupt_rocketry") if is_science_seat || own_has_spaceport => 320.0,
                    ("A", "disrupt_rocketry") if is_science_seat || own_has_spaceport => -220.0,
                    // Non-Science seats boost Disrupt Rocketry against a Space runaway.
                    ("A", "disrupt_rocketry") if space_runaway_rival => 330.0,
                    ("B", "disrupt_rocketry") if space_runaway_rival => -180.0,
                    // Culture seats shield their Great Works from heists.
                    ("B", "great_work_heist") if is_culture_seat => 250.0,
                    ("A", "great_work_heist") if is_culture_seat => -160.0,
                    // Otherwise boost economic/tech espionage.
                    ("A", "siphon_funds") => 185.0,
                    ("A", "steal_tech_boost") => 175.0,
                    ("B", "recruit_partisans") => 140.0,
                    ("A", _) => 50.0,
                    ("B", _) => 20.0,
                    _ => 0.0,
                };
                Some(score)
            }
            "sovereignty" => {
                let preferred_kind = match strategy {
                    GrandStrategy::Science => "scientific",
                    GrandStrategy::Culture => "cultural",
                    GrandStrategy::Religion => "religious",
                    GrandStrategy::Diplomacy => "trade",
                    GrandStrategy::Conquest | GrandStrategy::Recovery => "militaristic",
                    GrandStrategy::Expansion => "industrial",
                };
                let mut own_suz = 0.0_f64;
                let mut rival_suz = 0.0_f64;
                for minor in g.players.iter().filter(|p| p.alive && p.is_city_state()) {
                    let kind = g
                        .rules
                        .city_states
                        .roster
                        .iter()
                        .find(|seat| seat.name == minor.civ.as_str())
                        .map(|seat| seat.kind.as_str());
                    if kind != Some(target) {
                        continue;
                    }
                    match g.suzerain_of(minor.id) {
                        Some(holder) if holder == pid => own_suz += 1.0,
                        Some(_) => rival_suz += 1.0,
                        None => {}
                    }
                }
                let lane_bonus = if target == preferred_kind { 110.0 } else { 0.0 };
                let score = match outcome {
                    "A" => 130.0 + lane_bonus + own_suz * 65.0,
                    "B" if own_suz > 0.0 => -220.0 - own_suz * 80.0,
                    "B" if rival_suz >= 2.0 => 165.0 + rival_suz * 55.0 - lane_bonus,
                    "B" => 25.0 + rival_suz * 35.0 - lane_bonus,
                    _ => 0.0,
                };
                Some(score)
            }
            "public_relations" => {
                let at_major_war = g.players.iter().any(|p| {
                    p.alive && !p.is_city_state() && p.id != pid && g.is_at_war(pid, p.id)
                });
                let score = match (outcome, target_player) {
                    ("B", Some(t))
                        if t == pid && (strategy == GrandStrategy::Conquest || at_major_war) =>
                    {
                        265.0
                    }
                    ("A", Some(t)) if t == pid => -180.0,
                    ("A", Some(t)) if Some(t) == counter_target && t != pid => 210.0,
                    ("B", Some(t)) if t == pid => 150.0,
                    ("A", Some(_)) => 45.0,
                    _ => 15.0,
                };
                Some(score)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::CongressResolution;

    fn resolution(id: &str, choices: &[&str]) -> CongressResolution {
        CongressResolution {
            id: id.to_string(),
            name: id.to_string(),
            choices: choices.iter().map(|s| (*s).to_string()).collect(),
            ballots: BTreeMap::new(),
        }
    }

    fn space_threat_board() -> Game {
        let mut g = Game::new_with(crate::game::GameOptions::new(3, 24, 16, 222_001, 200, 0));
        g.world_era = 6;
        g.met.insert((0, 1));
        g.met.insert((1, 0));
        g.players[1]
            .science_projects
            .insert(crate::name!("launch_earth_satellite"));
        g.board_written();
        g
    }

    #[test]
    fn congress_denial_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().congress_denies_runaway_space_and_gp);
        assert!(!AdvancedAi::legacy().congress_denies_runaway_space_and_gp);

        let g = space_threat_board();
        let res = resolution(
            "public_works_program",
            &["A:exoplanet_expedition", "B:exoplanet_expedition"],
        );
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_congress_denies_runaway_space_and_gp();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.congress_denial_and_missing_res_score(
                &g,
                0,
                &res,
                GrandStrategy::Diplomacy,
                Some(1),
                "B",
                "exoplanet_expedition",
                None,
            ),
            None
        );
    }

    #[test]
    fn halves_runaway_space_projects_bans_scientist_and_scores_espionage_pact() {
        let g = space_threat_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_congress_denies_runaway_space_and_gp();

        let pwp = resolution(
            "public_works_program",
            &["A:exoplanet_expedition", "B:exoplanet_expedition"],
        );
        assert_eq!(
            on.choose_congress_vote(&g, 0, &pwp, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("B:exoplanet_expedition")
        );

        let pat = resolution("patronage", &["A:merchant", "B:scientist", "A:scientist"]);
        assert_eq!(
            on.choose_congress_vote(&g, 0, &pat, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("B:scientist")
        );

        let esp = resolution(
            "espionage_pact",
            &["A:siphon_funds", "A:disrupt_rocketry", "B:disrupt_rocketry"],
        );
        assert_eq!(
            on.choose_congress_vote(&g, 0, &esp, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("A:disrupt_rocketry")
        );
    }
}
