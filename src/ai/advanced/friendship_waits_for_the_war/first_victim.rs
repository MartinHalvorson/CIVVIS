//! Experiment: one victim at a time. SiegeTheDay names the neighbour it will
//! conquer, signs nothing with it, arms against it and marches once it has the
//! edge; everybody else is a friend. Numbers come from `CIVVIS_X_FIRST` while
//! they are being chosen, such as `edge=1.3,reach=10,army=4,from=20,last=250`.

use super::*;
use std::sync::OnceLock;

/// The neighbour this seat is conquering.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::ai::advanced) struct Victim {
    pub(in crate::ai::advanced) rival: usize,
    /// The turn it was named, its war began or it last lost a city.
    since: u32,
    at_war: bool,
    cities: usize,
    /// The neighbour it turns to afterwards, while this war is on.
    after: Option<usize>,
}

/// The numbers under test.
struct Terms {
    /// Our power over theirs from which the seat goes to war.
    edge: f64,
    /// Tiles between the nearest two cities.
    reach: i32,
    /// Soldiers wanted over the ordinary target while arming.
    army: usize,
    /// The turns a victim may be named on.
    from: u32,
    last: u32,
    /// Turns without a war, or another city, after which it is let go.
    patience: u32,
    /// Cities the seat holds before it arms.
    cities: usize,
    fist: crate::ai::advanced::siege_train::FistTerms,
    /// Soldiers its cities train ahead of other work once a victim is named.
    train: usize,
    /// Whether research goes for their weapons first.
    tech: bool,
    /// Technologies short of the Bomber from which research goes straight for
    /// it, and the first turn it may.
    air: usize,
    air_from: u32,
    /// Aluminum it buys from players at peace until this much is banked.
    buy: f64,
    /// Turns of fuel a banked Bomber must have for the wing to count on it.
    bank: f64,
    /// Whether a war at peace waits for the Bombers.
    waits: bool,
    /// Turns between two victims.
    rest: u32,
    /// Whether the next victim gets no new pact while this war is on.
    next: bool,
    /// The turn before which it does not give conquest up.
    stay: u32,
    /// Whether the wing outlives an empty treasury.
    pay: bool,
    /// The share its science grows by in a turn, for when the Bomber lands.
    grow: f64,
    /// Airfields it raises before the Bomber is known.
    fields: usize,
    /// What a city-state's Aluminum adds to an envoy there; over 0, it also
    /// buys and settles deposits before an airfield is under way.
    ore: f64,
    /// Whether a war is aimed at cities its Bombers reach.
    near: bool,
    /// Whether the victim is still taken once the seat plays for another
    /// victory than Domination.
    lane: bool,
    /// Whether the empire goes on with its own victory while the army fights.
    calm: bool,
    /// Whether it signs no peace with the victim while it can still take it.
    hold: bool,
    /// Whether Bombers in reach count as what breaks the walls when the army
    /// weighs its declaration.
    open: bool,
    /// Warships with guns that go for a city from the sea; 0 turns that off.
    fleet: usize,
}

fn terms() -> Option<&'static Terms> {
    static TERMS: OnceLock<Option<Terms>> = OnceLock::new();
    TERMS
        .get_or_init(|| {
            let text = std::env::var("CIVVIS_X_FIRST").ok()?;
            let of = |key: &str, otherwise: f64| {
                text.split(',')
                    .filter_map(|part| part.split_once('='))
                    .find(|(name, _)| *name == key)
                    .map_or(otherwise, |(_, value)| value.parse().unwrap())
            };
            Some(Terms {
                edge: of("edge", 1.3),
                reach: of("reach", 10.0) as i32,
                army: of("army", 4.0) as usize,
                from: of("from", 20.0) as u32,
                last: of("last", 250.0) as u32,
                patience: of("patience", 40.0) as u32,
                cities: of("cities", 2.0) as usize,
                fist: crate::ai::advanced::siege_train::FistTerms {
                    bodies: of("fist", 0.0) as usize,
                    local: of("local", 1.3),
                    surprise: of("surprise", 1.0) > 0.0,
                    patience: of("press", 12.0) as u32,
                    wing: of("wing", 0.0) as usize,
                    storm: of("storm", 0.0) > 0.0,
                    column: of("column", 0.0) > 0.0,
                    assault: of("assault", 0.0) as usize,
                },
                train: of("train", 0.0) as usize,
                tech: of("tech", 1.0) > 0.0,
                air: of("air", 0.0) as usize,
                air_from: of("airfrom", 50.0) as u32,
                buy: of("buy", 0.0),
                bank: of("bank", 0.0),
                waits: of("waits", 0.0) > 0.0,
                rest: of("rest", 10.0) as u32,
                next: of("next", 0.0) > 0.0,
                stay: of("stay", 0.0) as u32,
                pay: of("pay", 0.0) > 0.0,
                grow: of("grow", 0.0),
                fields: of("fields", 1.0) as usize,
                ore: of("ore", 0.0),
                near: of("near", 0.0) > 0.0,
                lane: of("lane", 0.0) > 0.0,
                calm: of("calm", 0.0) > 0.0,
                hold: of("hold", 0.0) > 0.0,
                open: of("open", 0.0) > 0.0,
                fleet: of("fleet", 0.0) as usize,
            })
        })
        .as_ref()
}

impl AdvancedAi {
    fn plays_first_victim(&self, g: &Game) -> Option<&'static Terms> {
        terms().filter(|terms| {
            self.plans_wars_around_pacts
                && (terms.lane || self.active_victory_target(g) == Some(VictoryTarget::Domination))
        })
    }

    /// Whether it keeps to conquest this turn whatever else is open.
    pub(in crate::ai::advanced) fn conquest_stays(&self, g: &Game) -> bool {
        self.plays_first_victim(g).is_some_and(|terms| g.turn < terms.stay)
    }

    pub(in crate::ai::advanced) fn fleet_wanted(&self, g: &Game) -> usize {
        self.plays_first_victim(g).map_or(0, |terms| terms.fleet)
    }

    /// Whether the Bombers open the walls of a city at `pos`.
    pub(in crate::ai::advanced) fn the_wing_opens(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        self.plays_first_victim(g)
            .is_some_and(|terms| terms.open && Self::fist_wing(g, pid).len() >= terms.fist.wing.max(1))
            && Self::air_surge_in_range(g, pid, pos)
    }

    /// Whether the war on the victim goes on: its Bombers fly, its army is no
    /// weaker, and the victim still has a city.
    pub(in crate::ai::advanced) fn the_victim_is_still_taken(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.plays_first_victim(g).is_some_and(|terms| {
            (terms.fleet > 0 && self.the_armada_fights(g, pid, rival)) || terms.hold
                && self.is_the_victim(rival)
                && g.is_at_war(pid, rival)
                && !g.player_city_ids(rival).is_empty()
                && Self::fist_wing(g, pid).len() >= terms.fist.wing.max(1)
                && g.military_power(pid) >= 0.8 * g.military_power(rival)
        })
    }

    /// Whether the war on the victim changes the empire's posture.
    pub(in crate::ai::advanced) fn the_empire_goes_to_war(&self, g: &Game, pid: usize) -> bool {
        self.victim_to_march_on(g, pid).is_some()
            && !(self.plays_first_victim(g).is_some_and(|terms| terms.calm)
                && self.active_victory_target(g) != Some(VictoryTarget::Domination))
    }

    /// Runs once a turn, before the plan is made.
    pub(in crate::ai::advanced) fn name_the_victim(&mut self, g: &Game, pid: usize) {
        let Some(terms) = self.plays_first_victim(g) else {
            self.victim = None;
            return;
        };
        if let Some(mut victim) = self.victim.take() {
            let cities = g.player_city_ids(victim.rival).len();
            let at_war = g.is_at_war(pid, victim.rival);
            if cities < victim.cities || at_war != victim.at_war {
                victim.since = g.turn;
            }
            victim.cities = cities;
            victim.at_war = at_war;
            let over = !g.players[victim.rival].alive
                || cities == 0
                || g.turn.saturating_sub(victim.since) > terms.patience;
            if !over {
                victim.after = (terms.next && at_war)
                    .then(|| self.nearest_prey(g, pid, terms, Some(victim.rival)))
                    .flatten();
                self.victim = Some(victim);
                return;
            }
            think!(self.journal(), Strategy, Strategy,
                   "Done with {}", g.players[victim.rival].civ;
                   "first-victim: {cities} cities left, {} turns since the last change",
                   g.turn.saturating_sub(victim.since));
            self.victim_rests_until = g.turn + terms.rest;
        }
        if g.turn < terms.from.max(self.victim_rests_until) || g.turn > terms.last {
            return;
        }
        let Some(rival) = self.nearest_prey(g, pid, terms, None) else { return };
        think!(self.journal(), Strategy, Strategy,
               "{} is the next to conquer", g.players[rival].civ;
               "first-victim: {} tiles away, power {:.0} against our {:.0}",
               Self::tiles_between(g, pid, rival), self.steady_rival_power(g, rival),
               g.military_power(pid));
        self.victim = Some(Victim {
            rival,
            since: g.turn,
            at_war: g.is_at_war(pid, rival),
            cities: g.player_city_ids(rival).len(),
            after: None,
        });
    }

    /// The neighbour that is nearest and weakest: whoever attacks it, first.
    fn nearest_prey(&self, g: &Game, pid: usize, terms: &Terms, not: Option<usize>) -> Option<usize> {
        let attacker = (0..g.players.len()).find(|&id| {
            id != pid && Some(id) != not && g.players[id].alive && g.players[id].is_major() && g.is_at_war(pid, id)
        });
        let mut best: Option<(f64, usize)> = None;
        let by_sea = (terms.fleet > 0).then(|| self.rivals_on_our_sea(g, pid));
        for rival in self.order_of_wars(g, pid) {
            if Some(rival) == not || attacker.is_some_and(|enemy| enemy != rival) {
                continue;
            }
            let tiles = Self::tiles_between(g, pid, rival);
            let reached = match &by_sea {
                Some(rivals) => rivals.contains(&rival),
                None => tiles <= terms.reach && self.rival_reachable_by_land(g, pid, rival),
            };
            if !reached {
                continue;
            }
            let value = f64::from(tiles) + self.steady_rival_power(g, rival) / 25.0;
            if best.is_none_or(|(least, _)| value < least) {
                best = Some((value, rival));
            }
        }
        best.map(|(_, rival)| rival)
    }

    /// Whether `other` is the neighbour it is conquering: it signs nothing with it.
    pub(super) fn is_the_victim(&self, other: usize) -> bool {
        self.victim.as_ref().is_some_and(|victim| victim.rival == other || victim.after == Some(other))
    }

    pub(in crate::ai::advanced) fn fist_terms(
        &self,
        g: &Game,
    ) -> Option<crate::ai::advanced::siege_train::FistTerms> {
        self.plays_first_victim(g)
            .map(|terms| terms.fist)
            .filter(|fist| fist.bodies > 0)
    }

    /// The victim, once the army can go: at war with it, or out of every pact
    /// with the edge in hand.
    pub(in crate::ai::advanced) fn victim_to_march_on(&self, g: &Game, pid: usize) -> Option<usize> {
        let terms = self.plays_first_victim(g)?;
        let rival = self.victim.as_ref()?.rival;
        let ready = g.is_at_war(pid, rival)
            || self.campaign_target_legal(g, pid, rival)
                && g.military_power(pid) >= terms.edge * self.steady_rival_power(g, rival)
                && (!terms.waits || Self::fist_wing(g, pid).len() >= terms.fist.wing.max(1));
        ready.then_some(rival)
    }

    /// The soldiers it wants while it arms and fights, over `ordinary`.
    pub(in crate::ai::advanced) fn army_for_the_victim(
        &self,
        g: &Game,
        pid: usize,
        ordinary: usize,
    ) -> usize {
        match (self.plays_first_victim(g), &self.victim) {
            (Some(terms), Some(_)) if g.player_city_ids(pid).len() >= terms.cities => {
                ordinary + terms.army
            }
            _ => ordinary,
        }
    }

    /// How many technologies short of the Bomber the beeline may open.
    pub(in crate::ai::advanced) fn bomber_horizon(&self, g: &Game, ordinary: usize) -> usize {
        self.plays_first_victim(g)
            .filter(|terms| terms.air > 0 && g.turn >= terms.air_from)
            .map_or(ordinary, |terms| terms.air)
    }

    /// The turns `cost` takes at `science` a turn, where that grows.
    pub(in crate::ai::advanced) fn turns_to_research(&self, g: &Game, cost: f64, science: f64) -> f64 {
        let level = cost / science;
        match self.plays_first_victim(g).map(|terms| terms.grow) {
            Some(grow) if grow > 0.0 => (1.0 + level * grow).ln() / grow,
            _ => level,
        }
    }

    /// Airfields wanted before the Bomber is known; one is enough after that.
    pub(in crate::ai::advanced) fn airfields_wanted(&self, g: &Game, pid: usize) -> usize {
        let fields = self.plays_first_victim(g).map_or(1, |terms| terms.fields.max(1));
        if Self::air_surge_missing_techs(g, pid) == 0 { 1 } else { fields }
    }

    /// Queues the surge may claim in one turn.
    pub(in crate::ai::advanced) fn surge_claims_a_turn(&self, g: &Game) -> usize {
        self.plays_first_victim(g).map_or(1, |terms| terms.fields.max(1))
    }

    /// Whether the objective in a war is one of the cities its Bombers reach.
    pub(in crate::ai::advanced) fn aims_within_the_wing(&self, g: &Game, pid: usize) -> bool {
        self.plays_first_victim(g).is_some_and(|terms| terms.near) && Self::fist_wing(g, pid).len() >= 2
    }

    /// Whether it claims Aluminum from the turn it can see it.
    pub(in crate::ai::advanced) fn seeks_ore(&self, g: &Game) -> bool {
        self.plays_first_victim(g).is_some_and(|terms| terms.ore > 0.0)
    }

    /// What the Aluminum of city-state `minor` is worth to the next envoy there,
    /// `needed` short of its Suzerain. Zero once the seat holds it safely, or
    /// while it has Aluminum from elsewhere.
    pub(in crate::ai::advanced) fn ore_of_the_city_state(&self, g: &Game, pid: usize, minor: usize, needed: i64) -> i64 {
        let Some(terms) = self.plays_first_victim(g).filter(|terms| terms.ore > 0.0) else { return 0 };
        let metal = crate::name!("aluminum");
        if !g.resource_visible_to(pid, "aluminum") {
            return 0;
        }
        let ours = g.suzerain_of(minor) == Some(pid);
        if !ours && g.strategic_resource_rate(pid, "aluminum") > 0.0 {
            return 0;
        }
        let mined = (g.player_city_ids(minor).into_iter())
            .flat_map(|cid| g.cities[&cid].owned_tiles.iter())
            .filter(|pos| g.players[pid].explored.contains(pos))
            .filter_map(|pos| g.map.get(*pos))
            .any(|tile| tile.resource == Some(metal) && tile.improvement.is_some() && !tile.pillaged);
        if mined { terms.ore as i64 / needed.max(1) } else { 0 }
    }

    /// Whether the seat sells and slims down before its treasury is empty.
    pub(in crate::ai::advanced) fn wing_is_paid_first(&self, g: &Game, pid: usize) -> bool {
        self.plays_first_victim(g).is_some_and(|terms| terms.pay) && !Self::bombers_of(g, pid).is_empty()
    }

    fn bombers_of(g: &Game, pid: usize) -> Vec<u32> {
        (g.player_unit_ids(pid).into_iter())
            .filter(|uid| Self::air_surge_is_bomber(g, g.units[uid].kind))
            .collect()
    }

    /// An empty treasury drops the newest unit, which is the Bomber just
    /// trained. So the weakest soldiers for their upkeep go before it does.
    pub(in crate::ai::advanced) fn soldiers_go_before_the_wing(&self, g: &mut Game, pid: usize) {
        if !self.wing_is_paid_first(g, pid) || !g.host_observed.is_empty() {
            return;
        }
        let mut short = -9.0 - g.players[pid].gold - g.players[pid].gold_per_turn;
        let discount = g.unit_maintenance_discount(pid);
        let mut spare: Vec<(f64, u32, f64)> = (g.player_unit_ids(pid).into_iter())
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let upkeep = Game::upkeep_after(Game::formation_upkeep(spec, unit.formation), discount);
                let soldier = spec.class == "military" && spec.domain.as_deref() != Some("air");
                let alone = g.city_at(unit.pos).is_some() && g.unit_ids_at(unit.pos).len() < 2;
                (soldier && !alone && upkeep > 0.0 && g.unit_can_be_disbanded(uid)).then(|| {
                    let strength = spec.strength.max(spec.ranged_attack_strength());
                    (strength / upkeep, uid, upkeep)
                })
            })
            .collect();
        spare.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, uid, upkeep) in spare.into_iter().take(4) {
            if short <= 0.0 {
                return;
            }
            let kind = g.units[&uid].kind;
            if g.apply(pid, &Action::DisbandUnit { unit: uid }).is_ok() {
                short -= upkeep;
                think!(self.journal(), Military, Decision,
                       "Disbanding a {} so that the Bombers stay", crate::reasoning::plain(kind.as_str());
                       "first-victim: an empty treasury would drop the newest unit");
            }
        }
    }

    /// The wing its bank can train and fly for `bank` turns, when that is
    /// larger than the one its mines sustain.
    pub(in crate::ai::advanced) fn wing_on_the_bank(&self, g: &Game, pid: usize, goal: usize) -> usize {
        let Some(terms) = self.plays_first_victim(g).filter(|terms| terms.bank > 0.0) else { return goal };
        let Some(spec) = Self::air_surge_bomber(g, pid).map(|bomber| &g.rules.units[bomber]) else { return goal };
        let Some(metal) = spec.requires_resource else { return goal };
        let flying = (g.player_unit_ids(pid).into_iter())
            .filter(|uid| Self::air_surge_is_bomber(g, g.units[uid].kind))
            .count();
        let fuel = spec.resource_maintenance * terms.bank;
        let spare = g.strategic_stockpile(pid, metal) - flying as f64 * fuel;
        let more = (spare / (spec.resource_cost + fuel)).floor().max(0.0) as usize;
        goal.max((flying + more).min(8))
    }

    /// Buys Aluminum for the wing from whoever sells it at peace, from the
    /// turn the Bomber is at most two technologies away.
    pub(in crate::ai::advanced) fn buy_the_wing_its_metal(&mut self, g: &mut Game, pid: usize) {
        let Some(terms) = self.plays_first_victim(g).filter(|terms| terms.buy > 0.0) else { return };
        if !g.host_observed.is_empty() || Self::air_surge_missing_techs(g, pid) > 2 {
            return;
        }
        let metal = crate::name!("aluminum");
        for _ in 0..3 {
            if g.strategic_stockpile(pid, metal) >= terms.buy {
                return;
            }
            let price = |deal: &crate::game::QuickDeal| deal.offer.gold + 25.0 * deal.offer.gold_per_turn;
            let best = (g.quick_deals(pid).into_iter())
                .filter(|deal| deal.direction == "buy" && deal.category == "strategic" && deal.item == "aluminum")
                .min_by(|a, b| price(a).total_cmp(&price(b)).then(a.partner.cmp(&b.partner)));
            let Some(deal) = best else { return };
            let (partner, paid) = (deal.partner, price(&deal));
            let (gold, income) = (g.players[pid].gold, g.players[pid].gold_per_turn);
            if terms.pay && gold - deal.offer.gold + 10.0 * (income - deal.offer.gold_per_turn) < 0.0 {
                return;
            }
            if !self.base.close_quick_deal(g, pid, deal) {
                return;
            }
            think!(self.journal(), Economy, Decision,
                   "Buying Aluminum from {}", g.players[partner].civ;
                   "first-victim: {paid:.0} Gold; {:.0} banked for the wing", g.strategic_stockpile(pid, metal));
        }
    }

    /// The next weapon the army lacks, in the order it pays.
    pub(in crate::ai::advanced) fn victim_research_goal(&self, g: &Game, pid: usize) -> Option<Name> {
        self.plays_first_victim(g).filter(|terms| terms.train > 0 && terms.tech)?;
        self.victim.as_ref()?;
        let known = &g.players[pid].techs;
        let iron = || {
            let seen = |city: &u32| {
                (g.wdisk(g.cities[city].pos, 3).into_iter())
                    .filter_map(|pos| g.map.get(pos))
                    .any(|tile| tile.resource == Some(crate::name!("iron")))
            };
            g.player_city_ids(pid).iter().any(seen)
        };
        [
            (crate::name!("archery"), true),
            (crate::name!("masonry"), true),
            (crate::name!("bronze_working"), true),
            (crate::name!("iron_working"), known.contains(&crate::name!("bronze_working")) && iron()),
        ]
        .into_iter()
        .find(|(tech, wanted)| *wanted && !known.contains(tech))
        .map(|(tech, _)| tech)
    }

    /// Its cities train the army: a ram, then shooters and melee in turn, in
    /// an idle queue and, past the opening book, ahead of work that can wait.
    pub(in crate::ai::advanced) fn arm_for_the_victim(&mut self, g: &mut Game, pid: usize, ahead: bool) {
        let Some(terms) = self.plays_first_victim(g).filter(|terms| terms.train > 0) else { return };
        let Some(victim) = self.victim.as_ref().map(|victim| victim.rival) else { return };
        let mut cities = g.player_city_ids(pid);
        if cities.len() < terms.cities {
            return;
        }
        let near = |g: &Game, cid: u32| {
            let here = g.cities[&cid].pos;
            (g.player_city_ids(victim).iter()).map(|theirs| g.wdist(here, g.cities[theirs].pos)).min()
        };
        cities.sort_by_key_shared(|cid| (near(g, *cid), *cid));
        for cid in cities {
            let head = g.cities[&cid].queue.first().cloned();
            let free = match &head {
                None => true,
                Some(Item::Unit { unit }) if g.rules.units[*unit].class == "military" => continue,
                Some(item) => ahead && Self::victim_army_may_displace(g, pid, cid, item),
            };
            if !free {
                continue;
            }
            let (mut shooters, mut melee, mut rams) = (0, 0, 0);
            let mut count = |kind: Name| {
                let spec = &g.rules.units[kind];
                if matches!(kind.as_str(), "battering_ram" | "siege_tower") {
                    rams += 1;
                } else if spec.class != "military" || matches!(spec.domain.as_deref(), Some("sea" | "air")) || spec.promotion_class == "recon" {
                } else if spec.has_ranged_attack() {
                    shooters += 1;
                } else {
                    melee += 1;
                }
            };
            for uid in g.player_unit_ids(pid) {
                count(g.units[&uid].kind);
            }
            for city in g.player_city_ids(pid) {
                if let Some(Item::Unit { unit }) = g.cities[&city].queue.first() {
                    count(*unit);
                }
            }
            if shooters + melee >= terms.train && rams > 0 {
                return;
            }
            let wants_ram = rams == 0 && shooters + melee >= terms.train / 2;
            let catalog = Self::player_unit_catalog(g, pid);
            let best = (catalog.into_iter())
                .filter_map(|kind| {
                    let spec = &g.rules.units[kind];
                    if kind == crate::name!("battering_ram") {
                        return wants_ram.then_some((1000.0, kind));
                    }
                    if spec.class != "military"
                        || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        || spec.promotion_class == "recon"
                        || shooters + melee >= terms.train
                    {
                        return None;
                    }
                    let shoots = spec.has_ranged_attack();
                    let power = if shoots { spec.ranged_strength.max(spec.strength) } else { spec.strength };
                    let short = shoots == (shooters <= melee);
                    // A ram opens the walls to foot soldiers only.
                    let foot = matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry");
                    let power = if foot { power + 8.0 } else { power };
                    Some((power + if short { 100.0 } else { 0.0 }, kind))
                })
                .filter(|(_, kind)| g.can_produce(pid, cid, &Item::Unit { unit: *kind }))
                .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, unit)) = best else { continue };
            let item = Item::Unit { unit };
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Military, Decision,
                       "{} trains a {unit} for the conquest", g.cities[&cid].name;
                       "first-victim: {shooters} shooters, {melee} melee and {rams} rams of {} soldiers", terms.train);
            }
        }
    }

    /// Work that can wait for a soldier: nothing nearly done, no soldier, no
    /// wall, no wonder, and no Settler while the empire has under three cities.
    fn victim_army_may_displace(g: &Game, pid: usize, cid: u32, item: &Item) -> bool {
        let left = g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
        if left <= g.city_yields(cid).production {
            return false;
        }
        match item {
            Item::Unit { unit } if *unit == "settler" => g.player_city_ids(pid).len() >= 3,
            Item::Unit { unit } => matches!(unit.as_str(), "builder" | "scout" | "trader"),
            Item::Building { building } => !g.rules.is_wall(*building),
            Item::District { .. } => g.item_invested_production(cid, item) <= 0.0,
            _ => false,
        }
    }
}
