//! `outgunned-seat-opens-armed` (opt-in): where the difficulty hands our rivals
//! [`OUTGUNNED_BY`] or more Combat Strength (Deity), the first real government
//! is Oligarchy instead of Classical Republic, and the opening holds
//! [`OPENING_ARCHERS`] Archers.
//!
//! **Why (35 live six-player Deity games against RHAI, 2026-12-20..22).** Our
//! cities start falling at a median turn 61. In our own attacks at turns 61-80
//! we stood 15.5 strength down (base 27 v 36, modifiers +0.4 v +7.3), and 94%
//! of the war turns there were fought in Classical Republic, which gives no
//! strength and seats no military card. The Science, Religion, Culture and
//! Expansion lists of `government_priorities` never name Oligarchy, and
//! `peacetime-classical-republic` only speaks for the Conquest list.
//!
//! **Measured (six players, Deity, five `rhai-5-live` rivals, to turn 100).**
//! Each half was positive and too small to pass alone on 400 paired maps:
//! Oligarchy +0.17 cities at turn 80 (z 2.9), the Archers +0.22 (z 2.4). The
//! two together, on 800 paired maps nothing was chosen on:
//!
//! | | without | with | z |
//! |---|---:|---:|---:|
//! | cities, turn 80 | 2.95 | 3.26 | +5.1 |
//! | cities, turn 100 | 2.42 | 2.73 | +4.3 |
//! | Production, turn 100 | 34.1 | 37.5 | +3.2 |
//! | science, turn 100 | 20.1 | 21.7 | +2.3 |
//! | alive, turn 80 | .74 | .77 | +2.4 |
//! | alive, turn 100 | .60 | .62 | +1.6 |
//!
//! More Archers do no better (six: +0.24 cities at turn 80, nothing more at
//! turn 100), and Bastions on top of Oligarchy add nothing.
//!
//! **The Archers.** From standard turn [`ARCHERS_FROM_STANDARD`] to
//! [`ARCHERS_UNTIL_STANDARD`], at the end of our turn, while we own fewer than
//! four land shooters of an Archer's strength, the city that finishes one
//! soonest builds it, whatever it was making except a Settler. The item it
//! puts aside keeps its progress. On the live board the first Walls or a
//! waiting Prophet's only Holy Site repair can finish first if the host
//! quotes at most two turns and the Archer would take at least as long.
//!
//! Nothing here runs at lower difficulties: it was not measured there, and the
//! Republic's Housing and Amenities earned their place at Emperor. Until
//! 2026-12-26 it did run at King, Emperor and Immortal in `gene_screen`'s
//! `--rival-mod rhai-5-live` games: the screen adds RHAI's 3 to the rung's own
//! strength, and the rule read the sum.

use super::AdvancedAi;
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::think;

/// Paid host queue heads that would finish before another opening shooter.
pub(super) type OpeningFinishes = Vec<(u32, Item)>;

/// The rivals' Combat Strength from difficulty, above ours, that arms the
/// opening. Deity gives 4, Immortal 3; the rule was measured at Deity alone.
pub(crate) const OUTGUNNED_BY: f64 = 4.0;

/// Under No Barbarians (`g.barb_pid.is_none()`), zero barbarian alarms trigger
/// early ranged units, so Emperor+ (`+2` difficulty Combat Strength, including
/// Immortal `+3` and Deity `+4`) also needs the opening Archer screen when
/// locally threatened to avoid sitting on a single Warrior at turn 40.
pub(crate) const OUTGUNNED_NO_BARBS_BY: f64 = 2.0;

/// Land shooters the opening holds.
pub(crate) const OPENING_ARCHERS: usize = 4;

/// The Archers' window, in standard turns: live turns 20 to 60 at Online.
pub(crate) const ARCHERS_FROM_STANDARD: u32 = 30;
pub(crate) const ARCHERS_UNTIL_STANDARD: u32 = 90;

/// The longest an Archer may take, in standard turns: 10 live turns at Online.
pub(crate) const ARCHER_MAX_BUILD_STANDARD: u32 = 15;

impl AdvancedAi {
    /// Whether the gene is on and a living major rival fights with at least
    /// `threshold` more Combat Strength from the difficulty than we do. What a
    /// test table adds for a rival's mod does not count: live, the difficulty
    /// is all we read.
    fn outgunned_by_at_least(&self, g: &Game, pid: usize, threshold: f64) -> bool {
        self.outgunned_seat_opens_armed && {
            let added = g.difficulty_spec().ai_strength_not_the_rungs;
            let ours = g.handicap_combat_strength(pid) + added;
            g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && g.handicap_combat_strength(rival.id) - ours >= threshold
            })
        }
    }

    /// Whether the gene is on and a living major rival fights with at least
    /// [`OUTGUNNED_BY`] more strength from the difficulty than we do.
    fn outgunned_by_the_difficulty(&self, g: &Game, pid: usize) -> bool {
        self.outgunned_by_at_least(g, pid, OUTGUNNED_BY)
    }

    /// Whether the seat is playing under No Barbarians at Immortal+ (`>= 3`
    /// difficulty Combat Strength edge for a living major rival) and faces a
    /// local non-friendly threat: either already at war with a major rival, or
    /// a met non-friendly major holding at least twice our public military
    /// power has a charted city or visible land soldier within 10 tiles of one
    /// of our cities. Distant rivals across a large Pangaea do not force a
    /// peaceful opening to divert into four Archers.
    pub(super) fn no_barbarians_threatened_for_archery(&self, g: &Game, pid: usize) -> bool {
        if !self.plays_planning_rules() || g.barb_pid.is_some() {
            return false;
        }
        let added = g.difficulty_spec().ai_strength_not_the_rungs;
        let ours_cs = g.handicap_combat_strength(pid) + added;
        let outgunned_rung = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && g.handicap_combat_strength(rival.id) - ours_cs >= OUTGUNNED_NO_BARBS_BY
        });
        if !outgunned_rung {
            return false;
        }
        if g.at_war_with_a_major(pid) {
            return true;
        }
        let own_cities: Vec<crate::Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if own_cities.is_empty() {
            return false;
        }
        let ours = g.military_power(pid).max(1.0);
        let visible = g.player_vision_frame(pid);
        let explored = &g.players[pid].explored;
        g.players.iter().any(|rival| {
            if rival.id == pid
                || !rival.alive
                || !rival.is_major()
                || !g.has_met(pid, rival.id)
                || g.are_friends(pid, rival.id)
                || g.are_allied(pid, rival.id)
                || g.military_power(rival.id) < 2.0 * ours
            {
                return false;
            }
            let near_city = g.cities.values().any(|city| {
                city.owner == rival.id
                    && explored.contains(&city.pos)
                    && own_cities.iter().any(|own| g.wdist(*own, city.pos) <= 10)
            });
            let near_soldier = g.units.values().any(|unit| {
                unit.owner == rival.id
                    && g.rules.units[unit.kind].is_land_soldier()
                    && g.sees(&visible, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && own_cities.iter().any(|own| g.wdist(*own, unit.pos) <= 10)
            });
            near_city || near_soldier
        })
    }

    /// Strict approach trigger for preemptive opening Archer queue claims under
    /// No Barbarians: either we are already at war with a major rival, or a
    /// met non-friendly Emperor+ major holding at least twice our public
    /// military power has at least two visible land soldiers marching within
    /// 7 tiles of one of our cities. Merely exploring a peaceful neighbor's
    /// city 10 tiles away does not hijack turns 20-60 Monument/Campus/Builder
    /// queues for four Archers.
    pub(super) fn no_barbarians_under_approach_for_archers(&self, g: &Game, pid: usize) -> bool {
        if !self.plays_planning_rules() || g.barb_pid.is_some() {
            return false;
        }
        let added = g.difficulty_spec().ai_strength_not_the_rungs;
        let ours_cs = g.handicap_combat_strength(pid) + added;
        let outgunned_rung = g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && g.handicap_combat_strength(rival.id) - ours_cs >= OUTGUNNED_NO_BARBS_BY
        });
        if !outgunned_rung {
            return false;
        }
        if g.at_war_with_a_major(pid) {
            return true;
        }
        let own_cities: Vec<crate::Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if own_cities.is_empty() {
            return false;
        }
        let approach_radius = if self.large_no_barbarians_planning_game(g) {
            5
        } else {
            7
        };
        let ours = g.military_power(pid).max(1.0);
        let visible = g.player_vision_frame(pid);
        g.players.iter().any(|rival| {
            if rival.id == pid
                || !rival.alive
                || !rival.is_major()
                || !g.has_met(pid, rival.id)
                || g.are_friends(pid, rival.id)
                || g.are_allied(pid, rival.id)
                || g.military_power(rival.id) < 2.0 * ours
            {
                return false;
            }
            let approaching_soldiers = g
                .units
                .values()
                .filter(|unit| {
                    unit.owner == rival.id
                        && g.rules.units[unit.kind].is_land_soldier()
                        && g.sees(&visible, unit.pos)
                        && g.unit_visible_to(unit.id, pid)
                        && own_cities
                            .iter()
                            .any(|own| g.wdist(*own, unit.pos) <= approach_radius)
                })
                .take(2)
                .count();
            approaching_soldiers >= 2
        })
    }

    /// Whether the opening Archer screen should arm: at Deity (`>= 4` CS) under
    /// `outgunned-seat-opens-armed`, or at Emperor+ (`>= 2` CS) under No
    /// Barbarians when `outgunned-seat-opens-armed` is on and we are either at
    /// war with a major or facing an approaching 2x column within 7 tiles.
    pub(super) fn outgunned_for_opening_archers(&self, g: &Game, pid: usize) -> bool {
        if self.outgunned_by_the_difficulty(g, pid) {
            return true;
        }
        self.outgunned_seat_opens_armed && self.no_barbarians_under_approach_for_archers(g, pid)
    }

    /// The government `strategic_government` should pursue given `choice`:
    /// Oligarchy in place of a Classical Republic we do not run yet, provided
    /// Oligarchy actually grants flat melee Combat Strength under the active
    /// ruleset (in BBG 7.5.1, `melee_combat_strength` is removed and replaced
    /// with `+1` per promotion, so Classical Republic keeps its place).
    pub(super) fn armed_government_choice(
        &self,
        g: &Game,
        pid: usize,
        choice: Option<String>,
    ) -> Option<String> {
        if choice.as_deref() != Some("classical_republic")
            || g.players[pid].government.as_deref() == Some("classical_republic")
            || !self.outgunned_by_the_difficulty(g, pid)
        {
            return choice;
        }
        let unlocked = g.rules.governments.get("oligarchy").is_some_and(|spec| {
            let grants_flat_melee =
                !self.plays_planning_rules() || spec.effects.melee_combat_strength > 0.0;
            grants_flat_melee
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|civic| g.players[pid].civics.contains(civic))
        });
        if !unlocked {
            return choice;
        }
        if g.players[pid].government.as_deref() != Some("oligarchy") {
            think!(self.journal(), Government, Detail,
                   "Oligarchy before the Republic";
                   "outgunned-seat-opens-armed: the difficulty gives our rivals {OUTGUNNED_BY} \
                    or more Combat Strength, and Oligarchy's strength holds more cities here \
                    than the Republic's Housing and Amenity");
        }
        Some("oligarchy".to_string())
    }

    /// The board may already have applied our founding order. The host
    /// still needs to move and activate the Prophet, then confirm beliefs.
    /// In Paris on turn 30 the only site was pillaged, and the order
    /// consumed the board's Prophet just before we chose its repair.
    fn host_prophet_waiting(g: &Game, pid: usize) -> bool {
        if g.players[pid].religion.is_none() {
            return g.players[pid].prophet_pending;
        }
        g.log
            .iter()
            .rev()
            .take_while(|(_, action)| !matches!(action, Action::EndTurn))
            .any(|(seat, action)| *seat == pid && matches!(action, Action::FoundReligion { .. }))
    }

    /// A late opening claim must not put a slower Archer ahead of a city's
    /// first usable defences. In native Deity games a city one turn from
    /// Walls could start a six-turn Archer instead. Keep the queue we
    /// already chose, then reconsider the army on the next turn. Moving
    /// this claim to a slower city can delay two queues for the same unit.
    fn finish_before_opening_archer(
        g: &Game,
        pid: usize,
        cid: u32,
        archer: &Item,
        shooters: usize,
    ) -> bool {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return false;
        }
        let city = &g.cities[&cid];
        let Some(head) = city.queue.first() else {
            return false;
        };
        let work = match head {
            Item::Building { building }
                if *building == "walls" && g.city_max_wall_hp(city) == 0 =>
            {
                head.clone()
            }
            // A Prophet in hand cannot found on a ruined Holy Site. At
            // peace, with a shooter already in the field, let the last
            // site's repair finish. The host quotes repairs under the
            // district itself (including a unique replacement).
            Item::Repair { repair, pos }
                if *repair == "district"
                    && shooters > 0
                    && Self::host_prophet_waiting(g, pid)
                    && !g.at_war_with_a_major(pid) =>
            {
                let Some(tile) = g.map.get(*pos) else {
                    return false;
                };
                let Some(district) = tile.district else {
                    return false;
                };
                if !tile.pillaged
                    || g.district_family(district) != "holy_site"
                    || g.city_district_family_position(city, district) != Some(*pos)
                    || Self::repair_site_threatened(g, pid, *pos)
                    || g.player_city_ids(pid).iter().any(|other| {
                        g.city_district_family_position(&g.cities[other], crate::name!("holy_site"))
                            .and_then(|site| g.map.get(site))
                            .is_some_and(|t| !t.pillaged)
                    })
                {
                    return false;
                }
                Item::District {
                    district,
                    pos: *pos,
                }
            }
            _ => return false,
        };
        // Use the same city's live menu for both prices. Include accrued
        // progress, policy bonuses and game speed. No guessed finish dates.
        let Some(turns) = g.host_production_turns(cid, &work) else {
            return false;
        };
        (1.0..=2.0).contains(&turns)
            && g.host_production_turns(cid, archer)
                .is_some_and(|time| time.is_finite() && turns <= time)
    }

    /// Record the host's head before the adapter releases a queue it did
    /// not start. Saved work and a short quote also fit a paused Settler.
    pub fn observe_opening_finishes(&mut self, g: &Game, pid: usize) {
        self.native_opening_finishes = None;
        if !self.outgunned_seat_opens_armed
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || self.rival_rules_frozen
            || g.turn > g.standard_duration(ARCHERS_UNTIL_STANDARD)
            || g.player_unit_replacement(pid, crate::name!("archer")) == "archer"
        {
            return;
        }
        let finishing: Vec<_> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let head = g.cities[&cid].queue.first()?;
                let turns = g.host_production_turns(cid, head)?;
                let soon = turns == 1.0
                    || (turns == 2.0 && matches!(head, Item::Unit { unit } if *unit == "settler"));
                (soon && g.item_invested_production(cid, head) > 0.0).then(|| (cid, head.clone()))
            })
            .collect();
        if !finishing.is_empty() {
            self.native_opening_finishes = Some((g.turn, finishing));
        }
    }

    pub(super) fn take_opening_finishes(&mut self, g: &Game, pid: usize) -> OpeningFinishes {
        self.native_opening_finishes
            .take()
            .filter(|(turn, _)| *turn == g.turn && pid == crate::game::MIRRORED_SEAT)
            .map(|(_, cities)| cities)
            .unwrap_or_default()
    }

    /// Put an Archer at the head of the queue that finishes it soonest while
    /// the opening holds fewer than [`OPENING_ARCHERS`] shooters. One claim a
    /// turn, made after every other writer of the queues.
    pub(super) fn claim_opening_archer(
        &self,
        g: &mut Game,
        pid: usize,
        opening_finishes: &[(u32, Item)],
    ) {
        let window = g.standard_duration(ARCHERS_FROM_STANDARD)
            ..=g.standard_duration(ARCHERS_UNTIL_STANDARD);
        if !window.contains(&g.turn) || !self.outgunned_for_opening_archers(g, pid) {
            return;
        }
        let base = crate::name!("archer");
        let Some(strength) = g.rules.units.get(base).map(|spec| spec.ranged_strength) else {
            return;
        };
        let held = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.class == "military"
                    && spec.domain.as_deref().unwrap_or("land") == "land"
                    && spec.ranged_strength >= strength
            })
            .count();
        // Keep the ordinary Archer's strength as the threshold above.
        // Maya and Nubia cannot train that unit. Use the same replacement
        // for the queue count, saved progress, cost and both host quotes.
        let archer = if self.rival_rules_frozen {
            base
        } else {
            g.player_unit_replacement(pid, base)
        };
        let item = Item::Unit { unit: archer };
        let cities = g.player_city_ids(pid);
        let training = cities
            .iter()
            .filter(|cid| g.cities[cid].queue.first() == Some(&item))
            .count();
        let at_war = g.at_war_with_a_major(pid);
        let large_nobarb_non_deity =
            self.large_no_barbarians_planning_game(g) && !self.outgunned_by_the_difficulty(g, pid);
        let target_archers = if large_nobarb_non_deity {
            if at_war {
                3
            } else {
                2
            }
        } else {
            OPENING_ARCHERS
        };
        if held + training >= target_archers {
            return;
        }
        let peaceful_prophet_race = self.plays_planning_rules()
            && !at_war
            && self.active_victory_target(g) == Some(super::VictoryTarget::Religion)
            && g.players[pid].religion.is_none();
        let longest = f64::from(g.standard_duration(ARCHER_MAX_BUILD_STANDARD));
        let pick = cities
            .into_iter()
            .filter(|cid| {
                let settler = Name::from("settler");
                let kept = g.cities[cid].queue.first().is_some_and(|head| {
                    *head == item
                        || matches!(head, Item::Unit { unit } if *unit == settler)
                        || (large_nobarb_non_deity
                            && !at_war
                            && match head {
                                Item::District { .. } | Item::Wonder { .. } => true,
                                Item::Building { building } => matches!(
                                    building.as_str(),
                                    "monument"
                                        | "granary"
                                        | "water_mill"
                                        | "walls"
                                        | "library"
                                        | "shrine"
                                        | "market"
                                        | "amphitheater"
                                ),
                                Item::Unit { unit } => {
                                    matches!(unit.as_str(), "builder" | "trader")
                                }
                                _ => false,
                            })
                        || (peaceful_prophet_race
                            && match head {
                                Item::District { district, .. } => {
                                    g.district_family(*district) == "holy_site"
                                }
                                Item::Building { building } => *building == "shrine",
                                Item::Project { project } => *project == "holy_site_prayers",
                                _ => false,
                            })
                });
                !kept && g.can_produce(pid, *cid, &item)
            })
            .map(|cid| {
                let left = g.item_cost_for_city(pid, cid, &item)
                    - Game::saved_item_progress(&g.cities[&cid], &item);
                let made = g.city_yields(cid).production.max(0.5);
                ((left / made).ceil().max(1.0), cid)
            })
            .filter(|(turns, _)| *turns <= longest)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some((turns, city)) = pick else {
            return;
        };
        // The new claim must not displace the last turn of paid work at
        // peace. In Meroë on turns 43 and 44 of 20261213T020104Z an earlier
        // Builder claim had already hidden the Settler. Keep those last two
        // turns when the Archer would take at least as long. Never undo a
        // defensive order or delay the first shooter.
        if let Some((_, head)) = opening_finishes.iter().find(|(cid, _)| *cid == city) {
            if held > 0
                && !g.at_war_with_a_major(pid)
                && !self.hint_city_in_reach_of_war(g, pid, city)
                && g.host_production_turns(city, head).is_some_and(|due| {
                    g.host_production_turns(city, &item)
                        .is_some_and(|time| time.is_finite() && due <= time)
                })
            {
                if matches!(head, Item::Unit { unit } if *unit == "settler")
                    && matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit }) if *unit == "builder")
                    && g.apply(
                        pid,
                        &Action::Produce {
                            city,
                            item: head.clone(),
                        },
                    )
                    .is_ok()
                {
                    think!(self.journal(), Military, Decision,
                        "{} finishes its Settler before another Archer", g.cities[&city].name;
                        "outgunned-seat-opens-armed: the host reports at most two turns left and a shooter is in the field");
                }
                return;
            }
        }
        if Self::finish_before_opening_archer(g, pid, city, &item, held) {
            think!(self.journal(), Military, Decision,
                "{} finishes its current work before the next Archer", g.cities[&city].name;
                "outgunned-seat-opens-armed: the first Walls or the waiting Prophet's only Holy Site will be ready within two turns, no later than the Archer");
            return;
        }
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Military, Decision,
                   "An Archer for the opening in {}", g.cities[&city].name;
                   "outgunned-seat-opens-armed: {held} of {OPENING_ARCHERS} shooters held, \
                    ready in {turns:.0} turns");
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod no_barbarians_and_bbg_tests {
    use super::*;
    use crate::game::{Game, GameOptions};
    use crate::setup::BaseRuleset;

    fn founded_game(difficulty: &str, barbarians: bool, base_ruleset: BaseRuleset) -> Game {
        let mut options = GameOptions::new(2, 24, 16, 41_046, 250, 0);
        options.difficulty = difficulty.to_string();
        options.barbarians = barbarians;
        options.base_ruleset = base_ruleset;
        options.speed = "online".to_string();
        let mut g = Game::new_with(options);
        g.human_seats.insert(0);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        for unit in g.player_unit_ids(0) {
            g.remove_unit(unit);
        }
        g.players[0].government = Some("chiefdom".to_string());
        g.players[0].techs.insert(crate::name!("archery"));
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0]
            .civics
            .insert(crate::name!("political_philosophy"));
        g.turn = 30;
        g
    }

    fn meet_stronger_rival(g: &mut Game) {
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let cap_pos = g.cities[&g.player_city_ids(0)[0]].pos;
        let rival_pos = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| {
                !g.rules.is_water(&g.map.tiles[pos]) && (4..=6).contains(&g.wdist(*pos, cap_pos))
            })
            .unwrap();
        g.found_city_for(1, rival_pos, None);
        g.players[0].explored.insert(rival_pos);
        for pos in g.nbrs(rival_pos).into_iter().take(4) {
            if !g.rules.is_water(&g.map.tiles[&pos]) {
                g.spawn_test_unit("swordsman", 1, pos);
            }
        }
    }

    #[test]
    fn immortal_no_barbarians_arms_opening_archers_against_met_stronger_rival() {
        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;
        ai.enable_outgunned_seat_opens_armed();

        let mut with_barbs = founded_game("immortal", true, BaseRuleset::Bbg);
        meet_stronger_rival(&mut with_barbs);
        ai.claim_opening_archer(&mut with_barbs, 0, &[]);
        let city = with_barbs.player_city_ids(0)[0];
        assert_ne!(
            with_barbs.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "with Barbarians enabled, Immortal stays on its stock gate"
        );

        let mut unmet_no_barbs = founded_game("immortal", false, BaseRuleset::Bbg);
        ai.claim_opening_archer(&mut unmet_no_barbs, 0, &[]);
        let city = unmet_no_barbs.player_city_ids(0)[0];
        assert_ne!(
            unmet_no_barbs.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "without meeting a stronger rival, Immortal No-Barbarians keeps its opening queue"
        );

        let mut no_barbs = founded_game("immortal", false, BaseRuleset::Bbg);
        meet_stronger_rival(&mut no_barbs);
        let cap_pos = no_barbs.cities[&no_barbs.player_city_ids(0)[0]].pos;
        // Merely exploring a distant rival city without visible approaching
        // soldiers must not hijack peacetime opening queues.
        ai.claim_opening_archer(&mut no_barbs, 0, &[]);
        let city = no_barbs.player_city_ids(0)[0];
        assert_ne!(
            no_barbs.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "merely exploring a peaceful rival city must not trigger peacetime 4-Archer preemption"
        );
        // Once two visible hostile soldiers march within 7 tiles (inside vision
        // of our capital), the opening Archer screen arms immediately.
        let mut placed = 0;
        for pos in no_barbs.nbrs(cap_pos) {
            if !no_barbs.rules.is_water(&no_barbs.map.tiles[&pos]) && placed < 2 {
                no_barbs.spawn_test_unit("swordsman", 1, pos);
                placed += 1;
            }
        }
        ai.claim_opening_archer(&mut no_barbs, 0, &[]);
        assert_eq!(
            no_barbs.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "with Barbarians disabled and >= 2 visible 2x Immortal soldiers approaching, arm the opening Archer screen"
        );
    }

    #[test]
    fn bbg_oligarchy_without_flat_melee_cs_does_not_replace_classical_republic() {
        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;
        ai.enable_outgunned_seat_opens_armed();

        let stock_deity = founded_game("deity", true, BaseRuleset::Civ6);
        assert_eq!(
            ai.armed_government_choice(&stock_deity, 0, Some("classical_republic".to_string()))
                .as_deref(),
            Some("oligarchy"),
            "stock Deity Oligarchy still overrides Classical Republic (+4 melee CS)"
        );

        let bbg_deity = founded_game("deity", false, BaseRuleset::Bbg);
        assert_eq!(
            ai.armed_government_choice(&bbg_deity, 0, Some("classical_republic".to_string()))
                .as_deref(),
            Some("classical_republic"),
            "BBG Oligarchy lacks flat melee CS and must not displace Classical Republic"
        );
    }

    #[test]
    fn planning_no_barbarians_requires_opt_in_and_approach_and_spares_prophet_race() {
        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;

        // Without the opt-in gene, even an Emperor No-Barbarians war leaves
        // `claim_opening_archer` inactive so peaceful/default openings keep
        // their economic snowball.
        let mut default_emp = founded_game("emperor", false, BaseRuleset::Bbg);
        meet_stronger_rival(&mut default_emp);
        default_emp.at_war.insert((0, 1));
        ai.claim_opening_archer(&mut default_emp, 0, &[]);
        let dcity = default_emp.player_city_ids(0)[0];
        assert_ne!(
            default_emp.cities[&dcity].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "without outgunned-seat-opens-armed, default openings stay untouched"
        );

        ai.enable_outgunned_seat_opens_armed();

        // King (+1 CS) stays below OUTGUNNED_NO_BARBS_BY even at war.
        let mut king = founded_game("king", false, BaseRuleset::Bbg);
        meet_stronger_rival(&mut king);
        king.at_war.insert((0, 1));
        ai.claim_opening_archer(&mut king, 0, &[]);
        let kcity = king.player_city_ids(0)[0];
        assert_ne!(
            king.cities[&kcity].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "King No-Barbarians must not arm the opening Archer override"
        );

        // Emperor (+2 CS) under No Barbarians arms when at war with a major.
        let mut emperor = founded_game("emperor", false, BaseRuleset::Bbg);
        meet_stronger_rival(&mut emperor);
        emperor.at_war.insert((0, 1));
        ai.claim_opening_archer(&mut emperor, 0, &[]);
        let ecity = emperor.player_city_ids(0)[0];
        assert_eq!(
            emperor.cities[&ecity].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "Emperor No-Barbarians arms under active war when the opt-in gene is enabled"
        );

        // Peaceful Religion seat chasing its Prophet preserves its Holy Site queue
        // even under an approaching column; once at war, Archers take the queue.
        let mut rel = AdvancedAi::targeting(super::super::VictoryTarget::Religion);
        rel.enable_outgunned_seat_opens_armed();
        let mut rel_g = founded_game("immortal", false, BaseRuleset::Bbg);
        meet_stronger_rival(&mut rel_g);
        let rcity = rel_g.player_city_ids(0)[0];
        let cap_pos = rel_g.cities[&rcity].pos;
        let mut placed = 0;
        for pos in rel_g.nbrs(cap_pos) {
            if !rel_g.rules.is_water(&rel_g.map.tiles[&pos]) && placed < 2 {
                rel_g.spawn_test_unit("swordsman", 1, pos);
                placed += 1;
            }
        }
        let site = rel_g
            .nbrs(cap_pos)
            .into_iter()
            .find(|p| !rel_g.rules.is_water(&rel_g.map.tiles[p]))
            .unwrap();
        let holy = Item::District {
            district: crate::name!("holy_site"),
            pos: site,
        };
        rel_g.cities.get_mut(&rcity).unwrap().queue = vec![holy.clone()];
        rel.claim_opening_archer(&mut rel_g, 0, &[]);
        assert_eq!(
            rel_g.cities[&rcity].queue.first(),
            Some(&holy),
            "peaceful unfound Religion seat keeps its Holy Site ahead of opening Archers"
        );

        rel_g.at_war.insert((0, 1));
        rel.claim_opening_archer(&mut rel_g, 0, &[]);
        assert_eq!(
            rel_g.cities[&rcity].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "active major war overrides the peaceful Prophet-race hold"
        );
    }

    #[test]
    fn large_nobarb_non_deity_opening_archers_preserve_peacetime_economy_and_cap_with_parity() {
        let mut options = GameOptions::new(6, 74, 46, 41_401, 250, 0);
        options.difficulty = "immortal".to_string();
        options.barbarians = false;
        options.base_ruleset = BaseRuleset::Bbg;
        options.speed = "online".to_string();
        let mut g = Game::new_with(options);
        g.human_seats.insert(0);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        for unit in g.player_unit_ids(0) {
            g.remove_unit(unit);
        }
        g.players[0].techs.insert(crate::name!("archery"));
        g.players[0].techs.insert(crate::name!("writing"));
        g.turn = 30;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let city = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&city].pos;
        let mut placed = 0;
        for pos in g.nbrs(cap_pos) {
            if !g.rules.is_water(&g.map.tiles[&pos]) && placed < 2 {
                g.spawn_test_unit("swordsman", 1, pos);
                placed += 1;
            }
        }
        let observed = std::sync::Arc::make_mut(&mut g.observed_military_power);
        observed.insert(0, 50.0);
        observed.insert(1, 200.0);

        let mut ai = AdvancedAi::new();
        ai.victory_planning = true;
        ai.enable_outgunned_seat_opens_armed();

        // Peacetime Monument is preserved on large No-Barbarians Immortal board.
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        g.cities.get_mut(&city).unwrap().queue = vec![monument.clone()];
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(
            g.cities[&city].queue.first(),
            Some(&monument),
            "peacetime Monument must not be overwritten by opening Archer on large No-Barbarians Immortal board"
        );

        // Idle queue claims Archers up to 2 at peace, not a 3rd.
        g.cities.get_mut(&city).unwrap().queue.clear();
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(
            g.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "idle queue still claims peacetime opening Archer when < 2 held"
        );
        g.cities.get_mut(&city).unwrap().queue.clear();
        g.spawn_test_unit("archer", 0, cap_pos);
        g.spawn_test_unit("archer", 0, cap_pos);
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert!(
            g.cities[&city].queue.is_empty(),
            "peacetime large No-Barbarians Immortal board caps opening Archers at 2"
        );

        // Active major war overrides Monument and scales cap to 3 (not 4).
        g.at_war.insert((0, 1));
        g.cities.get_mut(&city).unwrap().queue = vec![monument];
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert_eq!(
            g.cities[&city].queue.first(),
            Some(&Item::Unit {
                unit: crate::name!("archer")
            }),
            "active war overrides peacetime Monument up to 3 Archers"
        );
        g.cities.get_mut(&city).unwrap().queue.clear();
        g.spawn_test_unit("archer", 0, cap_pos);
        ai.claim_opening_archer(&mut g, 0, &[]);
        assert!(
            g.cities[&city].queue.is_empty(),
            "wartime large No-Barbarians Immortal board caps opening Archers at 3"
        );
    }
}
