//! `stacked-soldiers-step-apart`: when our unit pass is over, every tile
//! where two or more of our soldiers of one stacking layer still stand keeps
//! one of them and steps each other one that still has movement onto the
//! best free tile beside it. A stacked unit is one the host will not let us
//! hold, so the seat's turn otherwise ends by force with the stack in place.
//!
//! **The host rule.** Civilization VI puts a unit trained or bought in a
//! city whose centre is already held onto the centre itself, and refuses a
//! unit that shares its tile with another of its owner's units of the same
//! layer every operation that keeps it there: Fortify, Alert, Skip Turn and
//! Sleep. The shipped Action Panel names the blocker
//! (`Base/Assets/UI/ActionPanel.lua:100`,
//! `ENDTURN_BLOCKING_STACKED_UNITS` -> `LOC_ACTION_PANEL_STACKED_UNIT`) and
//! answers it only with `UI.SelectNextReadyUnit()` (`:575-578`): a person
//! moves one of them. The engine models the end-of-move rule
//! ([`Game::can_stop`]) but not a stack it is handed, so a plan that leaves
//! one in place says nothing to either unit.
//!
//! **Why (hotseat `hotseat-20261128T031456Z`, seat p2, Poland, 2026-11-27).**
//! Kraków (12,36) built a Warrior on turn 15 while another stood on its
//! centre. The turn's battle plan sent the third Warrior after a barbarian
//! Scout ("1 unit(s) placed, 0 paced") and the per-unit ladder gave the two
//! on the centre nothing; `decisions.jsonl` names neither on turns 15 and 16.
//! The bridge's hold pass tried Fortify, Alert and Skip Turn on both, the
//! end-turn parking pass Skip Turn, Fortify, Alert and Sleep: 11
//! `operation_refused` on each turn, `orders`
//! `unmentioned_held: 2, unmentioned_held_applied: 0` both turns, and both
//! turns ended by force (`dismissed {"forced": true}`). Two of p2's three
//! soldiers stood idle for two turns beside five barbarians. Every other
//! unmentioned unit of that game from turn 13 on (six civilians and one
//! soldier, each alone on its tile) took the bridge's hold.
//!
//! `stacked-shooter-steps-out` already breaks a stack that holds a shooter
//! with an enemy soldier near, before the battle is planned. This is the
//! rest: any layer-mates, any time, after every other pass has had them.
//!
//! ## What the gene does
//!
//! After the per-unit ladder, for each tile holding two or more of our combat
//! units (land and sea are separate layers, as in [`Game::can_stop`]):
//!
//! 1. **Who keeps the tile.** A unit with no movement left cannot step and
//!    keeps it; then a soldier guarding a civilian (in a formation, a
//!    Settler's bound escort, a Builder's reserved guard); then a shooter;
//!    then the strongest in melee, then the most wounded (it heals on the
//!    tile it holds, and the healthier goes out), then the lowest id.
//!    In the native Deity duel profile, a capital under a visible major
//!    assault keeps a much stronger defender even when a weaker soldier
//!    cannot leave. At Qaraqorum t149 the Warrior's Siege Tower link kept
//!    it in place and this cleanup stepped the Pike and Shot into a tile
//!    that the ordinary defense pass had refused for its risk.
//! 2. **Who steps.** Every other one with movement left that is no guard and
//!    not embarked steps once onto a tile beside it, chosen and scored as
//!    `stacked-shooter-steps-out` chooses (no City Center, no unit of another
//!    player, no soldier of ours; enemy melee beside or near the tile costs,
//!    cover and our own ground pay). The enemies read are every soldier at
//!    war with us in sight within [`STEP_OUT_THREAT_TILES`] + 2 tiles. A step
//!    the engine refuses tries the next tile.
//! 3. **Civilians, support and religious units** of planning seats step apart
//!    too, onto a tile of their own domain. A Settler never does, and no
//!    civilian or support unit steps where a raider can take it.
//! 4. **Nothing else.** The step is the gene's only order. With no tile it
//!    can take, the stack stands and a Detail line says so.
//!
//! Stateless: every frame is read from that frame's board. Off, nothing here
//! runs. Grep the journal for `stacked-soldiers-step-apart:`.

use super::civilian_safety::REACH_SCAN_RADIUS;
use super::last_orders::OrderStep;
use super::stacked_shooter_steps_out::STEP_OUT_THREAT_TILES;
use super::*;

const CAPITAL_STACK_STRENGTH_GAP: f64 = 20.0;
const CAPITAL_STACK_ASSAULT_RADIUS: i32 = 2;

impl AdvancedAi {
    /// The post-pass: see the module. The number of soldiers stepped off a
    /// shared tile. Nothing with the gene off.
    pub(super) fn step_stacked_soldiers_apart(&mut self, g: &mut Game, pid: usize) -> usize {
        if !self.stacked_soldiers_step_apart || self.base.minor || self.base.barb {
            return 0;
        }
        let mut tiles: BTreeMap<Pos, Vec<u32>> = BTreeMap::new();
        for uid in g.player_unit_ids(pid) {
            if Self::step_out_soldier(g, pid, uid) {
                tiles.entry(g.units[&uid].pos).or_default().push(uid);
            }
        }
        let mut stepped = 0;
        for (tile, mut soldiers) in tiles {
            if soldiers.len() < 2 {
                continue;
            }
            soldiers.sort_unstable();
            // One stacking layer at a time: a ship in port and a soldier on
            // the centre do not contend.
            let mut layers: Vec<Vec<u32>> = Vec::new();
            for uid in soldiers {
                match layers
                    .iter_mut()
                    .find(|layer| g.units_share_stacking_layer(uid, layer[0]))
                {
                    Some(layer) => layer.push(uid),
                    None => layers.push(vec![uid]),
                }
            }
            for layer in layers.into_iter().filter(|layer| layer.len() >= 2) {
                stepped += self.step_one_layer_apart(g, pid, tile, &layer);
            }
        }
        if self.plays_planning_rules() {
            stepped += self.step_stacked_non_soldiers_apart(g, pid);
        }
        if stepped > 0 {
            self.force_groups_dirty = true;
            self.credit_orders(g, OrderStep::StandDown);
        }
        stepped
    }

    /// Unstack same-layer civilian, religious, and support units (including a
    /// civilian sharing a tile with a host-only Great Person in
    /// `great_person_plots`) onto safe adjacent tiles so Civ VI does not
    /// refuse Skip/Fortify/Sleep and force-end the turn.
    fn step_stacked_non_soldiers_apart(&mut self, g: &mut Game, pid: usize) -> usize {
        let mut tiles: BTreeMap<Pos, Vec<u32>> = BTreeMap::new();
        for uid in g.player_unit_ids(pid) {
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            if unit.hp <= 0
                || Self::step_out_soldier(g, pid, uid)
                || spec.domain.as_deref() == Some("air")
                || matches!(unit.kind.as_str(), "trader" | "spy")
            {
                continue;
            }
            tiles.entry(unit.pos).or_default().push(uid);
        }
        let mut stepped = 0;
        for (tile, mut units) in tiles {
            units.sort_unstable();
            let mut layers: Vec<Vec<u32>> = Vec::new();
            for uid in units {
                match layers
                    .iter_mut()
                    .find(|layer| g.units_share_stacking_layer(uid, layer[0]))
                {
                    Some(layer) => layer.push(uid),
                    None => layers.push(vec![uid]),
                }
            }
            let has_host_gp = g.great_person_plots.get(&tile) == Some(&pid);
            for layer in layers {
                let first_class = g.rules.units[g.units[&layer[0]].kind].class.as_str();
                if layer.len() >= 2 {
                    let keeper = Self::non_soldier_stack_keeper(g, &layer);
                    let kept = plain(g.units[&keeper].kind.as_str());
                    let movers: Vec<u32> = layer
                        .iter()
                        .copied()
                        .filter(|uid| {
                            *uid != keeper
                                && Self::step_apart_can_step(g, *uid)
                                && g.units[uid].linked_to.is_none()
                        })
                        .collect();
                    for uid in movers {
                        if self.step_non_soldier_off_tile(g, pid, tile, uid, &kept, layer.len()) {
                            stepped += 1;
                        }
                    }
                } else if has_host_gp && first_class == "civilian" {
                    let uid = layer[0];
                    if Self::step_apart_can_step(g, uid)
                        && g.units[&uid].linked_to.is_none()
                        && self.step_non_soldier_off_tile(g, pid, tile, uid, "great person", 2)
                    {
                        stepped += 1;
                    }
                }
            }
        }
        stepped
    }

    fn non_soldier_stack_keeper(g: &Game, layer: &[u32]) -> u32 {
        layer
            .iter()
            .copied()
            .max_by_key(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                (
                    !Self::step_apart_can_step(g, *uid),
                    unit.linked_to.is_some(),
                    unit.kind == crate::name!("settler"),
                    spec.class == "religious" && unit.hp < 100,
                    std::cmp::Reverse(unit.hp),
                    std::cmp::Reverse(*uid),
                )
            })
            .expect("a layer holds two units")
    }

    fn step_non_soldier_off_tile(
        &mut self,
        g: &mut Game,
        pid: usize,
        tile: Pos,
        uid: u32,
        kept: &str,
        stack_len: usize,
    ) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let kind = unit.kind;
        // A Settler is never sent out of the tile its own rules chose for it:
        // a stack costs a forced end of turn, a captured Settler a city.
        if kind == crate::name!("settler") {
            return false;
        }
        let spec = &g.rules.units[kind];
        let religious = spec.class == "religious";
        let ship = spec.domain.as_deref() == Some("sea");
        // What can take a unit that has no strength of its own, remembered
        // raiders and Horsemen included.
        let reach = self.barbarian_reach(g, pid, tile, REACH_SCAN_RADIUS);
        let our_religion = g.players[pid].religion.as_deref();
        let mut options: Vec<(i64, Pos)> = Vec::new();
        for to in g.nbrs(tile) {
            if !g.can_move(uid, to)
                || !g.can_stop(uid, to)
                || g.map.get(to).is_none_or(|t| g.rules.is_water(t) != ship)
                || (!religious && !self.civilian_safe_at(g, pid, uid, to, &reach))
            {
                continue;
            }
            let friendly_escort = g.unit_ids_at(to).iter().any(|oid| {
                let other = &g.units[oid];
                let ospec = &g.rules.units[other.kind];
                other.owner == pid
                    && ospec.class == "military"
                    && ospec.strength > 0.0
                    && ospec.domain.as_deref() != Some("air")
            });
            let hostile_military_dist = g
                .units
                .values()
                .filter(|other| {
                    let ospec = &g.rules.units[other.kind];
                    other.owner != pid
                        && other.hp > 0
                        && (g.is_at_war(pid, other.owner) || g.players[other.owner].is_barbarian)
                        && ospec.class == "military"
                        && ospec.strength > 0.0
                        && ospec.domain.as_deref() != Some("air")
                        && g.unit_visible_to(other.id, pid)
                })
                .map(|other| g.wdist(to, other.pos))
                .min()
                .unwrap_or(99);
            if religious {
                let rival_theologian_dist = g
                    .units
                    .values()
                    .filter(|other| {
                        other.owner != pid
                            && other.hp > 0
                            && matches!(other.kind.as_str(), "apostle" | "inquisitor")
                            && g.players[other.owner].religion.as_deref() != our_religion
                            && g.unit_visible_to(other.id, pid)
                    })
                    .map(|other| g.wdist(to, other.pos))
                    .min()
                    .unwrap_or(99);
                if rival_theologian_dist <= 2 || (hostile_military_dist <= 2 && !friendly_escort) {
                    continue;
                }
            } else if hostile_military_dist <= 3 && !(friendly_escort && hostile_military_dist >= 2)
            {
                continue;
            }
            let mut score = i64::from(hostile_military_dist.min(6)) * 5;
            if let Some(t) = g.map.tiles.get(&to) {
                if t.owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
                {
                    score += 40;
                }
                if religious
                    && t.district
                        .is_some_and(|d| g.district_family(d) == "holy_site")
                {
                    score += 20;
                }
            }
            if friendly_escort {
                score += 30;
            }
            if g.city_at(to).is_none() {
                score += 15;
            }
            options.push((score, to));
        }
        options.sort_by_shared(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (score, to) in options {
            if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                continue;
            }
            think!(self.journal(), Military, Decision,
                "The {} steps off the tile it shared with our {kept}", plain(kind.as_str());
                "stacked-soldiers-step-apart: {stack_len} of our units of one layer ended the unit \
                 pass on {tile:?}, and the host refuses every hold to a stacked unit; \
                 {tile:?} -> {to:?}, score {score}");
            return true;
        }
        false
    }

    /// Whether `uid` can take a step this frame at all.
    pub(super) fn step_apart_can_step(g: &Game, uid: u32) -> bool {
        g.units
            .get(&uid)
            .is_some_and(|unit| unit.moves_left > 0.0 && !g.is_embarked(unit))
    }

    /// The unit of `layer` that keeps `tile`: see the module, rule 1.
    fn step_apart_keeper(&self, g: &Game, layer: &[u32]) -> u32 {
        layer
            .iter()
            .copied()
            .max_by_key(|uid| {
                let unit = &g.units[uid];
                (
                    !Self::step_apart_can_step(g, *uid),
                    self.step_out_guard(g, *uid),
                    Self::step_out_shooter(g, *uid),
                    (g.rules.units[unit.kind].strength * 100.0).round() as i64,
                    std::cmp::Reverse(unit.hp),
                    std::cmp::Reverse(*uid),
                )
            })
            .expect("a layer holds two units")
    }

    /// Keep a clearly better land defender at the original capital when
    /// visible major assault units are at the gate. A linked or immobile
    /// weaker unit is not freed by this exception; it can leave a stack.
    fn native_capital_stack_keeper(
        &self,
        g: &Game,
        pid: usize,
        tile: Pos,
        layer: &[u32],
    ) -> Option<u32> {
        let general = self.plays_planning_rules();
        if g.host_observed.is_empty()
            || if general {
                pid != crate::game::MIRRORED_SEAT || !g.at_war_with_a_major(pid)
            } else {
                g.difficulty != "deity"
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !super::battle_planner::DangerField::native_duel_city_trade(g, pid)
                    || !g.is_at_war(pid, 1)
            }
        {
            return None;
        }
        let city = &g.cities[&g.city_at(tile)?];
        if city.owner != pid || !city.is_capital || city.original_owner != pid || city.hp <= 0 {
            return None;
        }

        let strength = |unit: &crate::game::Unit| {
            crate::game::effective_strength(g.unit_strength(unit, false), unit.hp)
        };
        let mut defenders = layer.iter().filter_map(|&uid| {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            (!g.is_embarked(unit) && matches!(spec.domain.as_deref(), None | Some("land")))
                .then(|| (uid, strength(unit)))
        });
        let (mut best, mut best_strength) = defenders.next()?;
        let mut backup = f64::NEG_INFINITY;
        for (uid, power) in defenders {
            if power > best_strength {
                backup = best_strength;
                best = uid;
                best_strength = power;
            } else {
                backup = backup.max(power);
            }
        }
        if !backup.is_finite() || best_strength - backup < CAPITAL_STACK_STRENGTH_GAP {
            return None;
        }

        let mut adjacent = false;
        let mut attackers = 0;
        for pos in g.wdisk(tile, CAPITAL_STACK_ASSAULT_RADIUS) {
            if !g.host_observed.contains(&pos) {
                continue;
            }
            for &uid in g.unit_ids_at(pos) {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let hostile = if general {
                    unit.owner != pid
                        && g.players[unit.owner].is_major()
                        && g.is_at_war(pid, unit.owner)
                } else {
                    unit.owner == 1
                };
                if hostile
                    && spec.class == "military"
                    && matches!(spec.domain.as_deref(), None | Some("land"))
                    && spec.is_melee_capable()
                    && !g.is_embarked(unit)
                    && g.unit_visible_to(uid, pid)
                    && strength(unit) >= best_strength
                {
                    attackers += 1;
                    adjacent |= g.wdist(pos, tile) == 1;
                }
            }
        }
        (adjacent && attackers >= 2).then_some(best)
    }

    /// Step every unit of `layer` but its keeper off `tile`. The number that
    /// stepped.
    fn step_one_layer_apart(
        &mut self,
        g: &mut Game,
        pid: usize,
        tile: Pos,
        layer: &[u32],
    ) -> usize {
        let usual_keeper = self.step_apart_keeper(g, layer);
        let capital_keeper = self.native_capital_stack_keeper(g, pid, tile, layer);
        let keeper = capital_keeper.unwrap_or(usual_keeper);
        let movers: Vec<u32> = layer
            .iter()
            .copied()
            .filter(|uid| {
                *uid != keeper
                    && Self::step_apart_can_step(g, *uid)
                    && !self.step_out_guard(g, *uid)
            })
            .collect();
        let kept = plain(g.units[&keeper].kind.as_str());
        let enemies = Self::step_out_enemies(g, pid, tile, STEP_OUT_THREAT_TILES + 2);
        let mut stepped = 0;
        if keeper != usual_keeper {
            think!(self.journal(), Military, Decision,
                "The {kept} keeps the threatened capital's center";
                "stacked-soldiers-step-apart: the stronger defender stays against a visible major assault; no formed escort is broken");
        }
        for uid in movers {
            let kind = g.units[&uid].kind;
            let options = Self::step_out_tiles(g, pid, uid, tile, &enemies);
            let open = options.len();
            let mut moved = false;
            for (score, to, _) in options {
                if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
                    continue;
                }
                stepped += 1;
                moved = true;
                think!(self.journal(), Military, Decision,
                    "The {} steps off the tile it shared with our {kept}", plain(kind.as_str());
                    "stacked-soldiers-step-apart: {} of our soldiers of one layer ended the unit \
                     pass on {tile:?}, and the host refuses every hold to a stacked unit; \
                     {tile:?} -> {to:?}, score {score}",
                    layer.len());
                break;
            }
            if !moved {
                think!(self.journal(), Military, Detail,
                    "The {} stays stacked with our {kept}", plain(kind.as_str());
                    "stacked-soldiers-step-apart: {} of our soldiers of one layer share {tile:?} and \
                     {open} tile(s) beside it are open, none of them a step it can take",
                    layer.len());
            }
        }
        // Layer-mates that cannot step (no movement, embarked, or a guard
        // other than the keeper) are named, so a stack left in place is never
        // silent.
        let stuck = layer
            .iter()
            .filter(|uid| {
                **uid != keeper
                    && (!Self::step_apart_can_step(g, **uid) || self.step_out_guard(g, **uid))
                    && g.units.get(uid).is_some_and(|unit| unit.pos == tile)
            })
            .count();
        if stuck > 0 {
            think!(self.journal(), Military, Detail,
                "{stuck} soldier(s) stay stacked with our {kept}";
                "stacked-soldiers-step-apart: on {tile:?} {stuck} layer-mate(s) have no step to \
                 take (no movement left, embarked, or guarding a civilian)");
        }
        stepped
    }
}

#[cfg(test)]
mod tests;
