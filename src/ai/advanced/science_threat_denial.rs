//! Science threat denial: delay the rival's finish, not only speed ours.
//!
//! ★★★★ THE SCIENCE LANE HAS AN OFFENSE AND NO DEFENSE. Every science gene in
//! this controller pushes our own launch forward — `science-victory-drive`
//! picks a launch city, `science-endgame` reserves the production, the boost
//! genes buy the techs. Nothing in the controller is aimed at the rival's
//! Spaceport. The Emperor ladder shows the cost: the rivals finish the space
//! race at standard turns 213–228 while we stand at a Spaceport with one to
//! three of four launches done. On the Immortal and Deity rungs the rival
//! carries a +24 or +32 percent yield handicap on top of that, so speeding
//! our own launch cannot close the gap by itself. The finish has to be taken
//! away from them.
//!
//! The one existing piece of denial is `deny_leaders`' espionage bonus
//! (`SCIENCE_ROCKETRY_DENIAL_PRIORITY`), and it arms at
//! `SCIENCE_ROCKETRY_DENIAL_PROGRESS` — 65 in `rival_victory_pressure`'s
//! currency, which is *the Mars colony already landed*, the third of four
//! stages. By then the seat has one launch left to stop and a spy that has
//! not yet travelled.
//!
//! ## What the gene does
//!
//! A rival is a [science threat](AdvancedAi::science_threats) when we have met
//! it and it is a living major that is not our teammate, the science victory
//! is enabled, and either
//!
//! - we have seen a Spaceport of theirs, or they have completed any space
//!   project — the race is physically under way — or
//! - they lead our technology count by [`SCIENCE_THREAT_TECH_LEAD`] after
//!   standard turn [`SCIENCE_THREAT_TECH_LEAD_TURN`]; the pace that produces
//!   a t213 finish is visible long before the first pad.
//!
//! Against the threats, in escalating order, each rung its own constant and
//! its own journal line. The rungs are two opt-in tags: `science-threat-denial`
//! is rungs 1 and 2 — the diplomatic refusals and the espionage, neither of
//! which costs a unit or a grievance — and `science-denial-war` is rungs 3
//! and 4, the raid and the war that opens it. The war tag REQUIRES the base:
//! `enable_science_denial_war` arms both flags, so the tag fires on its own in
//! a screen, and the raid and the war read
//! [`AdvancedAi::science_denial_war_active`], which is both flags together.
//! The two are priced apart because the first probe of the four rungs as one
//! tag opened 13 wars for 2 pillaged pads and went −3.9 pp on wins
//! (`docs/eval/2026-09-09-science-threat-denial.md`): the war rung was the
//! whole of the cost and one sixth of the effect.
//!
//! 1. **Diplomacy.** No research agreement and no alliance of any kind with a
//!    threat, no sale of passage and no sale of a Great Work to one, and the
//!    most pressing threat is denounced once per turn (the same primitive
//!    `culture-threat-early` uses, [`AdvancedAi::denounce_most_pressing`]).
//!    A denouncement costs them the friendship and alliance routes to our
//!    market and starts the Formal War clock rung 4 reads. An EXISTING
//!    alliance is never touched: the alliance filter only refuses a new one
//!    (`propose_strategic_alliance` already skips a standing ally), and an
//!    allied threat is left out of the denunciation ranking — the engine's
//!    `do_denounce` refuses an ally anyway, and a refused apply would spend
//!    the turn's one denunciation on nothing.
//! 2. **Espionage.** The model's launch-denial mission is `disrupt_rocketry`:
//!    it is gated on the `spaceport` district family, it pillages the pad and
//!    it zeroes the city's spaceport-project progress (`Game`'s
//!    `apply_spy_mission_effect`). That is the sabotage-of-production this
//!    lane wants, so it is what the gene sends — our best idle spy assigned
//!    to the threat's launch city ([`DENIAL_SPY_ASSIGN_PRIORITY`]) and the
//!    disruption run from it ahead of every other operation
//!    ([`DENIAL_SPY_MISSION_PRIORITY`]), at our own threat threshold rather
//!    than at Mars. ONE spy per pad: the posting bonus is withheld once any
//!    spy of ours is in or on its way to that city, so the rest of the
//!    network keeps the stock table, and both bonuses are zero the turn the
//!    rival stops being a threat, which releases the spy to the stock table
//!    too. The engine only lists `disrupt_rocketry` against an active pad, so
//!    a pad already pillaged is never disrupted twice.
//! 3. **Raid** (`science-denial-war`). While we are at war with a threat, the
//!    [`DENIAL_RAID_SIZE`] nearest mobile soldiers within
//!    [`DENIAL_RAID_REACH`] of the pad walk onto it and pillage it. A pillaged
//!    Spaceport cannot run a project until it is repaired. The party never
//!    includes the lone garrison of one of our cities — the existing floor
//!    `opportunistic_war` uses for the same question.
//! 4. **War** (`science-denial-war`). When a threat is inside
//!    [`DENIAL_WAR_LAUNCH_HORIZON`] standard turns of finishing, and our own
//!    finish is neither sooner than theirs nor inside that same horizon, the
//!    cheapest legal war is declared for the sake of rung 3 —
//!    subject to the war-affordability gates that already exist
//!    (`war-needs-a-treasury` through `war_is_affordable`,
//!    `one-war-at-a-time` through `one_war_holds_declaration`) and to the
//!    raid being able to *reach* the pad at all
//!    ([`AdvancedAi::science_denial_raid_can_reach`]). Peace is offered as
//!    soon as the pad is pillaged, or after [`DENIAL_WAR_MAX_TURNS`],
//!    whichever comes first.
//!
//! Off by default: opt-in registry rows `science-threat-denial` and
//! `science-denial-war`. With the base flag off every entry point below
//! returns before it reads the board, so the controller is byte-identical to
//! the one without the gene; with the war flag off, rungs 3 and 4 are.
//!
//! What the threat model reads, and how far past the fog it reaches: the
//! pad is a tile in `players[pid].explored`; landed projects, the
//! expedition's distance and the technology count are the public victory
//! and score screens, which `rival_victory_pressure` reads the same way. The
//! one reach past what a player could see is rung 4's projection
//! ([`AdvancedAi::science_denial_turns_to_finish`]): it prices the remaining
//! projects at the explored pad city's own production and banked progress,
//! which a real player only learns from a spy posted there. It is confined
//! to that city — no other city of the rival is read — and it is the same
//! reach `science_project_build_turns` has on our own cities.

use crate::shared_sort::SharedSort;
use std::cmp::Ordering;
use std::collections::BTreeSet;

use super::AdvancedAi;
use crate::game::{Action, ActionFamilies, Game, QuickDeal};
use crate::rules::space_race::launch_stages;
use crate::Pos;

/// Technologies a rival must lead us by to be a threat on pace alone. The
/// Emperor games we lose run 12–33 techs behind by the end
/// (`docs/civvis-the-empire-builds-forts-not-science.md`); six is where the
/// gap stops being noise and starts compounding, and it is half the smallest
/// deficit any lost game finished with.
pub(crate) const SCIENCE_THREAT_TECH_LEAD: usize = 6;

/// No pace threat before this standard turn. Early tech counts swing on a
/// single hut or a first-to-meet bonus, and a six-tech gap at turn 40 is a
/// scouting result, not a race.
pub(crate) const SCIENCE_THREAT_TECH_LEAD_TURN: u32 = 120;

/// Added to a spy assignment whose destination is a threat's launch city.
/// The stock Science table already pays 150 for any Spaceport and 180 for the
/// war plan's target; this outranks both together so the pad that is actually
/// going to launch is the posting, not merely a good one.
pub(crate) const DENIAL_SPY_ASSIGN_PRIORITY: i32 = 340;

/// Added to a `disrupt_rocketry` mission run against a threat. The stock
/// Science table values Tech Boost at 320 and Rocketry disruption at 290.
/// Disruption also needs one higher roll at the same effective level.
/// The bonus must clear both gaps after weighting by the success chance.
pub(crate) const DENIAL_SPY_MISSION_PRIORITY: f64 = 700.0;

/// `science-denial-spy-reads-the-leader`: added, on top of
/// [`DENIAL_SPY_ASSIGN_PRIORITY`], to a posting whose destination is the
/// LEADING threat's launch city. Every threat's pad already carries the base
/// bonus, so between two pads the stock table decides — and its largest
/// terms favour the rival we are fighting: +180 for the war plan's target and
/// up to +155 of Conquest terms, on top of a population and district spread
/// of a few hundred. A thousand clears all of it, so the pad that is actually
/// going to launch is the posting whatever the war plan says.
pub(crate) const DENIAL_LEADER_SPY_ASSIGN_PRIORITY: i32 = 1_000;

/// A rival's science endgame as this seat can read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScienceThreat {
    /// The threatening major.
    pub(crate) rival: usize,
    /// Space projects they have completed, 0 to 4.
    pub(crate) stages: usize,
    /// Actual remaining flight at the observed rate, once the ship has launched.
    flight_turns: Option<f64>,
    /// Technologies they lead us by; 0 when they do not lead.
    pub(crate) tech_lead: usize,
    /// Their launch city and its Spaceport tile, when we have seen one.
    pub(crate) pad: Option<(u32, Pos)>,
}

impl ScienceThreat {
    /// Most pressing first. Tech lead still breaks ties before launch, but
    /// after launch research breadth cannot overrule a faster expedition.
    fn by_urgency(&self, other: &Self) -> Ordering {
        other
            .stages
            .cmp(&self.stages)
            .then_with(|| {
                AdvancedAi::compare_expedition_clocks(self.flight_turns, other.flight_turns)
            })
            .then_with(|| other.tech_lead.cmp(&self.tech_lead))
            .then_with(|| self.rival.cmp(&other.rival))
    }
}

impl AdvancedAi {
    /// Whether the denial layer runs at all: the gene, the seat's victory
    /// planning, and a science victory that can actually be won.
    fn science_denial_active(&self, g: &Game) -> bool {
        self.science_threat_denial && self.victory_planning && g.victory_conditions.science
    }

    /// The Spaceport city of `rival` we would aim at: prefer a standing pad
    /// we have explored, then the most productive city, ties to the older
    /// city. A pillaged pad still establishes that this rival can race, but
    /// must not hide its other pads from a spy or raider. Unseen pads are
    /// never targets — both orders need a location on our board.
    ///
    /// Which of two pads comes first asks what their cities produce. A caller that only
    /// wants to know whether there is one asks [`Self::known_pads`].
    pub(crate) fn science_denial_pad(g: &Game, pid: usize, rival: usize) -> Option<(u32, Pos)> {
        let _memo = g.query_memo();
        Self::known_pads(g, pid, rival).max_by(|(left, lpad), (right, rpad)| {
            let standing = |pad| g.map.get(pad).is_some_and(|tile| !tile.pillaged);
            standing(*lpad)
                .cmp(&standing(*rpad))
                .then_with(|| {
                    g.city_yields(*left)
                        .production
                        .total_cmp(&g.city_yields(*right).production)
                })
                .then_with(|| right.cmp(left))
        })
    }

    /// Every Spaceport city of `rival` whose pad `pid` has explored, pillaged or not.
    pub(super) fn known_pads(
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> impl Iterator<Item = (u32, Pos)> + '_ {
        let explored = &g.players[pid].explored;
        g.player_city_ids(rival).into_iter().filter_map(move |cid| {
            let city = &g.cities[&cid];
            let pad = city.districts.iter().find_map(|(district, position)| {
                (g.district_family(*district) == "spaceport").then_some(*position)
            })?;
            explored.contains(&pad).then_some((cid, pad))
        })
    }

    /// Space projects `pid` has completed, a Mars colony in parts as one.
    pub(super) fn science_denial_stages(g: &Game, pid: usize) -> usize {
        launch_stages(&g.players[pid].science_projects)
    }

    /// Public flight clock. No pad, production estimate or rival city sight
    /// is needed after launch. A host reporting zero speed is not an ETA of
    /// zero. The simulator uses its own laser-station-adjusted speed.
    pub(super) fn science_expedition_clock(g: &Game, pid: usize) -> Option<f64> {
        let speed = g.exoplanet_speed(pid);
        if speed <= 0.0 {
            return None;
        }
        let turns =
            (g.science_victory_points_needed(pid) - g.science_victory_points(pid)).max(0.0) / speed;
        turns.is_finite().then_some(turns)
    }

    /// Earliest known deadline first. Put an unknown deadline after a known
    /// one so ties with a missing reading cannot make the ordering cyclic.
    pub(super) fn compare_expedition_clocks(a: Option<f64>, b: Option<f64>) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) => a.total_cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }

    /// Every rival that threatens to win the science victory, most pressing
    /// first. Empty when the gene is off, so every rung below it is inert.
    ///
    /// The guards are `culture_trade_threats`': met, alive, a major, not a
    /// teammate. The two admissions are the physical race — a pad we have
    /// seen or a project they have landed — and the pace, a technology lead
    /// of [`SCIENCE_THREAT_TECH_LEAD`] after
    /// [`SCIENCE_THREAT_TECH_LEAD_TURN`] standard turns.
    pub(crate) fn science_threats(&self, g: &Game, pid: usize) -> Vec<ScienceThreat> {
        self.science_threats_with(g, pid, |rival| Self::science_denial_pad(g, pid, rival))
    }

    /// [`Self::science_threats`] with the pad `pad_of` names for each rival. It must name
    /// one whenever there is one.
    fn science_threats_with(
        &self,
        g: &Game,
        pid: usize,
        pad_of: impl Fn(usize) -> Option<(u32, Pos)>,
    ) -> Vec<ScienceThreat> {
        if !self.science_denial_active(g) {
            return Vec::new();
        }
        let ours = g.players[pid].techs.len();
        let pace_open = g.turn >= g.standard_duration(SCIENCE_THREAT_TECH_LEAD_TURN);
        let mut threats: Vec<ScienceThreat> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .filter_map(|rival| {
                let stages = Self::science_denial_stages(g, rival.id);
                let pad = pad_of(rival.id);
                let their_techs = g
                    .observed_public_empire_stats
                    .get(&rival.id)
                    .and_then(|stats| stats.techs)
                    .unwrap_or(rival.techs.len());
                let tech_lead = their_techs.saturating_sub(ours);
                let racing = stages > 0 || pad.is_some();
                let pacing = pace_open && tech_lead >= SCIENCE_THREAT_TECH_LEAD;
                (racing || pacing).then_some(ScienceThreat {
                    rival: rival.id,
                    stages,
                    flight_turns: Self::science_expedition_clock(g, rival.id),
                    tech_lead,
                    pad,
                })
            })
            .collect();
        threats.sort_by_shared(ScienceThreat::by_urgency);
        threats
    }

    /// [`Self::science_threats`] in the same order for a caller that asks whether a rival
    /// has a pad and not which: naming the one to aim at weighs what its cities produce.
    fn science_threats_ranked(&self, g: &Game, pid: usize) -> Vec<ScienceThreat> {
        self.science_threats_with(g, pid, |rival| Self::known_pads(g, pid, rival).next())
    }

    /// The threatening seats alone, for the filters that only need the set.
    pub(crate) fn science_threat_seats(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        self.science_threats_ranked(g, pid)
            .into_iter()
            .map(|threat| threat.rival)
            .collect()
    }

    // ---- Rung 1: diplomacy ------------------------------------------------

    /// Rung 1: passage and Great Works are the two sales that pay a rival's
    /// space race directly — passage in Gold and route yields for the whole
    /// treaty, a Great Work in the Culture and the Gold of the sale. Neither
    /// is sold to a threat. Purchases from a threat and every other sale stay
    /// open: starving our own treasury does not slow their launch.
    ///
    /// Off, and with no threat on the board, this is `true` for every deal.
    pub(crate) fn science_denial_deal_allowed(
        &self,
        deal: &QuickDeal,
        threats: &BTreeSet<usize>,
    ) -> bool {
        !(self.science_threat_denial
            && deal.direction == "sell"
            && threats.contains(&deal.partner)
            && (deal.item == "open_borders" || deal.category == "great_work"))
    }

    /// Rung 1: no research agreement and no alliance of any other kind with a
    /// threat. A research agreement hands a science threat exactly the yield
    /// it is winning with, and any alliance makes the war of rung 4 illegal
    /// for its whole term.
    ///
    /// Off, and with no threat on the board, this is `false` for everyone.
    pub(crate) fn science_denial_refuses_alliance(
        &self,
        threats: &BTreeSet<usize>,
        other: usize,
    ) -> bool {
        self.science_threat_denial && threats.contains(&other)
    }

    /// Rung 1: denounce the most pressing threat, once per turn. Returns the
    /// denounced rival for the caller's journal line.
    ///
    /// A threat we are allied with is left out of the ranking. The engine
    /// refuses to denounce an ally (`do_denounce`), so the alliance could not
    /// be broken here in any case; leaving it in would only spend the turn's
    /// one denunciation on a refused apply.
    ///
    /// `science-denounce-waits-for-the-race`: only a rival physically in the
    /// race -- a project landed or a pad we have seen -- is denounced; a
    /// technology lead alone is not. On October 5 the live seat sent 452
    /// denunciations over 44 runs, 294 of them before turn 160 (median turn
    /// 116), long before any Spaceport: each one closed Open Borders to us
    /// (0 of 7 passage purchases closed after one) and cost standing for
    /// nothing a launch had yet begun. Game 131 denounced the Inca at turns
    /// 80, 102 and 257 "for a space race" while Rome, at war with us and so
    /// past denouncing, won on Science at 268. The pace still admits a threat
    /// for the other rungs.
    pub(crate) fn science_threat_denunciation(&self, g: &mut Game, pid: usize) -> Option<usize> {
        let mut ranked: Vec<usize> = self
            .science_threats_ranked(g, pid)
            .into_iter()
            .filter(|threat| {
                !self.science_denounce_waits_for_the_race
                    || threat.stages > 0
                    || threat.pad.is_some()
            })
            .map(|threat| threat.rival)
            .filter(|rival| g.alliance_with(pid, *rival).is_none())
            .collect();
        // `science-denounce-names-the-leader`: only the most pressing threat
        // (the most space projects landed, then the biggest technology lead)
        // is denounced. Denouncing it keeps the formal launcher war legal,
        // and since the launcher war answers only the leading racer, every
        // other denunciation buys nothing and costs the friendship, alliance
        // and goodwill the Culture and Science seats need. Live Immortal
        // 6-major Science seat civvis-20261031T111516Z denounced all four
        // rivals with a pad at t142-150 and every 21 turns after ("their space
        // race is a science threat"); every rival stood DENOUNCED by t160, two
        // at war with us by t188, and `science-seat-allies` never had a
        // partner. 104757Z denounced 41 times, 094146Z 49.
        if self.science_denounce_names_the_leader {
            ranked.truncate(1);
        }
        // `denounce-only-to-declare`: the war opening denounces when a war
        // follows; this rung's word alone only invites one. See
        // `advanced/denounce_only_to_declare.rs`.
        if self.denunciation_waits_for_the_war(g, pid, &ranked) {
            return None;
        }
        let rival = Self::denounce_most_pressing(g, pid, &ranked)?;
        // The base tag's own record that it reached the board, beside the
        // war tag's `denial_wars`: rungs 1 and 2 leave no unit and no war a
        // screen row could otherwise count.
        *g.players[pid]
            .counters
            .entry("denial_denunciations".to_string())
            .or_insert(0) += 1;
        Some(rival)
    }

    // ---- Rung 2: espionage ------------------------------------------------

    /// The launch cities of every threat: the spy pass reads this once a turn
    /// rather than per candidate city, because the threat model walks every
    /// rival's cities. Empty when the gene is off.
    pub(crate) fn science_denial_pad_cities(&self, g: &Game, pid: usize) -> BTreeSet<u32> {
        self.science_threats(g, pid)
            .into_iter()
            .filter_map(|threat| threat.pad)
            .map(|(cid, _)| cid)
            .collect()
    }

    /// Rung 2: what posting `spy` to `cid` is worth beyond the stock table.
    /// Only a threat's launch city earns it, so a Spaceport belonging to a
    /// rival that is not racing is still valued exactly as before — and only
    /// while no other spy of ours is already in or on its way to that city.
    /// The engine sets `Spy::city` to the destination the turn the order is
    /// given, so one read covers both the posted and the travelling agent,
    /// and the spy pass mutates the board between spies, so a second idle
    /// spy the same turn already sees the first's order. One pad takes one
    /// spy; the rest of the network keeps the stock table.
    pub(crate) fn science_denial_spy_assignment_bonus(
        g: &Game,
        pid: usize,
        spy: u32,
        pads: &BTreeSet<u32>,
        cid: u32,
    ) -> i32 {
        Self::unheld_spy_target_bonus(g, pid, spy, pads, cid, DENIAL_SPY_ASSIGN_PRIORITY)
    }

    /// Rung 2: what a `disrupt_rocketry` run against a threat is worth beyond
    /// the stock table. `disrupt_rocketry` is the model's launch sabotage —
    /// it pillages the pad and zeroes the city's spaceport-project progress —
    /// so it is the mission this rung sends. Every other mission, and every
    /// city that is not a threat's, scores exactly as before.
    pub(crate) fn science_denial_spy_mission_bonus(
        threats: &BTreeSet<usize>,
        city_owner: usize,
        mission: &str,
    ) -> f64 {
        if mission == "disrupt_rocketry" && threats.contains(&city_owner) {
            DENIAL_SPY_MISSION_PRIORITY
        } else {
            0.0
        }
    }

    /// `science-denial-spy-reads-the-leader`: the launch city the denial spy
    /// is for — the pad of the most pressing threat (launches, then the
    /// flight deadline or technology lead) that has a standing pad we have
    /// seen. A pillaged pad cannot launch and `disrupt_rocketry` is not
    /// offered against it, so the next threat's is read instead. `None` with
    /// the gene off, so every caller below is the stock pass.
    pub(crate) fn science_denial_leading_pad_city(&self, g: &Game, pid: usize) -> Option<u32> {
        if !self.science_denial_spy_reads_the_leader {
            return None;
        }
        self.science_threats(g, pid)
            .into_iter()
            .filter_map(|threat| threat.pad)
            .find(|(_, pad)| g.map.get(*pad).is_some_and(|tile| !tile.pillaged))
            .map(|(cid, _)| cid)
    }

    /// `science-denial-spy-reads-the-leader`: what posting `spy` to `cid` is
    /// worth beyond [`AdvancedAi::science_denial_spy_assignment_bonus`] —
    /// [`DENIAL_LEADER_SPY_ASSIGN_PRIORITY`] for the leading threat's launch
    /// city while no other spy of ours holds it, nothing anywhere else. One
    /// pad still takes one spy; a second spy reads the stock table and the
    /// base bonus, so it goes to the next threat's pad.
    pub(crate) fn science_denial_leader_spy_assignment_bonus(
        g: &Game,
        pid: usize,
        spy: u32,
        leader: Option<u32>,
        cid: u32,
    ) -> i32 {
        if leader != Some(cid) || Self::other_spy_of_ours_in(g, pid, spy, cid) {
            0
        } else {
            DENIAL_LEADER_SPY_ASSIGN_PRIORITY
        }
    }

    /// `science-denial-spy-reads-the-leader`: whether an idle `spy` should
    /// leave the foreign city it stands in for the leading threat's launch
    /// city. Only a spy in a city whose owner is no science threat moves — a
    /// spy in a threat's city can disrupt where it is — and only while no
    /// other spy of ours holds that pad. A spy at home goes through the
    /// ordinary posting, where the leader's pad already outranks the rest.
    pub(crate) fn science_denial_spy_reposts_to_the_leader(
        g: &Game,
        pid: usize,
        spy: u32,
        current_city: Option<u32>,
        leader: Option<u32>,
        threats: &BTreeSet<usize>,
    ) -> bool {
        let Some(leader) = leader else {
            return false;
        };
        let Some(here) = current_city.and_then(|city| g.cities.get(&city)) else {
            return false;
        };
        here.id != leader
            && here.owner != pid
            && !threats.contains(&here.owner)
            && !Self::other_spy_of_ours_in(g, pid, spy, leader)
    }

    // ---- Rung 3: the raid -------------------------------------------------

    // ---- Rung 4: the war --------------------------------------------------
}

/// The shared denunciation primitive, used by `culture-threat-early` and
/// `science-threat-denial` alike.
impl AdvancedAi {
    /// Denounce the first rival on `ranked` — most pressing first — that the
    /// engine lists as a legal denouncement, and return it.
    ///
    /// The legality (met, at peace, not friends or allied, not already
    /// denounced) is read from the diplomacy family rather than assumed, so
    /// an active denouncement is never repeated and a friend is never
    /// denounced. One per turn: the loop stops at the first that applies.
    pub(super) fn denounce_most_pressing(
        g: &mut Game,
        pid: usize,
        ranked: &[usize],
    ) -> Option<usize> {
        if ranked.is_empty() {
            return None;
        }
        let legal = g.legal_actions_within(pid, ActionFamilies::DIPLOMACY);
        let rival = *ranked
            .iter()
            .find(|rival| legal.contains(&Action::Denounce { player: **rival }))?;
        g.apply(pid, &Action::Denounce { player: rival })
            .is_ok()
            .then_some(rival)
    }
}

#[cfg(test)]
mod tests;
