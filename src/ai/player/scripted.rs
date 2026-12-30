//! A scripted agent seated as a player: it plans on what its civilization
//! can see, as every other rated agent does.
//!
//! Operator, 2026-12-13, on being told that the Elo tables' agents planned on
//! the whole board: "we should abide by honest play at all times, even when
//! testing. this will also ensure we are rewarding the right genes."
//!
//! `BasicAi` is one script and three things sit behind it: the city-states,
//! the Barbarians and TrainingWheels, the roster's scripted player. The first
//! two are the game's own and read the board as they always have. The third
//! is a player with a rating, and until now it read the board too: where the
//! unexplored land was good, where a rival's army stood, what a city it had
//! never met was building. [`ScriptedSeat`] is TrainingWheels with the same
//! contract a planner has (`take_turn` in the parent module): the script
//! writes its turn on a fog-redacted copy of the board
//! (`Game::player_decision_view`) and the orders it wrote are replayed on the
//! board, which may refuse them.
//!
//! The script is not changed. It is the body `AdvancedAi` already runs on a
//! view as its city governor, so a view is a board it has always played on.
use std::collections::BTreeSet;
use std::sync::Arc;

use super::{
    block_refused_city_sites, block_refused_production, execute_frame_recorded,
    execute_observed_action_recorded, record_replan, REPLAN_FRAMES,
};
use crate::ai::finishing::WarFinishingVolley;
use crate::ai::{Ai, BasicAi, SiteShortcuts};
use crate::game::{Action, Game, Item, PlanningRole};
use crate::reasoning::Journal;
use crate::Pos;

/// The scripted player at a table. Fog-honest as built; a table can turn
/// that over for a tool that measures the difference (`Ai::set_fog_honest`).
#[derive(Clone)]
pub struct ScriptedSeat {
    script: BasicAi,
    fog_honest: bool,
    /// Sites the board refused this seat a city on. Kept for the game, as a
    /// planner's are, so the script is not sent back to one every turn.
    refused_city_sites: BTreeSet<Pos>,
}

impl ScriptedSeat {
    pub fn new(script: BasicAi) -> Self {
        Self {
            script,
            fog_honest: true,
            refused_city_sites: BTreeSet::new(),
        }
    }
}

impl Ai for ScriptedSeat {
    fn uses_player_observation(&self) -> bool {
        self.fog_honest
    }

    fn take_turn(&mut self, game: &mut Game, pid: usize) {
        let player = &game.players[pid];
        if self.fog_honest && player.is_major() {
            take_turn(&mut self.script, &mut self.refused_city_sites, game, pid);
        } else {
            self.script.take_turn(game, pid);
        }
    }

    fn set_fog_honest(&mut self, on: bool) {
        self.fog_honest = on;
    }

    fn fork(&self) -> Option<Box<dyn Ai + Send>> {
        Some(Box::new(self.clone()))
    }

    fn attach_journal(&mut self, journal: Journal) {
        self.script.attach_journal(journal);
    }

    fn set_site_shortcuts(&mut self, shortcuts: SiteShortcuts) {
        self.script.set_site_shortcuts(shortcuts);
    }

    fn site_shortcuts(&self) -> SiteShortcuts {
        self.script.site_shortcuts()
    }

    fn save_memory(&self) -> Option<crate::ai::SavedAiMemory> {
        let mut saved = self.script.save_basic_memory();
        saved.refused_city_sites = self.refused_city_sites.clone();
        (!saved.is_empty()).then_some(saved)
    }

    fn restore_memory(&mut self, memory: crate::ai::SavedAiMemory) {
        self.script.restore_basic_memory(&memory);
        self.refused_city_sites = memory.refused_city_sites;
    }
}

/// One turn of the script through fog: observe, write the turn on the view,
/// replay it on the board, and look again when the board answered with
/// something the view could not have shown (a discovery, a fight's result, a
/// refusal). The same frames and the same per-order executor as a planner's
/// turn, without the parts only a planner has.
fn take_turn(script: &mut BasicAi, refused_sites: &mut BTreeSet<Pos>, game: &mut Game, pid: usize) {
    // Production orders the board refused this turn, so the next frame's
    // view does not offer them again.
    let mut refused: Vec<(u32, Item)> = Vec::new();
    for frame in 0..=REPLAN_FRAMES {
        if game.current != pid || game.winner.is_some() {
            return;
        }
        let mut view = game.player_decision_view(pid);
        // The script's closing `EndTurn` only moves the view's cursor; the
        // board's turn is closed below.
        view.set_planning_role(PlanningRole::Seat);
        block_refused_production(&mut view, &refused);
        block_refused_city_sites(&mut view, refused_sites);
        // What the settler lens shows a person holding a Settler.
        if view.observed_settlement_loyalty.is_none()
            && game
                .player_unit_ids(pid)
                .iter()
                .any(|uid| game.units[uid].kind == "settler")
        {
            view.observed_settlement_loyalty = Some(Arc::new(game.board_settler_lens(pid)));
        }
        let begin = view.log.len();
        script.take_turn(&mut view, pid);
        game.players[pid]
            .counters
            .adopt_notes(&view.players[pid].counters);
        // Governor preferences are the player's decisions, not predictions.
        let seat = &view.players[pid];
        if game.players[pid].citizen_food_bias.to_bits() != seat.citizen_food_bias.to_bits()
            || game.players[pid].city_directives != seat.city_directives
        {
            game.players[pid].citizen_food_bias = seat.citizen_food_bias;
            game.players[pid].city_directives = seat.city_directives.clone();
            game.board_written();
        }
        let mut movement = Vec::new();
        let changed = if frame == REPLAN_FRAMES {
            // No frame follows, so a refused order is stepped past and the
            // orders behind it still run.
            let mut changed = false;
            for (seat, action) in view.log.since(begin) {
                if game.current != pid || game.winner.is_some() {
                    break;
                }
                if *seat != pid || matches!(action, Action::EndTurn) {
                    continue;
                }
                match execute_observed_action_recorded(
                    game,
                    pid,
                    action,
                    &mut movement,
                    &mut refused,
                    refused_sites,
                ) {
                    Some(refresh) => changed |= refresh,
                    None if game.current == pid && game.winner.is_none() => changed = true,
                    None => break,
                }
            }
            changed
        } else {
            execute_frame_recorded(
                game,
                pid,
                &WarFinishingVolley::default(),
                view.log.since(begin),
                &mut movement,
                &mut refused,
                refused_sites,
            )
        };
        if !changed {
            break;
        }
        record_replan(game, pid);
    }
    // A fight's rolled outcome can leave a city to keep or free that the
    // view never held. Settle it, then close the turn.
    for _ in 0..64 {
        if game.current != pid || game.winner.is_some() {
            break;
        }
        game.fortify_idle_soldiers(pid);
        if game.apply(pid, &Action::EndTurn).is_ok() {
            break;
        }
        let resolution = game
            .legal_city_disposition_actions(pid)
            .into_iter()
            .find(|action| {
                matches!(
                    action,
                    Action::KeepCity { .. } | Action::LiberateCity { .. }
                )
            });
        let Some(action) = resolution else {
            break;
        };
        if game.apply(pid, &action).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::run_game;
    use crate::game::GameOptions;

    fn table(seed: u64) -> (Game, Vec<Box<dyn Ai + Send>>) {
        let game = Game::new_with(GameOptions::new(3, 32, 20, seed, 60, 1));
        let fleet = game
            .players
            .iter()
            .map(|player| -> Box<dyn Ai + Send> {
                if !player.is_major() {
                    Box::new(BasicAi::new())
                } else {
                    Box::new(ScriptedSeat::new(BasicAi::new()))
                }
            })
            .collect();
        (game, fleet)
    }

    /// The scripted player says it plans through fog, a table can turn that
    /// over, and a copy of it plays the same way.
    #[test]
    fn the_scripted_player_plans_through_fog_until_a_table_says_otherwise() {
        let mut seat = ScriptedSeat::new(BasicAi::new());
        assert!(seat.uses_player_observation());
        assert!(seat.fork().expect("a copy").uses_player_observation());
        seat.set_fog_honest(false);
        assert!(!seat.uses_player_observation());
        assert!(!seat.fork().expect("a copy").uses_player_observation());
    }

    /// A game of scripted players through fog is a whole game: every major
    /// founds its capital, grows past it, researches, and the turns run to
    /// the limit or a winner. Nothing here is a strength claim; it is that
    /// the script still plays when it is handed only what it can see.
    #[test]
    fn scripted_players_play_a_whole_game_through_fog() {
        let (mut game, mut fleet) = table(90_417);
        run_game(&mut game, &mut fleet);
        assert!(
            game.winner.is_some() || game.turn > game.max_turns,
            "the game stopped at turn {}",
            game.turn
        );
        for (pid, player) in game.players.iter().enumerate() {
            if !player.is_major() {
                continue;
            }
            assert!(
                !game.player_city_ids(pid).is_empty() || !player.alive,
                "seat {pid} never founded a city"
            );
            // Two or three cities on this script finish three to five
            // technologies in sixty turns, by what the barbarians leave them.
            assert!(player.techs.len() >= 3, "seat {pid} hardly researched");
            assert!(
                player.counters.get("player:replans").copied().unwrap_or(0) > 0,
                "seat {pid} never looked again after a discovery"
            );
        }
    }

    /// The turn is written on a view, so the script's orders reach the board
    /// through the executor and nothing else does: the board holds no order
    /// the view did not log, and a seat that is told to read the board plays
    /// a different game from the same seed.
    #[test]
    fn the_fog_changes_the_game_the_script_plays() {
        let played = |fog: bool| {
            let (mut game, mut fleet) = table(90_418);
            for seat in &mut fleet {
                seat.set_fog_honest(fog);
            }
            run_game(&mut game, &mut fleet);
            serde_json::to_string(&game.log).expect("the action log serializes")
        };
        assert_eq!(played(true), played(true), "the same game twice");
        assert_ne!(
            played(true),
            played(false),
            "a script that reads the whole board explores and settles differently"
        );
    }
}
