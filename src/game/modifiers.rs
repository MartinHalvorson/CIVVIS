//! Modifiers: government and policy effects, and modifiers attached to a
//! player or to a player type.
//!
//! Reading effects: the government's (`gov_effects`), a slotted policy's
//! (`has_policy`, `policy_effect`, `policy_effect_for_unit`), a city's and a
//! building's (`city_modifier_effect`, `building_modifier_yields`), the
//! purchase discount and the abilities a modifier grants a unit. Modifiers
//! attached at runtime: to one player or to every player of a type
//! (`attach_modifier_to_player*`, `detach_modifier_from_player*`), the
//! context and player-type matching they read through, and the
//! policy-read trace (`trace_policy_reads`) that records which effects a
//! caller consulted.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use super::*;
use crate::effect_map::EffectRows;
use crate::rules::EffectFamily;
use std::borrow::Cow;
use std::cell::Cell;

/// What a player's cards and attachments add of `N` effects
/// ([`Game::card_effects`]): added up at once where only the cards can add to
/// them, and asked for one at a time where an attachment may too, or where a
/// trace writes down which are read.
pub(in crate::game) struct CardEffects<'a, const N: usize> {
    game: &'a Game,
    pid: usize,
    effects: &'a [Name; N],
    known: [Cell<Option<f64>>; N],
}

impl<const N: usize> CardEffects<'_, N> {
    /// The effect that stands `at` this place in its table.
    #[inline]
    pub(in crate::game) fn at(&self, at: usize) -> f64 {
        self.known[at].get().unwrap_or_else(|| {
            let worth = self.game.policy_effect(self.pid, self.effects[at]);
            self.known[at].set(Some(worth));
            worth
        })
    }

    /// `effect`, one of its table's.
    #[inline]
    pub(in crate::game) fn of(&self, effect: Name) -> f64 {
        let at = self.effects.iter().position(|named| *named == effect);
        self.at(at.expect("an effect of the table"))
    }
}

/// Whether a bundle's requirements hold for one kind of unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BundleHolds {
    Never,
    Always,
    /// It takes a look at the unit, or at its player.
    Depends,
}

/// A bundle that says how far a player's units see, and which kinds it speaks of.
pub(super) struct SightBundle {
    /// Its place in the rules' `modifiers`.
    at: usize,
    sight: f64,
    /// By the id of the kind's name.
    kinds: Vec<BundleHolds>,
}

impl SightBundle {
    /// Every such bundle of `rules`.
    pub(super) fn all(rules: &Rules) -> Vec<Self> {
        let ids = rules.units.keys().map(|name| name.id() as usize + 1);
        let ids = ids.max().unwrap_or(0);
        rules
            .modifiers
            .values()
            .enumerate()
            .filter(|(_, spec)| spec.collection == ModifierCollection::PlayerUnits)
            .filter_map(|(at, spec)| {
                let sight = *spec.effects.get("sight")?;
                let mut kinds = vec![BundleHolds::Depends; ids];
                if spec.requirements.ask_only_of_the_unit() {
                    for (&kind, unit) in &rules.units {
                        kinds[kind.id() as usize] = Self::holds(spec, kind, unit);
                    }
                }
                Some(Self { at, sight, kinds })
            })
            .collect()
    }

    fn holds(
        spec: &crate::rules::ModifierSpec,
        kind: Name,
        unit: &crate::rules::UnitSpec,
    ) -> BundleHolds {
        let context = Game::unit_kind_context(kind, Some(unit), ModifierContext::default());
        let held = [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .filter(|&(embarked, wounded)| {
                spec.requirements.matches(&ModifierContext {
                    unit_embarked: Some(embarked),
                    unit_wounded: Some(wounded),
                    ..context
                })
            })
            .count();
        match held {
            0 => BundleHolds::Never,
            4 => BundleHolds::Always,
            _ => BundleHolds::Depends,
        }
    }

    #[inline]
    fn holds_for(&self, kind: Name) -> BundleHolds {
        self.kinds
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(BundleHolds::Depends)
    }
}

/// See [`Game::seat_sight`].
pub(super) struct SeatSight<'a> {
    bundles: Vec<&'a SightBundle>,
    /// What a policy card gives a Recon unit, and Leif Erikson a ship.
    recon: i32,
    at_sea: i32,
}

impl SeatSight<'_> {
    /// Whether some bundle has a word in it: what the cards and Leif Erikson
    /// give is in [`Game::kept_sight_epoch`].
    #[inline]
    pub(super) fn has_bundles(&self) -> bool {
        !self.bundles.is_empty()
    }

    /// Whether how far a unit of `kind` sees stays the same while it stands.
    #[inline]
    pub(super) fn is_settled_for(&self, kind: Name) -> bool {
        self.bundles
            .iter()
            .all(|bundle| bundle.holds_for(kind) != BundleHolds::Depends)
    }
}

impl Game {
    /// What `pid`'s government pays, with the cards of those it has left. Few players
    /// hold such a card, so for most this is the ruleset's own row and no copy of it.
    pub fn gov_effects(&self, pid: usize) -> Cow<'_, crate::rules::GovEffects> {
        let government = self.player_gov_spec(pid);
        let mut legacies = self.government_legacies(pid);
        let Some(first) = legacies.next() else {
            // Returned where it is made: a row moved out of a variable is copied whole,
            // though only a pointer to it is meant.
            return match government {
                Some(government) => Cow::Borrowed(&government.effects),
                None => Cow::Owned(Default::default()),
            };
        };
        let mut effects = government.map(|own| own.effects).unwrap_or_default();
        for left in std::iter::once(first).chain(legacies) {
            effects.add_legacy(left);
        }
        Cow::Owned(effects)
    }

    pub fn has_policy(&self, pid: usize, name: &str) -> bool {
        let card = Name::new(name);
        self.note_policy_card_read(card);
        !self.in_anarchy(pid) && self.players[pid].policies.contains(&card)
    }

    /// Record every question the next read-only sweep asks `pid`'s policy
    /// deck, so a caller that runs the same sweep once per candidate card can
    /// tell which candidates it already holds the answer for. See
    /// [`PolicyReadSet`].
    ///
    /// One trace covers one sweep; opening a second while the first is alive
    /// restarts the recording rather than nesting.
    pub fn trace_policy_reads(&self, pid: usize) -> PolicyReadTrace<'_> {
        *self.query_memo.policy_reads.borrow_mut() = PolicyReadSet {
            // A runtime attachment that requires a card is matched against the
            // deck by card name, not by effect key, so a seat carrying one is
            // not classifiable.
            opaque: self.attachments(pid).any(|modifier| {
                let needs = &modifier.requirements;
                [&needs.all, &needs.any, &needs.none]
                    .into_iter()
                    .flatten()
                    .any(|requirement| requirement.policy.is_some())
            }),
            ..PolicyReadSet::default()
        };
        self.query_memo.policy_reads_on.set(true);
        PolicyReadTrace { game: self }
    }

    #[inline]
    fn note_policy_effect_read_indexed(&self, slot: usize, name: Name) {
        let mut seen = self.query_memo.policy_reads.borrow_mut();
        if slot < 256 {
            let word = &mut seen.effect_slot_bits[slot >> 6];
            let bit = 1u64 << (slot & 63);
            if (*word & bit) != 0 {
                return;
            }
            *word |= bit;
            seen.effects.push(name);
        } else if !seen.effects.contains_name(name) {
            seen.effects.push(name);
        }
    }

    #[inline]
    pub(super) fn note_policy_card_read(&self, card: Name) {
        if self.query_memo.policy_reads_on.get() {
            let mut seen = self.query_memo.policy_reads.borrow_mut();
            if !seen.cards.contains(&card) {
                seen.cards.push(card);
            }
        }
    }

    /// The runtime modifier bundles one seat carries.
    ///
    /// [`crate::rules::EffectIndex`] speaks for the ruleset, and the ruleset
    /// is fixed once a game begins, but `Rules::modifiers` is swapped in
    /// wholesale when a resolution installs a bundle, so an indexed answer
    /// about it could be stale. Every collection path that consults the index
    /// also asks the seat's own bundles, which are few: most seats carry none,
    /// and each rival of a `--rival-mod` field carries six.
    #[inline]
    fn attachments(&self, pid: usize) -> impl Iterator<Item = &crate::rules::ModifierSpec> {
        self.players
            .get(pid)
            .into_iter()
            .flat_map(|player| player.attached_modifiers.iter())
            .filter_map(|&name| self.rules.modifiers.get_interned(name))
    }

    /// [`Self::attachments`], and of them only the bundles that name `effect`:
    /// the ones a sum of it is made of, in the order the seat holds them.
    #[inline]
    fn attachments_naming(
        &self,
        pid: usize,
        effect: impl crate::specmap::SpecKey,
    ) -> impl Iterator<Item = &crate::rules::ModifierSpec> {
        let index = self.rules.bundle_index();
        index.effect(effect).into_iter().flat_map(move |effect| {
            self.players
                .get(pid)
                .into_iter()
                .flat_map(|player| player.attached_modifiers.iter())
                .filter_map(|&name| self.rules.modifiers.position_of(name))
                .filter(move |&bundle| index.names(bundle, effect))
                .filter_map(|bundle| self.rules.modifiers.value_at(bundle))
        })
    }

    /// Whether a bundle this seat carries names `effect`, whatever the bundle
    /// requires. Where none does, the index alone answers for the seat.
    ///
    /// This is asked behind nearly every effect lookup of a seat that
    /// carries bundles, and the answer is nearly always no. The rules know
    /// what each of their bundles names ([`crate::rules::BundleIndex`]): an
    /// effect none of them names ends here, before the seat's are looked at.
    #[inline]
    fn attachments_carry(&self, pid: usize, effect: impl crate::specmap::SpecKey) -> bool {
        self.attachments_carry_what(pid, |index| index.effect(effect))
    }

    /// [`Self::attachments_carry`] for the effect `find` finds in the index.
    /// Nothing is looked for on behalf of a seat that carries no bundle.
    #[inline]
    fn attachments_carry_what(
        &self,
        pid: usize,
        find: impl FnOnce(&crate::rules::BundleIndex) -> Option<usize>,
    ) -> bool {
        let Some(player) = self.players.get(pid) else {
            return false;
        };
        if player.attached_modifiers.is_empty() {
            return false;
        }
        let index = self.rules.bundle_index();
        let Some(effect) = find(index) else {
            return false;
        };
        player.attached_modifiers.iter().any(|&name| {
            self.rules
                .modifiers
                .position_of(name)
                .is_some_and(|bundle| index.names(bundle, effect))
        })
    }

    /// [`Self::attachments_carry`] for a whole namespaced effect family.
    #[inline]
    fn attachments_carry_family(&self, pid: usize, family: EffectFamily) -> bool {
        let Some(player) = self.players.get(pid) else {
            return false;
        };
        if player.attached_modifiers.is_empty() {
            return false;
        }
        let index = self.rules.bundle_index();
        index.family_is_named(family)
            && player.attached_modifiers.iter().any(|&name| {
                self.rules
                    .modifiers
                    .position_of(name)
                    .is_some_and(|bundle| index.names_family(bundle, family))
            })
    }

    fn modifier_player_type(player: &Player) -> &'static str {
        if player.is_free_city {
            "free_cities"
        } else if player.is_barbarian {
            "barbarian"
        } else if player.is_minor {
            "minor"
        } else {
            "major"
        }
    }

    pub(super) fn modifier_context(&self, pid: usize) -> ModifierContext<'_> {
        let player = &self.players[pid];
        ModifierContext {
            player_type: Some(Self::modifier_player_type(player)),
            civilization: Some(player.civ.as_str()),
            government: player.government.as_deref(),
            religion: player.religion.as_deref(),
            pantheon: player.pantheon.as_deref(),
            secret_society: player.secret_society.as_deref(),
            age: Some(player.age.as_str()),
            policies: Some(&player.policies),
            technologies: Some(&player.techs),
            civics: Some(&player.civics),
            unit_embarked: None,
            unit_wounded: None,
            unit_kind: None,
            unit_class: None,
            unit_tag: None,
            unit_promotion_class: None,
            unit_domain: None,
            unit_abilities: None,
            plot_adjacent_feature: None,
            plot_is_hills: None,
        }
    }

    fn unit_modifier_tag(
        kind: Name,
        spec: Option<&crate::rules::UnitSpec>,
    ) -> Option<&'static str> {
        match kind.as_str() {
            "settler" => Some("class_settler"),
            "builder" => Some("class_builder"),
            "trader" => Some("class_trader"),
            "spy" => Some("class_spy"),
            "rock_band" => Some("class_rock_band"),
            _ => spec.and_then(|s| {
                if s.class == "religious" {
                    return Some("class_religious_all");
                }
                if s.class == "support" {
                    return Some("class_support");
                }
                match s.promotion_class.as_str() {
                    "recon" => Some("class_recon"),
                    "melee" => Some("class_melee"),
                    "ranged" => Some("class_ranged"),
                    "anti_cavalry" => Some("class_anti_cavalry"),
                    "light_cavalry" => Some("class_light_cavalry"),
                    "heavy_cavalry" => Some("class_heavy_cavalry"),
                    "siege" => Some("class_siege"),
                    "naval_melee" => Some("class_naval_melee"),
                    "naval_ranged" => Some("class_naval_ranged"),
                    "naval_raider" => Some("class_naval_raider"),
                    "naval_carrier" => Some("class_naval_carrier"),
                    "air_fighter" => Some("class_aircombat"),
                    "air_bomber" => Some("class_aircombat"),
                    "religious_apostle" => Some("class_religious_all"),
                    "warrior_monk" => Some("class_warrior_monk"),
                    "giant_death_robot" => Some("class_giant_death_robot"),
                    _ => None,
                }
            }),
        }
    }

    pub(super) fn unit_modifier_context<'a>(&'a self, unit: &'a Unit) -> ModifierContext<'a> {
        ModifierContext {
            unit_embarked: Some(self.is_embarked(unit)),
            unit_wounded: Some(unit.hp < 100),
            ..Self::unit_kind_context(
                unit.kind,
                self.rules.units.get(unit.kind),
                self.modifier_context(unit.owner),
            )
        }
    }

    /// `context` with what a unit's kind alone tells of it.
    fn unit_kind_context<'a>(
        kind: Name,
        spec: Option<&'a crate::rules::UnitSpec>,
        context: ModifierContext<'a>,
    ) -> ModifierContext<'a> {
        ModifierContext {
            unit_kind: Some(kind.as_str()),
            unit_class: spec.map(|s| s.class.as_str()),
            unit_tag: Self::unit_modifier_tag(kind, spec),
            unit_promotion_class: spec
                .map(|s| s.promotion_class.as_str())
                .filter(|s| !s.is_empty()),
            unit_domain: spec.map(|s| s.domain.as_deref().unwrap_or("land")),
            ..context
        }
    }

    /// Sum a contextual `ModifierCollection::Player` modifier attached to a
    /// civilization (e.g. France's Castles-gated Flying Squadron Spy slot).
    pub(super) fn civ_contextual_modifier_effect(&self, pid: usize, effect: &str) -> f64 {
        if !self.uses_civ6_content(pid) {
            return 0.0;
        }
        let Some(civ) = self
            .players
            .get(pid)
            .and_then(|player| self.rules.civs.get(player.civ.as_str()))
        else {
            return 0.0;
        };
        if civ.contextual_modifiers.is_empty() {
            return 0.0;
        }
        let context = self.modifier_context(pid);
        civ.contextual_modifiers
            .iter()
            .filter_map(|modifier| self.rules.modifiers.get(modifier))
            .filter(|modifier| modifier.collection == ModifierCollection::Player)
            .filter(|modifier| modifier.requirements.matches(&context))
            .filter_map(|modifier| modifier.effects.get(effect))
            .sum()
    }

    /// BBG attaches the settlers' ability to Dido (XP2/Phoenicie.sql).
    /// Only filter the civilization's bundles. Explicit attachments still apply.
    fn civ_unit_bundle_applies(&self, pid: usize, name: &str) -> bool {
        !matches!(
            name,
            "mediterranean_colonies_extra_sight"
                | "mediterranean_colonies_ignore_embark_disembark_cost"
        ) || !self.expanded_leader_is(pid, "LEADER_LIME_PHOE_AHIRAM")
    }

    /// Whether `pid` carries any runtime or civilization-level contextual
    /// modifier that can alter a unit's `effect` value: a bundle that names it.
    ///
    /// A seat that only carried bundles used to answer yes. Each rival of a
    /// `--rival-mod` field carries some, none of which speaks of units, so its
    /// sight was put together unit by unit on every look, past the union kept
    /// for a seat whose units see as their kind does.
    #[inline]
    pub(super) fn player_has_unit_effect_modifiers(&self, pid: usize, effect: &str) -> bool {
        if self.players.get(pid).is_none() {
            return false;
        }
        if self.attachments_carry(pid, effect) {
            return true;
        }
        if !self.uses_civ6_content(pid) {
            return false;
        }
        self.player_civ_spec(pid).is_some_and(|civ| {
            civ.contextual_modifiers.iter().any(|name| {
                self.civ_unit_bundle_applies(pid, name)
                    && self.rules.modifiers.get(name).is_some_and(|spec| {
                        spec.collection == ModifierCollection::PlayerUnits
                            && spec.effects.contains_key(effect)
                    })
            })
        })
    }

    /// Whether `pid` carries any runtime or civilization-level contextual
    /// modifier that can alter a unit's sight range.
    #[inline]
    pub(super) fn player_has_unit_sight_modifiers(&self, pid: usize) -> bool {
        self.player_has_unit_effect_modifiers(pid, "sight")
            || self
                .players
                .get(pid)
                .is_some_and(|player| player.counters.has_seafarer_rules())
            || self.card_recon_sight(pid) != 0
    }

    /// The counter that what is kept of `pid`'s units' sight is kept under.
    ///
    /// `Units::owner_sight_epoch` moves when a unit does. How far units see can
    /// also change with every one of them standing still: a Recon unit's by a
    /// policy card, a ship's by Leif Erikson. So both are asked here, as the
    /// sight itself asks them. A card taken out left its extra ring of tiles in
    /// sight, and one put in added none, until some unit moved (2026-12-27).
    /// Bundles and promotions tell of themselves: see `forget_kept_sight`.
    #[inline]
    pub(super) fn kept_sight_epoch(&self, pid: usize) -> u64 {
        let moved = self.units.owner_sight_epoch(pid);
        let seafarers = self
            .players
            .get(pid)
            .is_some_and(|player| player.counters.has_seafarer_rules());
        let at_sea = if seafarers {
            self.great_person_bonus(pid, "great_person:naval_sight") as i32
        } else {
            0
        };
        match (self.card_recon_sight(pid), at_sea) {
            (0, 0) => moved,
            (recon, at_sea) => vision_key(&[moved, recon as u64, at_sea as u64]),
        }
    }

    /// Sight a policy card gives Recon units (Discipline in the league's rules).
    #[inline]
    fn card_recon_sight(&self, pid: usize) -> i32 {
        if !self.rules.effect_index.recon_sight_card {
            return 0;
        }
        self.policy_effect(pid, crate::name!("recon_sight")) as i32
    }

    /// Sum a numeric `ModifierCollection::PlayerUnits` effect evaluated against
    /// one unit's live state (embarked, wounded, tag, promotion class, domain)
    /// across both civilization contextual modifiers and runtime attachments.
    pub(super) fn unit_modifier_effect(&self, unit: &Unit, effect: &str) -> f64 {
        let Some(player) = self.players.get(unit.owner) else {
            return 0.0;
        };
        let civ_mods = if self.uses_civ6_content(unit.owner) {
            self.rules
                .civs
                .get(player.civ.as_str())
                .map_or(&[][..], |civ| civ.contextual_modifiers.as_slice())
        } else {
            &[][..]
        };
        if civ_mods.is_empty() && player.attached_modifiers.is_empty() {
            return 0.0;
        }
        let mut naming = civ_mods
            .iter()
            .filter(|name| self.civ_unit_bundle_applies(unit.owner, name))
            .filter_map(|modifier| self.rules.modifiers.get(modifier))
            .filter(|modifier| modifier.effects.contains_key(effect))
            .chain(self.attachments_naming(unit.owner, effect))
            .filter(|modifier| modifier.collection == ModifierCollection::PlayerUnits)
            .peekable();
        // What the unit is and does is read only for a bundle that asks.
        if naming.peek().is_none() {
            return 0.0;
        }
        let context = self.unit_modifier_context(unit);
        naming
            .filter(|modifier| modifier.requirements.matches(&context))
            .filter_map(|modifier| modifier.effects.get(effect))
            .sum()
    }

    #[inline]
    pub(super) fn unit_conditional_sight(&self, unit: &Unit) -> i32 {
        self.seat_sight(unit.owner)
            .map_or(0, |seat| self.unit_sight_from_seat(&seat, unit))
    }

    /// What lets `pid`'s units see further than their kind and promotions do,
    /// to be asked of each of them ([`Self::unit_sight_from_seat`]). `None`:
    /// nothing does.
    ///
    /// Every look over a seat's units used to work this out again for each of
    /// them. A sixth to a quarter of the time a Phoenician rival of the
    /// Workshop mod thought went there (2026-12-30), and Portugal's units all
    /// carry such a bundle.
    pub(super) fn seat_sight(&self, pid: usize) -> Option<SeatSight<'_>> {
        if !self.player_has_unit_sight_modifiers(pid) {
            return None;
        }
        let player = &self.players[pid];
        let civ_bundles = if self.uses_civ6_content(pid) {
            self.rules
                .civs
                .get(player.civ.as_str())
                .map_or(&[][..], |civ| civ.contextual_modifiers.as_slice())
        } else {
            &[][..]
        };
        let table = &UnitVisionTable::get(&self.rules).bundles;
        let bundles = civ_bundles
            .iter()
            .filter(|name| self.civ_unit_bundle_applies(pid, name))
            .filter_map(|name| self.rules.modifiers.position_str(name))
            .chain(
                player
                    .attached_modifiers
                    .iter()
                    .filter_map(|&name| self.rules.modifiers.position_of(name)),
            )
            .filter_map(|at| table.iter().find(|bundle| bundle.at == at))
            .collect();
        // Leif Erikson, `ABILITY_ERIKSON_NAVAL_SIGHT`.
        let at_sea = if player.counters.has_seafarer_rules() {
            self.great_person_bonus(pid, "great_person:naval_sight") as i32
        } else {
            0
        };
        Some(SeatSight {
            bundles,
            recon: self.card_recon_sight(pid),
            at_sea,
        })
    }

    /// How much further `unit`, one of the seat's, sees for `seat`.
    pub(super) fn unit_sight_from_seat(&self, seat: &SeatSight<'_>, unit: &Unit) -> i32 {
        let mut context = None;
        let mut bonus = 0.0;
        for bundle in &seat.bundles {
            let holds = match bundle.holds_for(unit.kind) {
                BundleHolds::Always => true,
                BundleHolds::Never => false,
                BundleHolds::Depends => {
                    self.rules
                        .modifiers
                        .value_at(bundle.at)
                        .is_some_and(|spec| {
                            let context =
                                context.get_or_insert_with(|| self.unit_modifier_context(unit));
                            spec.requirements.matches(context)
                        })
                }
            };
            if holds {
                bonus += bundle.sight;
            }
        }
        let mut bonus = bonus as i32;
        if seat.recon != 0 && self.rules.units[unit.kind].promotion_class == "recon" {
            bonus += seat.recon;
        }
        if seat.at_sea != 0 && self.rules.units[unit.kind].domain.as_deref() == Some("sea") {
            bonus += seat.at_sea;
        }
        bonus
    }

    #[inline]
    pub(super) fn unit_ignores_shores_from_modifiers(&self, unit: &Unit) -> bool {
        if !self.player_has_unit_effect_modifiers(unit.owner, "ignore_shores") {
            return false;
        }
        self.unit_modifier_effect(unit, "ignore_shores") > 0.0
    }

    #[inline]
    pub(super) fn unit_ignores_rivers_from_modifiers(&self, unit: &Unit) -> bool {
        if !self.player_has_unit_effect_modifiers(unit.owner, "ignore_rivers") {
            return false;
        }
        self.unit_modifier_effect(unit, "ignore_rivers") > 0.0
    }

    #[inline]
    pub(super) fn unit_ignores_terrain_from_modifiers(&self, unit: &Unit) -> bool {
        if !self.player_has_unit_effect_modifiers(unit.owner, "ignore_terrain_cost") {
            return false;
        }
        self.unit_modifier_effect(unit, "ignore_terrain_cost") > 0.0
    }

    #[inline]
    pub(super) fn unit_hills_move_cost_from_modifiers(&self, unit: &Unit) -> f64 {
        let wonder = self.wonder_hills_move_cost(unit);
        if wonder > 0.0 {
            return wonder;
        }
        if !self.player_has_unit_effect_modifiers(unit.owner, "hills_move_cost") {
            return 0.0;
        }
        self.unit_modifier_effect(unit, "hills_move_cost")
    }

    #[inline]
    pub(super) fn unit_woods_move_cost_from_modifiers(&self, unit: &Unit) -> f64 {
        if !self.player_has_unit_effect_modifiers(unit.owner, "woods_move_cost") {
            return 0.0;
        }
        self.unit_modifier_effect(unit, "woods_move_cost")
    }

    /// Whether a wonder spec carries a `GRANT_PROMOTION` contextual modifier
    /// naming `promotion` (e.g. Mont St. Michel granting `martyr`).
    pub(crate) fn wonder_grants_promotion(
        &self,
        spec: &crate::rules::WonderSpec,
        promotion: &str,
    ) -> bool {
        if spec.contextual_modifiers.is_empty() {
            return false;
        }
        let key = crate::rules::grant_promotion_effect_key(promotion);
        spec.contextual_modifiers.iter().any(|name| {
            self.rules.modifiers.get(name).is_some_and(|bundle| {
                bundle.collection == ModifierCollection::PlayerUnits
                    && bundle.effects.get(&key).copied().unwrap_or(0.0) > 0.0
            })
        })
    }

    /// Whether any active `GRANT_PROMOTION` contextual modifier (from a
    /// researched technology, completed wonder, civilization trait, or runtime
    /// player attachment) grants `promotion` to `unit`.
    ///
    /// Matches Civ VI's `EFFECT_GRANT_PROMOTION`: when `promotion` belongs to
    /// a promotion class in `data/promotions.json` (such as `martyr` on
    /// `religious_apostle`), units outside that promotion class do not receive
    /// it even when the modifier carries no explicit `RequirementSetId`.
    pub(super) fn unit_modifier_grants_promotion(&self, unit: &Unit, promotion: &str) -> bool {
        let Some(player) = self.players.get(unit.owner) else {
            return false;
        };
        if let Some(promo_spec) = self.rules.promotions.get(promotion) {
            if !promo_spec.class.is_empty() {
                let unit_class = self
                    .rules
                    .units
                    .get(unit.kind)
                    .map_or("", |spec| spec.promotion_class.as_str());
                if unit_class != promo_spec.class {
                    return false;
                }
            }
        }
        let key = crate::rules::grant_promotion_effect_key(promotion);
        let context = self.unit_modifier_context(unit);
        let bundle_matches = |name: &str| {
            self.rules.modifiers.get(name).is_some_and(|spec| {
                spec.collection == ModifierCollection::PlayerUnits
                    && spec.effects.get(&key).copied().unwrap_or(0.0) > 0.0
                    && spec.requirements.matches(&context)
            })
        };
        if player
            .attached_modifiers
            .iter()
            .any(|name| bundle_matches(name.as_str()))
        {
            return true;
        }
        if player.techs.iter().any(|tech| {
            self.rules.techs.get_interned(*tech).is_some_and(|spec| {
                spec.contextual_modifiers
                    .iter()
                    .any(|name| bundle_matches(name))
            })
        }) {
            return true;
        }
        if self.uses_civ6_content(unit.owner)
            && self.rules.civs.get(player.civ.as_str()).is_some_and(|civ| {
                civ.contextual_modifiers
                    .iter()
                    .any(|name| bundle_matches(name))
            })
        {
            return true;
        }
        if self.cities.player_has_any_wonder(unit.owner) {
            let mut granted = false;
            self.cities.with_ids_for_owner(unit.owner, |cids| {
                for &cid in cids {
                    if let Some(city) = self.cities.get(&cid) {
                        for &wonder in city.wonders.keys() {
                            if self.rules.wonders.get_interned(wonder).is_some_and(|spec| {
                                spec.contextual_modifiers
                                    .iter()
                                    .any(|name| bundle_matches(name))
                            }) {
                                granted = true;
                                return;
                            }
                        }
                    }
                }
            });
            if granted {
                return true;
            }
        }
        false
    }

    /// Apply any `GRANT_PROMOTION` contextual modifiers on a newly completed
    /// wonder (such as Mont St. Michel's `mont_st_michel_grant_martyr`) to
    /// matching units already on the map.
    pub(super) fn apply_wonder_granted_promotions(
        &mut self,
        pid: usize,
        spec: &crate::rules::WonderSpec,
    ) {
        if spec.contextual_modifiers.is_empty() {
            return;
        }
        const PREFIX: &str = "grant_promotion:";
        let mut promotions: Vec<String> = Vec::new();
        for name in &spec.contextual_modifiers {
            if let Some(bundle) = self.rules.modifiers.get(name) {
                if bundle.collection == ModifierCollection::PlayerUnits {
                    for (key, value) in &bundle.effects {
                        if *value > 0.0 {
                            if let Some(promo) = key.strip_prefix(PREFIX) {
                                if !promotions.iter().any(|existing| existing == promo) {
                                    promotions.push(promo.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        if promotions.is_empty() {
            return;
        }
        let unit_ids = self.player_unit_ids(pid);
        for uid in unit_ids {
            let to_grant: Vec<Name> = {
                let unit = &self.units[&uid];
                promotions
                    .iter()
                    .filter(|promo| self.unit_modifier_grants_promotion(unit, promo))
                    .map(|promo| Name::new(promo))
                    .collect()
            };
            if !to_grant.is_empty() {
                if let Some(unit) = self.units.get_mut(&uid) {
                    unit.promotions.extend(to_grant);
                }
            }
        }
    }

    pub fn player_modifier_effect(&self, pid: usize, effect: &str) -> f64 {
        self.player_modifier_effect_in_collections(pid, effect, &[ModifierCollection::Player])
    }

    fn player_modifier_effect_in_collections(
        &self,
        pid: usize,
        effect: &str,
        collections: &[ModifierCollection],
    ) -> f64 {
        let context = self.modifier_context(pid);
        self.attachments_naming(pid, effect)
            .filter(|modifier| collections.contains(&modifier.collection))
            .filter_map(|modifier| Some((modifier, modifier.effects.get(effect)?)))
            .filter(|(modifier, _)| modifier.requirements.matches(&context))
            .map(|(_, value)| value)
            .sum()
    }

    /// Drop what is kept of `pid`'s sight: its bundles changed, and one may say
    /// how far its units see, which no unit's move tells. Every seat's frame is
    /// asked for again, for another seat may look through these units.
    fn forget_kept_sight(&mut self, pid: usize) {
        self.vision.borrow_mut().clear_unit_union(pid);
        if let Some(slot) = self.vision_frames.unit_stamps.borrow_mut().as_mut() {
            if let Some(stamp) = slot.1.get_mut(pid) {
                *stamp = 0;
            }
        }
        if let Some(settled) = self
            .vision_frames
            .settled_sight_epochs
            .borrow_mut()
            .get_mut(pid)
        {
            *settled = None;
        }
        *self.vision_frames.input_stamps.borrow_mut() = None;
    }

    /// Attach one named modifier to one player. Repeating the same attachment
    /// is idempotent, matching Civ VI's stable modifier identity.
    pub fn attach_modifier_to_player(
        &mut self,
        pid: usize,
        modifier: &str,
    ) -> Result<bool, String> {
        if !self.rules.modifiers.contains_key(modifier) {
            return Err(format!("unknown modifier {modifier}"));
        }
        let player = self
            .players
            .get_mut(pid)
            .ok_or_else(|| format!("unknown player {pid}"))?;
        // The table holds the name, so this finds it and interns nothing new.
        let inserted = player.attached_modifiers.insert(Name::new(modifier));
        if inserted {
            self.forget_kept_sight(pid);
        }
        Ok(inserted)
    }

    /// Remove one named runtime attachment from one player.
    pub fn detach_modifier_from_player(&mut self, pid: usize, modifier: &str) -> bool {
        // Found among the seat's own, so a name nobody attached is not interned.
        let removed = self.players.get_mut(pid).is_some_and(|player| {
            let held = player
                .attached_modifiers
                .iter()
                .copied()
                .find(|name| name.as_str() == modifier);
            held.is_some_and(|name| player.attached_modifiers.remove(&name))
        });
        if removed {
            self.forget_kept_sight(pid);
        }
        removed
    }

    /// Sum a numeric primitive across all currently slotted policy cards and
    /// runtime player attachments. Policy rules remain data-driven while
    /// callers provide the game context (unit class, district family, city
    /// state, and so on). Anarchy suppresses cards but not external modifiers.
    #[inline]
    pub fn policy_effect(&self, pid: usize, effect: impl crate::effect_map::EffectKey) -> f64 {
        let player = self.players.get(pid);
        let no_attachments = !self.attachments_carry(pid, effect);
        let tracing = self.query_memo.policy_reads_on.get();
        if no_attachments && !tracing {
            let Some(p) = player else {
                return 0.0;
            };
            if p.policies.is_empty() || p.anarchy_turns > 0 {
                return 0.0;
            }
            let Some((&named, ())) = self.rules.effect_index.policies.get_key_value(effect) else {
                return 0.0;
            };
            return self.card_total(pid, named).unwrap_or(0.0);
        }
        self.policy_effect_slow(pid, effect, no_attachments, tracing)
    }

    /// What `pid`'s cards and attachments add of each effect of `rows`, which
    /// holds what every card is worth: each is [`Self::policy_effect`].
    #[inline]
    pub(in crate::game) fn card_effects<'a, const N: usize>(
        &'a self,
        pid: usize,
        rows: &'a EffectRows<N>,
    ) -> CardEffects<'a, N> {
        let player = &self.players[pid];
        let known = if self.query_memo.policy_reads_on.get() {
            [const { Cell::new(None) }; N]
        } else {
            let worth = if player.anarchy_turns > 0 {
                [0.0; N]
            } else {
                rows.sum(&player.policies)
            };
            // Only the cards add to an effect none of the seat's bundles names.
            let none_attached = player.attached_modifiers.is_empty();
            std::array::from_fn(|at| {
                let only_cards = none_attached || !self.attachments_carry(pid, rows.effects()[at]);
                Cell::new(only_cards.then_some(worth[at]))
            })
        };
        CardEffects {
            game: self,
            pid,
            effects: rows.effects(),
            known,
        }
    }

    #[inline(never)]
    fn policy_effect_slow(
        &self,
        pid: usize,
        effect: impl crate::effect_map::EffectKey,
        no_attachments: bool,
        tracing: bool,
    ) -> f64 {
        // A runtime attachment can carry any key at all, and the table it
        // comes from is swapped in after the ruleset is indexed, so the
        // index only settles this for a key no attachment of the seat carries.
        // The index names the effect as well as ruling it out, so each card
        // below is asked by interned name rather than by text.
        let indexed = self.rules.effect_index.policies.get_index_key(effect);
        if let Some((slot, named)) = indexed {
            if tracing {
                // A key no card in the ruleset grants cannot be a card's key, so
                // a trace loses nothing by recording only the ones that are.
                self.note_policy_effect_read_indexed(slot, named);
            }
        } else if no_attachments {
            return 0.0;
        }
        // The generic empire/city path collects player-wide and city-wide
        // bundles together. Unit-wide bundles are collected by
        // `policy_effect_for_unit`, where the subject is known.
        let attached = if no_attachments {
            0.0
        } else {
            self.player_modifier_effect_in_collections(
                pid,
                effect.text(),
                &[ModifierCollection::Player, ModifierCollection::PlayerCities],
            )
        };
        if self.players.get(pid).is_some_and(|p| p.anarchy_turns > 0) {
            return attached; // the cards come out; external modifiers remain
        }
        if let Some((_, named)) = indexed {
            return attached + self.card_total(pid, named).unwrap_or(0.0);
        }
        attached
            + self.players[pid]
                .policies
                .iter()
                .filter_map(|name| {
                    let effects = &self.rules.policies.get_interned(*name)?.effects;
                    effect.in_effects(effects)
                })
                .sum::<f64>()
    }

    /// A numeric modifier whose subject is this city. This is the common
    /// collection path for typed selector effects: runtime attachments,
    /// policies, researched nodes and civilization traits are empire-wide;
    /// infrastructure, beliefs and Governors contribute only where active.
    pub(super) fn city_modifier_effect(&self, city: &City, effect: &str) -> f64 {
        // Nine sweeps follow, over the player's policies, trees, traits,
        // buildings, districts, wonders, beliefs, pantheon and Governors.
        // Every one of them ends in `spec.effects.get(effect)`, so if nothing
        // in the ruleset grants this key they all add up to the same nothing
        // — unless a runtime attachment of the owner carries it, which the
        // index cannot speak for.
        if !self.rules.effect_index.any(effect) && !self.attachments_carry(city.owner, effect) {
            return 0.0;
        }
        let pid = city.owner;
        self.policy_effect(pid, effect)
            + self.tree_effect(pid, effect)
            + self.civ_effect(pid, effect)
            + self.city_building_effect(city, effect)
            + self.city_district_effect(city, effect)
            + self.empire_wonder_effect(pid, effect)
            + self.city_religion_belief_effect(city, effect)
            + self.pantheon_effect(pid, effect)
            + self.governor_effect(pid, city.id, effect)
    }

    pub(super) fn building_modifier_yields(&self, city: &City, building: &str) -> Yields {
        let mut selectors = [building, "*", ""];
        let mut len = 2usize;
        if let Some(replaced) = self.rules.buildings[building].replaces {
            selectors[len] = replaced.as_str();
            len += 1;
        }
        // Each surviving selector costs six assembled keys and six collection
        // sweeps. A selector no modifier anywhere names contributes zero to
        // all six, so it is dropped before a key is built for it — but only
        // where the index speaks for every source, which excludes a seat whose
        // runtime attachments name one.
        if !self.attachments_carry_family(city.owner, EffectFamily::BuildingYield) {
            let mut kept = 0usize;
            for idx in 0..len {
                let selector = selectors[idx];
                if self.rules.effect_index.modifies_building_yields(selector) {
                    selectors[kept] = selector;
                    kept += 1;
                }
            }
            len = kept;
            if len == 0 {
                return Yields::default();
            }
        }
        let active = &selectors[..len];
        let effect = |yield_type: &str| {
            active
                .iter()
                .map(|selector| {
                    self.city_modifier_effect(
                        city,
                        &building_yield_effect_key(selector, yield_type),
                    )
                })
                .sum()
        };
        Yields {
            food: effect("food"),
            production: effect("production"),
            gold: effect("gold"),
            science: effect("science"),
            culture: effect("culture"),
            faith: effect("faith"),
        }
    }

    pub(super) fn unit_purchase_modifier_discount(&self, city: &City, unit: &str) -> f64 {
        let mut selectors = [unit, "*", ""];
        let mut len = 2usize;
        if let Some(replaced) = self.rules.units[unit].replaces {
            selectors[len] = replaced.as_str();
            len += 1;
        }
        if !self.attachments_carry_family(city.owner, EffectFamily::UnitPurchase) {
            let mut kept = 0usize;
            for idx in 0..len {
                let selector = selectors[idx];
                if self.rules.effect_index.discounts_unit_purchase(selector) {
                    selectors[kept] = selector;
                    kept += 1;
                }
            }
            len = kept;
            if len == 0 {
                return 0.0;
            }
        }
        selectors[..len]
            .iter()
            .map(|selector| {
                self.city_modifier_effect(city, &unit_purchase_discount_effect_key(selector))
            })
            .sum()
    }

    pub(super) fn modifier_grants_ability(&self, pid: usize, ability: &str) -> bool {
        // Assembling the key allocates, and this is asked behind every
        // `has_ability` call, so rule the question out on the borrowed name.
        if !self.rules.effect_index.grants_ability(ability)
            && !self.attachments_carry_what(pid, |index| index.ability(ability))
        {
            return false;
        }
        let effect = grant_ability_effect_key(ability);
        let religion = self
            .players
            .get(pid)
            .and_then(|player| player.religion.as_deref());
        self.player_modifier_effect(pid, &effect)
            + self.tree_effect(pid, &effect)
            + self.civ_effect(pid, &effect)
            + self.empire_wonder_effect(pid, &effect)
            + self.empire_building_sum(pid, |building| {
                building.effects.get(&effect).copied().unwrap_or(0.0)
            })
            + religion.map_or(0.0, |religion| {
                self.religion_belief_effect(religion, &effect)
            })
            > 0.0
    }

    /// Sums a policy effect over the cards whose era window admits `era`.
    pub(super) fn policy_effect_for_unit(&self, pid: usize, effect: &str, unit: &str) -> f64 {
        let tracing = self.query_memo.policy_reads_on.get();
        let no_attachments = !self.attachments_carry(pid, effect);
        if no_attachments && !tracing {
            let Some(player) = self.players.get(pid) else {
                return 0.0;
            };
            if player.policies.is_empty() || player.anarchy_turns > 0 {
                return 0.0;
            }
            let Some((&named, ())) = self.rules.effect_index.policies.get_key_value(effect) else {
                return 0.0;
            };
            if self.card_total(pid, named).is_none() {
                return 0.0;
            }
            return 0.0 + self.policy_effect_for_unit_cards(player, Some(named), effect, unit);
        }
        self.policy_effect_for_unit_slow(pid, effect, unit, no_attachments, tracing)
    }

    #[inline(never)]
    fn policy_effect_for_unit_slow(
        &self,
        pid: usize,
        effect: &str,
        unit: &str,
        no_attachments: bool,
        tracing: bool,
    ) -> f64 {
        let indexed = self.rules.effect_index.policies.get_index_key(effect);
        if let Some((slot, named)) = indexed {
            if tracing {
                self.note_policy_effect_read_indexed(slot, named);
            }
        } else if no_attachments {
            return 0.0;
        }
        let attached = if no_attachments {
            0.0
        } else {
            self.player_modifier_effect_in_collections(
                pid,
                effect,
                &[ModifierCollection::Player, ModifierCollection::PlayerUnits],
            )
        };
        let player = &self.players[pid];
        if player.anarchy_turns > 0 || player.policies.is_empty() {
            return attached;
        }
        let named = indexed.map(|(_, named)| named);
        if let Some(named) = named {
            if self.card_total(pid, named).is_none() {
                return attached;
            }
        }
        attached + self.policy_effect_for_unit_cards(player, named, effect, unit)
    }

    fn policy_effect_for_unit_cards(
        &self,
        player: &Player,
        named: Option<Name>,
        effect: &str,
        unit: &str,
    ) -> f64 {
        let era = self.unit_era(unit);
        let class = self
            .rules
            .units
            .get(unit)
            .map_or("", |unit| unit.promotion_class.as_str());
        player
            .policies
            .iter()
            .filter_map(|name| self.rules.policies.get_interned(*name))
            .filter(|spec| spec.unit_eras.is_empty() || spec.unit_eras.contains(&era))
            .filter(|spec| {
                !spec
                    .unit_era_gaps
                    .get(class)
                    .is_some_and(|eras| eras.contains(&era))
            })
            .filter_map(|spec| match named {
                Some(named) => spec.effects.get_name(named),
                None => spec.effects.get(effect).copied(),
            })
            .sum::<f64>()
    }
}
