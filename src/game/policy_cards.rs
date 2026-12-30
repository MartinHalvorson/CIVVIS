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

use std::sync::OnceLock;

use super::*;
use crate::rules::PolicySpec;

/// The per-item production effects `Game::item_prod_mult` reads. A card all
/// of whose effects are in this list is a queue card: the production it adds
/// to the items being built is the whole of what it does.
const QUEUE_CARD_EFFECTS: [&str; 22] = [
    "infantry_production_pct",
    "recon_production_pct",
    "siege_production_pct",
    "cavalry_production_pct",
    "naval_production_pct",
    "air_production_pct",
    "support_production_pct",
    "carrier_production_pct",
    "gdr_production_pct",
    "spy_production_pct",
    "builder_production_pct",
    "settler_production_pct",
    "wall_production_pct",
    "military_port_production_pct",
    "aerodrome_production_pct",
    "wonder_production_pct",
    "classical_wonder_production_pct",
    "renaissance_wonder_production_pct",
    "project_production_pct",
    "space_project_production_pct",
    "nuclear_project_production_pct",
    "nuclear_device_production_pct",
];

#[derive(Clone, Copy)]
struct PolicyCatalogRow {
    card: Name,
    civic: Option<Name>,
    dark_age: bool,
    eras: Option<(usize, usize)>,
    requires_great_person: Option<Name>,
    legacy_of: Option<Name>,
    only_under: Option<Name>,
    replaces_start: u16,
    replaces_len: u16,
    /// Every effect is an item-production bonus: see [`QUEUE_CARD_EFFECTS`].
    queue_card: bool,
}

pub(crate) struct PolicyCatalog {
    cards: Vec<PolicyCatalogRow>,
    replaces_pool: Vec<u16>,
    /// For each retired card `Name`, the `Option<Name>` civic gate of every
    /// successor card that replaces it.
    replaced_by: crate::fast_map::FastMap<Name, Vec<Option<Name>>>,
    /// The cards that keep a left government's bonuses.
    government_legacies: Vec<Name>,
}

impl PolicyCatalog {
    fn build(rules: &Rules) -> Self {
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
                legacy_of: spec.legacy_of,
                only_under: spec.only_under,
                replaces_start,
                replaces_len,
                queue_card: !spec.dark_age
                    && !spec.effects.is_empty()
                    && spec
                        .effects
                        .keys()
                        .all(|effect| QUEUE_CARD_EFFECTS.contains(&effect.as_str())),
            });
        }
        let government_legacies = rules
            .policies
            .iter()
            .filter(|(_, spec)| spec.legacy_effects.is_some())
            .map(|(&card, _)| card)
            .collect();
        Self {
            cards,
            replaces_pool,
            replaced_by,
            government_legacies,
        }
    }
}

#[inline]
fn with_policy_catalog<R>(rules: &Rules, f: impl FnOnce(&PolicyCatalog) -> R) -> R {
    let cat = rules
        .policy_catalog
        .get_or_init(|| PolicyCatalog::build(rules));
    f(cat)
}

struct PolicyCardNames {
    military_policy_slots: Name,
    economic_policy_slots: Name,
    diplomatic_policy_slots: Name,
    wildcard_policy_slots: Name,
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
        })
    }
}

impl Game {
    /// Tell an open policy-read trace that the government's bonuses were read,
    /// which any legacy card can change.
    pub(super) fn note_government_legacy_reads(&self) {
        with_policy_catalog(&self.rules, |cat| {
            for &card in &cat.government_legacies {
                self.note_policy_card_read(card);
            }
        });
    }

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
        let player = &self.players[pid];
        if let (None, Some(slots)) = (&player.government, player.host_policy_slots) {
            // A government another mod added has no row here, but the host
            // shows its slots, those of wonders and leaders already included.
            return slots;
        }
        self.gov_slots_under(pid, player.government.as_deref())
    }

    /// The slots `pid` has, or would have, under `government`. Under the one
    /// it is in, a live host may show others than the rules give: another mod
    /// can change a government's slots or add one of its own.
    pub(crate) fn gov_slots_under(
        &self,
        pid: usize,
        government: Option<&str>,
    ) -> crate::rules::PolicySlots {
        let mut slots = self.ruled_slots_under(pid, government);
        if let Some((under, shift)) = &self.players[pid].host_slot_shift {
            if government == Some(under.as_str()) {
                slots.military = (slots.military + shift.military).max(0);
                slots.economic = (slots.economic + shift.economic).max(0);
                slots.diplomatic = (slots.diplomatic + shift.diplomatic).max(0);
                slots.wildcard = (slots.wildcard + shift.wildcard).max(0);
            }
        }
        slots
    }

    /// [`Self::gov_slots_under`] by the rules alone.
    pub(crate) fn ruled_slots_under(
        &self,
        pid: usize,
        government: Option<&str>,
    ) -> crate::rules::PolicySlots {
        let mut slots = match government {
            Some(g) => self
                .rules
                .governments
                .get(g)
                .map(|s| s.slots)
                .unwrap_or_default(),
            None => Default::default(),
        };
        let any = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        if any > 0 && self.caesar_wildcard(pid) {
            slots.wildcard += 1;
        }
        if any > 0
            && self.has_ability(pid, "platos_republic")
            && (!self.base_ruleset.uses_bbg()
                || self.players[pid]
                    .civics
                    .contains(&crate::name!("early_empire")))
        {
            slots.wildcard += 1; // Greece: Plato's Republic (unlocked at Early Empire in BBG)
        }
        if any > 0 {
            self.add_dedication_slots(pid, &mut slots);
            if let Some(leader) = self.observed_leader_types.get(&pid) {
                let extra = Self::native_leader_policy_slots(leader);
                slots.military += extra.military;
                slots.economic += extra.economic;
            }
        }
        let names = PolicyCardNames::get();
        if self.memo.wonder_effects.is_open() {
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
                for (wonder, _) in city.working_wonders() {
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
        self.leader_replaces_a_policy_slot(pid, &mut slots);
        if !self.active_congress_effects.is_empty() {
            if let Some(government) = government {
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
        let player = &self.players[pid];
        let government = player.government.as_deref();
        let closed: Vec<Name> = player
            .policies
            .iter()
            .copied()
            .filter(|card| {
                self.rules.policies.get_interned(*card).is_some_and(|spec| {
                    spec.legacy_of
                        .is_some_and(|left| Some(left.as_str()) == government)
                        || !Self::government_card_open(player, spec.only_under, false)
                })
            })
            .collect();
        for card in closed {
            self.players[pid].policies.remove(&card);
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

    /// Losing a dedication only changes the slot counts. Keep each card
    /// that still fits, even if a different slot type is over capacity.
    pub(super) fn expire_dedication_slots(&mut self, pid: usize) {
        if self.policies_fit(pid, &self.players[pid].policies) {
            return;
        }
        let mut kept = NameSet::default();
        for &card in &self.players[pid].policies {
            kept.insert(card);
            if !self.policies_fit(pid, &kept) {
                kept.remove(&card);
            }
        }
        self.players[pid].policies = kept;
    }

    pub(super) fn policies_fit(&self, pid: usize, cards: &NameSet) -> bool {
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

    /// Whether a card that belongs to one government may be slotted. In the
    /// boards live games exported from 2026-12-22 to 12-24, the six such cards
    /// were on the menu 2,507 times of 2,508 under their own government and
    /// never, of 4,960, under another.
    /// While the government is unknown, a host menu that lists the card
    /// answers for it. Any other card passes.
    #[inline]
    fn government_card_open(player: &Player, only_under: Option<Name>, on_host_menu: bool) -> bool {
        only_under.is_none_or(|own| match player.government.as_deref() {
            Some(held) => held == own.as_str(),
            None => on_host_menu,
        })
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
    ) -> bool {
        let p = &self.players[pid];
        // The host's menu records the earned legacy even on a fresh mirror
        // without earlier governments or buildings. The menu filter below
        // still has to admit the card, and it cannot stack with its source.
        (p.policies.is_empty() || !p.policies.contains(&card))
            && (!has_blocked || !self.blocked_policies.contains(&card))
            && menu.is_none_or(|choices| choices.contains(&card))
            && Self::legacy_card_open(p, spec.legacy_of, menu.is_some())
            && Self::government_card_open(p, spec.only_under, menu.is_some())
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
        if spec.civic.is_some_and(|c| !p.civics.contains(&c)) {
            return false;
        }
        let menu = (!self.host_policy_choices.is_empty())
            .then(|| self.host_policy_choices.get(&pid))
            .flatten();
        if !self.unlocked_card_offered(pid, card, spec, menu, !self.blocked_policies.is_empty()) {
            return false;
        }
        with_policy_catalog(&self.rules, |cat| {
            cat.replaced_by.get(&card).is_none_or(|successors| {
                !successors
                    .iter()
                    .any(|civic| civic.is_none_or(|c| p.civics.contains(&c)))
            })
        })
    }

    /// Whether every effect of `card` is an item-production bonus.
    pub(crate) fn is_queue_card(&self, card: Name) -> bool {
        with_policy_catalog(&self.rules, |cat| {
            cat.cards
                .iter()
                .any(|row| row.queue_card && row.card == card)
        })
    }

    /// Cards the player has unlocked and may slot (not yet slotted, civic
    /// met, not obsoleted by an unlocked successor card).
    pub fn available_policies(&self, pid: usize) -> Vec<Name> {
        self.available_policies_where(pid, |_| true)
    }

    /// The queue cards among [`Self::available_policies`].
    pub(crate) fn available_queue_cards(&self, pid: usize) -> Vec<Name> {
        self.available_policies_where(pid, |row| row.queue_card)
    }

    fn available_policies_where(
        &self,
        pid: usize,
        wanted: impl Fn(&PolicyCatalogRow) -> bool,
    ) -> Vec<Name> {
        let p = &self.players[pid];
        if p.is_minor {
            return vec![];
        }
        let menu = (!self.host_policy_choices.is_empty())
            .then(|| self.host_policy_choices.get(&pid))
            .flatten();
        let has_blocked = !self.blocked_policies.is_empty();
        let is_dark = p.age == "dark";
        let world_era = self.world_era;
        let mut slotted_buf = [crate::name!("gov_classical_republic"); 16];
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
                if row.civic.is_some_and(|c| !p.civics.contains(&c)) {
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
                // Asked here because an unwanted card still retires others.
                if !wanted(row) {
                    continue;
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
                if !Self::legacy_card_open(p, row.legacy_of, menu.is_some())
                    || !Self::government_card_open(p, row.only_under, menu.is_some())
                {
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
