//! The best blow a unit can strike from where it stands.
//!
//! Every blow the engine would allow is played out on a private copy of the board, together
//! with the enemy's best reply, and priced. The best one is struck if it is worth its margin.

use super::military_turn::{Front, Soldier};
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::reasoning::Level;

/// One blow and its price. The parts are kept beside the sum so that a declined blow can
/// say which of them sank it.
struct Blow {
    score: f64,
    target: Pos,
    action: Action,
    /// A simulated direct kill with a positive immediate exchange and a
    /// survivable post-strike tile. It outranks a nonlethal option:
    /// a unit that can be removed now does not get another turn to heal,
    /// retreat, pillage, or join a focus fire sequence.
    lethal_kill: bool,
    /// Exact attack value, required threshold, local-odds caution and priced
    /// forcing reply.
    parts: [f64; 4],
    /// Preserve the generator's deterministic order when scores and targets
    /// tie (for example, a hybrid unit's ranged and melee actions).
    order: usize,
}

/// What a private copy of the board says about one blow.
struct BlowReading {
    attack: ExactAttackResult,
    reply_penalty: f64,
    /// A worker cannot ask whether the finisher outlives the reply.
    finisher_unchecked: bool,
}

impl AdvancedAi {
    /// Strike the best blow in reach. `false`: none was struck, and the unit may still march.
    pub(super) fn strike_in_reach(
        &mut self,
        g: &mut Game,
        unit: &mut Soldier,
        front: &Front,
    ) -> bool {
        let blows = self.blows_in_reach(g, unit, front);
        let readings = self.read_blows(g, unit, &blows);
        // `napoleon-one-chief`: the plan's target city while we are at war
        // with its owner.
        let objective = unit
            .plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|city| city.owner != unit.pid && g.is_at_war(unit.pid, city.owner))
            .map(|city| city.pos);
        let best = blows
            .into_iter()
            .zip(readings)
            .enumerate()
            .filter_map(|(order, ((target, action), reading))| {
                let mut blow =
                    self.price_blow(g, unit, front, objective, target, action, reading?)?;
                blow.order = order;
                Some(blow)
            })
            .max_by(|left, right| {
                left.lethal_kill.cmp(&right.lethal_kill).then_with(|| {
                    left.score
                        .chip_cmp(&right.score)
                        .then_with(|| right.target.cmp(&left.target))
                        .then_with(|| right.order.cmp(&left.order))
                })
            });
        let Some(best) = best else {
            return false;
        };
        let required_margin = if unit.hp < 55 { 12.0 } else { 0.0 };
        let worth_it = best.lethal_kill || best.score > required_margin;
        if !worth_it {
            self.explain_the_declined_blow(g, unit, &best, required_margin);
            return false;
        }
        if self.victory_planning
            && !best.lethal_kill
            && !unit.holding_threatened_city
            && front.only_barbarians
            && unit.at_sea()
            && self.charting_ship_sails_past_the_skirmish(g, unit.pid, unit.uid)
        {
            self.ordering(OrderStep::Explorer);
            return true;
        }
        self.explain_the_blow(g, unit, front, &best, required_margin);
        if g.apply(unit.pid, &best.action).is_err() {
            return false;
        }
        self.ordering(OrderStep::TacticalAttack);
        self.force_groups_dirty = true;
        true
    }

    /// ★★★★★ EVERY CANDIDATE COSTS TWO SPECULATIVE CLONES AND A
    /// NESTED REPLY SEARCH, so a candidate the engine will refuse is an
    /// expensive derivation computed and then discarded -- the exact
    /// shape `docs/SIMULATOR_PERFORMANCE.md` names as the thing worth
    /// removing. This loop used to propose on enemy-tile and range
    /// alone: a census of one 150-turn six-player game counted 340
    /// refused Ranged orders (159 "target is not visible", 112 "line of
    /// sight blocked") and 163 refused Attack orders (124 "unit cannot
    /// attack into that domain"), all of them scored in full first.
    ///
    /// ⚠ These are the engine's own predicates, not re-derivations of
    /// them. `ranged_order_is_legal` is deliberately passed the
    /// hoisted frames: rebuilding them per tile made the first version
    /// of this guard slower. Its line-of-sight check also knows about
    /// the firing unit's `see_through_woods`, so re-deriving any part
    /// of the legality rule here would be the same bug in a new place.
    ///
    /// ⚠ This is a CORRECTNESS change and nothing else. Measured on
    /// `tools/speed_ab.py`, 8 paired games at the deployment shape, it
    /// is **-0.18%: inside the +/-0.2% noise floor**, so it buys no
    /// CPU. It buys no strength either -- the arm returned 24 neutral
    /// splits on 24 maps against stock. A refused candidate never wins
    /// the argmax anyway, because scoring it applies it to a clone that
    /// refuses it too. What it buys is that the candidate set is
    /// truthful, which matters to anything that trusts it.
    ///
    /// ⚠⚠ The first version of this gate was a **+6.43% pessimization**
    /// because it called `combat_target_visible`, which recomputes the
    /// full vision and viewer derivation per call. The frames are
    /// hoisted below for that reason. Do not inline them back.
    fn blows_in_reach(&self, g: &Game, unit: &mut Soldier, front: &Front) -> Vec<(Pos, Action)> {
        let (pid, uid) = (unit.pid, unit.uid);
        let mut blows = Vec::new();
        if unit.spec().class != "military" {
            return blows;
        }
        // Hoisted out of the tile loop below: `visibility_viewers` walks the
        // alliance graph, and neither frame can move while this loop applies
        // nothing. Built lazily, because most units reach no enemy tile at
        // all. `player_vision_frame` hands back the engine's own `Arc`, so
        // even that one build is a refcount bump rather than a `TileBits`
        // clone.
        let mut vision_frames = None;
        for target in g.wdisk(unit.pos, front.radius) {
            if target == unit.pos || !self.base.is_enemy_tile(g, target, &front.enemies) {
                continue;
            }
            if unit.decline_settlers
                && self.holds_an_unwanted_settler(g, unit, target)
                && g.city_at(target).is_none()
            {
                continue;
            }
            let city_deferred = g
                .city_at(target)
                .is_some_and(|cid| Self::native_revolt_retaking_would_not_hold(g, pid, cid));
            let (visible, viewers) = vision_frames
                .get_or_insert_with(|| (g.player_vision_frame(pid), g.visibility_viewers(pid)));
            if !city_deferred && g.ranged_order_is_legal(pid, uid, target, visible, viewers) {
                blows.push((target, Action::Ranged { unit: uid, target }));
            }
            if unit.kind == "spec_ops"
                && g.wdist(unit.pos, target) <= g.unit_attack_range(uid)
                && g.priority_support_target_at(pid, target).is_some()
            {
                blows.push((target, Action::PriorityTarget { unit: uid, target }));
            }
            if !city_deferred && Self::tactical_melee_candidate_is_legal(g, pid, uid, target) {
                blows.push((target, Action::Attack { unit: uid, target }));
            }
        }
        blows
    }

    fn holds_an_unwanted_settler(&self, g: &Game, unit: &mut Soldier, at: Pos) -> bool {
        let settler_name = crate::name!("settler");
        g.unit_ids_at(at).iter().any(|oid| {
            let other = &g.units[oid];
            other.kind == settler_name && !unit.wants_settler_of(&self.base, g, other.owner)
        })
    }

    /// Play each blow out. Each score consumes two private worlds: one for the exact attack
    /// result and one for the enemy reply search. Those are the same two
    /// clones the serial evaluator made, moved to persistent workers only
    /// after cloning so the authoritative `Game` never crosses threads.
    ///
    /// `None`: a finishing blow that the finisher would not outlive.
    fn read_blows(
        &self,
        g: &Game,
        unit: &Soldier,
        blows: &[(Pos, Action)],
    ) -> Vec<Option<BlowReading>> {
        let (pid, uid) = (unit.pid, unit.uid);
        if let Some(pool) = self.work_pool.as_ref().filter(|_| blows.len() > 1) {
            let boards = blows
                .iter()
                .map(|(_, action)| (g.speculative_clone(), action.clone()))
                .collect();
            let plan = unit.plan.clone();
            let nested_pool = Arc::clone(pool);
            return pool.map_owned(boards, move |(mut board, action)| {
                let (attack, applied) =
                    Self::tactical_attack_result_in(&mut board, pid, uid, &action, &plan);
                let pool = Some(Arc::clone(&nested_pool));
                Some(BlowReading {
                    attack,
                    reply_penalty: Self::forcing_reply_penalty_applied(
                        pool, &mut board, applied, pid, uid, &action,
                    ),
                    finisher_unchecked: true,
                })
            });
        }
        let read = |(_, action): &(Pos, Action)| {
            let mut board = g.speculative_clone();
            let (attack, applied) =
                Self::tactical_attack_result_in(&mut board, pid, uid, action, unit.plan);
            // Check finisher reach survival on the already-applied
            // `board` BEFORE paying for the two-ply forcing-reply
            // search and without cloning/applying a second time.
            if self.victory_planning
                && attack.eliminates_enemy_unit
                && (!matches!(applied, AppliedAttack::Applied)
                    || !self.finisher_survives_reach(&board, pid, uid))
            {
                return None;
            }
            let pool = self.work_pool.clone();
            Some(BlowReading {
                attack,
                reply_penalty: Self::forcing_reply_penalty_applied(
                    pool, &mut board, applied, pid, uid, action,
                ),
                finisher_unchecked: false,
            })
        };
        blows.iter().map(read).collect()
    }

    /// What the blow is worth to this unit, or `None` when it is refused whatever its worth.
    #[allow(clippy::too_many_arguments)]
    fn price_blow(
        &self,
        g: &Game,
        unit: &Soldier,
        front: &Front,
        objective: Option<Pos>,
        target: Pos,
        action: Action,
        reading: BlowReading,
    ) -> Option<Blow> {
        let (pid, uid) = (unit.pid, unit.uid);
        let ExactAttackResult {
            value: attack_value,
            eliminates_enemy_unit,
            attacker_survives,
        } = reading.attack;
        // The immediate-kill pass and the ordinary tactical ladder must
        // agree: declining a poisoned finish above is useless if this
        // second path immediately takes it through its kill override.
        if reading.finisher_unchecked && self.victory_planning && eliminates_enemy_unit {
            let mut after = g.speculative_clone();
            if after.apply(pid, &action).is_err() || !self.finisher_survives_reach(&after, pid, uid)
            {
                return None;
            }
        }
        let threshold = self.base.attack_threshold(g, uid, target);
        let ranged = matches!(&action, Action::Ranged { .. });
        let mut score = attack_value - threshold;
        // `siege-at-the-walls-dies-first`: a blow on a gun at our walls,
        // or on the taker beside an open city, carries the premium, and a
        // shot at one or a kill of one ranks with the lethal kills. Zero
        // with the gene off. See `advanced/siege_at_the_walls_dies_first.rs`.
        let wall_premium = if attack_value.is_finite() {
            self.wall_threat_blow_premium(g, pid, &action)
        } else {
            0.0
        };
        score += wall_premium;
        let wall_tier = wall_premium > 0.0 && (ranged || eliminates_enemy_unit);
        score += self
            .base
            .harmless_naval_xp_bonus(g, pid, uid, target, ranged);
        let target_city = unit.plan.target_city.and_then(|cid| g.cities.get(&cid));
        if target_city.is_some_and(|city| city.pos == target) {
            score += 28.0;
        }
        if g.unit_ids_at(target)
            .iter()
            .any(|oid| g.units[oid].hp <= 35)
        {
            score += 16.0;
        }
        let weights = &self.base.w;
        let orders = front.group.as_ref();
        if orders.and_then(|orders| orders.focus_target) == Some(target) {
            score += weights.focus_fire * 10.0;
        }
        // `fire-plan`: the planned target gets the focus bias too; the
        // exact decision below is unchanged. `None` with the gene off.
        if self.fire_plan_target(uid) == Some(target) {
            score += weights.focus_fire * 10.0;
        }
        let caution = orders
            .map(|orders| weights.local_superiority * (1.0 - orders.local_strength_ratio).max(0.0))
            .unwrap_or(0.0);
        score -= caution;
        let reply = weights.trade_caution * reading.reply_penalty;
        score -= reply;
        // Napoleon's maxims (LXV, LXXII, XVI, LXIV, XXIX, IX, LXIII): a
        // refusal or a change to the score. No refusal and no change with
        // every gene off. See `advanced/napoleon_maxims.rs`.
        let napoleon = self.napoleon_blow(
            g,
            pid,
            &g.units[&uid],
            ranged,
            napoleon_maxims::BlowFacts {
                target,
                attack_value,
                threshold,
                eliminates_enemy_unit,
                attacker_survives,
                caution,
                objective,
            },
        );
        if napoleon.refuse {
            return None;
        }
        score += napoleon.delta;
        // `napoleon-objects-to-the-lost-blow`: a blow that kills nothing
        // and leaves the soldier to die to the reply is refused. Read on a
        // branch, only for a blow the scorer would take.
        if self.napoleon_objects_to_the_lost_blow
            && score > 0.0
            && !eliminates_enemy_unit
            && attack_value.is_finite()
            && self.napoleon_ruinous_blow(g, pid, uid, &action)
        {
            return None;
        }
        Some(Blow {
            score,
            target,
            action,
            // `advanced_v1` is a frozen evaluator anchor.  This is a
            // production policy, so leave that controller's historical
            // candidate ordering untouched.
            lethal_kill: self.victory_planning
                && ((eliminates_enemy_unit && attack_value > 0.0) || wall_tier),
            parts: [attack_value, threshold, caution, reply],
            order: 0,
        })
    }

    // ---- saying so

    fn explain_the_blow(
        &self,
        g: &Game,
        unit: &Soldier,
        front: &Front,
        blow: &Blow,
        required_margin: f64,
    ) {
        if !self.journal().wants(Level::Detail) {
            return;
        }
        let verb = match &blow.action {
            Action::Ranged { .. } => "shells",
            Action::PriorityTarget { .. } => "targets",
            _ => "attacks",
        };
        let defender = Self::defender_at(g, blow.target);
        let orders = match &front.group {
            Some(orders) => format!(
                "{} group at {:.2} local strength",
                orders.posture.as_str(),
                orders.local_strength_ratio
            ),
            None => "unattached".to_string(),
        };
        let score = blow.score;
        think!(self.journal(), Military, Detail,
               "{} {verb} {defender}", plain(&unit.kind);
               "worth {score:.0} over a margin of {required_margin:.0}, \
                on {} health, {orders}{}", unit.hp,
               if blow.lethal_kill { "; finishing it now" } else { "" }; blow.target);
    }

    /// ★★★★★ SAY WHY THE ARMY DID NOT SWING.
    ///
    /// `explain_the_blow` records every attack that happens and there
    /// is none for an attack that does not, so a unit standing in
    /// range declining a shot is indistinguishable in `why.log`
    /// from one that had no target at all. Measured on live run
    /// `civvis-20260803T005930Z`: of 1787 military unit-turns in
    /// 188 turns of war, 186 were in range of a target and **117
    /// did not attack — 77 of them with movement left and a median
    /// 100 health**, 37 of those Field Cannons. Not one of those 77
    /// decisions left a trace.
    ///
    /// The terms are named because the score is a sum and
    /// knowing it was negative says nothing about which part sank
    /// it. `worth` is the exact forward-model attack value,
    /// `asking` the doctrine threshold from
    /// `BasicAi::attack_threshold`, `caution` the local-superiority
    /// deduction, and `reply` the enemy's best answer priced by
    /// `trade_caution`.
    fn explain_the_declined_blow(
        &self,
        g: &Game,
        unit: &Soldier,
        blow: &Blow,
        required_margin: f64,
    ) {
        if !self.journal().wants(Level::Detail) {
            return;
        }
        let [attack_value, threshold, caution, reply] = blow.parts;
        let defender = Self::defender_at(g, blow.target);
        let score = blow.score;
        think!(self.journal(), Military, Detail,
               "{} declines {defender}", plain(&unit.kind);
               "worth {attack_value:.0} against asking {threshold:.0}, \
                caution {caution:.0}, reply {reply:.0} — {score:.0} \
                under a margin of {required_margin:.0}, on {} health",
               unit.hp; blow.target);
    }

    fn defender_at(g: &Game, at: Pos) -> String {
        let city = g.city_at(at).and_then(|cid| g.cities.get(&cid));
        if let Some(city) = city {
            return city.name.clone();
        }
        match g.unit_ids_at(at).first() {
            Some(oid) => plain(&g.units[oid].kind),
            None => format!("{at:?}"),
        }
    }
}
