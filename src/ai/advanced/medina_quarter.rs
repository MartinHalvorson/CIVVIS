//! `medina-quarter-houses-the-districts`: the deck plays the one housing card
//! a district-heavy empire can reach, while its housing caps growth.
//!
//! Medina Quarter (+2 Housing in every city with at least three specialty
//! districts; Economic; Medieval Faires) is modelled in `data/policies.json`
//! (`housing_at_3_districts`), but no lane portfolio in
//! `AdvancedAi::strategic_policies` names it, and the base deck's reading does
//! not price growth, so it is never played. Insulae, the earlier housing card
//! (`ai.rs` `POLICY_PRIORITY`), leaves the host's menu at Medieval Faires, so
//! from there to New Deal the deck holds no housing card at all.
//!
//! Over 32 Emperor passers and near-passers of 10-14/15 the card was on the
//! menu in 31-32 games at t100-t140 and slotted in none. Per-city production
//! at t140 was 0.72x the top producer's, 71% of it population per city (food
//! per citizen equal; production per citizen ahead of the AI once its x1.4 is
//! removed), and 42% of our cities sat housing-limited (growth x0.25 or x0.5;
//! 26% of growth lost on average against 10% to Amenities). Housing-limited
//! cities that already hold three specialty districts: 22 at t100, 36 at t120,
//! 67 at t140 (about two a game, half of all housing-limited cities).
//!
//! With the gene on, while at least [`MEDINA_QUARTER_ENTER_CITIES`] of our
//! cities are housing-limited (Housing minus Population under 2, read without
//! the card's own +2) and hold three specialty districts, the card joins the
//! portfolio ahead of the plan's ordinary cards (behind any wartime gold or
//! treasury card the deck puts first); a held card stays wanted while at least
//! [`MEDINA_QUARTER_STAY_CITIES`] qualifies. It fills a free slot, or else
//! displaces the weakest slotted Economic card: the one the plan ranks lowest
//! (a card the plan does not want before any card it does), never a
//! production, Builder or Settler card ([`MEDINA_QUARTER_SPARES`]) nor a card
//! the deck protects (culture defence, a timed Nobel Peace card, the Builder
//! window, an upgrade card, the race card, wartime Economic Union).
//!
//! Medieval Faires retires Insulae. Suffrage retires Medina Quarter for
//! New Deal. If an older board still holds Insulae, its Economic slot is
//! outside the protected cards and can make way for Medina Quarter.
//!
//! `medina-yields-to-the-amenities` (opt-in): live Lv 8 Deity Korea Online
//! (11-04/05), the card held a slot on 243 late turns (t100+) of the long
//! games, 159 of them with two or more cities short of Amenities and 170
//! without Rationalism; in `civvis-20261105T041217Z` it displaced Liberalism
//! ("the Economic card the science plan wants least") and the civics
//! Amenities fell 11 -> 0 with every city short, the host's Amenities line
//! costing 10-15% of all Science by t185. With the gene on, while
//! [`MEDINA_YIELDS_SHORT_CITIES`] or more of our cities are short of
//! Amenities, the card is not wanted, so a held one makes way and the slot
//! goes back to the plan's own cards.
//!
//! `medina-spares-the-lane-multipliers` (opt-in): live T12 ladder (52 games
//! with `medina-yields-to-the-amenities` already armed, 2026-12-08..14):
//! `medina_quarter` still evicted `Natural Philosophy` (76 times), `Scripture`
//! (65), `Civil Prestige` (50), `Liberalism` (25), `Rationalism` (20), and
//! `Aesthetics` (2). With the gene on, core victory-lane Economic multipliers
//! and Amenity/Housing cards ([`MEDINA_QUARTER_LANE_SPARES`]) are never
//! evicted for Medina Quarter, and any desired card in that set may reclaim a
//! slot occupied by Medina Quarter. Exact no-op while the gene is off.

use super::AdvancedAi;

/// `medina-spares-the-lane-multipliers`: core victory-lane Economic yield
/// multipliers and Amenity/Housing cards that Medina Quarter must never evict
/// (and that may reclaim an Economic slot from Medina Quarter).
pub(super) const MEDINA_QUARTER_LANE_SPARES: [&str; 13] = [
    "natural_philosophy",
    "rationalism",
    "scripture",
    "simultaneum",
    "aesthetics",
    "grand_opera",
    "sports_media",
    "heritage_tourism",
    "satellite_broadcasts",
    "online_communities",
    "civil_prestige",
    "liberalism",
    "new_deal",
];

impl AdvancedAi {
    /// `medina-spares-the-lane-multipliers`: whether a desired core lane
    /// multiplier or Amenity card may reclaim an Economic slot currently held
    /// by `medina_quarter`. Always false while the gene is off.
    pub(super) fn lane_multiplier_reclaims_medina_quarter(
        &self,
        card: &str,
        current: &str,
    ) -> bool {
        self.medina_spares_the_lane_multipliers
            && current == "medina_quarter"
            && MEDINA_QUARTER_LANE_SPARES.contains(&card)
    }
}

#[cfg(test)]
mod tests;
