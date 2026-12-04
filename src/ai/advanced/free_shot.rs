//! `free-shot-is-taken`: a shooter the ladder would walk or hold past a
//! legal shot takes the shot first.
//!
//! **The defect, read off the live ledger.** In 24 Deity duels
//! (2026-12-03/04, `civ6_tactics_ledger` frame-0 states) our healthy ranged
//! units began 1,738 unit-turns with an at-war combat unit inside their own
//! range. They fired on 1,119 and did not on 493 healthy ones: 322 of those
//! were sent a MOVE_TO instead (an escort, a march, a garrison walk), 53 got
//! no order and 38 a FORTIFY. A ranged blow costs the shooter nothing, so
//! each of those is damage the seat chose not to deal.
//!
//! **Why the ladder passes them by.** `advanced_military_step_with_decline`
//! is some forty-five branches, most of which end by walking the unit or by
//! `fortify_or_stop`, and a Fortify spends the unit's movement, so nothing
//! after the branch can still fire. Only the tactical branches look for a
//! target. A unit claimed by any earlier branch never reaches them.
//!
//! **The gene.** Before a shooter's ladder pass (`credited_military_step`,
//! so the serial loop and the planned intents both read it), when the unit
//! holds a legal ranged strike on a tile with an at-war unit:
//!
//! 1. The unit's whole turn is rehearsed on a cloned board with the gene
//!    off. If the rehearsal strikes with it, the ladder is left alone: it
//!    has a blow of its own, chosen with more context than this has.
//! 2. Otherwise the best shot on offer is priced on a clone: a kill first,
//!    then the most damage. A shot that deals nothing is not taken.
//! 3. It is fired when one of these holds:
//!    - it kills, and the shooter survives the worst reply on its tile;
//!    - the rehearsal ended on the tile the unit stands on (it would have
//!      held here anyway), unless the unit is under `FREE_SHOT_RESTING_HP`
//!      and has not moved or struck this turn (it is resting, and a blow
//!      costs it the heal);
//!    - the rehearsal walked, and all of these hold: the walk is not one a
//!      shot may replace (a bound civilian guard's, a siege engine's, a
//!      civilian's capture, or the withdrawal of a unit the baseline holds
//!      in recovery, `BasicAi::recovering_units`: 45 HP in, 80 out); the
//!      unit stands at `FREE_SHOT_RESTING_HP` or more; the shot deals
//!      `FREE_SHOT_WALK_DAMAGE` or more; and the unit survives the worst
//!      reply on its tile after the shot. A strike spends the unit's
//!      movement (`Game::consume_unit_attack`), so this shot costs it the
//!      turn's walk: a march arrives a turn later with the blow dealt.
//!
//! The ladder's pass still follows, for the unit a promotion lets move after
//! its attack.
//!
//! Off by default; with it off nothing here is read.

use super::last_orders::OrderStep;
use super::*;

/// A shooter under this that has neither moved nor struck is resting, and a
/// shooter under this does not give up its walk for a shot that does not
/// kill.
pub(super) const FREE_SHOT_RESTING_HP: i32 = 50;

/// A shot under this is not worth a turn's walk: a third of an even blow.
pub(super) const FREE_SHOT_WALK_DAMAGE: i32 = 10;

/// One priced shot.
struct PricedShot {
    action: Action,
    target: Pos,
    kills: usize,
    damage: i32,
    /// The board after the shot, for the reply on the shooter's tile.
    after: Game,
}

/// What the verdict reads about one shooter and its best shot.
#[derive(Clone, Copy, Debug)]
pub(super) struct Standing {
    /// The shot removes an at-war unit.
    pub(super) kills: bool,
    /// The shooter outlives the worst reply on its tile after the shot.
    pub(super) survives: bool,
    /// The rehearsed pass ended on the tile the unit stands on.
    pub(super) holds: bool,
    pub(super) hp: i32,
    /// The unit has neither moved nor struck this turn.
    pub(super) rested: bool,
    /// The walk is one a shot does not replace: a Builder's or Settler's
    /// bound guard, a siege engine on its march, a civilian's capture, the
    /// withdrawal of a unit in the baseline's recovery.
    pub(super) bound: bool,
    /// What the shot takes off the units on its tile.
    pub(super) damage: i32,
}

/// Whether the shot is fired. The module comment's three cases.
pub(super) fn free_shot_verdict(standing: Standing) -> bool {
    let healthy = standing.hp >= FREE_SHOT_RESTING_HP;
    if standing.kills && standing.survives {
        return true;
    }
    if standing.holds {
        return standing.kills || healthy || !standing.rested;
    }
    !standing.bound && healthy && standing.survives && standing.damage >= FREE_SHOT_WALK_DAMAGE
}

impl AdvancedAi {
    /// The legal ranged strikes of `uid` on tiles holding an at-war unit.
    fn free_shots_on_offer(g: &Game, pid: usize, uid: u32) -> Vec<Action> {
        g.legal_unit_combat_actions(pid, uid)
            .into_iter()
            .filter(|action| match action {
                Action::Ranged { target, .. } => {
                    Self::at_war_units_at(g, pid, *target).next().is_some()
                }
                _ => false,
            })
            .collect()
    }

    fn at_war_units_at(g: &Game, pid: usize, pos: Pos) -> impl Iterator<Item = u32> + '_ {
        g.unit_ids_at(pos).iter().copied().filter(move |other| {
            let other = &g.units[other];
            other.owner != pid && g.is_at_war(pid, other.owner)
        })
    }

    /// The best shot on offer: most kills, then most damage, then the lowest
    /// tile so the choice does not turn on enumeration order.
    fn best_free_shot(g: &Game, pid: usize, shots: Vec<Action>) -> Option<PricedShot> {
        shots
            .into_iter()
            .filter_map(|action| {
                let Action::Ranged { target, .. } = action else {
                    return None;
                };
                let before: Vec<(u32, i32)> = Self::at_war_units_at(g, pid, target)
                    .map(|other| (other, g.units[&other].hp))
                    .collect();
                let mut after = g.speculative_clone();
                after.apply(pid, &action).ok()?;
                let mut kills = 0;
                let mut damage = 0;
                for (other, hp) in before {
                    match after.units.get(&other) {
                        Some(unit) => damage += (hp - unit.hp).max(0),
                        None => {
                            kills += 1;
                            damage += hp;
                        }
                    }
                }
                (damage > 0).then_some(PricedShot {
                    action,
                    target,
                    kills,
                    damage,
                    after,
                })
            })
            .max_by(|left, right| {
                left.kills
                    .cmp(&right.kills)
                    .then_with(|| left.damage.cmp(&right.damage))
                    .then_with(|| right.target.cmp(&left.target))
            })
    }

    /// `free-shot-is-taken`, before one ladder pass of `uid`. `None` with the
    /// gene off, for a unit with no shot on offer, and whenever the ladder is
    /// to play the pass itself.
    pub(super) fn free_shot_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        decline_settlers: bool,
    ) -> Option<bool> {
        if !self.free_shot_is_taken {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if !spec.has_ranged_attack()
            || spec.domain.as_deref() == Some("air")
            || unit.attacks_left <= 0
            || unit.moves_left <= 0.0
        {
            return None;
        }
        let (stood, hp, rested) = (unit.pos, unit.hp, !unit.moved && !unit.acted);
        let (kind, siege) = (unit.kind, spec.siege);
        let shots = Self::free_shots_on_offer(g, pid, uid);
        if shots.is_empty() {
            return None;
        }
        // The ladder's own turn for this unit, with the gene off so the
        // rehearsal does not ask this question again. A clone's journal is
        // silent (`reasoning::Journal::clone`).
        let mut rehearsal = self.clone();
        rehearsal.free_shot_is_taken = false;
        let mut board = g.speculative_clone();
        let intent = rehearsal.plan_general_unit_turn(&mut board, pid, uid, plan, decline_settlers);
        let strikes = intent.actions.iter().any(|action| {
            matches!(
                action,
                Action::Attack { unit, .. }
                    | Action::Ranged { unit, .. }
                    | Action::PriorityTarget { unit, .. }
                    if *unit == uid
            )
        });
        if strikes {
            return None;
        }
        let holds = board.units.get(&uid).is_some_and(|unit| unit.pos == stood);
        let shot = Self::best_free_shot(g, pid, shots)?;
        let survives = self.finisher_survives_reach(&shot.after, pid, uid);
        let bound = siege
            || intent.step == OrderStep::CivilianCapture
            || self.base.recovering_units.contains(&uid)
            || self.builder_guard_reserved(uid)
            || self.guard_is_bound_to_any_settler(uid);
        if !free_shot_verdict(Standing {
            kills: shot.kills > 0,
            survives,
            holds,
            hp,
            rested,
            bound,
            damage: shot.damage,
        }) {
            return None;
        }
        g.apply(pid, &shot.action).ok()?;
        self.force_groups_dirty = true;
        self.ordering(OrderStep::TacticalAttack);
        census_shot(
            g,
            pid,
            kind.as_str(),
            shot.kills > 0,
            if holds { "holds" } else { intent.step.as_str() },
            shot.damage,
        );
        think!(self.journal(), Military, Detail,
               "Free shot: {kind} {uid} at {:?} fires on {:?} for {} ({})",
               stood, shot.target, shot.damage,
               if shot.kills > 0 { "a kill" } else if holds { "it would have held here" } else { "before its walk" };
               "free-shot-is-taken: the ladder would have left this shot unfired");
        Some(true)
    }
}

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// LOCAL CENSUS, not shipped: with `CIVVIS_FREE_SHOT_CENSUS=<file>` set, every
// unit pass appends one line per shooter that began the pass with a legal
// ranged strike on an at-war unit, saying what became of the shot.
// ---------------------------------------------------------------------------

/// One shooter's standing at the start of the unit pass.
#[derive(Clone, Debug)]
pub(super) struct ShotChance {
    uid: u32,
    pos: Pos,
    hp: i32,
    attacks_left: i32,
    targets: Vec<Pos>,
    kill_on_offer: bool,
}

/// One line for a shot the gene took: `walk` is `holds`, or the step whose
/// walk the shot replaced.
fn census_shot(g: &Game, pid: usize, kind: &str, kill: bool, walk: &str, damage: i32) {
    use std::io::Write;
    let Some(path) = census_path() else {
        return;
    };
    let line = format!(
        "{pid},{},on,gene_shot,{walk},{kind},{damage},{}\n",
        g.turn,
        if kill { "kill" } else { "nokill" },
    );
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn census_path() -> Option<&'static str> {
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var("CIVVIS_FREE_SHOT_CENSUS").ok())
        .as_deref()
}

impl AdvancedAi {
    pub(super) fn free_shot_census_open(&self, g: &Game, pid: usize) -> Vec<ShotChance> {
        if census_path().is_none() {
            return Vec::new();
        }
        let mut chances = Vec::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if !spec.has_ranged_attack()
                || spec.domain.as_deref() == Some("air")
                || unit.attacks_left <= 0
                || unit.moves_left <= 0.0
            {
                continue;
            }
            let shots = Self::free_shots_on_offer(g, pid, uid);
            if shots.is_empty() {
                continue;
            }
            let targets: Vec<Pos> = shots
                .iter()
                .filter_map(|action| match action {
                    Action::Ranged { target, .. } => Some(*target),
                    _ => None,
                })
                .collect();
            let kill_on_offer =
                Self::best_free_shot(g, pid, shots).is_some_and(|shot| shot.kills > 0);
            chances.push(ShotChance {
                uid,
                pos: unit.pos,
                hp: unit.hp,
                attacks_left: unit.attacks_left,
                targets,
                kill_on_offer,
            });
        }
        chances
    }

    pub(super) fn free_shot_census_close(&self, g: &Game, pid: usize, chances: Vec<ShotChance>) {
        use std::io::Write;
        let Some(path) = census_path() else {
            return;
        };
        if chances.is_empty() {
            return;
        }
        let gene = if self.free_shot_is_taken { "on" } else { "off" };
        let mut out = String::new();
        for chance in chances {
            let Some(unit) = g.units.get(&chance.uid).filter(|unit| unit.owner == pid) else {
                out.push_str(&format!("{pid},{},{gene},gone,-,-,-,-\n", g.turn));
                continue;
            };
            let step = self
                .last_order_step(chance.uid)
                .map_or("none", |step| step.as_str());
            let outcome = if unit.attacks_left < chance.attacks_left {
                "fired"
            } else if !Self::free_shots_on_offer(g, pid, chance.uid).is_empty() {
                "spare"
            } else if chance
                .targets
                .iter()
                .all(|target| Self::at_war_units_at(g, pid, *target).next().is_none())
            {
                "targets_gone"
            } else if unit.pos != chance.pos {
                "walked"
            } else {
                "held"
            };
            out.push_str(&format!(
                "{pid},{},{gene},{outcome},{step},{},{},{}\n",
                g.turn,
                unit.kind,
                if chance.hp >= FREE_SHOT_RESTING_HP {
                    "healthy"
                } else {
                    "wounded"
                },
                if chance.kill_on_offer {
                    "kill"
                } else {
                    "nokill"
                },
            ));
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = file.write_all(out.as_bytes());
        }
    }
}
