//! Policy cards: the slots a government offers and the cards that may fill
//! them.
//!
//! A government's slots by kind (`gov_slots`), whether a deck fits them
//! (`policies_fit`), pruning the cards a changed government can no longer
//! hold (`prune_policies_to_government`), and the cards a player may slot
//! (`available_policies`). Reading what a slotted card does is in
//! `game/modifiers.rs`.
//!
//! A civic that unlocks a replacement also retires any predecessors in
//! the current deck. The player chooses how to refill the vacant slots.

use std::cell::RefCell;
use std::sync::OnceLock;

use super::*;
use crate::rules::PolicySpec;

#[derive(Clone, Copy)]
struct PolicyCatalogRow {
    card: Name,
    civic: Option<Name>,
    dark_age: bool,
    eras: Option<(usize, usize)>,
    requires_great_person: Option<Name>,
    replaces_start: u16,
    replaces_len: u16,
}

struct PolicyCatalog {
    rules: Arc<Rules>,
    cards: Vec<PolicyCatalogRow>,
    replaces_pool: Vec<u16>,
    /// For each retired card `Name`, the `Option<Name>` civic gate of every
    /// successor card that replaces it.
    replaced_by: crate::fast_map::FastMap<Name, Vec<Option<Name>>>,
}

impl PolicyCatalog {
    fn build(rules: &Arc<Rules>) -> Self {
        let mut idx_by_name: crate::fast_map::FastMap<Name, u16> =
            crate::fast_map::FastMap::default();
        idx_by_name.reserve(rules.policies.len());
        for (i, (&card, _)) in rules.policies.iter().enumerate() {
            idx_by_name.insert(card, i as u16);
        }
        let mut cards = Vec::with_capacity(rules.policies.len());
        let mut replaces_pool = Vec::new();
        let mut replaced_by: crate::fast_map::FastMap<Name, Vec<Option<Name>>> =
            crate::fast_map::FastMap::default();
        for (&card, spec) in rules.policies.iter() {
            let replaces_start = replaces_pool.len() as u16;
            for &old in &spec.replaces {
                if let Some(&old_idx) = idx_by_name.get(&old) {
                    replaces_pool.push(old_idx);
                }
                replaced_by.entry(old).or_default().push(spec.civic);
            }
            let replaces_len = (replaces_pool.len() as u16) - replaces_start;
            cards.push(PolicyCatalogRow {
                card,
                civic: spec.civic,
                dark_age: spec.dark_age,
                eras: spec.eras,
                requires_great_person: spec.requires_great_person,
                replaces_start,
                replaces_len,
            });
        }
        Self {
            rules: Arc::clone(rules),
            cards,
            replaces_pool,
            replaced_by,
        }
    }
}

const POLICY_CATALOG_SLOTS: usize = 4;

thread_local! {
    static POLICY_CATALOG: RefCell<[Option<PolicyCatalog>; POLICY_CATALOG_SLOTS]> =
        const { RefCell::new([None, None, None, None]) };
}

#[inline]
fn with_policy_catalog<R>(rules: &Arc<Rules>, f: impl FnOnce(&PolicyCatalog) -> R) -> R {
    POLICY_CATALOG.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(cat) = slots[0].as_ref() {
            if Arc::ptr_eq(&cat.rules, rules) {
                return f(cat);
            }
        }
        for i in 1..POLICY_CATALOG_SLOTS {
            if slots[i]
                .as_ref()
                .is_some_and(|cat| Arc::ptr_eq(&cat.rules, rules))
            {
                slots[..=i].rotate_right(1);
                return f(slots[0].as_ref().expect("policy catalog initialized"));
            }
        }
        slots.rotate_right(1);
        slots[0] = Some(PolicyCatalog::build(rules));
        f(slots[0].as_ref().expect("policy catalog initialized"))
    })
}

struct PolicyCardNames {
    military_policy_slots: Name,
    economic_policy_slots: Name,
    diplomatic_policy_slots: Name,
    wildcard_policy_slots: Name,
    gov_classical_republic: Name,
}

impl PolicyCardNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<PolicyCardNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            military_policy_slots: Name::new("military_policy_slots"),
            economic_policy_slots: Name::new("economic_policy_slots"),
            diplomatic_policy_slots: Name::new("diplomatic_policy_slots"),
            wildcard_policy_slots: Name::new("wildcard_policy_slots"),
            gov_classical_republic: Name::new("gov_classical_republic"),
        })
    }
}

impl Game {
    /// Gathering Storm's ObsoletePolicies applies when the successor
    /// unlocks, even if the player never slots it. Walk only the unlocks
    /// indexed for the newly completed civic. A successor can retire
    /// several cards, including cards in another slot type.
    pub(super) fn retire_civic_policies(&mut self, pid: usize, civic: &str) {
        let cards = &mut self.players[pid].policies;
        if cards.is_empty() {
            return;
        }
        for unlock in &self.rules.civics[civic].unlocks {
            if unlock.kind == "policy" {
                for old in &self.rules.policies[unlock.id.as_str()].replaces {
                    cards.remove(old);
                }
            }
        }
    }

    /// Both Republican Legacy modifiers require CITY_HAS_1_SPECIALTY_DISTRICT.
    /// A damaged Campus still uses a population slot, but earns neither bonus.
    pub(crate) fn city_earns_republican_legacy(&self, city: &City) -> bool {
        city.districts.iter().any(|(district, pos)| {
            self.rules.districts[district].specialty
                && self.district_is_active(city, district, *pos)
        })
    }

    /// The policy slot a host leader's own ability adds to every government,
    /// read from the leader the host reports for the seat: Frederick
    /// Barbarossa's Holy Roman Emperor adds a Military slot, Kublai Khan's
    /// Gerege (as China's or Mongolia's leader) an Economic one.
    ///
    /// Live T11/T12, 2026-12-05/06: the host gave every Barbarossa seat one
    /// more Military slot than the government (Chiefdom read Military,
    /// Economic, Military) and every Kublai Khan seat one more Economic slot,
    /// while the deck we sent was sized by the government alone: 4 cards for
    /// 5 slots, 6 for 7. The extra slot stood empty at every policy window,
    /// nearly all game (156 to 244 slot-turns in the five full-length runs of
    /// 163 to 251 turns); at t27 of `civvis-t12-20261206T100951Z` the request
    /// took Survey out of it. Ludwig, Qin, Yongle and Wu Zetian seats matched
    /// their governments.
    ///
    /// Only an observed host leader counts. The historical simulator's
    /// Germany keeps the base slots, as stock Mali keeps its Markets
    /// (`native_market_writing_slots`).
    pub(crate) fn native_leader_policy_slots(leader: &str) -> crate::rules::PolicySlots {
        match leader {
            "LEADER_BARBAROSSA" => crate::rules::PolicySlots {
                military: 1,
                ..Default::default()
            },
            "LEADER_KUBLAI_KHAN_CHINA" | "LEADER_KUBLAI_KHAN_MONGOLIA" => {
                crate::rules::PolicySlots {
                    economic: 1,
                    ..Default::default()
                }
            }
            _ => Default::default(),
        }
    }

    pub fn gov_slots(&self, pid: usize) -> crate::rules::PolicySlots {
        // Anarchy has no slots of its own, and none a wonder can lend it.
        if self.in_anarchy(pid) {
            return Default::default();
        }
        let mut slots = match &self.players[pid].government {
            Some(g) => self
                .rules
                .governments
                .get(g)
                .map(|s| s.slots)
                .unwrap_or_default(),
            None => Default::default(),
        };
        let any = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if any > 0 && self.has_ability(pid, "platos_republic") {
            slots.wildcard += 1; // Greece: Plato's Republic
        }
        if any > 0 {
            if let Some(leader) = self.observed_leader_types.get(&pid) {
                let extra = Self::native_leader_policy_slots(leader);
                slots.military += extra.military;
                slots.economic += extra.economic;
            }
        }
        let names = PolicyCardNames::get();
        if self.query_memo.wonder_effects.borrow().is_some() {
            slots.military += self.empire_wonder_effect(pid, names.military_policy_slots) as i64;
            slots.economic += self.empire_wonder_effect(pid, names.economic_policy_slots) as i64;
            slots.diplomatic +=
                self.empire_wonder_effect(pid, names.diplomatic_policy_slots) as i64;
            slots.wildcard += self.empire_wonder_effect(pid, names.wildcard_policy_slots) as i64;
        } else {
            let (mut mil, mut eco, mut dip, mut wild) = (0.0, 0.0, 0.0, 0.0);
            for city in self.cities.values() {
                if city.owner != pid || city.wonders.is_empty() {
                    continue;
                }
                for wonder in city.wonders.keys() {
                    let effects = &self.rules.wonders[wonder].effects;
                    if let Some(v) = effects.get_name(names.military_policy_slots) {
                        mil += v;
                    }
                    if let Some(v) = effects.get_name(names.economic_policy_slots) {
                        eco += v;
                    }
                    if let Some(v) = effects.get_name(names.diplomatic_policy_slots) {
                        dip += v;
                    }
                    if let Some(v) = effects.get_name(names.wildcard_policy_slots) {
                        wild += v;
                    }
                }
            }
            slots.military += mil as i64;
            slots.economic += eco as i64;
            slots.diplomatic += dip as i64;
            slots.wildcard += wild as i64;
        }
        // Gathering Storm, TRAIT_ALL_DIPLO_POLICY_ARE_WILDCARDS:
        // ReplacedGovernmentSlotType=SLOT_DIPLOMATIC, AddedGovernmentSlotType
        // =SLOT_WILDCARD, ReplacesAll=1. Include the Potala Palace slot.
        if slots.diplomatic > 0 && self.has_ability(pid, "founding_fathers") {
            slots.wildcard += slots.diplomatic;
            slots.diplomatic = 0;
        }
        if !self.active_congress_effects.is_empty() {
            if let Some(government) = self.players[pid].government.as_deref() {
                if self.congress_effect_active("world_ideology", "A", government) {
                    slots.wildcard += 1;
                } else if self.congress_effect_active("world_ideology", "B", government) {
                    slots.wildcard = slots.wildcard.saturating_sub(1);
                }
            }
        }
        slots
    }

    /// Can this set of cards be seated in the player's slots? Typed cards
    /// fill their own slot type first; overflow and wildcard cards need
    /// wildcard slots (Civ 6 rule).
    /// Drop slotted cards until the deck fits `pid`'s CURRENT government.
    ///
    /// ⚠⚠ A GOVERNMENT CHANGE INVALIDATES A DECK AND NOTHING RE-CHECKED IT.
    /// `policies_fit` is enforced when a card is SLOTTED and never again, so a
    /// deck legal under the old constitution survived into the new one. On the
    /// live bridge the mirror sets the government from the host export, and
    /// CIVVIS then re-sent that stale deck EVERY TURN and the host refused it
    /// every turn: run `civvis-20260805T192809Z` switched Theocracy ->
    /// Merchant Republic on t155 and was still asking for the Theocracy shape
    /// (ECONOMIC x3, MILITARY x2, DIPLOMATIC x1) at t160-163, while the host sat
    /// at FIVE cards in SIX slots.
    ///
    /// Cards are dropped in reverse slot order so the deterministic `BTreeSet`
    /// iteration cannot depend on insertion history.
    pub(crate) fn prune_policies_to_government(&mut self, pid: usize) -> usize {
        let mut dropped = 0;
        let classical_legacy = PolicyCardNames::get().gov_classical_republic;
        if self.players[pid].government.as_deref() == Some("classical_republic")
            && self.players[pid].policies.remove(&classical_legacy)
        {
            dropped += 1;
        }
        loop {
            if self.players[pid].policies.is_empty()
                || self.policies_fit(pid, &self.players[pid].policies)
            {
                return dropped;
            }
            let Some(victim) = self.players[pid].policies.iter().next_back().copied() else {
                return dropped;
            };
            self.players[pid].policies.remove(&victim);
            dropped += 1;
        }
    }

    pub(super) fn policies_fit(&self, pid: usize, cards: &BTreeSet<Name>) -> bool {
        let slots = self.gov_slots(pid);
        let (mut m, mut e, mut d, mut w) = (0i64, 0i64, 0i64, 0i64);
        for c in cards {
            match self.rules.policies.get(c).map(|p| p.slot.as_str()) {
                Some("military") => m += 1,
                Some("economic") => e += 1,
                Some("diplomatic") => d += 1,
                _ => w += 1,
            }
        }
        let overflow = (m - slots.military).max(0)
            + (e - slots.economic).max(0)
            + (d - slots.diplomatic).max(0);
        overflow + w <= slots.wildcard
    }

    /// Gates shared by the full menu and a single-card query. The caller
    /// checks the civic separately because even a hidden, occupied or
    /// exhausted successor can retire another card.
    #[inline]
    fn unlocked_card_offered(
        &self,
        pid: usize,
        card: Name,
        spec: &PolicySpec,
        menu: Option<&BTreeSet<Name>>,
        has_blocked: bool,
        gov_classical_republic: Name,
    ) -> bool {
        let p = &self.players[pid];
        // The host's menu records the earned legacy even on a fresh mirror
        // without earlier governments or buildings. The menu filter below
        // still has to admit the card, and it cannot stack with its source.
        (p.policies.is_empty() || !p.policies.contains(&card))
            && (!has_blocked || !self.blocked_policies.contains(&card))
            && menu.is_none_or(|choices| choices.contains(&card))
            && (card != gov_classical_republic
                || (p.government.as_deref() != Some("classical_republic")
                    && (menu.is_some()
                        || (p.tier_one_legacy_unlocked
                            && p.tier_one_government.as_deref() == Some("classical_republic")))))
            && spec.offered(&p.age, self.world_era)
            && (menu.is_some()
                || spec
                    .requires_great_person
                    .is_none_or(|kind| self.great_person_class_earnable(pid, kind.as_str())))
    }

    /// Membership in `available_policies` for one requested card. Usually
    /// only one successor (if any) needs a civic check.
    pub(crate) fn policy_available(&self, pid: usize, card: Name) -> bool {
        let p = &self.players[pid];
        if p.is_minor {
            return false;
        }
        let Some(spec) = self.rules.policies.get_interned(card) else {
            return false;
        };
        let bits = self.player_tech_civic_bits(pid);
        if spec
            .civic
            .is_some_and(|c| !self.has_civic_with_bits(pid, bits, c))
        {
            return false;
        }
        let menu = (!self.host_policy_choices.is_empty())
            .then(|| self.host_policy_choices.get(&pid))
            .flatten();
        if !self.unlocked_card_offered(
            pid,
            card,
            spec,
            menu,
            !self.blocked_policies.is_empty(),
            PolicyCardNames::get().gov_classical_republic,
        ) {
            return false;
        }
        with_policy_catalog(&self.rules, |cat| {
            cat.replaced_by.get(&card).is_none_or(|successors| {
                !successors
                    .iter()
                    .any(|civic| civic.is_none_or(|c| self.has_civic_with_bits(pid, bits, c)))
            })
        })
    }

    /// Cards the player has unlocked and may slot (not yet slotted, civic
    /// met, not obsoleted by an unlocked successor card).
    pub fn available_policies(&self, pid: usize) -> Vec<Name> {
        let p = &self.players[pid];
        if p.is_minor {
            return vec![];
        }
        let bits = self.player_tech_civic_bits(pid);
        let menu = (!self.host_policy_choices.is_empty())
            .then(|| self.host_policy_choices.get(&pid))
            .flatten();
        let has_blocked = !self.blocked_policies.is_empty();
        let gov_classical_republic = PolicyCardNames::get().gov_classical_republic;
        let is_dark = p.age == "dark";
        let world_era = self.world_era;
        let allow_classical_legacy = p.government.as_deref() != Some("classical_republic")
            && (menu.is_some()
                || (p.tier_one_legacy_unlocked
                    && p.tier_one_government.as_deref() == Some("classical_republic")));
        let mut slotted_buf = [gov_classical_republic; 16];
        let slotted_small = p.policies.len() <= slotted_buf.len();
        let mut slotted_len = 0usize;
        if slotted_small {
            for &c in &p.policies {
                slotted_buf[slotted_len] = c;
                slotted_len += 1;
            }
        }
        let slotted_slice = &slotted_buf[..slotted_len];
        with_policy_catalog(&self.rules, |cat| {
            let n = cat.cards.len();
            let mut obsolete_stack = [0u64; 4];
            let mut obsolete_heap: Vec<u64> = if n > 256 {
                vec![0u64; n.div_ceil(64)]
            } else {
                Vec::new()
            };
            let obsolete_words: &mut [u64] = if n > 256 {
                &mut obsolete_heap
            } else {
                &mut obsolete_stack
            };
            let mut any_obsolete = false;
            let mut offered: Vec<(u16, Name)> = Vec::with_capacity(32);
            for (idx, row) in cat.cards.iter().enumerate() {
                if row
                    .civic
                    .is_some_and(|c| !self.has_civic_with_bits(pid, bits, c))
                {
                    continue;
                }
                if row.replaces_len > 0 {
                    any_obsolete = true;
                    let start = row.replaces_start as usize;
                    let end = start + row.replaces_len as usize;
                    for &old_idx in &cat.replaces_pool[start..end] {
                        let oi = old_idx as usize;
                        obsolete_words[oi >> 6] |= 1u64 << (oi & 63);
                    }
                }
                let card = row.card;
                let already_slotted = if slotted_small {
                    slotted_slice.contains(&card)
                } else {
                    p.policies.contains(&card)
                };
                if already_slotted {
                    continue;
                }
                if has_blocked && self.blocked_policies.contains(&card) {
                    continue;
                }
                if menu.is_some_and(|choices| !choices.contains(&card)) {
                    continue;
                }
                if card == gov_classical_republic && !allow_classical_legacy {
                    continue;
                }
                if row.dark_age
                    && !(is_dark
                        && row
                            .eras
                            .is_none_or(|(first, last)| world_era >= first && world_era <= last))
                {
                    continue;
                }
                if menu.is_none()
                    && row
                        .requires_great_person
                        .is_some_and(|kind| !self.great_person_class_earnable(pid, kind.as_str()))
                {
                    continue;
                }
                offered.push((idx as u16, card));
            }
            if any_obsolete {
                offered
                    .into_iter()
                    .filter_map(|(idx, card)| {
                        let i = idx as usize;
                        ((obsolete_words[i >> 6] & (1u64 << (i & 63))) == 0).then_some(card)
                    })
                    .collect()
            } else {
                offered.into_iter().map(|(_, card)| card).collect()
            }
        })
    }
}

#[cfg(test)]
#[path = "leader_policy_slots_tests.rs"]
mod leader_policy_slots_tests;

#[cfg(test)]
mod retirement_tests;

#[cfg(test)]
mod single_card_tests;

#[cfg(test)]
mod tests;
