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
//! puts aside keeps its progress.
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
                    && !rival.is_minor
                    && !rival.is_barbarian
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
        let Some(strength) = g.rules.units.get(&archer).map(|spec| spec.ranged_strength) else {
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
