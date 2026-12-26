//! What follows from a player's own state, kept until that player changes: where
//! their civilization, pantheon and government stand in the rules, how far their
//! technologies and civics have brought them, and what their cards pay.
//!
//! `Players::seat_epoch` moves whenever anything about a player may have been
//! written. So each fact is kept beside what it was worked out from, and a new
//! epoch works out again only those whose ground has moved.

use super::key_mix::KeyMix;
use super::{leader_roster, Game, Name, NameSet, Player};
use crate::rules::{BeliefSpec, CivSpec, GovSpec, Rules, TechSpec};
use crate::specmap::{SpecKey, SpecMap};
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct PlayerFacts {
    epoch: u64,
    rules: Arc<Rules>,
    civilization: Civilization,
    pantheon: Choice,
    government: Choice,
    learning: Learning,
    /// From the first time somebody asks what the cards pay.
    cards: Option<CardTotals>,
}

impl PlayerFacts {
    fn of(rules: &Arc<Rules>, player: &Player, epoch: u64) -> Self {
        Self {
            epoch,
            rules: Arc::clone(rules),
            civilization: Civilization::of(rules, player),
            pantheon: Choice::of(&player.pantheon, &rules.beliefs.pantheon),
            government: Choice::of(&player.government, &rules.governments),
            learning: Learning::of(rules, player),
            cards: None,
        }
    }

    fn renew(&mut self, player: &Player, epoch: u64) {
        let rules = &self.rules;
        if self.civilization.name != player.civ || self.civilization.is_major != player.is_major() {
            self.civilization = Civilization::of(rules, player);
        }
        if self.pantheon.id != player.pantheon {
            self.pantheon = Choice::of(&player.pantheon, &rules.beliefs.pantheon);
        }
        if self.government.id != player.government {
            self.government = Choice::of(&player.government, &rules.governments);
        }
        if self.learning.techs != player.techs || self.learning.civics != player.civics {
            self.learning = Learning::of(rules, player);
        }
        self.epoch = epoch;
    }
}

#[derive(Clone)]
struct Civilization {
    name: String,
    is_major: bool,
    /// Its place in `rules.civs`.
    place: Option<usize>,
    /// [`Game::uses_civ6_content`].
    uses_civ6: bool,
}

impl Civilization {
    fn of(rules: &Rules, player: &Player) -> Self {
        Self {
            name: player.civ.clone(),
            is_major: player.is_major(),
            place: rules.civs.position_str(&player.civ),
            uses_civ6: player.is_major() && leader_roster::uses_civ6_mechanics(&player.civ),
        }
    }
}

/// What a player has chosen, and its place in the rules.
#[derive(Clone)]
struct Choice {
    id: Option<String>,
    place: Option<usize>,
}

impl Choice {
    fn of<V>(id: &Option<String>, among: &SpecMap<V>) -> Self {
        let place = id.as_deref().and_then(|id| among.position_str(id));
        let id = id.clone();
        Self { id, place }
    }
}

#[derive(Clone)]
struct Learning {
    techs: NameSet,
    civics: NameSet,
    /// The latest era of any of them.
    era: usize,
    /// [`Game::game_progress_percent`].
    progress: f64,
    /// [`Game::knowledge_key`].
    key: u64,
    /// [`Game::land_knowledge_key`].
    land_key: u64,
}

impl Learning {
    fn of(rules: &Rules, player: &Player) -> Self {
        let (techs, civics) = (&player.techs, &player.civics);
        let tech_eras = techs.iter().filter_map(|tech| {
            let spec = rules.techs.get_interned(*tech);
            spec.map(|spec| spec.era)
        });
        let civic_eras = civics.iter().filter_map(|civic| {
            let spec = rules.civics.get_interned(*civic);
            spec.map(|spec| spec.era)
        });
        let part = |known: usize, all: usize| known as f64 / all.max(1) as f64;
        let progress = part(tech_eras.clone().count(), rules.techs.len())
            .max(part(civic_eras.clone().count(), rules.civics.len()));
        let key_of = |counts: &dyn Fn(Name, &SpecMap<TechSpec>) -> bool| {
            let trees = [(techs, &rules.techs), (civics, &rules.civics)];
            trees.into_iter().fold(0, |key, (known, tree)| {
                let known = known.iter().filter(|name| counts(**name, tree));
                let key = (key ^ known.clone().count() as u64).key_mix();
                let ids = known.map(|name| u64::from(name.id()));
                ids.fold(key, |key, id| (key ^ id).key_mix())
            })
        };
        Self {
            techs: techs.clone(),
            civics: civics.clone(),
            era: tech_eras.chain(civic_eras).max().unwrap_or(0),
            progress: (100.0 * progress).floor(),
            key: key_of(&|_, _| true),
            land_key: key_of(&|name, tree| tells_of_land(rules, name, tree)),
        }
    }
}

/// Technologies and civics that the pay of a plot beside a unique improvement
/// asks for by name (`game/city/tile_yields.rs`). Those that only the improvement
/// itself asks for are not among them.
const ASKED_FOR_BY_NAME: [&str; 4] = [
    "steam_power",
    "mass_production",
    "rapid_deployment",
    "civil_service",
];

/// Whether knowing `name`, of `tree`, can change what a tile pays or shows: it
/// has an effect of its own, reveals a resource, or is asked for by name.
fn tells_of_land(rules: &Rules, name: Name, tree: &SpecMap<TechSpec>) -> bool {
    (tree.get_interned(name)).is_none_or(|spec| !spec.effects.is_empty())
        || ASKED_FOR_BY_NAME.contains(&name.as_str())
        || (rules.resources.values())
            .any(|spec| spec.tech == Some(name) || spec.civic == Some(name))
}

/// What a player's cards pay together, effect by effect.
#[derive(Clone)]
struct CardTotals {
    cards: NameSet,
    /// A bit for `id % 64` of every effect in `totals`. Most asks are for an effect
    /// no card has, and end here.
    effects: u64,
    totals: Vec<(Name, f64)>,
}

impl CardTotals {
    fn of(rules: &Rules, cards: &NameSet) -> Self {
        let mut all = Self {
            cards: cards.clone(),
            effects: 0,
            totals: Vec::new(),
        };
        for card in cards {
            let Some(spec) = rules.policies.get_interned(*card) else {
                continue;
            };
            for (effect, amount) in spec.effects.iter_named() {
                all.effects |= Self::bit(effect);
                match all.totals.iter_mut().find(|(other, _)| *other == effect) {
                    Some((_, total)) => *total += amount,
                    None => all.totals.push((effect, amount)),
                }
            }
        }
        all
    }

    #[inline]
    fn bit(effect: Name) -> u64 {
        1 << (effect.id() % 64)
    }

    /// `None` when no card has the effect.
    #[inline]
    fn of_effect(&self, effect: Name) -> Option<f64> {
        if self.effects & Self::bit(effect) == 0 {
            return None;
        }
        let total = self.totals.iter().find(|(other, _)| *other == effect);
        total.map(|(_, total)| *total)
    }
}

impl Game {
    /// `None` for a seat nobody has.
    #[inline]
    fn player_facts<R>(&self, pid: usize, read: impl FnOnce(&PlayerFacts) -> R) -> Option<R> {
        let epoch = self.players.seat_epoch(pid)?;
        {
            let seats = self.query_memo.player_facts.borrow();
            if let Some(Some(facts)) = seats.get(pid) {
                if facts.epoch == epoch && Arc::ptr_eq(&facts.rules, &self.rules) {
                    return Some(read(facts));
                }
            }
        }
        self.renew_player_facts(pid, epoch);
        let seats = self.query_memo.player_facts.borrow();
        seats.get(pid)?.as_deref().map(read)
    }

    #[cold]
    #[inline(never)]
    fn renew_player_facts(&self, pid: usize, epoch: u64) {
        let player = &self.players[pid];
        let mut seats = self.query_memo.player_facts.borrow_mut();
        if seats.len() <= pid {
            seats.resize(pid + 1, None);
        }
        match &mut seats[pid] {
            Some(facts) if Arc::ptr_eq(&facts.rules, &self.rules) => {
                Arc::make_mut(facts).renew(player, epoch);
            }
            seat => *seat = Some(Arc::new(PlayerFacts::of(&self.rules, player, epoch))),
        }
    }

    /// Whether this seat is one of the official Civilization VI identities
    /// entitled to the ruleset's unique content.  Historical and Today roster
    /// entries are deliberately neutral even where an older rules row happens
    /// to share their civilization name.
    #[inline]
    pub fn uses_civ6_content(&self, pid: usize) -> bool {
        self.player_facts(pid, |facts| facts.civilization.uses_civ6)
            .unwrap_or(false)
    }

    /// The place in `rules.civs` of a player who [uses its content](Self::uses_civ6_content).
    #[inline]
    pub(super) fn civ6_place(&self, pid: usize) -> Option<usize> {
        self.player_facts(pid, |facts| {
            let civilization = &facts.civilization;
            civilization.place.filter(|_| civilization.uses_civ6)
        })?
    }

    /// The civilization of a player who [uses its content](Self::uses_civ6_content).
    #[inline]
    pub(super) fn civ6_name(&self, pid: usize) -> Option<Name> {
        let place = self.civ6_place(pid)?;
        self.rules.civs.keys().nth(place).copied()
    }

    #[inline]
    pub(super) fn player_civ_place(&self, pid: usize) -> Option<usize> {
        self.player_facts(pid, |facts| facts.civilization.place)?
    }

    #[inline]
    pub(super) fn player_civ_spec(&self, pid: usize) -> Option<&CivSpec> {
        self.rules.civs.value_at(self.player_civ_place(pid)?)
    }

    #[inline]
    pub(super) fn player_pantheon_place(&self, pid: usize) -> Option<usize> {
        self.player_facts(pid, |facts| facts.pantheon.place)?
    }

    #[inline]
    pub(super) fn player_pantheon_spec(&self, pid: usize) -> Option<&BeliefSpec> {
        let place = self.player_pantheon_place(pid)?;
        self.rules.beliefs.pantheon.value_at(place)
    }

    #[inline]
    pub(super) fn player_gov_spec(&self, pid: usize) -> Option<&GovSpec> {
        let place = self.player_facts(pid, |facts| facts.government.place)??;
        self.rules.governments.value_at(place)
    }

    /// The latest era any of the player's technologies and civics is from.
    #[inline]
    pub(super) fn latest_era_learned(&self, pid: usize) -> usize {
        self.player_facts(pid, |facts| facts.learning.era)
            .unwrap_or(0)
    }

    /// COST_PROGRESSION_GAME_PROGRESS and district scaling both use the
    /// civilization's farther-advanced tree, truncated to a whole percent.
    #[inline]
    pub(super) fn game_progress_ratio(&self, pid: usize) -> f64 {
        self.game_progress_percent(pid) / 100.0
    }

    /// [`Self::game_progress_ratio`] as the whole percent it is. A price that is cut to a
    /// whole number multiplies by this one: 58 times 14 is exact and 0.58 times 14 is a
    /// little under, which took 1 off the project that costs 114 there.
    #[inline]
    pub(super) fn game_progress_percent(&self, pid: usize) -> f64 {
        self.player_facts(pid, |facts| facts.learning.progress)
            .unwrap_or(0.0)
    }

    /// A number that stands for exactly the technologies and civics a player has,
    /// for the key of an answer that depends on them.
    #[inline]
    pub(super) fn knowledge_key(&self, pid: usize) -> u64 {
        self.player_facts(pid, |facts| facts.learning.key)
            .unwrap_or(0)
    }

    /// [`Self::knowledge_key`] of those alone that can change what a tile pays
    /// or shows. Two in three cannot.
    #[inline]
    pub(super) fn land_knowledge_key(&self, pid: usize) -> u64 {
        self.player_facts(pid, |facts| facts.learning.land_key)
            .unwrap_or(0)
    }

    /// Whether the player has the technology and the civic something needs.
    #[inline]
    pub(super) fn unlocked(&self, pid: usize, tech: &Option<Name>, civic: &Option<Name>) -> bool {
        let player = &self.players[pid];
        tech.is_none_or(|tech| player.techs.contains(&tech))
            && civic.is_none_or(|civic| player.civics.contains(&civic))
    }

    /// What a player's technologies and civics add up to for one effect.
    #[inline]
    pub fn tree_effect(&self, pid: usize, effect: impl SpecKey) -> f64 {
        let Some((_, sources)) = self.rules.tree_effects.get_key_value(effect) else {
            // An empty sum, as `worth` gives when the player knows none of them.
            return -0.0;
        };
        let player = &self.players[pid];
        sources.worth(&player.techs, &player.civics)
    }

    /// What the player's cards pay together of an effect. `None` when none of them
    /// has it.
    #[inline]
    pub(super) fn card_total(&self, pid: usize, effect: Name) -> Option<f64> {
        let cards = &self.players.get(pid)?.policies;
        if cards.is_empty() {
            return None;
        }
        // The cards themselves say whether the totals still hold: a tried deck
        // (`with_toggled_policy`) does not move the player's epoch.
        let kept = self.player_facts(pid, |facts| {
            let totals = facts.cards.as_ref().filter(|totals| totals.cards == *cards);
            totals.map(|totals| totals.of_effect(effect))
        })?;
        kept.unwrap_or_else(|| self.add_up_cards(pid).of_effect(effect))
    }

    #[cold]
    #[inline(never)]
    fn add_up_cards(&self, pid: usize) -> CardTotals {
        let totals = CardTotals::of(&self.rules, &self.players[pid].policies);
        let mut seats = self.query_memo.player_facts.borrow_mut();
        if let Some(Some(facts)) = seats.get_mut(pid) {
            Arc::make_mut(facts).cards = Some(totals.clone());
        }
        totals
    }
}

#[cfg(test)]
mod tests;
