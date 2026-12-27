//! Gold and the production cards: four opt-in genes that decide WHICH of the
//! two currencies pays for an item. From the operator's heuristic
//! (2026-08-25):
//!
//! > production is most efficiently spent in combination with boosted
//! > production policy cards. money is flexible — a new city will always
//! > have low production but has access to the same money as anywhere else.
//! > somewhat optimal to spend money on things that can't be boosted by
//! > production policy cards and to spend money on new cities (that take a
//! > while to scale production) and on emergencies. money is also immediate
//! > — whereas production takes turns to build.
//!
//! ## What the controller did before
//!
//! The engine knows exactly what a slotted card is worth to a build:
//! [`Game::item_prod_mult`] returns the +% Production a city's queue head
//! earns from Agoge, Colonization, Ilkum, Maritime Industries, Maneuver,
//! Limes, Feudal Contract and the rest, and `process_city` applies it every
//! turn. **No controller ever read it** — `grep item_prod_mult src/ai` is
//! empty before this module. Both places that price an item against a city's
//! Production, `gold_purchase_score` and `production_value`, divide the
//! remaining cost by the RAW city yield. A Settler under Colonization
//! therefore looks half again slower to build than it is, which makes it a
//! BETTER Gold purchase in the scorer's eyes: the shipped purchaser is biased
//! toward buying exactly the items a card is already discounting, and the
//! governor is indifferent to the discount.
//!
//! The emergency purchase, `emergency_city_defense_purchase`, is gated on
//! `garrison_under_fire`, a live-bridge-only flag no native controller sets
//! (`BasicAi::besieged_city_item` says so in its own comment), so on a native
//! board a city can bleed to nothing beside a full treasury while the
//! purchaser runs its ordinary reserve arithmetic.
//!
//! ## The Gold and emergency genes
//!
//! 1. **`buy-what-cards-cannot-boost`** — the Gold purchase scorer prices the
//!    turns a build would take at the card-boosted rate, and scales the Gold
//!    price by the same multiplier: a Gold spent on a boosted item replaces
//!    less Production than the same Gold spent on an item no card touches.
//!    Boosted items lose purchase priority to unboosted ones; an item at
//!    multiplier 1 scores exactly as it did.
//! 2. **`build-what-cards-boost`** — the city production governor scales a
//!    positive item value by [`BUILD_BOOST_SHARE`] of the card's bonus (a +50%
//!    card is +25% value), capped at [`BUILD_BOOST_CAP`], so the queue leans
//!    toward what the slotted deck makes cheap. It only reorders: a value at
//!    or below zero is never raised.
//! 3. **`native-emergency-purchase`** — the emergency defence purchase fires
//!    on a native signal: a city that has lost health, was struck within the
//!    last [`EMERGENCY_RECENT_TURNS`] turns. The confirmed damage remains
//!    authoritative if the attacker has left the current board; it buys Walls
//!    if the city can raise them, otherwise the best land defender — the live
//!    doctrine's own choice — and it spends through the reserve exactly as
//!    the live path does.
//! 4. **`native-emergency-purchase-2`** — a narrower successor to version
//!    one. A host-confirmed hit in the current turn is enough on its own;
//!    damage from the preceding turn still requires a currently visible,
//!    at-war military unit whose legal attack envelope reaches the City
//!    Center. That keeps a same-frame siege hit actionable after its attacker
//!    leaves sight, while rejecting an older uncorroborated scar.
//!
//! ⚠ Version one asks for DAMAGE, not for a hostile in sight.
//! `besieged_city_item` records why: reacting to a single raider in range
//! "bought city count while COSTING score: walls and defenders displace the
//! buildings and districts score is actually made of". Version two preserves
//! that lesson by requiring either the host's same-frame strike fact or the
//! stronger fact that a visible attacker can legally strike the City Center
//! now, rather than treating mere proximity as proof.
//!
//! Each gene is byte-identical when off: every multiplier reads exactly 1.0
//! (and `x * 1.0`, `x / (p * 1.0)` are exact in IEEE arithmetic), and the
//! emergency branch is not consulted.
//!
//! ## The treasury genes (2026-08-26)
//!
//! The live King seat `civvis-20260826T164105Z` held 286 Gold at turn 36 on
//! +7 a turn and had bought nothing in 36 turns; the 130 live runs of the
//! three days before it banked 250–330 Gold by turn 50 and made 0–3 Gold
//! purchases in their first 100 turns. Not one `purchase` order reached the
//! host in the opening of any of them. The cause is the reserve in
//! `advanced_gold_spending`: `250 + 75` Gold per city under Expansion
//! (`300 + 75` under Diplomacy and Culture), and a purchase must leave the
//! whole of it behind — so with one city the seat needs 325 Gold *plus* the
//! price, and with five 625 plus the price, while a Settler costs 160 and a
//! Builder 100 at Online speed. The only Gold purchases in the whole census
//! were made under Recovery's `75 + 25`, and the journal wrote "above a
//! reserve of 150–175" on every one of them. `BasicAi::spend_gold`'s far
//! smaller `100 + 25` runs only while the four-build opening book is in play,
//! when the bank is still under 100.
//!
//! 5. **`treasury-at-work-2`** — the reserve is what an emergency costs plus
//!    what a deficit would drain before it can be corrected: the Gold price
//!    of the dearest land ranged unit some city can build now (the dearest
//!    land melee unit failing that, [`FALLBACK_DEFENDER_PRICE`] failing
//!    both) plus [`DEFICIT_COVER_TURNS`] turns of any recurring deficit.
//!    It scales with the
//!    era through the defender's price and with insolvency through the
//!    deficit; it does not scale with the number of cities, which is the
//!    number that made the shipped reserve unreachable. A treasury at work
//!    also stays solvent: a unit whose upkeep would take the recurring
//!    budget below zero is not bought (`unit_purchase_keeps_solvent`), so
//!    the open reserve cannot buy the empire into the bankruptcy the King
//!    autopsy of `civvis-20260826T112920Z` recorded from turn 85. And before
//!    the purchase argmax runs, one under-bought compounding asset is bought
//!    outright in
//!    the city producing the least: a Builder whenever the empire has none
//!    and there is tile work, otherwise a Monument for a city without one.
//!    One a turn, at the working reserve. This is
//!    `solvency-first-trade-slot`'s measured pattern — reserving ONE Trader
//!    priced +4.65 pp, reserving every slot −2.80 — applied to the two
//!    assets the argmax prices lowest against a Settler. Version one
//!    (`treasury-at-work`, the reserve alone) left the code on 2026-09-08
//!    with version two shipping on.
//!
//! Replayed over turns 16–52 of the live run above (`--serve --fresh-board`,
//! every other turn): the stock decider issues one purchase (a Scout at
//! t46); the reserve alone issued thirteen (Archers and Warriors for the
//! threatened cities, a Settler at t40, a Granary at t50) at a reserve of
//! 70 (Slinger) then 120 (Archer) Gold; version two sixteen, the Builder in
//! the weakest city first. A fresh-board replay cannot carry a purchase
//! forward, so those counts say the gene binds, not what a game spends.
//!
//! It is an exact no-op while off: the reserve helper returns the stock
//! value untouched and the ladder is not consulted.

pub(super) mod native_library_fund;

use super::{AdvancedAi, StrategicPlan, CITY_MAX_HP};
use crate::ai::BasicAi;
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::shared_sort::SharedSort;
use crate::think;

/// Share of a card's Production bonus the governor turns into item value: a
/// +50% card raises a positive value by 25%.
pub const BUILD_BOOST_SHARE: f64 = 0.5;
/// The most card bonus the governor prices. Limes and a Maritime Industries
/// Galley reach +100%; nothing is priced past a doubling.
pub const BUILD_BOOST_CAP: f64 = 1.0;
/// Version two only reacts while the damage is still fresh: this turn or the
/// immediately preceding turn. A longer-lived scar belongs to version one's
/// deliberately broader experiment.
pub const EMERGENCY_V2_FRESH_TURNS: u32 = 1;
/// `treasury-at-work-2`: turns of a recurring deficit the working reserve
/// keeps in the bank, so a purchase never turns a deficit into bankruptcy
/// before the deck or the army can be corrected.
pub const DEFICIT_COVER_TURNS: f64 = 10.0;
/// `treasury-at-work-2`: the Standard-speed Gold price of one emergency
/// defender when no city can name one — an Archer's 60 Production at the
/// shipped ×4 Gold purchase rate. Scaled by the game speed where it is used.
pub const FALLBACK_DEFENDER_PRICE: f64 = 240.0;
/// The Gold purchase rate per point of Production, the shipped
/// `GOLD_PURCHASE_MULTIPLIER` `unit_purchase_cost_for_formation` applies.
const GOLD_PER_PRODUCTION: f64 = 4.0;

/// The working reserve: one emergency defender at `defender` Gold plus
/// [`DEFICIT_COVER_TURNS`] turns of any recurring deficit in `gold_per_turn`.
pub fn working_treasury_reserve_from(defender: f64, gold_per_turn: f64) -> f64 {
    defender + DEFICIT_COVER_TURNS * (-gold_per_turn).max(0.0)
}

/// Whether a unit costing `maintenance` a turn leaves a recurring budget of
/// `gold_per_turn` at or above zero.
pub fn unit_purchase_keeps_solvent(gold_per_turn: f64, maintenance: f64) -> bool {
    maintenance <= 0.0 || gold_per_turn - maintenance >= 0.0
}

/// `upkeep-reserve`: turns of the empire's unit bill an upgrade pass leaves
/// in the treasury.
///
/// Both upgrade passes spent down to a flat 30 Gold at war. On live King
/// 2026-10-03T040354Z the army's bill was 130-220 Gold a turn, and a deck
/// that dropped Levée en Masse for one turn (a government change, a
/// re-ranked military slot) added 60-70 to it: upgrades took the treasury
/// from 155 to 30 at turn 179 and from 459 to 104 at turn 192, the swing
/// then ran it to zero at turns 180-186 and 207-213 (net -108 and -128 a
/// turn), and bankruptcy's Amenity penalty took 100-140 Science a turn while
/// Kongo flew to its Technology victory. One and a half turns of the bill
/// rides out a one-turn swing and most of a second.
pub const UPKEEP_RESERVE_TURNS: f64 = 1.5;

/// The treasury an upgrade pass keeps: `floor`, raised to
/// [`UPKEEP_RESERVE_TURNS`] turns of a unit bill of `unit_upkeep`.
pub fn upgrade_floor_from(floor: f64, unit_upkeep: f64) -> f64 {
    floor.max(UPKEEP_RESERVE_TURNS * unit_upkeep.max(0.0))
}

impl AdvancedAi {
    /// `build-what-cards-boost`: a positive governor value leans toward what
    /// the slotted deck makes cheap. Unchanged while the gene is off, and for
    /// any value at or below zero.
    pub(super) fn card_boosted_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        value: f64,
    ) -> f64 {
        if !self.build_what_cards_boost || value <= 0.0 {
            return value;
        }
        let bonus = (g.item_prod_mult(pid, cid, Some(item)) - 1.0).clamp(0.0, BUILD_BOOST_CAP);
        if bonus <= 0.0 {
            return value;
        }
        value * (1.0 + BUILD_BOOST_SHARE * bonus)
    }

    /// Whether either native emergency-purchase family member is armed.
    /// Individual versions remain mutually exclusive through their toggles,
    /// but the shared purchase and reserve paths deliberately ask this one
    /// family gate.
    pub(super) fn native_emergency_purchase_on(&self) -> bool {
        self.native_emergency_purchase_2
    }

    /// `native-emergency-purchase-2`: a damaged city is an emergency when
    /// the host just observed its health fall, or when a still-fresh native
    /// damage record agrees with a present, visible legal attacker. The
    /// same-frame host signal remains authoritative after a siege unit fires
    /// from fog and leaves sight; an older scar still needs corroboration.
    /// Reuse the battlefront's terrain- and movement-accurate envelope rather
    /// than approximating danger with a radius or peeking through fog.
    pub(super) fn native_city_emergency_2(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.native_emergency_purchase_2 {
            return false;
        }
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        if city.hp >= CITY_MAX_HP
            || city.last_attacked == 0
            || city.last_attacked > g.turn
            || g.turn - city.last_attacked > EMERGENCY_V2_FRESH_TURNS
        {
            return false;
        }
        if city.last_attacked == g.turn {
            return true;
        }
        let visible = g.player_vision_frame(pid);
        Self::imminent_city_attack(g, pid, cid, &visible)
    }

    /// The native emergency signal selected by the active family member.
    pub(super) fn native_city_emergency_on(&self, g: &Game, pid: usize, cid: u32) -> bool {
        self.native_city_emergency_2(g, pid, cid)
    }

    /// The emergency's answer for a bleeding city: Walls if the city can raise
    /// them, otherwise the best land defender. This is
    /// `BasicAi::besieged_city_item`'s own choice without its live gate.
    pub(super) fn native_emergency_item(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !self.native_city_emergency_on(g, pid, cid) {
            return None;
        }
        if let Some(wall) = g.next_wall(pid, cid) {
            return Some(wall);
        }
        self.base
            .best_military(g, pid, cid, Some(false))
            .map(|unit| Item::Unit {
                unit: Name::new(&unit),
            })
    }
}

impl AdvancedAi {
    /// `upkeep-reserve`: the treasury an upgrade pass keeps, never below
    /// [`UPKEEP_RESERVE_TURNS`] turns of the empire's unit bill (the host's
    /// own figure when it exports one). `stock` comes back unchanged while
    /// the gene is off.
    pub(super) fn upgrade_treasury_floor(&self, g: &Game, pid: usize, stock: f64) -> f64 {
        if !self.upkeep_reserve {
            return stock;
        }
        upgrade_floor_from(stock, g.unit_gold_maintenance(pid))
    }

    /// The treasury a discretionary Gold buy leaves: `stock`, raised by the
    /// upgrade bills the two genes below hold back.
    pub(super) fn purchase_upkeep_floor(&self, g: &Game, pid: usize, stock: f64) -> f64 {
        // `edge-unit-takes-the-soft-city`: the upgrade bill of the bodies
        // that upgrade into the edge unit is held back from every
        // discretionary buy while its window is open (and, with
        // `edge-unit-opens-from-the-start`, while the opening is live). Zero
        // (the floor unchanged) with the gene off. See
        // `advanced/edge_unit_takes_the_soft_city.rs`.
        // `capital-archers-before-the-surprise`: the Archer upgrade bills of
        // the Slingers at a watched, unwalled capital are held the same way.
        // Zero with the gene off. See
        // `advanced/capital_archers_before_the_surprise.rs`.
        let held = self
            .edge_upgrade_gold_held(g, pid)
            .max(self.capital_archers_gold_held(g, pid))
            .max(self.city_lift_upgrade_gold_held(g, pid))
            .max(self.standing_army_upgrade_gold_held(g, pid));
        if held > 0.0 {
            stock.max(held)
        } else {
            stock
        }
    }

    /// `treasury-at-work-2`: the reserve `advanced_gold_spending` keeps back,
    /// given the plan's stock reserve. Returns `stock` untouched while the
    /// gene is off.
    pub(super) fn working_treasury_reserve(&self, g: &Game, pid: usize, stock: f64) -> f64 {
        if !self.treasury_at_work_2 {
            return stock;
        }
        let defender = self
            .emergency_defender_price(g, pid)
            .unwrap_or_else(|| g.game_speed.scale(FALLBACK_DEFENDER_PRICE));
        working_treasury_reserve_from(defender, g.players[pid].gold_per_turn)
    }

    /// `treasury-at-work-2`: whether buying `item` leaves the recurring budget
    /// at or above zero. Always true while the gene is off, and for
    /// anything that is not a unit with upkeep.
    pub(super) fn treasury_purchase_stays_solvent(
        &self,
        g: &Game,
        pid: usize,
        item: &Item,
    ) -> bool {
        if !self.treasury_at_work_2 {
            return true;
        }
        let unit = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => unit,
            _ => return true,
        };
        let maintenance = g.rules.units.get(unit).map_or(0.0, |spec| spec.maintenance);
        unit_purchase_keeps_solvent(g.players[pid].gold_per_turn, maintenance)
    }

    /// `threatened-city-reserve`: the Gold an ordinary purchase must leave in
    /// the treasury while a city of ours is threatened (`plan.threatened_city`)
    /// or bleeding (`native_city_emergency_on`) — one emergency defender at
    /// today's price, [`FALLBACK_DEFENDER_PRICE`] when nothing military is
    /// unlocked. Exactly 0.0 while the gene is off and while no city is under
    /// threat, so both buyers keep their stock reserve then.
    pub(super) fn threatened_city_gold_floor(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> f64 {
        if !self.threatened_city_reserve {
            return 0.0;
        }
        let threatened = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| city.owner == pid)
            || g.player_city_ids(pid)
                .into_iter()
                .any(|cid| self.native_city_emergency_on(g, pid, cid));
        if !threatened {
            return 0.0;
        }
        self.emergency_defender_price(g, pid)
            .unwrap_or_else(|| g.game_speed.scale(FALLBACK_DEFENDER_PRICE))
    }

    /// The reserve `advanced_gold_spending` keeps, lifted to
    /// [`Self::threatened_city_gold_floor`]. `stock` unchanged while the gene
    /// is off.
    pub(super) fn reserve_for_the_threatened_city(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        stock: f64,
    ) -> f64 {
        stock.max(self.threatened_city_gold_floor(g, pid, plan))
    }

    /// The Gold price of the dearest land ranged unit some city of `pid` can
    /// build now, else the dearest land melee unit; `None` with no city or
    /// nothing military unlocked. Priced at the shipped ×4 rate on the
    /// speed-scaled Production cost, deliberately without the per-city
    /// purchase-slot rule: the reserve is for the city that will be
    /// attacked, not the one whose garrison stands on the centre today.
    pub(super) fn emergency_defender_price(&self, g: &Game, pid: usize) -> Option<f64> {
        let player = &g.players[pid];
        let mut defenders: Vec<(bool, f64, Item)> = g
            .rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            })
            // No city can build what the empire has not unlocked or has
            // outgrown, so those are neither priced nor asked about.
            .filter(|(_, spec)| {
                spec.tech.is_none_or(|tech| player.techs.contains(&tech))
                    && spec
                        .civic
                        .is_none_or(|civic| player.civics.contains(&civic))
                    && spec
                        .obsolete_tech
                        .is_none_or(|tech| !player.techs.contains(&tech))
            })
            .map(|(name, spec)| {
                let item = Item::Unit { unit: *name };
                let price = g.item_cost_for(pid, &item) * GOLD_PER_PRODUCTION;
                (spec.has_ranged_attack(), price, item)
            })
            .collect();
        // Whether a city can build it is the dear question, so the first yes
        // is the answer.
        defenders.sort_by_shared(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        let cities = g.player_city_ids(pid);
        defenders
            .into_iter()
            .find(|(_, _, item)| cities.iter().any(|cid| g.can_produce(pid, *cid, item)))
            .map(|(_, price, _)| price)
    }

    /// `treasury-at-work-2`: buy one under-bought compounding asset ahead of
    /// the purchase argmax — a Builder whenever the empire has none (on the
    /// map or at the head of a queue) and there is tile work, otherwise a
    /// Monument for a city that has none — in the city producing the least,
    /// leaving `reserve` in the bank. At most one purchase a turn; false when
    /// nothing qualifies or clears the reserve.
    pub(super) fn young_empire_purchase(&self, g: &mut Game, pid: usize, reserve: f64) -> bool {
        let bank = g.players[pid].gold;
        // The cities that can pay for `item`, the least Production first.
        let offers = |g: &Game, item: &Item, price: &dyn Fn(u32) -> Option<f64>| {
            let mut offers: Vec<(f64, u32, f64)> = g
                .player_city_ids(pid)
                .into_iter()
                .filter_map(|cid| Some((0.0, cid, price(cid)?)))
                .filter(|&(_, cid, price)| {
                    bank + f64::EPSILON >= reserve + price && !g.purchase_is_blocked(cid, item)
                })
                .collect();
            if offers.len() > 1 {
                let _memo = g.query_memo();
                for (production, cid, _) in &mut offers {
                    *production = g.city_yields(*cid).production;
                }
                offers.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            }
            offers
        };
        if self.counts(g, pid).builders == 0 && BasicAi::has_builder_work(g, pid) {
            let unit = crate::name!("builder");
            let price = |cid| g.unit_purchase_cost(pid, cid, "builder", "gold");
            for (_, city, price) in offers(g, &Item::Unit { unit }, &price) {
                let action = Action::Buy {
                    city,
                    unit,
                    formation: 0,
                    currency: "gold".to_string(),
                };
                if g.apply(pid, &action).is_err() {
                    continue;
                }
                if self.journal().wants(crate::reasoning::Level::Decision) {
                    let name = &g.cities[&city].name;
                    let left = g.players[pid].gold - reserve;
                    let placement = "in the city producing the least";
                    think!(self.journal(), Economy, Decision,
                        "Buying a builder for {name}, the empire having none";
                        "{price:.0} Gold {placement}; {left:.0} left \
                         above a working reserve of {reserve:.0}");
                }
                return true;
            }
        }
        // The Voidsingers raise their Obelisk in its place.
        let monument = crate::name!("monument");
        let voidsingers = g.players[pid].secret_society.as_deref() == Some("voidsingers");
        let building = if voidsingers {
            crate::name!("old_god_obelisk")
        } else {
            monument
        };
        let price = |cid| {
            let city = &g.cities[&cid];
            let has_one = city
                .buildings
                .iter()
                .any(|&owned| g.building_is_family(owned, monument));
            if has_one {
                return None;
            }
            g.building_purchase_cost(pid, cid, building.as_str(), "gold")
        };
        for (_, city, price) in offers(g, &Item::Building { building }, &price) {
            let action = Action::BuyBuilding {
                city,
                building,
                currency: "gold".to_string(),
            };
            if g.apply(pid, &action).is_err() {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let name = &g.cities[&city].name;
                let left = g.players[pid].gold - reserve;
                think!(self.journal(), Economy, Decision,
                    "Buying a monument for {name}";
                    "{price:.0} Gold for a city without one; {left:.0} left above a \
                     working reserve of {reserve:.0}");
            }
            return true;
        }
        if !self.surplus_gold_buys_housing_and_production_core {
            return false;
        }
        // `surplus-gold-buys-housing-and-production-core`: buy a Granary in a
        // calm housing-bound city, else a Water Mill in a calm river city,
        // weakest producer first, leaving `reserve` untouched.
        let granary = crate::name!("granary");
        let granary_price = |cid| {
            let city = &g.cities[&cid];
            let attacked = city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4;
            if attacked
                || (city.pop as f64) + 1.0 < g.city_housing(city)
                || city
                    .buildings
                    .iter()
                    .any(|&owned| g.building_is_family(owned, granary))
            {
                return None;
            }
            g.building_purchase_cost(pid, cid, "granary", "gold")
        };
        for (_, city, price) in offers(g, &Item::Building { building: granary }, &granary_price) {
            let action = Action::BuyBuilding {
                city,
                building: granary,
                currency: "gold".to_string(),
            };
            if g.apply(pid, &action).is_err() {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let name = &g.cities[&city].name;
                let left = g.players[pid].gold - reserve;
                think!(self.journal(), Economy, Decision,
                    "Buying a granary for {name}";
                    "surplus-gold-buys-housing-and-production-core: {price:.0} Gold for a \
                     housing-bound city; {left:.0} left above a working reserve of {reserve:.0}");
            }
            return true;
        }
        let water_mill = crate::name!("water_mill");
        let water_mill_price = |cid| {
            let city = &g.cities[&cid];
            let attacked = city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4;
            if attacked
                || city
                    .buildings
                    .iter()
                    .any(|&owned| g.building_is_family(owned, water_mill))
            {
                return None;
            }
            g.building_purchase_cost(pid, cid, "water_mill", "gold")
        };
        for (_, city, price) in offers(
            g,
            &Item::Building {
                building: water_mill,
            },
            &water_mill_price,
        ) {
            let action = Action::BuyBuilding {
                city,
                building: water_mill,
                currency: "gold".to_string(),
            };
            if g.apply(pid, &action).is_err() {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let name = &g.cities[&city].name;
                let left = g.players[pid].gold - reserve;
                think!(self.journal(), Economy, Decision,
                    "Buying a water mill for {name}";
                    "surplus-gold-buys-housing-and-production-core: {price:.0} Gold for a \
                     river city; {left:.0} left above a working reserve of {reserve:.0}");
            }
            return true;
        }
        false
    }
}
