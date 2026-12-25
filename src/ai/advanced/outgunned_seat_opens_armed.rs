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
//! Republic's Housing and Amenities earned their place at Emperor.

use super::AdvancedAi;
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::think;

/// The rivals' Combat Strength from difficulty, above ours, that arms the
/// opening. Deity gives 4, Immortal 3; the rule was measured at Deity alone.
pub(crate) const OUTGUNNED_BY: f64 = 4.0;

/// Land shooters the opening holds.
pub(crate) const OPENING_ARCHERS: usize = 4;

/// The Archers' window, in standard turns: live turns 20 to 60 at Online.
pub(crate) const ARCHERS_FROM_STANDARD: u32 = 30;
pub(crate) const ARCHERS_UNTIL_STANDARD: u32 = 90;

/// The longest an Archer may take, in standard turns: 10 live turns at Online.
pub(crate) const ARCHER_MAX_BUILD_STANDARD: u32 = 15;

impl AdvancedAi {
    /// Whether the gene is on and a living major rival fights with at least
    /// [`OUTGUNNED_BY`] more strength from the difficulty than we do.
    fn outgunned_by_the_difficulty(&self, g: &Game, pid: usize) -> bool {
        self.outgunned_seat_opens_armed && {
            let ours = g.handicap_combat_strength(pid);
            g.players.iter().any(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && g.handicap_combat_strength(rival.id) - ours >= OUTGUNNED_BY
            })
        }
    }

    /// The government `strategic_government` should pursue given `choice`:
    /// Oligarchy in place of a Classical Republic we do not run yet.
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
            spec.civic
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

    /// Put an Archer at the head of the queue that finishes it soonest while
    /// the opening holds fewer than [`OPENING_ARCHERS`] shooters. One claim a
    /// turn, made after every other writer of the queues.
    pub(super) fn claim_opening_archer(&self, g: &mut Game, pid: usize) {
        let window = g.standard_duration(ARCHERS_FROM_STANDARD)
            ..=g.standard_duration(ARCHERS_UNTIL_STANDARD);
        if !window.contains(&g.turn) || !self.outgunned_by_the_difficulty(g, pid) {
            return;
        }
        let archer = crate::name!("archer");
        let Some(strength) = g.rules.units.get(archer).map(|spec| spec.ranged_strength) else {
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
        let item = Item::Unit { unit: archer };
        let cities = g.player_city_ids(pid);
        let training = cities
            .iter()
            .filter(|cid| g.cities[cid].queue.first() == Some(&item))
            .count();
        if held + training >= OPENING_ARCHERS {
            return;
        }
        let longest = f64::from(g.standard_duration(ARCHER_MAX_BUILD_STANDARD));
        let pick = cities
            .into_iter()
            .filter(|cid| {
                let settler = Name::from("settler");
                let kept = g.cities[cid].queue.first().is_some_and(|head| {
                    *head == item || matches!(head, Item::Unit { unit } if *unit == settler)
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

    // ---- prototype: one strong soldier for the opening (env SOLDIER=1) ----
    fn strong_soldier_basis(&self, g: &Game, pid: usize) -> Option<f64> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("SOLDIER").is_some()) {
            return None;
        }
        let window = g.standard_duration(20)..=g.standard_duration(160);
        if !window.contains(&g.turn)
            || !self.outgunned_by_the_difficulty(g, pid)
            || !g.players[pid].techs.contains(&crate::name!("archery"))
        {
            return None;
        }
        Some(Self::city_lift_basis(g, pid).0)
    }

    pub(super) fn strong_soldier_research(&self, g: &Game, pid: usize) -> Option<Name> {
        let best = self.strong_soldier_basis(g, pid)?;
        let techs = &g.players[pid].techs;
        let science = Self::war_science_per_turn(g, pid);
        let production = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).production)
            .fold(0.1, f64::max);
        let mut pick: Option<(f64, Name)> = None;
        for (unit, spec) in &g.rules.units {
            let lift = spec.strength - best;
            if spec.class != "military"
                || !spec.buildable
                || lift < 5.0
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || g.player_unit_replacement(pid, *unit) != *unit
                || spec.civic.is_some_and(|civic| !g.players[pid].civics.contains(&civic))
                || spec.requires_resource.is_some_and(|resource| {
                    g.strategic_stockpile(pid, resource) < spec.resource_cost.max(1.0)
                })
            {
                continue;
            }
            // One we can already train: the claim takes it, no research.
            let Some(tech) = spec.tech.filter(|tech| !techs.contains(tech)) else {
                return None;
            };
            let research = (Self::war_remaining_research_cost(g, pid, tech) / science)
                .ceil()
                .max(1.0);
            let build = g.item_cost_for(pid, &Item::Unit { unit: *unit }) / production;
            if research > f64::from(g.standard_duration(24)) || build > f64::from(g.standard_duration(16)) {
                continue;
            }
            let value = lift / (research + build + 2.0);
            if pick.as_ref().is_none_or(|(old, name)| {
                value > *old + 1e-9 || ((value - old).abs() <= 1e-9 && tech.as_str() < name.as_str())
            }) {
                pick = Some((value, tech));
            }
        }
        let goal = pick?.1;
        let ready = |tech: &str| {
            !techs.contains(&Name::new(tech))
                && g.rules
                    .tech_ancestors
                    .get(tech)
                    .is_none_or(|up| up.iter().all(|a| techs.contains(&Name::new(a))))
        };
        let next = if ready(goal.as_str()) {
            goal
        } else {
            g.rules
                .tech_ancestors
                .get(goal.as_str())?
                .iter()
                .find(|tech| ready(tech.as_str()))
                .map(|tech| Name::new(tech.as_str()))?
        };
        Some(next)
    }

    pub(super) fn claim_strong_soldier(&self, g: &mut Game, pid: usize) {
        let Some(best) = self.strong_soldier_basis(g, pid) else {
            return;
        };
        let lifts = |g: &Game, unit: Name| {
            g.rules.units.get(unit).is_some_and(|spec| {
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && spec.strength - best >= 5.0
            })
        };
        let cities = g.player_city_ids(pid);
        if cities.iter().any(|cid| {
            matches!(g.cities[cid].queue.first(), Some(Item::Unit { unit }) if lifts(g, *unit))
        }) {
            return;
        }
        let units: Vec<Name> = g.rules.units.keys().copied().filter(|unit| lifts(g, *unit)).collect();
        let longest = f64::from(g.standard_duration(20));
        let mut pick: Option<(f64, u32, Name)> = None;
        for cid in cities {
            let head = g.cities[&cid].queue.first();
            if matches!(head, Some(Item::Unit { unit }) if unit.as_str() == "settler") {
                continue;
            }
            let made = g.city_yields(cid).production.max(0.5);
            for unit in &units {
                let item = Item::Unit { unit: *unit };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                let left = g.item_cost_for_city(pid, cid, &item)
                    - Game::saved_item_progress(&g.cities[&cid], &item);
                let turns = (left / made).ceil().max(1.0);
                if turns > longest {
                    continue;
                }
                let value = (g.rules.units[*unit].strength - best) / (turns + 2.0);
                if pick.as_ref().is_none_or(|(old, ..)| value > *old + 1e-9) {
                    pick = Some((value, cid, *unit));
                }
            }
        }
        if let Some((_, city, unit)) = pick {
            let _ = g.apply(pid, &Action::Produce { city, item: Item::Unit { unit } });
        }
    }
}

#[cfg(test)]
mod tests;
