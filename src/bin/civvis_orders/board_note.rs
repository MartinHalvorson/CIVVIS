//! What the board looked like around the turn, for the reply's note.
//!
//! An empty reply reads the same whether CIVVIS chose to do nothing or could
//! do nothing: a stopped game, an army with no movement, a war that is not
//! legal in its model and a unit it cannot name all come out as no orders.
//! These figures tell them apart. Nothing reads them back into play.

use super::*;

/// The reply's note: what the decision did and saw, in short pieces.
pub(super) trait Note {
    /// Add `name=count`, unless nothing was counted.
    fn push_count(&mut self, name: &str, count: usize);
}

impl Note for Vec<String> {
    fn push_count(&mut self, name: &str, count: usize) {
        if count > 0 {
            self.push(format!("{name}={count}"));
        }
    }
}

/// The board as it stood before the turn was taken. Counted afterwards, a
/// healthy turn reads as an army that cannot move.
pub(super) struct BeforeTurn {
    pub(super) legal_actions: usize,
    pub(super) legal_wars: usize,
    pub(super) movable: usize,
    /// The length of the game's log, where this turn's own entries start.
    pub(super) logged: usize,
}

impl BeforeTurn {
    /// Before a turn that nobody will be told about.
    pub(super) fn uncounted(logged: usize) -> Self {
        Self {
            legal_actions: 0,
            legal_wars: 0,
            movable: 0,
            logged,
        }
    }
}

/// Whether `action` opens a war, with a casus belli or without.
pub(super) fn declares_war(action: &Action) -> bool {
    matches!(
        action,
        Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
    )
}

/// How many of the seat's units can still move.
pub(super) fn movable(game: &civvis::game::Game) -> usize {
    game.units
        .values()
        .filter(|unit| unit.owner == 0 && unit.moves_left > 0.0)
        .count()
}

/// Add how the plan came about: the attacks the model refused, the genes held
/// off, the Traders that waited and the volley that opened the turn.
pub(super) fn append_plan_note(
    mirror_state: &mirror::LiveMirror,
    withheld: &[String],
    traders: &[String],
    finishers: &civvis::ai::finishing::WarFinishingVolley,
    note: &mut Vec<String>,
) {
    // Which rule refused the army its attacks. Of 87 declined on one replayed
    // run the model rejected 45 outright rather than judging them bad, and
    // `do_ranged` alone refuses for seven reasons. A named one can be repaired.
    let census = civvis::ai::AdvancedAi::illegal_attack_census();
    if !census.is_empty() {
        let named: Vec<String> = census
            .iter()
            .take(6)
            .map(|(why, count)| format!("{why}={count}"))
            .collect();
        note.push(format!("illegal_attacks [{}]", named.join("; ")));
    }
    // A control arm that does not say so in its own run log is one nobody can
    // trust afterwards.
    if !withheld.is_empty() {
        note.push(format!("withheld=[{}]", withheld.join(",")));
    }
    if !traders.is_empty() {
        note.push(format!(
            "traders capacity={} active={} [{}]",
            mirror_state.game.trade_capacity(0),
            mirror_state.game.active_routes(0),
            traders.join("; ")
        ));
    }
    note.push_count(
        "war_unit_finishing_roll_rejections",
        finishers.roll_rejections,
    );
    note.push_count(
        "war_unit_finishing_survival_rejections",
        finishers.survival_rejections,
    );
    if finishers.targets > 0 {
        note.push(format!(
            "war_unit_finishing_volleys={} attacks={} reserves={}",
            finishers.targets,
            finishers.actions.len(),
            finishers.reserves,
        ));
    }
}

/// Add the board's figures to the reply's note.
pub(super) fn append_board_note(
    mirror_state: &mirror::LiveMirror,
    snapshot: &mirror::Snapshot,
    before: &BeforeTurn,
    note: &mut Vec<String>,
) {
    let game = &mirror_state.game;
    let units = game.units.values().filter(|unit| unit.owner == 0).count();
    let cities = game.cities.values().filter(|city| city.owner == 0).count();
    // A unit with no Civ 6 counterpart takes orders that vanish: CIVVIS
    // believes a Settler is marching while nothing moves in the real game.
    let phantom: Vec<String> = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && !mirror_state.civ6_of.contains_key(&unit.id))
        .map(|unit| format!("{}:{}", unit.id, unit.kind.as_str()))
        .collect();
    note.push(format!(
        "pre_all_legal={} pre_war_legal={} has_met01={} phantom=[{}]",
        before.legal_actions,
        before.legal_wars,
        game.has_met(0, 1),
        phantom.join(",")
    ));
    note.push(format!(
        "p1 alive={} at_war={} friends={} allied={} treaty={:?} denounced={:?}",
        game.players.get(1).is_some_and(|player| player.alive),
        game.is_at_war(0, 1),
        game.are_friends(0, 1),
        game.are_allied(0, 1),
        game.peace_treaty_until(0, 1),
        game.players[0].denounced_until.get(&1),
    ));
    let players: Vec<String> = game
        .players
        .iter()
        .map(|player| {
            let size = if player.is_minor { "minor" } else { "major" };
            format!("{}:{size}", player.id)
        })
        .collect();
    note.push(format!(
        "war_legal={} met={:?} players=[{}]",
        game.legal_actions_within(0, civvis::game::ActionFamilies::DIPLOMACY)
            .iter()
            .filter(|action| declares_war(action))
            .count(),
        game.players[0].met,
        players.join(",")
    ));
    // Whether the engine still sees the roster: `player_unit_ids` answers from
    // a memo, and a stale one is an army that no longer matches `units`.
    note.push(format!("roster={} ", game.player_unit_ids(0).len()));
    note.push(format!(
        "movable_before={}/{units} movable_after={} winner={:?} logged={}",
        before.movable,
        movable(game),
        game.winner,
        game.log.len() - before.logged
    ));
    note.push(format!(
        "synced={} units={units} cities={cities} revealed={}",
        mirror_state.turns_synced,
        snapshot.revealed_count()
    ));
}
