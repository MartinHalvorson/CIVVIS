//! What two civilizations' traits and one leader's make of Great Works, Great People,
//! policy slots and borders, row by row from the shipped database.
//!
//! Kongo (`TRAIT_CIVILIZATION_NKISI`, both of its leaders): every Relic,
//! Artifact and Sculpture pays 2 Food, 2 Production, 4 Gold and 1 Faith beside
//! what its kind pays; the Palace has four more slots for any Great Work; and
//! Great Artist, Merchant and Musician points come 50% faster. In the league,
//! works pay 2 Faith and Writers get the bonus. Only Mbande keeps the Merchant bonus.
//!
//! Poland (`TRAIT_LEADER_LITHUANIAN_UNION`,
//! `TRAIT_CIVILIZATION_GOLDEN_LIBERTY`): every Relic pays 2 Culture, 2 Faith and
//! 4 Gold more. One Military slot becomes a Wildcard, from Early Empire in
//! the league. An Encampment or a Fort claims the unowned land around it,
//! as Fishing Boats do for the Maori, a Pasture for Australia and a Mine for Gaul.
//!
//! Sundiata Keita (`TRAIT_LEADER_SUNDIATA_KEITA`, not Mansa Musa): every Great Work of
//! Writing pays 4 Gold and 2 Production more, and Great People cost 20% less Gold.

use super::*;

/// `TRAIT_EXTRA_PALACE_SLOTS`.
const NKISI_PALACE_SLOTS: usize = 4;
/// `TRAIT_DOUBLE_*_POINTS`, whose amount is 50 and not 100.
const NKISI_POINTS_PCT: f64 = 50.0;
/// `SUNDIATA_KEITA_PURCHASE_GREAT_PEOPLE`, 20%, as the game holds it: 51 parts of 256.
/// All 85,259 logged quotes are what this leaves of the full price, rounded up.
const LION_KING_PRICE: f64 = 205.0 / 256.0;

impl Game {
    fn nkisi(&self, pid: usize) -> bool {
        self.has_ability(pid, "nkisi")
    }

    /// Both leaders of Poland share the policy slot and culture bombs.
    fn golden_liberty(&self, pid: usize) -> bool {
        self.has_ability(pid, "golden_liberty")
    }

    fn sundiata_keita(&self, pid: usize) -> bool {
        (self.observed_leader_types.get(&pid))
            .is_some_and(|leader| leader == "LEADER_SUNDIATA_KEITA")
            && self.owns_civ_unique(pid, "Mali")
    }

    /// The Gold `pid` pays for a Great Person whose full price is `price`.
    pub(super) fn leader_patronage_gold(&self, pid: usize, price: f64) -> f64 {
        if self.sundiata_keita(pid) {
            (price * LION_KING_PRICE).ceil()
        } else {
            price
        }
    }

    /// Slots for any Great Work the Palace has beyond its own.
    pub(super) fn leader_palace_slots(&self, pid: usize) -> usize {
        if self.nkisi(pid) {
            NKISI_PALACE_SLOTS
        } else {
            0
        }
    }

    /// The percentage `kind`'s Great Person points gain from the trait.
    pub(super) fn leader_great_person_pct(&self, pid: usize, kind: &str) -> f64 {
        let league = self.base_ruleset.uses_bbg();
        let applies = match kind {
            "artist" | "musician" => true,
            "writer" => league,
            "merchant" => {
                !league
                    || self
                        .observed_leader_types
                        .get(&pid)
                        .is_some_and(|leader| leader == "LEADER_NZINGA_MBANDE")
            }
            _ => false,
        };
        if applies && self.nkisi(pid) {
            NKISI_POINTS_PCT
        } else {
            0.0
        }
    }

    /// What the traits add to the yields of the Great Works city `cid` houses,
    /// counted by kind in `works`.
    pub(super) fn leader_great_work_yields(
        &self,
        pid: usize,
        cid: u32,
        works: &BTreeMap<String, usize>,
    ) -> Yields {
        let of = |kind: &str| works.get(kind).copied().unwrap_or(0);
        let mut pays = Yields::default();
        if self.nkisi(pid) {
            let sculptures = if of("art") == 0 {
                0
            } else {
                let sculpture = crate::name!("sculpture");
                self.housed_great_work_pieces(pid)
                    .get(&cid)
                    .map_or(0, |pieces| {
                        pieces
                            .iter()
                            .filter(|piece| piece.object == Some(sculpture))
                            .count()
                    })
            };
            let count = (of("relic") + of("artifact") + sculptures) as f64;
            pays.food += 2.0 * count;
            pays.production += 2.0 * count;
            pays.gold += 4.0 * count;
            pays.faith += if self.base_ruleset.uses_bbg() {
                2.0 * count
            } else {
                count
            };
        }
        if of("relic") > 0 && self.led_by_default(pid, "Poland", "LEADER_JADWIGA") {
            let relics = of("relic") as f64;
            pays.culture += 2.0 * relics;
            pays.faith += 2.0 * relics;
            pays.gold += 4.0 * relics;
        }
        if of("writing") > 0 && self.sundiata_keita(pid) {
            let writings = of("writing") as f64;
            pays.gold += 4.0 * writings;
            pays.production += 2.0 * writings;
        }
        pays
    }

    /// `TRAIT_REPLACE_MILITARY_SLOT_WITH_WILDCARD`: one slot, where America's
    /// row beside it (`ReplacesAll`) turns every Diplomatic one.
    pub(super) fn leader_replaces_a_policy_slot(
        &self,
        pid: usize,
        slots: &mut crate::rules::PolicySlots,
    ) {
        // BBG sql/DLC_Poland/dlc_poland.sql:34 puts the civic requirement
        // on the slot modifier alone. Both culture bombs stay active.
        if slots.military > 0
            && self.golden_liberty(pid)
            && (!self.base_ruleset.uses_bbg()
                || self.players[pid]
                    .civics
                    .contains(&crate::name!("early_empire")))
        {
            slots.military -= 1;
            slots.wildcard += 1;
        }
    }

    /// Whether finishing `what`, a district or an improvement, claims the
    /// land around it for `pid`: the `MODIFIER_PLAYER_ADD_CULTURE_BOMB_TRIGGER`
    /// rows of a trait. `GAUL_MINE_CULTURE_BOMB` names the Mine and nothing else.
    pub(super) fn leader_claims_land_around(&self, pid: usize, what: &str) -> bool {
        match what {
            "encampment" | "fort" => self.golden_liberty(pid),
            "fishing_boats" => !self.base_ruleset.uses_bbg() && self.has_ability(pid, "mana"),
            "pasture" => self.has_ability(pid, "outback_stations"),
            "mine" => {
                self.has_ability(pid, "hallstatt_culture")
                    && !self.expanded_leader_is(pid, "LEADER_SUK_VERCINGETORIX_DLC")
            }
            // `TRAIT_HARBOR_CULTURE_BOMB`, `TRAIT_HOLY_SITE_CULTURE_BOMB`.
            "harbor" => self.has_ability(pid, "grootscheepsvaart"),
            "holy_site" => self.has_ability(pid, "baray"),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
