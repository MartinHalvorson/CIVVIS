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
use crate::game::Game;
use crate::name::Name;
use crate::shared_sort::SharedSort;
use crate::think;

/// Housing-limited cities with three specialty districts that bring the card
/// onto the deck.
pub(super) const MEDINA_QUARTER_ENTER_CITIES: usize = 2;

/// `medina-yields-to-the-amenities`: this many cities of ours short of
/// Amenities (surplus below zero) and the housing card is not wanted.
pub(super) const MEDINA_YIELDS_SHORT_CITIES: usize = 2;

/// A slotted card stays wanted while at least this many cities qualify.
pub(super) const MEDINA_QUARTER_STAY_CITIES: usize = 1;

/// The card's Housing in a city with three specialty districts
/// (`data/policies.json`, `housing_at_3_districts`).
const MEDINA_QUARTER_HOUSING: f64 = 2.0;

/// Housing minus Population below this throttles growth
/// (`CITY_HOUSING_LEFT_50PCT_GROWTH` is 1; see `Game::housing_growth_mult`).
const MEDINA_QUARTER_HEADROOM: f64 = 2.0;

/// Production, Builder and Settler Economic cards: another lane's levers,
/// never evicted for the housing card.
pub(super) const MEDINA_QUARTER_SPARES: [&str; 11] = [
    "urban_planning",
    "serfdom",
    "public_works",
    "ilkum",
    "colonization",
    "corvee",
    "gothic_architecture",
    "five_year_plan",
    "collectivization",
    "economic_union",
    "expropriation",
];

/// `medina-spares-the-lane-multipliers`: core victory-lane Economic yield
/// multipliers and Amenity/Housing cards that Medina Quarter must never evict
/// (and that may reclaim an Economic slot from Medina Quarter).
pub(super) const MEDINA_QUARTER_LANE_SPARES: [&str; 14] = [
    "natural_philosophy",
    "empirical_method",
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
    /// Our cities with qualifying specialty districts (3 in stock GS, 2 in BBG
    /// where `housing_per_specialty_district` gives +1 per specialty district)
    /// and limited housing without the card's own bonus.
    pub(super) fn medina_quarter_qualifying_cities(g: &Game, pid: usize) -> usize {
        let held = g.players[pid]
            .policies
            .contains(&crate::name!("medina_quarter"));
        let per_district = g
            .rules
            .policies
            .get("medina_quarter")
            .and_then(|spec| spec.effects.get("housing_per_specialty_district"))
            .copied()
            .unwrap_or(0.0);
        let min_districts = if per_district > 0.0 { 2 } else { 3 };
        g.player_city_ids(pid)
            .iter()
            .filter(|cid| {
                let city = &g.cities[*cid];
                if !g.city_has_active_specialty_districts(city, min_districts) {
                    return false;
                }
                let own = if !held {
                    0.0
                } else if per_district > 0.0 {
                    let count = (1..=city.districts.len())
                        .take_while(|&n| g.city_has_active_specialty_districts(city, n))
                        .count();
                    per_district * count as f64
                } else {
                    MEDINA_QUARTER_HOUSING
                };
                g.city_housing(city) - own - (city.pop as f64) < MEDINA_QUARTER_HEADROOM
            })
            .count()
    }

    /// `Some(qualifying cities)` when the gene wants the card this review.
    /// `medina-yields-to-the-amenities`: how many of our cities are short of
    /// Amenities (surplus below zero).
    pub(super) fn medina_amenity_short_cities(g: &Game, pid: usize) -> usize {
        // Luxury allocation is empire-wide: one memo scope for the sweep.
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .iter()
            .filter(|cid| g.city_amenity_surplus(&g.cities[*cid]) < 0)
            .count()
    }

    /// EXPERIMENT, by the coin `exp_medina`: in the league's rules the card houses one
    /// citizen for each specialty district, and three more a city won 8.2 of 100. So a
    /// Science or free seat plays it from one and a half districts a city on, however many are full.
    fn league_medina_districts(&self, g: &Game, pid: usize) -> Option<usize> {
        let player = &g.players[pid];
        let card = crate::name!("medina_quarter");
        if !player.counters.contains_key("exp_medina")
            || !self.plays_the_league_space_race(g, pid)
            || !(player.policies.contains(&card) || g.available_policies(pid).contains(&card))
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        let districts: usize = (cities.iter())
            .map(|cid| {
                let city = &g.cities[cid];
                (1..=city.districts.len())
                    .take_while(|&n| g.city_has_active_specialty_districts(city, n))
                    .count()
            })
            .sum();
        (!cities.is_empty() && districts * 2 >= cities.len() * 3).then_some(districts)
    }

    pub(super) fn medina_quarter_wanted(&self, g: &Game, pid: usize) -> Option<usize> {
        if let Some(districts) = self.league_medina_districts(g, pid) {
            return Some(districts);
        }
        if !self.medina_quarter_houses_the_districts {
            return None;
        }
        // `medina-yields-to-the-amenities`: Housing grows cities the empire
        // cannot keep content, and the card's slot is the one Liberalism or
        // Rationalism would take. While two or more cities are short of
        // Amenities, the housing card is not wanted (held, it makes way).
        if self.medina_yields_to_the_amenities {
            let short = Self::medina_amenity_short_cities(g, pid);
            if short >= MEDINA_YIELDS_SHORT_CITIES {
                think!(self.journal(), Policies, Detail,
                       "Medina Quarter yields to the Amenities";
                       "medina-yields-to-the-amenities: {short} cities are short of Amenities; \
                        the slot goes back to the plan's own cards");
                return None;
            }
        }
        let card = crate::name!("medina_quarter");
        let held = g.players[pid].policies.contains(&card);
        if !held && !g.available_policies(pid).contains(&card) {
            return None;
        }
        let qualifying = Self::medina_quarter_qualifying_cities(g, pid);
        let bar = if held {
            MEDINA_QUARTER_STAY_CITIES
        } else {
            MEDINA_QUARTER_ENTER_CITIES
        };
        (qualifying >= bar).then_some(qualifying)
    }

    /// Whether the housing card may take `current`'s slot: an Economic card
    /// outside the spares. The deck's own protections (culture defence, the
    /// timed and window cards, wartime Economic Union) are applied by the
    /// caller beside it.
    pub(super) fn medina_quarter_may_displace(g: &Game, current: &str) -> bool {
        current != "medina_quarter"
            && g.rules
                .policies
                .get(current)
                .is_some_and(|spec| spec.slot == "economic")
            && !MEDINA_QUARTER_SPARES.contains(&current)
    }

    /// `medina-spares-the-lane-multipliers`: variant of
    /// [`Self::medina_quarter_may_displace`] that also protects core
    /// victory-lane multipliers and Amenity cards while the gene is on.
    pub(super) fn medina_quarter_may_displace_for(
        &self,
        g: &Game,
        pid: usize,
        current: &str,
    ) -> bool {
        // EXPERIMENT: by its coin the card takes the slot of a small Economic card alone.
        if g.players[pid].counters.contains_key("exp_medina")
            && self.plays_the_league_space_race(g, pid)
        {
            return [
                "urban_planning",
                "town_charters",
                "serfdom",
                "caravansaries",
                "colonization",
                "triangular_trade",
                "public_works",
            ]
            .contains(&current);
        }
        Self::medina_quarter_may_displace(g, current)
            && !(self.medina_spares_the_lane_multipliers
                && MEDINA_QUARTER_LANE_SPARES.contains(&current))
    }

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

    /// Orders displaceable cards weakest first: the lowest-ranked in
    /// `desired` (an unwanted card before any wanted one), then the older
    /// civic, then the name.
    pub(super) fn medina_quarter_weakest_first(g: &Game, desired: &[&str], cards: &mut [Name]) {
        let rank = |card: &str| {
            desired
                .iter()
                .position(|wanted| *wanted == card)
                .unwrap_or(usize::MAX)
        };
        let era = |card: &str| {
            g.rules
                .policies
                .get(card)
                .and_then(|policy| policy.civic.as_ref())
                .and_then(|civic| g.rules.civics.get(civic))
                .map_or(0, |civic| civic.era)
        };
        cards.sort_by_shared(|first, second| {
            rank(second.as_str())
                .cmp(&rank(first.as_str()))
                .then(era(first.as_str()).cmp(&era(second.as_str())))
                .then(first.cmp(second))
        });
    }
}

#[cfg(test)]
mod tests;
