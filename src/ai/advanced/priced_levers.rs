//! `price-*`: experiment levers that say what a stolen or a blocked rival
//! Settler is worth to our seat at most, before anybody writes the rule that
//! earns one.
//!
//! **Why.** The operator asked on 2026-12-26 for a seat that finds its
//! rivals, blocks their Settlers and holds their growth down. Every such rule
//! pays for what it does: a soldier that waits on a pass is not at home, and
//! a Settler taken from a rival opens a war with it. What a rule could win is
//! not known. In 1,200 simulated whole Deity games against the live RHAI
//! field (seeds 942000000..599, every victory on and Diplomatic off) the
//! seat took a rival's Settler in 6 and 54 games, and the rules that were
//! worth most in the study of the live list were those that kept the seat
//! from declaring (`unchosen-war-takes-the-first-peace` +5.9 points,
//! `declaration-needs-a-capture` +4.6;
//! `docs/gene_screens/studies/2026-12-26-deity-live-list.json`).
//!
//! So these genes hand the seat the outcome for nothing and the screen says
//! what the outcome is worth. A rule that has to earn it can win no more.
//!
//! - `price-free-settler`: a Settler appears in our capital on turn
//!   [`FREE_SETTLER_TURN`]. What the unit a steal brings home is worth.
//! - `price-neighbour-loses-a-settler`: the first Settler the nearest rival
//!   major holds from turn [`BLOCK_FROM_TURN`] on is removed. What the city
//!   a steal or a block costs the neighbour is worth to us.
//! - `price-neighbour-founds-nothing`: every Settler the nearest rival major
//!   holds on our turns [`BLOCK_FROM_TURN`] to [`BLOCK_THROUGH_TURN`] is
//!   removed. The most that blocking a neighbour's Settlers could do.
//!
//! - `price-free-builder`: a Builder appears in our capital on turn
//!   [`FREE_SETTLER_TURN`]. What a Builder taken in an early war is worth.
//! - `price-meets-every-rival`: on turn [`MEET_TURN`] our seat and every
//!   living major have met. What finding every rival early is worth, with
//!   the wars that a rival who knows us may then declare.
//!
//! - `price-explorers-keep-near-home`: before turn 50 our explorers aim at
//!   no fog farther than eight tiles from the Palace. This one is an order
//!   the seat could give. It prices our own early exploring: the villages
//!   and sites it finds against the rivals it meets, each of whom can
//!   declare war from the turn it knows us.
//!
//! - `price-rival-pads-disrupted`: on turn [`PADS_FROM_TURN`] and every
//!   [`PADS_EVERY`] turns after it, every standing Spaceport of a rival major
//!   is pillaged, which is all the engine's Disrupt Rocketry does
//!   (`Game::apply_spy_mission_effect`: a project stops with the district and
//!   keeps its Production). What delaying the rivals' launch is worth. In the
//!   pilot's 100 baseline games 17 were lost alive to a rival's Science
//!   victory on turns 161 to 192 with our seat at 14 to 19 of the 20
//!   Diplomatic points, and `science-threat-denial`'s row counters read a
//!   spy posting in three games and nothing else.
//! - `price-rival-pads-disrupted-often`: the same every
//!   [`PADS_EVERY_OFTEN`] turns, about what one Spy a pad could do if every
//!   mission succeeded.
//!
//! - `price-invaders-halved`: on the first turn our seat plays in a war a
//!   rival major opened on it, the half of that rival's land soldiers nearest
//!   our cities is removed. What destroying half of every invading army is
//!   worth: 36 of the pilot's 100 baseline games ended in elimination, and
//!   in 43 recorded Deity games against RHAI elimination was 3 of the 4
//!   losses with the Diplomatic Victory on and 19 of the 32 with it off.
//!
//! - `price-neighbour-conquered`: on turn [`CONQUEST_TURN`] every city of the
//!   major whose capital stands nearest ours falls to us and is kept as a
//!   conquest would leave it, so that rival is out of the game. No army of
//!   ours is spent and no war is declared: the most an early war of conquest
//!   could deliver, for nothing. Every lever before this one handed over
//!   something small (a Settler, a Builder, one city-state city).
//!
//! - `price-neighbour-three-cities`: the same for the three of its cities
//!   nearest our capital only, so the neighbour lives on. The smaller dose.
//!
//! - `price-neighbour-conquered-late`: the whole neighbour on turn
//!   [`LATE_CONQUEST_TURN`] instead. What waiting for the army costs.
//!
//! - `price-free-army`: on turn [`ARMY_TURN`] the soldiers of [`ARMY`] stand
//!   around our capital, ours, for nothing. What the seat does with an army
//!   it did not have to build: whether it holds, and whether it takes a city.
//!
//!   Its doses, each alone: `price-free-swordsmen` (the four Swordsmen),
//!   `price-free-shooters` (the four Archers and two Catapults),
//!   `price-free-archers` (three Archers, what a seat could pay for),
//!   `price-free-army-late` (the whole army on turn [`LATE_ARMY_TURN`]) and
//!   `price-free-army-at-war` (the whole army on the first turn our seat
//!   plays in a war a major opened on it: the same soldiers, no warning).
//!
//! - `army-floor-two-a-city`, `army-floor-three-a-city`: not levers but the
//!   paid twin of the free army, kept here beside it. From turn
//!   [`FLOOR_FROM`] to turn [`FLOOR_UNTIL`] the governor that fills our
//!   cities' queues holds its standing army at two, or three, soldiers a
//!   city instead of the genome's one, and pays for them out of the cities'
//!   own Production ([`AdvancedAi::opening_army_floor`]).
//!
//! - `three-archers-by-turn-forty`: the paid twin of `price-free-archers`,
//!   and the hook the floor above lacked (that governor counts heads, and
//!   our seat holds five with two cities by turn 27). From turn
//!   [`PAID_FROM`] the seat orders [`PAID_ARCHERS`] Archers of its own at the
//!   head of its most productive cities' queues, once a game
//!   ([`AdvancedAi::claim_the_paid_archers`]).
//!
//! - `price-war-on-the-neighbour`: on turn [`ARMY_TURN`] + 1 the seat
//!   declares war on the nearest major, as any seat may. With the army lever
//!   this is the test of feasibility: handed the army and the war, how many
//!   of the neighbour's cities does the seat take.
//!
//! - `price-city-state-joins`: on turn [`CITY_STATE_TURN`] the city-state
//!   city nearest our capital, if one stands within [`CITY_STATE_REACH`]
//!   tiles, falls to us and is kept as a conquest would leave it
//!   (`Game::priced_lever_takes_city`): the population a conquest costs, the
//!   city-state gone, the grievances of its elimination. What a perfect
//!   harvest of the near city-state is worth. The seat took no city in any of
//!   the pilot's 100 baseline games with `city-state-harvest` on its list,
//!   and a free Settler on turn 20 won 56 of 100 against 47.
//!
//! - `price-racers-charted`: from the turn a rival major we have met stands
//!   a Spaceport, on every [`CHART_EVERY`]th turn we see each of its cities
//!   and the ground [`CHART_RADIUS`] tiles around it
//!   (`Game::priced_lever_sees`). What perfect scouting of the space racers
//!   is worth to the Spies we already train: a Spy travels only to a city
//!   whose tile we have explored, and in 19 replayed games lost alive with
//!   the Diplomatic Victory on, 9 began no Disrupt Rocketry at all while the
//!   search named 5 to 14 of the leading racer's cities as never seen and
//!   went back to cities it had already searched.
//!
//! The nearest rival is the living major whose capital is nearest ours when
//! a lever is first pulled, and stays the same one.
//!
//! **Not play.** The levers reach into the board (`Game::spawn_unit`,
//! `Game::remove_unit`): no order in Civilization VI does that. They are off
//! by default, on no list, and act only for a seat the screen measures
//! (`Game::is_handicap_exempt`), so a rival chair that carried one would do
//! nothing. No real game may be played with one on.

use super::AdvancedAi;
use crate::game::Game;
use crate::shared_sort::SharedSort;

/// The turn the free Settler appears: our second city is founded at turn 17
/// at the median and the third at 27, and a Settler taken at a first meeting
/// would come home about now.
pub(super) const FREE_SETTLER_TURN: u32 = 20;

/// The turn of `price-meets-every-rival`. On `main` our seat has met two
/// rivals by turn 30 in most games and all five by turn 100 in under a third.
pub(super) const MEET_TURN: u32 = 30;

/// The first turn the neighbour's Settlers are removed. The Settlers a Deity
/// rival starts with have founded by then.
pub(super) const BLOCK_FROM_TURN: u32 = 15;

/// The last turn of `price-neighbour-founds-nothing`.
pub(super) const BLOCK_THROUGH_TURN: u32 = 60;

/// The turn the near city-state falls to us: a Classical army is the first
/// that takes a city, and the seat's third and fourth cities stand by now.
pub(super) const CITY_STATE_TURN: u32 = 50;
/// The turn the nearest rival's cities fall to us (`price-neighbour-conquered`).
pub(super) const CONQUEST_TURN: u32 = 60;
/// The same for `price-neighbour-conquered-late`.
pub(super) const LATE_CONQUEST_TURN: u32 = 100;
/// How many of the neighbour's cities `price-neighbour-three-cities` takes.
pub(super) const BORDER_CITIES: usize = 3;
/// The turn the free army stands (`price-free-army`); the war of
/// `price-war-on-the-neighbour` is declared on the turn after.
pub(super) const ARMY_TURN: u32 = 40;
/// The free army: what a seat that went for Iron Working and Mathematics
/// could field by then, had it built nothing else.
pub(super) const ARMY: [&str; 10] = [
    "swordsman",
    "swordsman",
    "swordsman",
    "swordsman",
    "archer",
    "archer",
    "archer",
    "archer",
    "catapult",
    "catapult",
];
/// The turn of `price-free-army-late`.
pub(super) const LATE_ARMY_TURN: u32 = 60;
/// The turns the paid army floor holds (`army-floor-two-a-city`,
/// `army-floor-three-a-city`): from the second city to past the median first
/// war.
pub(super) const FLOOR_FROM: u32 = 20;
pub(super) const FLOOR_UNTIL: u32 = 70;
/// The turn `three-archers-by-turn-forty` starts ordering, and how many.
pub(super) const PAID_FROM: u32 = 30;
pub(super) const PAID_ARCHERS: u32 = 3;
/// How far from our capital the free army may stand.
const ARMY_REACH: i32 = 3;

/// How far from our capital the city-state city may stand, in tiles: the
/// reach `raid-takes-the-lone-settler` uses for a prize near home.
pub(super) const CITY_STATE_REACH: i32 = 12;

/// The first turn the rivals' Spaceports are pillaged: the earliest rival
/// launch in the pilot's lost games was turn 161 and a first project takes
/// about thirty turns at the simulated rivals' cost.
pub(super) const PADS_FROM_TURN: u32 = 130;

/// Turns between two pulls of `price-rival-pads-disrupted`.
pub(super) const PADS_EVERY: u32 = 20;

/// Turns between two pulls of `price-rival-pads-disrupted-often`.
pub(super) const PADS_EVERY_OFTEN: u32 = 10;

/// Turns between two pulls of `price-racers-charted`.
pub(super) const CHART_EVERY: u32 = 5;

/// How far around a racer's city `price-racers-charted` sees: a district
/// stands within three tiles of its City Center.
pub(super) const CHART_RADIUS: i32 = 3;

/// What the levers have done in this game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pulled {
    /// The free Settler was given.
    settler_given: bool,
    /// The free Builder was given.
    builder_given: bool,
    /// Every rival was introduced.
    rivals_met: bool,
    /// The neighbour whose Settlers are removed, once chosen.
    neighbour: Option<usize>,
    /// How many of its Settlers were removed.
    pub(super) settlers_removed: u32,
    /// The last turn the rivals' Spaceports were pillaged.
    pads_pulled_on: Option<u32>,
    /// How many standing Spaceports were pillaged.
    pub(super) pads_disrupted: u32,
    /// The wars opened on us whose invaders were halved: the rival and the
    /// turn its war began.
    invasions_met: std::collections::BTreeSet<(usize, u32)>,
    /// How many invading soldiers were removed.
    pub(super) invaders_removed: u32,
    /// The near city-state was looked for, on its turn.
    city_state_tried: bool,
    /// The nearest rival's cities were taken, on their turn.
    conquest_tried: bool,
    /// The free army was handed over.
    army_given: bool,
    /// The Archers `three-archers-by-turn-forty` has ordered.
    paid_archers: u32,
    /// The war on the neighbour was declared, or could not be.
    war_tried: bool,
    /// The last turn the racers' cities were shown to us.
    charted_on: Option<u32>,
    /// How many racers' cities we had not explored were shown to us.
    pub(super) cities_charted: u32,
}

impl AdvancedAi {
    /// `price-explorers-keep-near-home`: an order the seat could give, not a
    /// reach into the board. See `BasicAi::explorers_keep_near_home`.
    pub fn enable_price_explorers_keep_near_home(&mut self) {
        self.base.explorers_keep_near_home = true;
    }

    pub fn disable_price_explorers_keep_near_home(&mut self) {
        self.base.explorers_keep_near_home = false;
    }

    /// Pull whichever levers are on, once a turn, before the seat plans.
    pub(super) fn pull_the_priced_levers(&mut self, g: &mut Game, pid: usize) {
        if !(self.price_free_settler
            || self.price_free_builder
            || self.price_meets_every_rival
            || self.price_neighbour_loses_a_settler
            || self.price_neighbour_founds_nothing
            || self.price_rival_pads_disrupted
            || self.price_rival_pads_disrupted_often
            || self.price_invaders_halved
            || self.price_city_state_joins
            || self.price_neighbour_conquered
            || self.price_neighbour_three_cities
            || self.price_neighbour_conquered_late
            || self.price_free_army
            || self.price_free_army_late
            || self.price_free_army_at_war
            || self.price_free_swordsmen
            || self.price_free_shooters
            || self.price_free_archers
            || self.price_war_on_the_neighbour
            || self.price_racers_charted)
            || !g.is_handicap_exempt(pid)
        {
            return;
        }
        self.disrupt_the_rival_pads(g, pid);
        self.halve_the_invaders(g, pid);
        self.chart_the_racers(g, pid);
        let Some(home) = capital_of(g, pid) else {
            return;
        };
        self.take_the_near_city_state(g, pid, home);
        self.conquer_the_neighbour(g, pid, home);
        self.field_the_free_army(g, pid, home);
        self.declare_on_the_neighbour(g, pid, home);
        if self.price_free_settler
            && !self.priced_levers.settler_given
            && g.turn >= FREE_SETTLER_TURN
        {
            g.spawn_unit("settler", pid, home);
            self.priced_levers.settler_given = true;
        }
        if self.price_free_builder
            && !self.priced_levers.builder_given
            && g.turn >= FREE_SETTLER_TURN
        {
            g.spawn_unit("builder", pid, home);
            self.priced_levers.builder_given = true;
        }
        if self.price_meets_every_rival && !self.priced_levers.rivals_met && g.turn >= MEET_TURN {
            for other in 0..g.players.len() {
                if other != pid && g.players[other].alive && g.players[other].is_major() {
                    g.record_contact(pid, other);
                }
            }
            self.priced_levers.rivals_met = true;
        }
        let one = self.price_neighbour_loses_a_settler && self.priced_levers.settlers_removed == 0;
        let all = self.price_neighbour_founds_nothing && g.turn <= BLOCK_THROUGH_TURN;
        if g.turn < BLOCK_FROM_TURN || !(one || all) {
            return;
        }
        if self.priced_levers.neighbour.is_none() {
            self.priced_levers.neighbour = nearest_major(g, pid, home);
        }
        let Some(neighbour) = self.priced_levers.neighbour else {
            return;
        };
        let held = g
            .units
            .iter()
            .filter(|(_, unit)| unit.owner == neighbour && unit.kind == "settler")
            .map(|(&uid, _)| uid);
        // All of them, or the one with the lowest id.
        let settlers: Vec<u32> = if all {
            held.collect()
        } else {
            held.min().into_iter().collect()
        };
        for uid in settlers {
            g.remove_unit(uid);
            self.priced_levers.settlers_removed += 1;
        }
    }

    /// `price-rival-pads-disrupted` and its faster twin: pillage every
    /// standing Spaceport of a rival major on the lever's turns.
    fn disrupt_the_rival_pads(&mut self, g: &mut Game, pid: usize) {
        let every = if self.price_rival_pads_disrupted_often {
            PADS_EVERY_OFTEN
        } else if self.price_rival_pads_disrupted {
            PADS_EVERY
        } else {
            return;
        };
        if g.turn < PADS_FROM_TURN
            || !(g.turn - PADS_FROM_TURN).is_multiple_of(every)
            || self.priced_levers.pads_pulled_on == Some(g.turn)
        {
            return;
        }
        self.priced_levers.pads_pulled_on = Some(g.turn);
        let pads: Vec<crate::Pos> = g
            .cities
            .values()
            .filter(|city| city.owner != pid && g.players[city.owner].is_major())
            .flat_map(|city| {
                city.districts
                    .iter()
                    .filter(|(district, _)| g.district_family(**district) == "spaceport")
                    .map(|(_, position)| *position)
            })
            .collect();
        let mut disrupted = 0;
        for pad in pads {
            if let Some(tile) = g.map.tiles.get_mut(&pad) {
                if !tile.pillaged && tile.district_foundation.is_none() {
                    tile.pillaged = true;
                    disrupted += 1;
                }
            }
        }
        self.priced_levers.pads_disrupted += disrupted;
        *g.players[pid]
            .counters
            .entry("price:pads_disrupted".to_string())
            .or_insert(0) += i64::from(disrupted);
    }

    /// `price-racers-charted`: on the lever's turns, show us every city of
    /// each met rival major that stands a Spaceport, and the ground around.
    fn chart_the_racers(&mut self, g: &mut Game, pid: usize) {
        if !self.price_racers_charted
            || !g.turn.is_multiple_of(CHART_EVERY)
            || self.priced_levers.charted_on == Some(g.turn)
        {
            return;
        }
        self.priced_levers.charted_on = Some(g.turn);
        let racers: std::collections::BTreeSet<usize> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.players[city.owner].is_major()
                    && g.has_met(pid, city.owner)
                    && city
                        .districts
                        .iter()
                        .any(|(district, _)| g.district_family(*district) == "spaceport")
            })
            .map(|city| city.owner)
            .collect();
        let cities: Vec<crate::Pos> = g
            .cities
            .values()
            .filter(|city| racers.contains(&city.owner))
            .map(|city| city.pos)
            .collect();
        let mut charted = 0;
        for city in cities {
            if !g.players[pid].explored.contains(&city) {
                charted += 1;
            }
            g.priced_lever_sees(pid, city, CHART_RADIUS);
        }
        self.priced_levers.cities_charted += charted;
        *g.players[pid]
            .counters
            .entry("price:cities_charted".to_string())
            .or_insert(0) += i64::from(charted);
    }

    /// `price-city-state-joins`: on its turn, the city-state city nearest
    /// `home` and within reach falls to us and is kept. Once a game.
    fn take_the_near_city_state(&mut self, g: &mut Game, pid: usize, home: crate::Pos) {
        if !self.price_city_state_joins
            || self.priced_levers.city_state_tried
            || g.turn < CITY_STATE_TURN
        {
            return;
        }
        self.priced_levers.city_state_tried = true;
        let near = g
            .cities
            .values()
            .filter(|city| g.players[city.owner].alive && g.players[city.owner].is_city_state())
            .map(|city| (g.wdist(home, city.pos), city.id))
            .filter(|(gap, _)| *gap <= CITY_STATE_REACH)
            .min();
        let Some((_, cid)) = near else {
            return;
        };
        if g.priced_lever_takes_city(cid, pid) {
            *g.players[pid]
                .counters
                .entry("price:city_states_taken".to_string())
                .or_insert(0) += 1;
        }
    }

    /// `price-neighbour-conquered`: on its turn every city of the major
    /// nearest `home` falls to us and is kept, its capital last. Once a game.
    fn conquer_the_neighbour(&mut self, g: &mut Game, pid: usize, home: crate::Pos) {
        let whole = (self.price_neighbour_conquered && g.turn >= CONQUEST_TURN)
            || (self.price_neighbour_conquered_late && g.turn >= LATE_CONQUEST_TURN);
        let border = self.price_neighbour_three_cities && g.turn >= CONQUEST_TURN;
        if self.priced_levers.conquest_tried || !(whole || border) {
            return;
        }
        self.priced_levers.conquest_tried = true;
        let Some(neighbour) = nearest_major(g, pid, home) else {
            return;
        };
        let capital = capital_of(g, neighbour);
        let mut cities: Vec<(bool, u32)> = if whole {
            g.cities
                .values()
                .filter(|city| city.owner == neighbour)
                .map(|city| (Some(city.pos) == capital, city.id))
                .collect()
        } else {
            // The border dose: its cities nearest our capital.
            let mut near: Vec<(i32, u32)> = g
                .cities
                .values()
                .filter(|city| city.owner == neighbour)
                .map(|city| (g.wdist(home, city.pos), city.id))
                .collect();
            near.sort();
            near.into_iter()
                .take(BORDER_CITIES)
                .map(|(_, cid)| (Some(g.cities[&cid].pos) == capital, cid))
                .collect()
        };
        cities.sort();
        let mut taken = 0;
        for (_, cid) in cities {
            if g.priced_lever_takes_city(cid, pid) {
                taken += 1;
            }
        }
        *g.players[pid]
            .counters
            .entry("price:neighbour_cities_taken".to_string())
            .or_insert(0) += taken;
    }

    /// `army-floor-two-a-city`, `army-floor-three-a-city`: the soldiers a
    /// city the delegated governor's standing army is lent inside the
    /// window, the larger when both are on. `None` outside it and with both
    /// off, so the governor keeps the genome's own floor.
    pub(super) fn opening_army_floor(&self, g: &Game) -> Option<f64> {
        if !(FLOOR_FROM..=FLOOR_UNTIL).contains(&g.turn) {
            return None;
        }
        if self.army_floor_three_a_city {
            Some(3.0)
        } else if self.army_floor_two_a_city {
            Some(2.0)
        } else {
            None
        }
    }

    /// `three-archers-by-turn-forty`: from turn [`PAID_FROM`] the seat
    /// orders [`PAID_ARCHERS`] Archers of its own, one a city, the most
    /// productive city first, at the head of the queue; the build it steps
    /// over keeps its place and its progress. A city already training a land
    /// soldier is passed over, and so is one that cannot train an Archer.
    pub(super) fn claim_the_paid_archers(&mut self, g: &mut Game, pid: usize) {
        if !self.three_archers_by_turn_forty
            || g.turn < PAID_FROM
            || self.priced_levers.paid_archers >= PAID_ARCHERS
        {
            return;
        }
        let item = crate::game::Item::Unit {
            unit: crate::name!("archer"),
        };
        let mut cities: Vec<(f64, u32)> = g
            .player_city_ids(pid)
            .iter()
            .map(|&cid| (g.city_yields(cid).production, cid))
            .collect();
        cities.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, cid) in cities {
            if self.priced_levers.paid_archers >= PAID_ARCHERS {
                break;
            }
            let training = g.cities[&cid].queue.first().is_some_and(|head| {
                matches!(head, crate::game::Item::Unit { unit }
                    | crate::game::Item::Formation { unit, .. }
                    if g.rules.units.get(unit).is_some_and(|spec| spec.class == "military"
                        && spec.domain.as_deref().is_none_or(|domain| domain == "land")))
            });
            if training || !g.can_produce(pid, cid, &item) {
                continue;
            }
            let order = crate::game::Action::Produce {
                city: cid,
                item: item.clone(),
            };
            if g.apply(pid, &order).is_ok() {
                self.priced_levers.paid_archers += 1;
                *g.players[pid]
                    .counters
                    .entry("price:paid_archers".to_string())
                    .or_insert(0) += 1;
            }
        }
    }

    /// `price-free-army`: on its turn the soldiers of [`ARMY`] stand on the
    /// free land nearest our capital. Once a game.
    fn field_the_free_army(&mut self, g: &mut Game, pid: usize, home: crate::Pos) {
        // The doses, largest first: the whole army, its Swordsmen, its shooters
        // and engines, three of its Archers.
        let whole =
            self.price_free_army || self.price_free_army_late || self.price_free_army_at_war;
        let roster: &[&str] = if whole {
            &ARMY
        } else if self.price_free_swordsmen {
            &ARMY[..4]
        } else if self.price_free_shooters {
            &ARMY[4..]
        } else if self.price_free_archers {
            &ARMY[4..7]
        } else {
            return;
        };
        // The whole army has three hours: turn 40, turn 60, or the first turn
        // our seat plays in a war a major opened on it.
        let due = if self.price_free_army {
            g.turn >= ARMY_TURN
        } else if self.price_free_army_late {
            g.turn >= LATE_ARMY_TURN
        } else if self.price_free_army_at_war {
            g.wars.values().any(|war| {
                war.defender == pid && war.ended.is_none() && g.players[war.aggressor].is_major()
            })
        } else {
            g.turn >= ARMY_TURN
        };
        if self.priced_levers.army_given || !due {
            return;
        }
        self.priced_levers.army_given = true;
        let mut ground: Vec<(i32, crate::Pos)> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                g.wdist(home, **pos) <= ARMY_REACH
                    && !g.rules.is_water(tile)
                    && tile.terrain != "mountain"
                    && g.city_at(**pos).is_none()
                    && g.units_at(**pos).is_empty()
            })
            .map(|(pos, _)| (g.wdist(home, *pos), *pos))
            .collect();
        ground.sort();
        let mut fielded = 0;
        for (kind, (_, pos)) in roster.iter().zip(ground) {
            g.spawn_unit(kind, pid, pos);
            fielded += 1;
        }
        *g.players[pid]
            .counters
            .entry("price:army_units".to_string())
            .or_insert(0) += fielded;
    }

    /// `price-war-on-the-neighbour`: the turn after the army's, the seat
    /// declares on the nearest major by the game's own action. Once a game.
    fn declare_on_the_neighbour(&mut self, g: &mut Game, pid: usize, home: crate::Pos) {
        if !self.price_war_on_the_neighbour || self.priced_levers.war_tried || g.turn <= ARMY_TURN {
            return;
        }
        self.priced_levers.war_tried = true;
        let Some(neighbour) = nearest_major(g, pid, home) else {
            return;
        };
        if g.is_at_war(pid, neighbour) {
            return;
        }
        if !g.has_met(pid, neighbour) {
            g.record_contact(pid, neighbour);
        }
        if g.apply(pid, &crate::game::Action::DeclareWar { player: neighbour })
            .is_ok()
        {
            let mode = std::env::var("CIVVIS_WAR").unwrap_or_default();
            if mode == "own" || mode == "campaign" {
                self.unchosen_war_declared.insert(neighbour, g.turn);
                self.unchosen_war_seen.insert(neighbour, true);
                self.fresh_war_peace_seen = std::mem::take(&mut self.fresh_war_peace_seen)
                    .into_iter()
                    .filter(|other| *other != neighbour)
                    .collect();
            }
            if mode == "campaign" {
                let lane = self
                    .active_victory_target(g)
                    .unwrap_or(super::VictoryTarget::Science);
                self.neighbour_campaign =
                    Some(super::lane_takes_the_weak_neighbour::NeighbourCampaign {
                        civ: g.players[neighbour].civ.to_string(),
                        since: g.turn,
                        cities: g.player_city_ids(neighbour).len(),
                        at_war: true,
                        lane,
                    });
                self.retarget_against(super::VictoryTarget::Domination, neighbour);
            }
            *g.players[pid]
                .counters
                .entry("price:wars_declared".to_string())
                .or_insert(0) += 1;
        }
    }

    /// `price-invaders-halved`: on the first turn our seat plays in a war a
    /// rival major opened on it, remove the half of that rival's land
    /// soldiers nearest our cities. Once a war.
    fn halve_the_invaders(&mut self, g: &mut Game, pid: usize) {
        if !self.price_invaders_halved {
            return;
        }
        let opened: Vec<(usize, u32)> = g
            .wars
            .values()
            .filter(|war| {
                war.defender == pid && war.ended.is_none() && g.players[war.aggressor].is_major()
            })
            .map(|war| (war.aggressor, war.started))
            .collect();
        let ours: Vec<crate::Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .collect();
        let mut removed = 0;
        for invasion in opened {
            if !self.priced_levers.invasions_met.insert(invasion) {
                continue;
            }
            let mut soldiers: Vec<(i32, u32)> = g
                .units
                .iter()
                .filter(|(_, unit)| {
                    let spec = &g.rules.units[unit.kind];
                    unit.owner == invasion.0
                        && spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                })
                .map(|(&uid, unit)| {
                    let gap = ours
                        .iter()
                        .map(|&city| g.wdist(unit.pos, city))
                        .min()
                        .unwrap_or(0);
                    (gap, uid)
                })
                .collect();
            soldiers.sort_unstable();
            for &(_, uid) in &soldiers[..soldiers.len() / 2] {
                g.remove_unit(uid);
                removed += 1;
            }
        }
        self.priced_levers.invaders_removed += removed;
        *g.players[pid]
            .counters
            .entry("price:invaders_removed".to_string())
            .or_insert(0) += i64::from(removed);
    }
}

/// Where `pid`'s capital stands, or its first city when it holds no capital.
fn capital_of(g: &Game, pid: usize) -> Option<crate::Pos> {
    g.cities
        .values()
        .filter(|city| city.owner == pid)
        .min_by_key(|city| (!city.is_capital, city.id))
        .map(|city| city.pos)
}

/// The living rival major whose capital is nearest `home`.
fn nearest_major(g: &Game, pid: usize, home: crate::Pos) -> Option<usize> {
    (0..g.players.len())
        .filter(|&other| other != pid && g.players[other].alive && g.players[other].is_major())
        .filter_map(|other| Some((g.wdist(home, capital_of(g, other)?), other)))
        .min()
        .map(|(_, other)| other)
}

#[cfg(test)]
mod tests;
