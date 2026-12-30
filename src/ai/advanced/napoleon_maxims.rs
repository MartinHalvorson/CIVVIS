//! Ten opt-in genes, one per maxim of Napoleon's that the operator picked
//! (operator 2026-12-11: "add new heuristics for napoloeon's top maxims ...
//! each should have a heuristic that we think will improve the performance of
//! our civvis strategies. we will test these over time and the beneficial ones
//! should be added to our default genome"). Each is off by default and
//! screenable; the screens decide which reach the default genome.
//!
//! | Maxim | Gene | Where it acts |
//! |---|---|---|
//! | VIII: ask all day what you would do if the enemy appeared in front or on a flank | `napoleon-flank-premortem` | a unit's turn, before it marches |
//! | LXV: councils of war drift timid; the general's wisdom is determined courage | `napoleon-determined-courage` | the tactical blow |
//! | LXXII: a general objects or resigns rather than carry out an order he knows is ruinous | `napoleon-objects-to-the-lost-blow` | the tactical blow |
//! | XVI: refuse the battle the enemy has prepared | `napoleon-refuses-prepared-ground` | the tactical blow |
//! | LXIV: one army, one base, one chief | `napoleon-one-chief` | the tactical blow near the objective |
//! | XXIX: bring the whole force together before a battle | `napoleon-masses-before-the-walls` | the tactical blow on a city |
//! | LXXIII: a cool head that sees things at their real value | `napoleon-cool-head` | the turn's threat reading |
//! | IX: strength is mass times speed; keep pushing | `napoleon-keeps-pushing` | the tactical blow |
//! | LXIII: be wary of what prisoners tell you; check it against other reports | `napoleon-checks-the-report` | the tactical blow |
//! | V: a war needs a clear objective and forces sized to its obstacles | `napoleon-war-needs-its-objective` | the declaration of war |
//!
//! # The heuristics
//!
//! - **Flank pre-mortem (VIII).** Before a land soldier outside a city
//!   marches, it asks what happens if every enemy soldier that can reach its
//!   tile next turn attacks it there: the expected damage of each blow, by the
//!   engine's own damage curve (`29.5·1.04^(attack − defence)`), summed. When
//!   that sum would kill it and no friendly soldier stands beside it, it steps
//!   to the neighbouring tile where the same sum is smallest, if that tile
//!   survives the reading or halves it, and holds there.
//! - **Determined courage (LXV).** The tactical scorer subtracts a
//!   local-superiority caution (the force group's strength ratio below 1) from
//!   every blow. A blow whose own forecast already beats its asking price and
//!   that the attacker survives no longer pays it: the council's caution
//!   cannot veto a blow the forecast backs.
//! - **Objects to the lost blow (LXXII).** A blow that kills nothing (no unit
//!   dies, no city falls) is refused when the attacker does not survive it, or
//!   when it survives only to die to the enemy's reply: played on a branch,
//!   the expected damage of every enemy attack that reaches the attacker's
//!   tile next turn (`incoming_damage`, without the worst-case roll) is at
//!   least its health. The forecast already prices the first case so low that
//!   a matched check (12 Domination worlds) never saw it chosen; the second is
//!   the ruinous order the scorer can still take.
//! - **Refuses prepared ground (XVI).** A blow that does not kill, on an enemy
//!   unit outside a city, pays for the ground the defender chose: its tile's
//!   defence (hills, woods, a fort), the river our melee unit would cross, and
//!   the turns it has fortified, [`PREPARED_GROUND_WEIGHT`] per point.
//! - **One chief (LXIV).** While the plan names a city of a civilization we
//!   are at war with, a soldier within [`OBJECTIVE_RADIUS`] tiles of it takes
//!   its orders from that objective alone: a blow that kills nothing, on
//!   anything but the city or a soldier within [`OBJECTIVE_GARRISON_RADIUS`]
//!   tiles of it, is refused. (Spain: each marshal fought his own war on
//!   orders from Paris, and none had the whole command.) A second front is
//!   `one-war-at-a-time`'s, not this gene's.
//! - **Masses before the walls (XXIX).** A blow on a city that does not take
//!   it waits until [`MASS_BEFORE_THE_WALLS`] of our land soldiers stand within
//!   [`MASS_RADIUS`] tiles of the city.
//! - **Cool head (LXXIII).** The turn's threatened city (which puts the empire
//!   in Recovery) needs two readings in a row before it is believed, unless the
//!   city has been hit or damaged or a hostile soldier stands beside it; and it
//!   stands down after two clear readings in a row or as soon as the city
//!   leaves our hands.
//! - **Keeps pushing (IX).** A blow on a wounded enemy unit that the attacker
//!   survives earns up to [`PURSUIT_WEIGHT`], in proportion to the wound: a
//!   beaten unit is pursued before it heals.
//! - **Checks the report (LXIII).** The plan's bonuses (focus fire, the target
//!   city, a low-health target) are reports about a blow; the forecast is the
//!   blow itself. A blow whose forecast is below its asking price and that
//!   kills nothing is refused, however much the bonuses add.
//! - **War needs its objective (V).** A declaration on a major is held unless
//!   one of the target's cities is an objective our army is sized for: our
//!   land soldiers within [`OBJECTIVE_RADIUS`] tiles of it hold at least
//!   [`OBJECTIVE_RATIO`] times the city's strength plus that of the target's
//!   soldiers we can see within [`OBJECTIVE_GARRISON_RADIUS`] of it.
//!
//! Off, nothing here is read and every decision is what it was.

use super::*;

/// XVI: score taken off a blow per point of defence the defender's ground
/// gives it. A hill or a wood is 3 points (9 off), a river crossing 5, a
/// fortified unit up to 6.
pub(crate) const PREPARED_GROUND_WEIGHT: f64 = 3.0;
/// XVI: the defence a melee attacker gives up crossing a river (Civ VI: −5).
pub(crate) const RIVER_CROSSING_DEFENCE: f64 = 5.0;
/// XXIX: land soldiers of ours near a city before a blow on it that does not
/// take it.
pub(crate) const MASS_BEFORE_THE_WALLS: usize = 3;
/// XXIX: how near a soldier stands to count toward the mass.
pub(crate) const MASS_RADIUS: i32 = 2;
/// IX: the most a pursuit adds, for a target at 1 health.
pub(crate) const PURSUIT_WEIGHT: f64 = 20.0;
/// V: how near our soldiers stand to a city to count toward its assault.
pub(crate) const OBJECTIVE_RADIUS: i32 = 6;
/// V: the target's soldiers counted in a city's defence.
pub(crate) const OBJECTIVE_GARRISON_RADIUS: i32 = 2;
/// V: our strength near the objective over its defence.
pub(crate) const OBJECTIVE_RATIO: f64 = 1.5;
/// VIII: a step must cut the reading to this share of the current one when it
/// does not make the tile survivable.
pub(crate) const PREMORTEM_RELIEF: f64 = 0.5;

/// What the attack scorer knows of one candidate blow.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlowFacts {
    pub(crate) target: Pos,
    pub(crate) attack_value: f64,
    pub(crate) threshold: f64,
    pub(crate) eliminates_enemy_unit: bool,
    pub(crate) attacker_survives: bool,
    pub(crate) caution: f64,
    /// The plan's target city, while we are at war with its owner.
    pub(crate) objective: Option<Pos>,
}

/// The maxims' verdict on one blow: refuse it, or add `delta` to its score.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BlowVerdict {
    pub(crate) refuse: bool,
    pub(crate) delta: f64,
}

/// LXXIII: the threat readings the cool head keeps between turns.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CoolHead {
    /// The turn of the last reading.
    pub(crate) turn: u32,
    /// The raw reading of that turn.
    pub(crate) raw: Option<u32>,
    /// The raw reading of the turn before it.
    pub(crate) previous_raw: Option<u32>,
    /// The reading the turn believes.
    pub(crate) held: Option<u32>,
    /// Clear raw readings in a row while `held` stood.
    pub(crate) clear_run: u32,
}

impl CoolHead {
    /// A captured city may change owners or disappear from the next board.
    fn held_city(&self, g: &Game, pid: usize) -> Option<u32> {
        self.held
            .filter(|cid| g.cities.get(cid).is_some_and(|city| city.owner == pid))
    }

    /// Takes one turn's raw reading; `urgent` is a reading backed by the city
    /// itself (hit, damaged, or a hostile soldier beside it). Returns the
    /// reading to believe.
    pub(crate) fn read(&mut self, turn: u32, raw: Option<u32>, urgent: bool) -> Option<u32> {
        // A clock that ran backwards is a new game.
        if turn < self.turn {
            *self = CoolHead::default();
        }
        if turn == self.turn && self.turn != 0 {
            return self.held;
        }
        let previous = if turn == self.turn.saturating_add(1) {
            self.raw
        } else {
            None
        };
        self.previous_raw = previous;
        self.turn = turn;
        self.raw = raw;
        match raw {
            Some(city) => {
                self.clear_run = 0;
                if urgent || previous.is_some() || self.held.is_some() {
                    self.held = Some(city);
                }
            }
            None => {
                if self.held.is_some() {
                    self.clear_run = self.clear_run.saturating_add(1);
                    if self.clear_run >= 2 {
                        self.held = None;
                        self.clear_run = 0;
                    }
                }
            }
        }
        self.held
    }
}

impl AdvancedAi {
    /// Whether any of the blow genes is active on `g` (including large
    /// No-Barbarians auto-armed `napoleon-checks-the-report` and
    /// `napoleon-keeps-pushing`).
    fn napoleon_reads_blows(&self, g: &Game) -> bool {
        self.napoleon_determined_courage
            || self.napoleon_objects_to_the_lost_blow
            || self.napoleon_refuses_prepared_ground
            || self.napoleon_masses_before_the_walls
            || self.napoleon_keeps_pushing
            || self.napoleon_checks_the_report
            || self.napoleon_one_chief
            || self.large_no_barbarians_planning_game(g)
    }

    /// The blow genes' verdict on one candidate (`unit` strikes at
    /// `facts.target`). Default (no refusal, no change) with every gene off.
    pub(crate) fn napoleon_blow(
        &self,
        g: &Game,
        pid: usize,
        unit: &crate::game::Unit,
        ranged: bool,
        facts: BlowFacts,
    ) -> BlowVerdict {
        let mut verdict = BlowVerdict::default();
        if !self.napoleon_reads_blows(g) {
            return verdict;
        }
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let city = g.city_at(facts.target);
        let takes = facts.eliminates_enemy_unit || !facts.attack_value.is_finite();
        // LXXII: an order that costs the soldier and buys nothing.
        if self.napoleon_objects_to_the_lost_blow && !facts.attacker_survives && !takes {
            verdict.refuse = true;
            return verdict;
        }
        // LXIII: the plan's reports cannot overrule the forecast.
        // Exempt healthy defenders holding a threatened city's walls
        // (`defenders-hold-the-walls`) from the large No-Barbarians auto-arm
        // so besieged cities never have defensive shots vetoed.
        if (self.napoleon_checks_the_report
            || (large_nobarb && !self.holds_the_walls(g, pid, unit.id)))
            && !takes
            && facts.attack_value < facts.threshold
        {
            verdict.refuse = true;
            return verdict;
        }
        // LXIV: near the objective, the objective gives the orders.
        if self.napoleon_one_chief && !takes {
            if let Some(objective) = facts.objective {
                if g.wdist(unit.pos, objective) <= OBJECTIVE_RADIUS
                    && g.wdist(facts.target, objective) > OBJECTIVE_GARRISON_RADIUS
                {
                    verdict.refuse = true;
                    return verdict;
                }
            }
        }
        // XXIX: no blow on the walls before the mass is there.
        if self.napoleon_masses_before_the_walls && !takes && city.is_some() {
            let massed = g
                .units
                .values()
                .filter(|other| {
                    other.owner == pid
                        && g.wdist(other.pos, facts.target) <= MASS_RADIUS
                        && Self::napoleon_land_soldier(g, other)
                })
                .count();
            if massed < MASS_BEFORE_THE_WALLS {
                verdict.refuse = true;
                return verdict;
            }
        }
        // LXV: the forecast backs it, so the council's caution does not veto.
        if self.napoleon_determined_courage
            && facts.attacker_survives
            && facts.attack_value >= facts.threshold
        {
            verdict.delta += facts.caution;
        }
        let defender = g
            .unit_ids_at(facts.target)
            .iter()
            .map(|id| &g.units[id])
            .filter(|other| other.owner != pid && g.rules.units[other.kind].class == "military")
            .min_by_key(|other| other.id);
        // XVI: the ground the defender chose.
        if self.napoleon_refuses_prepared_ground && !takes && city.is_none() {
            if let Some(defender) = defender {
                let mut prepared = g.tile_defense_bonus(facts.target).max(0.0)
                    + g.rules.parameters.fortification(defender.fortify_turns);
                if !ranged
                    && g.wdist(unit.pos, facts.target) == 1
                    && g.map.has_river_edge(unit.pos, facts.target)
                {
                    prepared += RIVER_CROSSING_DEFENCE;
                }
                verdict.delta -= PREPARED_GROUND_WEIGHT * prepared;
            }
        }
        // IX: pursue the beaten.
        if (self.napoleon_keeps_pushing || large_nobarb)
            && facts.attacker_survives
            && city.is_none()
        {
            if let Some(defender) = defender {
                let wound = f64::from((100 - defender.hp).clamp(0, 99)) / 100.0;
                verdict.delta += PURSUIT_WEIGHT * wound;
            }
        }
        verdict
    }

    /// LXXII: whether `action` leaves our `uid` dead, or alive on a tile the
    /// enemy's expected reply next turn kills it on. Read on a branch.
    pub(crate) fn napoleon_ruinous_blow(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        action: &Action,
    ) -> bool {
        let mut after = g.speculative_clone();
        if after.apply(pid, action).is_err() {
            return false;
        }
        let Some(unit) = after.units.get(&uid) else {
            return true;
        };
        let envelopes = self
            .base
            .enemy_attack_envelopes_for_tile_speculative(&after, pid, unit.pos);
        let incoming = BasicAi::incoming_damage(&after, pid, uid, unit.pos, &envelopes);
        incoming.total >= f64::from(unit.hp)
    }

    pub(crate) fn napoleon_land_soldier(g: &Game, unit: &crate::game::Unit) -> bool {
        let spec = &g.rules.units[unit.kind];
        spec.class == "military"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && spec.strength > 0.0
    }

    /// VIII: the expected damage our `unit` takes at `at` if every hostile
    /// soldier that can reach `at` next turn attacks it there.
    pub(crate) fn napoleon_premortem(
        g: &Game,
        pid: usize,
        unit: &crate::game::Unit,
        at: Pos,
        hostiles: &[(Pos, f64, i32)],
    ) -> f64 {
        let support = g
            .nbrs(at)
            .into_iter()
            .filter(|pos| {
                g.unit_ids_at(*pos).iter().any(|other| {
                    *other != unit.id
                        && g.units[other].owner == pid
                        && Self::napoleon_land_soldier(g, &g.units[other])
                })
            })
            .count() as f64;
        let mut standing = unit.clone();
        standing.pos = at;
        let defence = crate::game::effective_strength(g.unit_strength(&standing, true), unit.hp)
            + g.tile_defense_bonus(at).max(0.0)
            + 2.0 * support;
        hostiles
            .iter()
            .filter(|(pos, _, reach)| g.wdist(*pos, at) <= *reach)
            .map(|(_, attack, _)| g.expected_damage(*attack, defence))
            .sum()
    }

    /// VIII: the hostile soldiers we can see, with their attack strength and
    /// how far they reach in a turn (moves, plus range or one).
    fn napoleon_hostile_reach(g: &Game, pid: usize, enemies: &[usize]) -> Vec<(Pos, f64, i32)> {
        let visible = g.player_vision_frame(pid);
        g.units
            .values()
            .filter(|other| enemies.contains(&other.owner))
            .filter(|other| g.sees(&visible, other.pos) && g.unit_visible_to(other.id, pid))
            .filter(|other| Self::napoleon_land_soldier(g, other))
            .map(|other| {
                let spec = &g.rules.units[other.kind];
                let (base, strike) = if spec.ranged_strength > 0.0 {
                    (spec.ranged_strength, spec.range.max(1))
                } else {
                    (g.unit_strength(other, false), 1)
                };
                (
                    other.pos,
                    crate::game::effective_strength(base, other.hp),
                    spec.moves.floor() as i32 + strike,
                )
            })
            .collect()
    }

    /// VIII `napoleon-flank-premortem`: a land soldier outside a city whose
    /// tile reads fatal, with no friend beside it, steps to the neighbour that
    /// reads safest and holds. `None` with the gene off, or when the tile
    /// reads survivable, or no neighbour is better.
    pub(crate) fn napoleon_flank_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        enemies: &[usize],
    ) -> Option<bool> {
        if !self.napoleon_flank_premortem || enemies.is_empty() {
            return None;
        }
        let unit = g.units.get(&uid)?.clone();
        if unit.moves_left <= 0.0 || !Self::napoleon_land_soldier(g, &unit) {
            return None;
        }
        if g.city_at(unit.pos).is_some() {
            return None;
        }
        let hostiles = Self::napoleon_hostile_reach(g, pid, enemies);
        if hostiles.is_empty() {
            return None;
        }
        let here = Self::napoleon_premortem(g, pid, &unit, unit.pos, &hostiles);
        if here < f64::from(unit.hp) {
            return None;
        }
        let supported = g.nbrs(unit.pos).into_iter().any(|pos| {
            g.unit_ids_at(pos).iter().any(|other| {
                g.units[other].owner == pid && Self::napoleon_land_soldier(g, &g.units[other])
            })
        });
        if supported {
            return None;
        }
        let best = g
            .nbrs(unit.pos)
            .into_iter()
            .filter(|pos| {
                g.map
                    .get(*pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                    && g.unit_ids_at(*pos).is_empty()
                    && g.city_at(*pos)
                        .is_none_or(|cid| g.cities[&cid].owner == pid)
            })
            .map(|pos| (Self::napoleon_premortem(g, pid, &unit, pos, &hostiles), pos))
            .filter(|(reading, _)| {
                *reading < f64::from(unit.hp) || *reading <= here * PREMORTEM_RELIEF
            })
            .min_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)))?;
        let (reading, to) = best;
        let from = unit.pos;
        if !self.base.step_toward(g, pid, uid, to) {
            return None;
        }
        if g.units.get(&uid).is_none_or(|moved| moved.pos == from) {
            return None;
        }
        if self.journal().wants(crate::reasoning::Level::Detail) {
            think!(self.journal(), Military, Detail,
                   "{} steps off an exposed tile", plain(&unit.kind);
                   "napoleon-flank-premortem: every hostile in reach would deal {here:.0} \
                    against {} health there and {reading:.0} here", unit.hp);
        }
        let _ = self.base.fortify_or_stop(g, pid, uid);
        Some(true)
    }

    /// Whether `napoleon-cool-head` is active for this controller: either
    /// explicitly opted in or active on planning seats (`plays_planning_rules`).
    pub(super) fn napoleon_cool_head_active(&self) -> bool {
        self.napoleon_cool_head || self.plays_planning_rules()
    }

    /// XVIII: a well defended city can lead the raw pressure ranking. Look
    /// for an uncovered front before settling on it. If every threat is met,
    /// keep the original reading for the cool head's two-turn memory. The
    /// plan still checks the held city against the troops there now.
    fn relief_priority(&self, g: &Game, pid: usize) -> Option<u32> {
        self.ranked_threatened_city(g, pid, |city| !self.napoleon_meets_the_threat(g, pid, city))
    }

    /// LXXIII `napoleon-cool-head`: reads this turn's threatened city once,
    /// through the cool head. Nothing with the gene off.
    pub(crate) fn napoleon_read_the_threat(&mut self, g: &Game, pid: usize) {
        if !self.napoleon_cool_head_active() {
            return;
        }
        // A later frame of this turn can already show the loss. Keep the
        // history of attacks, but stop counting clear turns for that city.
        let head = &mut self.napoleon_cool_head_state;
        if head.held.is_some() && head.held_city(g, pid).is_none() {
            head.held = None;
            head.clear_run = 0;
        }
        if head.turn == g.turn && g.turn != 0 {
            return;
        }
        let raw = self.relief_priority(g, pid);
        let urgent = raw.is_some_and(|cid| {
            g.cities.get(&cid).is_some_and(|city| {
                let hit = city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 1;
                let damaged = city.hp < CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city);
                if hit || damaged {
                    return true;
                }
                // Match the raw reading's visibility checks. An unseen Scout
                // on a visible tile cannot confirm a more distant attack.
                let visible = g.player_vision_frame(pid);
                g.nbrs(city.pos).into_iter().chain([city.pos]).any(|pos| {
                    g.unit_ids_at(pos).iter().any(|other| {
                        let other = &g.units[other];
                        other.owner != pid
                            && g.is_at_war(pid, other.owner)
                            && g.rules.units[other.kind].class == "military"
                            && g.sees(&visible, pos)
                            && g.unit_visible_to(other.id, pid)
                    })
                })
            })
        });
        let before = self.napoleon_cool_head_state.held;
        let held = self.napoleon_cool_head_state.read(g.turn, raw, urgent);
        if held != raw && self.journal().wants(crate::reasoning::Level::Strategy) {
            let name = |cid: Option<u32>| {
                cid.and_then(|cid| g.cities.get(&cid))
                    .map(|city| city.name.to_string())
                    .unwrap_or_else(|| "none".to_string())
            };
            think!(self.journal(), Military, Strategy, "A cool head on the threat";
                   "napoleon-cool-head: the reading says {}, the turn believes {} (it believed {})",
                   name(raw), name(held), name(before));
        }
    }

    /// The threatened city the turn plans around, using the cool head's
    /// reading when it has already assessed this turn.
    pub(crate) fn planned_threatened_city(&self, g: &Game, pid: usize) -> Option<u32> {
        if self.napoleon_cool_head_active() && self.napoleon_cool_head_state.turn == g.turn {
            return self
                .napoleon_cool_head_state
                .held_city(g, pid)
                .filter(|city| !self.napoleon_meets_the_threat(g, pid, *city));
        }
        // `napoleon-marches-to-meet-it`: not a threat the soldiers there
        // already outweigh. See `advanced/napoleon_campaign.rs`.
        self.relief_priority(g, pid)
            .filter(|city| !self.napoleon_meets_the_threat(g, pid, *city))
    }

    /// V `napoleon-war-needs-its-objective`: whether a declaration of war on
    /// `target` is held. `false` with the gene off.
    pub(crate) fn napoleon_holds_the_declaration(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> bool {
        if self.napoleon_war_needs_its_objective
            && g.players.get(target).is_some_and(|player| !player.is_minor)
            && Self::napoleon_objective(g, pid, target).is_none()
        {
            if self.journal().wants(crate::reasoning::Level::Strategy) {
                think!(self.journal(), Military, Strategy, "Holding a war without an objective";
                       "napoleon-war-needs-its-objective: no city of player {target} has \
                        {OBJECTIVE_RATIO:.1}x its defence in our soldiers within \
                        {OBJECTIVE_RADIUS} tiles");
            }
            return true;
        }
        false
    }

    /// V: the target's city our army is sized for, with our strength near it
    /// over its defence; `None` when there is none.
    pub(crate) fn napoleon_objective(g: &Game, pid: usize, target: usize) -> Option<(u32, f64)> {
        let visible = g.player_vision_frame(pid);
        let ours: Vec<(Pos, f64)> = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && Self::napoleon_land_soldier(g, unit))
            .map(|unit| {
                (
                    unit.pos,
                    crate::game::effective_strength(g.unit_strength(unit, false), unit.hp),
                )
            })
            .collect();
        let theirs: Vec<(Pos, f64)> = g
            .units
            .values()
            .filter(|unit| unit.owner == target && Self::napoleon_land_soldier(g, unit))
            .filter(|unit| g.sees(&visible, unit.pos) && g.unit_visible_to(unit.id, pid))
            .map(|unit| {
                (
                    unit.pos,
                    crate::game::effective_strength(g.unit_strength(unit, true), unit.hp),
                )
            })
            .collect();
        g.player_city_ids(target)
            .into_iter()
            .filter_map(|cid| {
                let city = g.cities.get(&cid)?;
                let near: f64 = ours
                    .iter()
                    .filter(|(pos, _)| g.wdist(*pos, city.pos) <= OBJECTIVE_RADIUS)
                    .map(|(_, strength)| strength)
                    .sum();
                if near <= 0.0 {
                    return None;
                }
                let defence = g.city_strength(cid)
                    + theirs
                        .iter()
                        .filter(|(pos, _)| g.wdist(*pos, city.pos) <= OBJECTIVE_GARRISON_RADIUS)
                        .map(|(_, strength)| strength)
                        .sum::<f64>();
                let ratio = near / defence.max(1.0);
                (ratio + f64::EPSILON >= OBJECTIVE_RATIO).then_some((cid, ratio))
            })
            .max_by(|left, right| left.1.total_cmp(&right.1).then(right.0.cmp(&left.0)))
    }
}

#[cfg(test)]
mod tests;
