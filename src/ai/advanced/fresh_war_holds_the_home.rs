//! `fresh-war-holds-the-home`: for about ten standard turns after a major
//! declares war on us, while its military is at least ours, the seat keeps
//! its Settlers off the ground where the declarer's soldiers were seen and
//! buys one ranged defender with the Gold it holds.
//!
//! **The finding (hotseat `hotseat-20261128T031456Z`, seat p1, Greece, the
//! religion seat, 2026-11-27).** The person (Sumeria) declared a surprise war
//! between p1's turns 11 and 12 and took its first Settler with a Scout. The
//! seat did not change posture: on turn 16, at war, at 47 power against the
//! person's 51 (`why.log` turn 16 "power 47 against the strongest rival's
//! 51"), it started another Settler at population 2 and sent it from Athens
//! toward (46, 26), the site the first one was walking to, a tile from where
//! the person's Scout and the captured Settler had stood on turn 13 (`why.log`
//! turn 16 "Settler begins an escorted expedition | the route from (48, 29)
//! to (46, 26)"; `events.jsonl` line 322). One Warrior stayed home. The
//! treasury held 53 to 85 Gold from turn 12 to 16 and a Slinger was for sale
//! at 65 from turn 14 (`purchasable` on lines 357-421). The grand strategy
//! reads Recovery only at `my_power * 1.25 < opponent` (`assessment.rs`), so
//! parity is peace as far as the empire's posture is concerned.
//!
//! **The gene.** Inert with the flag off. General, written for a person's
//! surprise war:
//! - **A war declared on us.** At the end of our turn the seat notes the
//!   majors it is at peace with, after its own declarations
//!   ([`AdvancedAi::note_fresh_war_peace`]). A war with one of them at the
//!   start of a later turn was declared on us in between; its first turn
//!   opens a window of [`FRESH_WAR_TURNS`] standard turns
//!   ([`AdvancedAi::observe_fresh_wars`]). A war we declared was already on
//!   at our turn's end, so it opens nothing; so does a war already on when
//!   the decider first saw the game.
//! - **While the declarer's military power is at least ours**
//!   ([`AdvancedAi::fresh_war_window`]), every tile within
//!   [`FRESH_WAR_GROUND_RADIUS`] of where we have seen its soldiers since the
//!   declaration is no site for a Settler (`settler_site_is_dead`, and a
//!   Settler holding such a target gives it up), and once per window the
//!   city nearest those sightings buys the strongest ranged land unit the
//!   treasury affords ([`AdvancedAi::fresh_war_defender_purchase`]), in the
//!   same lane as the surprise-war purchases, after the city-saving ones.
//!   Against visible land troops on the live board, compare the shots the
//!   defenders can land on those troops without giving up range. A
//!   Catapult's 35 is only 18 there.
//!   Liverpool bought one for 240 Gold on turn 91 of a Deity game when an
//!   Archer with a shot of 25 cost 120 and two land units were three tiles away.
//!
//! - **At the declaration**, a stronger, unseen rival is no reason to
//!   leave an unwalled city for a rally point one tile away. The garrison
//!   already covers that ground. A fight, rescue or real march takes priority.
//!
//! The grand strategy and production queues stay in place. Settlers already
//! built go to other sites or wait.

use super::*;
use crate::shared_sort::SharedSort;

/// Standard-speed turns a declaration on us holds the home.
pub(super) const FRESH_WAR_TURNS: u32 = 10;

/// Tiles around a sighting of the declarer's soldiers that are no site for a
/// Settler while the window holds: the capture scars' own radius
/// (`SETTLER_CAPTURE_SCAR_RADIUS`), the ground a walking Warrior or Scout
/// covers in a turn and a half.
pub(super) const FRESH_WAR_GROUND_RADIUS: i32 = 3;

/// Gold kept back from the window's purchase. None: the war is the reason
/// the Gold was being held.
pub(super) const FRESH_WAR_PURCHASE_RESERVE: f64 = 0.0;

/// The living majors other than `pid` that `pid` has met.
fn met_majors(g: &Game, pid: usize) -> Vec<usize> {
    g.players
        .iter()
        .filter(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.players[pid].met.contains(&other.id)
        })
        .map(|other| other.id)
        .collect()
}

impl AdvancedAi {
    /// End of our turn: the met majors we are at peace with now, after our
    /// own declarations. Exact no-op with the gene off.
    pub(super) fn note_fresh_war_peace(&mut self, g: &Game, pid: usize) {
        if !self.fresh_war_holds_the_home {
            return;
        }
        self.fresh_war_peace_seen = met_majors(g, pid)
            .into_iter()
            .filter(|other| !g.is_at_war(pid, *other))
            .collect();
    }

    /// Start of our turn: open a window for each war declared on us since
    /// our last turn, close the windows that ended, note where we see each
    /// declarer's soldiers, and rebuild the ground a Settler keeps off.
    /// Exact no-op with the gene off.
    pub(super) fn observe_fresh_wars(&mut self, g: &Game, pid: usize) {
        if !self.fresh_war_holds_the_home {
            return;
        }
        let turn = g.turn;
        let duration = g.standard_duration(FRESH_WAR_TURNS).max(1);
        for other in met_majors(g, pid) {
            if g.is_at_war(pid, other)
                && self.fresh_war_peace_seen.contains(&other)
                && !self.fresh_war_onsets.contains_key(&other)
            {
                self.fresh_war_onsets.insert(other, turn);
                think!(self.journal(), Military, Decision,
                    "{} declared war on us", g.players[other].civ;
                    "fresh-war-holds-the-home: at peace at the end of our last turn; for {} \
                     standard turns, while their military is at least ours, Settlers keep off \
                     the ground their soldiers are seen on and one shooter is bought",
                    FRESH_WAR_TURNS);
            }
        }
        self.fresh_war_onsets.retain(|other, onset| {
            g.is_at_war(pid, *other) && *onset <= turn && turn < onset.saturating_add(duration)
        });
        let visible = self.battlefront_visibility(g, pid);
        let sightings: Vec<(usize, Pos)> = g
            .units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                self.fresh_war_onsets.contains_key(&unit.owner)
                    && spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && g.unit_visible_to(unit.id, pid)
                    && g.sees(&visible, unit.pos)
            })
            .map(|unit| (unit.owner, unit.pos))
            .collect();
        for sighting in sightings {
            self.fresh_war_seen.insert(sighting, turn);
        }
        let onsets = &self.fresh_war_onsets;
        self.fresh_war_seen
            .retain(|(owner, _), _| onsets.contains_key(owner));
        let holding: BTreeSet<usize> = self
            .fresh_war_onsets
            .keys()
            .copied()
            .filter(|other| self.fresh_war_holds_against(g, pid, *other))
            .collect();
        self.fresh_war_held_ground = self
            .fresh_war_seen
            .keys()
            .filter(|(owner, _)| holding.contains(owner))
            .flat_map(|(_, pos)| g.wdisk(*pos, FRESH_WAR_GROUND_RADIUS))
            .collect();
    }

    /// Whether `other`'s fresh war holds the home now: a window is open for
    /// it, we are still at war, and its military power is at least ours.
    fn fresh_war_holds_against(&self, g: &Game, pid: usize, other: usize) -> bool {
        let duration = g.standard_duration(FRESH_WAR_TURNS).max(1);
        self.fresh_war_onsets.get(&other).is_some_and(|onset| {
            g.is_at_war(pid, other)
                && *onset <= g.turn
                && g.turn < onset.saturating_add(duration)
                && g.military_power(other) >= g.military_power(pid)
        })
    }

    /// The newest declaration whose window holds the home this turn:
    /// `(declarer, first turn of the war)`. `None` with the gene off.
    pub(super) fn fresh_war_window(&self, g: &Game, pid: usize) -> Option<(usize, u32)> {
        if !self.fresh_war_holds_the_home {
            return None;
        }
        self.fresh_war_onsets
            .iter()
            .filter(|(other, _)| self.fresh_war_holds_against(g, pid, **other))
            .max_by_key(|(other, onset)| (**onset, std::cmp::Reverse(**other)))
            .map(|(other, onset)| (*other, *onset))
    }

    /// A blind rally one tile away can strip ten strength from the city.
    /// In Series 5 Game 10 Rome answered a declaration at 108 power against
    /// 376. The Warrior walked from Ravenna to the force's rally tile with
    /// no enemy in view. Its banner fell from 24 to 14 before the first
    /// attack. The Warrior walked back wounded on the next turn.
    ///
    /// A strike, a rescue, a reinforcement or a known objective has already
    /// had its turn. Hold the melee garrison for this opening only.
    pub(super) fn fresh_war_keeps_the_post(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        group: &ForceGroup,
    ) -> bool {
        if !self.fresh_war_holds_the_home
            || !self.fresh_war_held_ground.is_empty()
            || group.domain != ForceDomain::Land
            || group.posture != ForcePosture::Advance
            || group.focus_target.is_some()
            || group.objective != group.anchor
        {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let Some(city) = g.city_at(unit.pos).and_then(|cid| g.cities.get(&cid)) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if city.owner != pid
            || city.wall_hp > 0
            || unit.owner != pid
            || unit.linked_to.is_some()
            || spec.class != "military"
            || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            || !spec.is_melee_capable()
            || spec.has_ranged_attack()
            || g.wdist(unit.pos, group.objective) != 1
        {
            return false;
        }
        let Some((other, onset)) = self.fresh_war_window(g, pid) else {
            return false;
        };
        if onset != g.turn || g.military_power(other) <= g.military_power(pid) {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "The {} stays in {}", unit.kind, city.name;
            "fresh-war-holds-the-home: {} declared this turn. Its army is stronger and out of sight. \
             Keep the city defended instead of rallying next to it", g.players[other].civ;
            city.pos);
        true
    }

    /// Whether a Settler keeps off `pos`: ground near the declarer's
    /// soldiers while a fresh war holds the home. False with the gene off.
    pub(super) fn fresh_war_holds_the_ground(&self, pos: Pos) -> bool {
        self.fresh_war_holds_the_home && self.fresh_war_held_ground.contains(&pos)
    }

    /// Past sightings still pick the city, but only soldiers we see now
    /// tell us what its new defender will shoot at. A ship as close as the
    /// nearest land unit keeps the siege option at full value. Look at
    /// every hostile major. In Neribtum the new declarer's land units
    /// were 18 tiles away, with a different enemy's Frigate four away.
    fn fresh_war_faces_land(&self, g: &Game, pid: usize, at: Pos) -> bool {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        g.units
            .values()
            .filter(|u| {
                u.owner != pid && g.players[u.owner].is_major() && g.is_at_war(pid, u.owner)
            })
            .filter_map(|u| {
                let spec = &g.rules.units[u.kind];
                (spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && g.unit_visible_to(u.id, pid)
                    && g.sees(&visible, u.pos))
                .then(|| (g.wdist(at, u.pos), spec.domain.as_deref() != Some("sea")))
            })
            .min()
            .is_some_and(|(_, land)| land)
    }

    fn fresh_war_faces_sea(&self, g: &Game, pid: usize, at: Pos) -> bool {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        g.units
            .values()
            .filter(|u| {
                u.owner != pid && g.players[u.owner].is_major() && g.is_at_war(pid, u.owner)
            })
            .filter_map(|u| {
                let spec = &g.rules.units[u.kind];
                (spec.class == "military"
                    && spec.domain.as_deref() != Some("air")
                    && g.unit_visible_to(u.id, pid)
                    && g.sees(&visible, u.pos))
                .then(|| (g.wdist(at, u.pos), spec.domain.as_deref() == Some("sea")))
            })
            .min()
            .is_some_and(|(_, sea)| sea)
    }

    /// Compare the same legal offers again when the strongest base shot
    /// belongs to a siege unit. Keep at least its range. At Edirne the
    /// Skirmisher's 30 beat the Trebuchet's field shot of 28, but it could
    /// only shoot adjacent units and had to let an attacker close first.
    fn fresh_war_best_shot(
        g: &Game,
        offers: &[(f64, Name)],
        against_land: bool,
        reach: i32,
    ) -> Option<(f64, Name)> {
        let mut best: Option<(f64, f64, Name)> = None;
        for &(price, name) in offers {
            let spec = &g.rules.units[name];
            if spec.range < reach {
                continue;
            }
            // Game::ranged_pair_bases applies the host's 17-point
            // bombard penalty against land units. Price the same shot.
            let mut power = spec.ranged_attack_strength();
            if against_land && spec.bombard_strength > 0.0 {
                power -= 17.0;
            }
            let better = best
                .as_ref()
                .is_none_or(|(best_power, best_price, best_name)| {
                    power > *best_power + 1e-9
                        || ((power - *best_power).abs() <= 1e-9
                            && (price < *best_price - 1e-9
                                || ((price - *best_price).abs() <= 1e-9
                                    && name.as_str() < best_name.as_str())))
                });
            if better {
                best = Some((power, price, name));
            }
        }
        best.map(|(_, price, name)| (price, name))
    }

    /// When a city facing land invaders can only afford a siege engine today
    /// (which takes the -17 anti-unit bombard penalty and cannot move-and-shoot),
    /// check whether a stronger true ranged defender of at least the same range
    /// is already unlocked, unblocked, and reachable within a few turns of the
    /// remaining fresh-war window (up to 4 turns).
    ///
    /// Live Game 6 (`rhai5-ffa-20261227T182221Z`, seat 4, T142): after
    /// researching Machinery (obsoleting Archers), `Hagmatana` had ~340 Gold
    /// and positive income, so `fresh_war_defender_purchase` spent 320 Gold on
    /// an 18-strength Catapult instead of waiting 1-3 turns for a 40-strength
    /// Crossbowman. Guarded on `self.plays_planning_rules()` for frozen/legacy
    /// parity.
    fn fresh_war_better_shooter_in_reach(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        chosen: Name,
        budget: f64,
        onset: u32,
    ) -> Option<(Name, f64)> {
        if !self.plays_planning_rules() {
            return None;
        }
        let chosen_spec = &g.rules.units[chosen];
        if chosen_spec.bombard_strength <= 0.0 {
            return None;
        }
        let gpt = g.players[pid].gold_per_turn;
        if gpt <= 0.0 {
            return None;
        }
        let window_end = onset.saturating_add(g.standard_duration(FRESH_WAR_TURNS));
        let save_turns = window_end.saturating_sub(g.turn).saturating_sub(1).min(4);
        if save_turns == 0 {
            return None;
        }
        let max_budget = budget + gpt * f64::from(save_turns);
        let siege_land_shot = chosen_spec.ranged_attack_strength() - 17.0;
        let mut best: Option<(f64, f64, Name)> = None;
        for (name, spec) in &g.rules.units {
            if spec.class != "military"
                || !spec.has_ranged_attack()
                || spec.bombard_strength > 0.0
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || spec.range < chosen_spec.range
                || spec.ranged_attack_strength() <= siege_land_shot + 1e-9
            {
                continue;
            }
            let item = Item::Unit { unit: *name };
            let Some(price) = g.unit_purchase_cost(pid, city, name, "gold") else {
                continue;
            };
            if price <= budget + 1e-9
                || price > max_budget + 1e-9
                || !g.can_produce(pid, city, &item)
                || g.purchase_is_blocked(city, &item)
            {
                continue;
            }
            let power = spec.ranged_attack_strength();
            let better = best
                .as_ref()
                .is_none_or(|(best_power, best_price, best_name)| {
                    power > *best_power + 1e-9
                        || ((power - *best_power).abs() <= 1e-9
                            && (price < *best_price - 1e-9
                                || ((price - *best_price).abs() <= 1e-9
                                    && name.as_str() < best_name.as_str())))
                });
            if better {
                best = Some((power, price, *name));
            }
        }
        best.map(|(_, price, name)| (name, price))
    }

    /// Whether an active, unpaid fresh-war window is saving Gold for a real
    /// non-siege land ranged defender reachable within the remaining turns of
    /// the window.
    ///
    /// Live Game 6 (`rhai5-ffa-20261227T182221Z`, seat 4, T138-T142): Persia
    /// declared surprise war on T138, yet on T139 `p4` spent Gold buying a
    /// Monument while still short of a Crossbowman, leaving the fresh-war
    /// window unpaid until T142. Holding discretionary civil Gold buys until
    /// the shooter is bought (or no longer reachable inside the window) also
    /// protects multi-turn saving under
    /// [`Self::fresh_war_better_shooter_in_reach`]. Guarded on
    /// `self.plays_planning_rules()` for frozen/legacy parity.
    pub(super) fn fresh_war_holds_the_chest(&self, g: &Game, pid: usize) -> bool {
        if !self.plays_planning_rules()
            || !self.fresh_war_holds_the_home
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let Some((declarer, onset)) = self.fresh_war_window(g, pid) else {
            return false;
        };
        if self.fresh_war_bought.contains(&(declarer, onset)) {
            return false;
        }
        let gpt = g.players[pid].gold_per_turn;
        if gpt <= 0.0 {
            return false;
        }
        let window_end = onset.saturating_add(g.standard_duration(FRESH_WAR_TURNS));
        let save_turns = window_end.saturating_sub(g.turn).saturating_sub(1);
        if save_turns == 0 {
            return false;
        }
        let budget = (g.players[pid].gold - FRESH_WAR_PURCHASE_RESERVE).max(0.0);
        let max_budget = budget + gpt * f64::from(save_turns);
        for city in g.player_city_ids(pid) {
            for (name, spec) in &g.rules.units {
                if spec.class != "military"
                    || !spec.has_ranged_attack()
                    || spec.bombard_strength > 0.0
                    || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                {
                    continue;
                }
                let item = Item::Unit { unit: *name };
                let Some(price) = g.unit_purchase_cost(pid, city, name, "gold") else {
                    continue;
                };
                if price > budget + 1e-9
                    && price <= max_budget + 1e-9
                    && g.can_produce(pid, city, &item)
                    && !g.purchase_is_blocked(city, &item)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Once per window, buy the strongest ranged land unit the treasury
    /// affords in the city nearest the declarer's sightings (the cheapest of
    /// equals). Returns whether it bought. `false` with the gene off.
    pub(super) fn fresh_war_defender_purchase(&mut self, g: &mut Game, pid: usize) -> bool {
        let Some((declarer, onset)) = self.fresh_war_window(g, pid) else {
            return false;
        };
        if self.fresh_war_bought.contains(&(declarer, onset)) {
            return false;
        }
        let budget = g.players[pid].gold - FRESH_WAR_PURCHASE_RESERVE;
        if budget <= 0.0 {
            return false;
        }
        let seen: Vec<Pos> = self
            .fresh_war_seen
            .keys()
            .filter(|(owner, _)| *owner == declarer)
            .map(|(_, pos)| *pos)
            .collect();
        let mut cities = g.player_city_ids(pid);
        cities.sort_by_key_shared(|cid| {
            let at = g.cities[cid].pos;
            let near = seen
                .iter()
                .map(|pos| g.wdist(at, *pos))
                .min()
                .unwrap_or(i32::MAX);
            (near, *cid)
        });
        for city in cities {
            let mut offers = Vec::new();
            for (name, spec) in &g.rules.units {
                if spec.class != "military"
                    || !spec.has_ranged_attack()
                    || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                {
                    continue;
                }
                let item = Item::Unit { unit: *name };
                let Some(price) = g.unit_purchase_cost(pid, city, name, "gold") else {
                    continue;
                };
                if price > budget + 1e-9
                    || !g.can_produce(pid, city, &item)
                    || g.purchase_is_blocked(city, &item)
                {
                    continue;
                }
                offers.push((price, *name));
            }
            let Some(raw) = Self::fresh_war_best_shot(g, &offers, false, 0) else {
                continue;
            };
            let strongest = &g.rules.units[raw.1];
            let faces_land = strongest.bombard_strength > 0.0
                && self.fresh_war_faces_land(g, pid, g.cities[&city].pos);
            let (price, unit) = if faces_land {
                Self::fresh_war_best_shot(g, &offers, true, strongest.range).unwrap_or(raw)
            } else {
                raw
            };
            let avoid_blind_siege = faces_land
                || (self.plays_planning_rules()
                    && strongest.bombard_strength > 0.0
                    && !self.fresh_war_faces_sea(g, pid, g.cities[&city].pos));
            if avoid_blind_siege {
                if let Some((better_unit, better_price)) =
                    self.fresh_war_better_shooter_in_reach(g, pid, city, unit, budget, onset)
                {
                    think!(self.journal(), Economy, Detail,
                        "{} saves for a {} instead of buying a stopgap {}",
                        g.cities[&city].name, plain(&better_unit), plain(&unit);
                        "fresh-war-holds-the-home: {better_price:.0} Gold is reachable within the window \
                         at +{:.0}/turn, avoiding a -17 anti-unit siege buy at {price:.0} Gold",
                        g.players[pid].gold_per_turn; g.cities[&city].pos);
                    return false;
                }
            }
            let bought = g
                .apply(
                    pid,
                    &Action::Buy {
                        city,
                        unit,
                        formation: 0,
                        currency: "gold".to_string(),
                    },
                )
                .is_ok();
            if bought {
                self.fresh_war_bought.insert((declarer, onset));
                think!(self.journal(), Economy, Decision,
                    "{} buys a {} against the fresh war", g.cities[&city].name, plain(&unit);
                    "fresh-war-holds-the-home: {} declared on us on turn {} and its military is \
                     at least ours; one shooter for {:.0} Gold in the city nearest its soldiers",
                    g.players[declarer].civ, onset, price; g.cities[&city].pos);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
