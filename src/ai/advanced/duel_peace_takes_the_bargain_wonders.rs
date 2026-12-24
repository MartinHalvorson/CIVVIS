//! `duel-peace-takes-the-bargain-wonders`: in a two-player game at peace, a
//! Domination seat takes the bargain wonders `cheapest-wonder-first` opens:
//! a wonder one of its working cities finishes within [`DUEL_WONDER_TURNS`].
//!
//! The wonder arm refuses a Domination seat the score race outright ("a
//! Domination contract needs production for its campaign, not a new race for
//! fifteen score points"). In a duel that contract usually ends at the turn
//! limit instead: when neither side is conquered, the game goes to the side
//! with the higher score, and a wonder is fifteen points of it (a district is
//! two, a building one), plus the era score its completion moment earns.
//!
//! **Why (live T11, 2026-12-04/05).**
//! - Across 54 two-player games, at turn 150 the rival held a median 18
//!   wonders (270 points) and we held 0. At turn 251 it was 24 (360 points)
//!   to 0, out of a median Score gap of 853 to 2,086.
//! - We built a wonder in 5 of 44 Domination duels. The rival's median was
//!   21.
//! - In 43 of 45 Domination duels, on turns at peace, one of our cities with
//!   at least 0.8 of the empire's best Production could finish a wonder
//!   within twelve turns. In most games that held for 100 to 220 turns, with
//!   10 to 22 different wonders on offer (Apadana, Chichen Itza, Etemenanki,
//!   Great Bath, Great Library, Hanging Gardens, Petra and more).
//!   `civvis-t11-20261205T190633Z` could finish Stonehenge in two turns at
//!   turn 120 in Lisbon (54 Production); it built no wonder in 251 turns and
//!   lost the tally 852 to America's 2,684, of which 41 wonders were 615.
//!   `civvis-t11-20261205T172005Z`, which built two wonders, lost by 83.
//!
//! - The routine scorer is rarely asked. Over the same 31 Domination duels of
//!   2026-12-05, a strong city with a twelve-turn wonder on offer made 2
//!   routine "starts/switches" choices at peace. Its other decisions went to
//!   the claims that run first (a Builder for the worked backlog, a Builder
//!   before the other claims, a Trader for an empty route, a Market). A gate
//!   on the scorer alone would almost never fire, so the gene is also a claim.
//!
//! **Which seats (2026-12-22).** The rule opened for a Domination target only,
//! and the seat rarely keeps one. In a duel that only Conquest or Score can
//! win, `stalled-conquest-takes-science` turns a quiet Domination seat to
//! Score at turn 62: it did in 7 of the 8 Domination duels of 2026-12-22
//! whose journals were read, and those 7 started 0 to 2 bargain wonders each.
//! Playing for the tally closed the rule that wins it.
//! `civvis-t12-20261222T093719Z` could finish Etemenanki in 5 to 10 turns in
//! its capital from turn 60 on and never named it. A seat dealt Science,
//! Culture, Religion or Diplomacy in the same lobby holds no target at all
//! and was never covered. So in a lobby with only Conquest and Score the rule
//! now opens for every target. In a lobby with another victory it still needs
//! the Domination target.
//!
//! **How many (2026-12-22).** The claim held one wonder per six cities, in a
//! city with 0.8 of the best Production, within twelve turns. In the
//! simulated live duel at Prince and King, 400 maps the setting was not
//! picked on, every city with 0.3 of the best Production racing one within
//! 25 turns won 44.0% against 37.0% (paired z 3.4), with 14.1 wonders to 11.5
//! and 1.10 cities lost to 1.55. Opening the rule to every target at the old
//! limits was worth +1.5 points on 200 maps, within chance.
//!
//! **What the gene does.** In a lobby only Conquest or Score can win, once
//! the seat has entered its victory-specialization half
//! (`phase_specialization_active`), is no longer actively targeting Domination
//! (e.g. after `stalled-conquest-takes-science` or `hopeless-duel-plays-for-score`
//! shifts it to Score, or when dealt an untargeted seat), is not on a
//! `Conquest` or `Recovery` plan, has no threatened city or active campaign
//! target, faces exactly one other living major at peace, and has
//! `live-wonder-race` on (the bargain does not need `cheapest-wonder-first`,
//! which the live controller deals at random as part of a trial bundle):
//! - **The claim** (`claim_duel_bargain_wonder`, after the Diplomatic-point
//!   wonder claim in `run_idle_queue_claims`). One city a turn starts the
//!   wonder it finishes soonest, within [`DUEL_WONDER_TURNS`]. The city
//!   must hold at least [`DUEL_WONDER_CITY_SHARE`] of the empire's best
//!   Production and two buildings, the empire three cities. The wonder must
//!   be no more than two eras behind the world's (or offered in this city by
//!   the host's own build menu this turn) and done within 0.65 of the
//!   turns left. Every such city may hold one at the same time. Not on a
//!   Recovery plan, and not in a threatened or struck city.
//! - **What it yields to and displaces.** It yields to every claim the
//!   Diplomatic-point wonder claim yields to: the early Settler floor,
//!   Granary, Monument, deterrent, Trader, backlog Builder, capped Aqueduct
//!   and a queued wall breaker. It displaces only a head that can wait: a
//!   civilian unit (a Settler only under a quarter paid), a building other
//!   than walls, a wonder, or a Campus / Industrial Zone building, or a
//!   non-Spaceport district under half paid. A soldier, Campus/Industrial
//!   Zone building, or Spaceport/space-race build keeps its queue, so the
//!   campaign's army and late science/production engine are not slowed.
//! - **The scorer.** The same bargain opens on the wonder arm of the
//!   routine production scorer (`production_arms.rs`), with or without
//!   `cheapest-wonder-first`, so a routine choice agrees with the claim and
//!   the governor does not trade the claimed wonder away.
//!
//! The ordinary race (a dearer wonder, a weaker city) stays closed, and a war
//! closes the bargain too, so the campaign keeps its production once the
//! shooting starts. Off, nothing changes. Grep the journal for
//! `duel-peace-takes-the-bargain-wonders:`.

use super::*;

/// The fewest cities the claim acts for, as the Diplomatic-point wonder
/// claim and the live race's ordinary lane.
pub(crate) const DUEL_BARGAIN_MIN_CITIES: usize = 3;

/// The share of the turns left a claimed wonder may take, as the wonder arm.
const DUEL_BARGAIN_REMAINING_SHARE: f64 = 0.65;

/// The most turns a claimed wonder may take. See the module, "How many".
pub(crate) const DUEL_WONDER_TURNS: f64 = 25.0;

/// The share of the empire's best Production a claiming city needs.
const DUEL_WONDER_CITY_SHARE: f64 = 0.3;

impl AdvancedAi {
    /// Whether only Conquest or the tally can end this game. Every seat then
    /// needs the tally, whatever lane it was dealt.
    pub(super) fn conquest_or_tally_only(g: &Game) -> bool {
        let lobby = &g.victory_conditions;
        lobby.score && !lobby.science && !lobby.culture && !lobby.religious && !lobby.diplomatic
    }

    /// Whether the bargain wonder race opens for this seat: the gene is on,
    /// only Conquest and the tally can end this game, the seat is no longer
    /// actively pursuing Domination (or Conquest / Recovery / active threat),
    /// the empire has entered its victory-specialization half, exactly one
    /// other major is alive, and we are at peace with it.
    pub(super) fn duel_peace_bargain_wonders(&self, g: &Game, pid: usize) -> bool {
        if !self.duel_peace_takes_the_bargain_wonders
            || self.victory_target == Some(VictoryTarget::Domination)
            || !Self::conquest_or_tally_only(g)
            || !self.phase_specialization_active(g)
            || self.campaign_target(g, pid).is_some()
            || self.plan.as_ref().is_some_and(|plan| {
                matches!(
                    plan.strategy,
                    GrandStrategy::Conquest | GrandStrategy::Recovery
                ) || plan.threatened_city.is_some()
            })
        {
            return false;
        }
        let mut rivals = g.players.iter().filter(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
        });
        match (rivals.next(), rivals.next()) {
            (Some(rival), None) => !g.is_at_war(pid, rival.id),
            _ => false,
        }
    }

    /// Whether `cid` makes at least [`DUEL_WONDER_CITY_SHARE`] of the
    /// Production of the empire's best city.
    fn duel_wonder_city(g: &Game, pid: usize, cid: u32) -> bool {
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .map(|other| g.city_yields(other).production)
            .fold(0.0_f64, f64::max);
        g.city_yields(cid).production >= DUEL_WONDER_CITY_SHARE * best
    }

    /// The bargain wonder `cid` would claim and its build turns: the legal
    /// wonder it finishes soonest within [`DUEL_WONDER_TURNS`]. `None`
    /// with the gene off and wherever a guard of the module fails.
    pub(super) fn duel_bargain_wonder_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        // ⚠ NOT GATED ON `cheapest-wonder-first`. That gene rides the live
        // controller's randomized "ranked" trial bundle, so it is on in about
        // half the games; the first duel launched with this gene armed
        // (`civvis-t11-20261205T213941Z`, Immortal, five cities at peace,
        // Athens with three wonders at 7-9 turns at turn 66) dealt it off and
        // the claim never ran. The bargain's guards are this module's own.
        if !self.live_wonder_race
            || matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            || plan.threatened_city.is_some()
            || !self.duel_peace_bargain_wonders(g, pid)
        {
            return None;
        }
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let city = g.cities.get(&cid)?;
        let city_count = g.player_city_ids(pid).len();
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || city_count < DUEL_BARGAIN_MIN_CITIES
            || city.buildings.len() < 2
            || !Self::duel_wonder_city(g, pid, cid)
        {
            return None;
        }
        let remaining = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);
        let refused = g.blocked_wonders.get(&cid);
        let production = g.city_yields(cid).production.max(0.5);
        g.producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| {
                let Item::Wonder { wonder, .. } = &item else {
                    return None;
                };
                if refused.is_some_and(|blocked| blocked.contains(wonder))
                    || g.host_unavailable_wonders.contains(wonder)
                {
                    return None;
                }
                let spec = g.rules.wonders.get(wonder)?;
                let era = spec
                    .tech
                    .as_deref()
                    .and_then(|tech| g.rules.techs.get(tech).map(|node| node.era))
                    .or_else(|| {
                        spec.civic
                            .as_deref()
                            .and_then(|civic| g.rules.civics.get(civic).map(|node| node.era))
                    })
                    .unwrap_or(0);
                // An older wonder only when the host offers it in this city
                // this turn. The two-era floor dates from August, when the
                // mirror did not know a rival had finished an old wonder and
                // the host refused 21 of 27 such orders. The host's own build
                // menu is that knowledge. A Deity rival drags the world era
                // ahead of ours: `civvis-t11-20261205T134848Z` t77 (world
                // era 3) offered Buda the Great Bath in 7 turns, and
                // `061726Z` t84 offered Thebes the Hanging Gardens, Great
                // Bath and Etemenanki in 7-8, all refused by the floor.
                let host_turns = g.host_production_turns(cid, &item);
                if era + 2 < g.world_era && host_turns.is_none() {
                    return None;
                }
                let turns = host_turns.unwrap_or_else(|| {
                    g.item_remaining_cost_for_city(pid, cid, &item) / production
                });
                (turns <= DUEL_WONDER_TURNS && turns <= remaining * DUEL_BARGAIN_REMAINING_SHARE)
                    .then_some((item, turns))
            })
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| format!("{:?}", a.0).cmp(&format!("{:?}", b.0)))
            })
    }

    /// Whether `head` is core science/production infrastructure or a space-race
    /// build that a bargain wonder must never displace: any Campus building
    /// (Library, University, Research Lab, and unique replacements), any
    /// Industrial Zone building (Workshop, Factory, Electronics Factory, and
    /// Coal / Oil / Nuclear Power Plants), or a Spaceport / space-race project.
    fn duel_bargain_protected_build(g: &Game, head: &Item) -> bool {
        if Self::space_race_item(g, head) {
            return true;
        }
        match head {
            Item::Building { building } => g.rules.buildings.get(building).is_some_and(|spec| {
                spec.district.is_some_and(|district| {
                    matches!(
                        g.district_family(district).as_str(),
                        "campus" | "industrial_zone"
                    )
                })
            }),
            _ => false,
        }
    }

    /// Whether a bargain wonder may take the place of `head`: a civilian unit
    /// (a Settler only under a quarter paid), a building other than walls, a
    /// wonder, or a Campus / Industrial Zone building, or a non-Spaceport
    /// district under half paid, none of them done this turn.
    pub(super) fn duel_bargain_may_displace(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        if Self::duel_bargain_protected_build(g, head) {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        if cost - invested <= g.city_yields(cid).production {
            return false;
        }
        match head {
            Item::Unit { unit } if *unit == "settler" => invested <= 0.25 * cost,
            Item::Unit { unit } => g
                .rules
                .units
                .get(unit)
                .is_some_and(|spec| spec.class != "military"),
            Item::Building { building } => g.rules.buildings.get(building).is_some_and(|spec| {
                !spec.wonder
                    && !matches!(
                        building.as_str(),
                        "walls" | "medieval_walls" | "renaissance_walls"
                    )
            }),
            Item::District { .. } => invested <= 0.5 * cost,
            _ => false,
        }
    }

    /// See the module: the strongest eligible city starts its bargain wonder,
    /// idle or over a head that may wait and that no earlier claim holds.
    /// One a turn. Exact no-op with the gene off.
    pub(super) fn claim_duel_bargain_wonder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.duel_peace_bargain_wonders(g, pid) {
            return;
        }
        let mut best: Option<(f64, f64, u32, Item)> = None;
        for cid in g.player_city_ids(pid) {
            let Some((item, turns)) = self.duel_bargain_wonder_item(g, pid, cid, plan) else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if matches!(head, Item::Wonder { .. })
                    || self.early_settler_floor_holds(g, pid, cid, plan)
                    || self.bound_granary_holds(g, pid, cid, plan, head)
                    || self.deterrence_unit_holds(g, pid, head)
                    || self.idle_route_trader_holds(g, pid, cid, plan, head)
                    || self.backlog_builder_holds(g, pid, cid, plan, head)
                    || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                    || Self::queued_wall_breaker(g, head)
                    || !Self::duel_bargain_may_displace(g, pid, cid, head)
                {
                    continue;
                }
            }
            let production = g.city_yields(cid).production;
            if best
                .as_ref()
                .is_none_or(|(old_turns, old_production, old_city, _)| {
                    (turns, -production, cid) < (*old_turns, -*old_production, *old_city)
                })
            {
                best = Some((turns, production, cid, item));
            }
        }
        let Some((turns, _, cid, item)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        let label = Self::plain_item(&item);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                "{name} starts the {label}";
                "duel-peace-takes-the-bargain-wonders: {turns:.1} turns in one of our working \
                 cities, at peace in a two-player game; fifteen points at the tally{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
