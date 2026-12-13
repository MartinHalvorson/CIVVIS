//! City campaign: appraise the neighbours, pick the city — or two, or three
//! — this empire can take AND hold, march a force with units to spare,
//! launch, and pillage with the movement the march does not use.
//!
//! Operator goal (2026-08-24): *"much stronger tactical smarts and planning
//! for taking enemy cities, particularly for weaker enemies. analyze
//! neighboring enemies' military strength (public information) and their
//! progress in science, which often dictates how strong their units are. we
//! can pick a city or two or more that we can likely take and hold and plan
//! out and launch an attack on the city. we should have units to spare as we
//! may lose some to the enemy units or cities (we should try not to though
//! certainly). we should also try to quickly pillage the tiles we can if we
//! have time and that won't slow down our attack too much."*
//!
//! ## What the shipped controller already does, and what it never reads
//!
//! The elective war opens on an EMPIRE-WIDE ratio — `assess`: `my_power >
//! weakest_rival × 1.8 + 20` from turn 55 — aims at a rival by
//! `rival_value` (distance, military power, score) and at a city by
//! `campaign_city_value`, then declares when `my_power > theirs × 1.32 + 12`
//! and three bodies stand on the 3–5 ring (`campaign_staged_for_war`). Three
//! things a human reads before a war are missing from every one of those:
//!
//! 1. **Science.** `military_power` sums the strength of the units a rival
//!    HAS; it says nothing about the units their next fifty turns of research
//!    field, and nothing about ours. Tech count is public (the score
//!    breakdown), and `damage` is `30·e^((att−def)/25)`: ten points of
//!    strength — one unit tier, six to eight techs — is a 1.5× blow each
//!    way. A neighbour ahead in science is a neighbour whose walls and
//!    garrison get stronger while we march; one behind is the weaker enemy
//!    the operator names.
//! 2. **The city, not the empire.** What takes a city is the strength AT it
//!    — its own strength, its walls, the defenders within reach — against
//!    the force we can put on its ring. The 1.32× rule compares empires and
//!    is satisfied by a navy on the other coast.
//! 3. **Holding it.** `campaign_city_value` charges `occupation_risk` for
//!    loyalty pressure but never refuses a city that flips back in eight
//!    turns; `should_defer_city_capture` refuses only the capital-first case.
//!
//! ## The gene `city-campaign`
//!
//! [`AdvancedAi::plan_city_campaign`] appraises every met major with a city
//! within [`CAMPAIGN_REACH`] of ours on public facts alone — military power
//! and tech count ([`AdvancedAi::appraise_neighbour`]) — and keeps the ones
//! we out-muscle by [`CAMPAIGN_POWER_RATIO`] and do not trail by more than
//! [`CAMPAIGN_TECH_DEFICIT_MAX`] techs (or out-muscle by
//! [`CAMPAIGN_OVERWHELMING_RATIO`] regardless). Each of their cities is
//! priced by [`AdvancedAi::campaign_city_requirement`]: the strength at the
//! city — defenders within [`CAMPAIGN_DEFENDER_RADIUS`], the city's own
//! strength, its walls at [`WALL_STRENGTH_PER_100_HP`] — with the tech gap
//! moving every defender by [`TECH_STRENGTH_PER_TECH`] a tech, times
//! [`CAMPAIGN_SUPERIORITY`], which is the spare: the bodies the force can
//! lose to the garrison and the walls and still take the city. A city is
//! holdable when the loyalty its capture projects
//! (`population_loyalty_delta_with_capture`, the engine's own pressure
//! arithmetic) is at least [`CAMPAIGN_HOLD_LOYALTY_FLOOR`] a turn and the
//! capital-first rule does not defer it. The plan is the cheapest holdable
//! city relative to the field army, drawn only once the army can already
//! afford [`CAMPAIGN_PLAN_FRACTION`] of it (Conquest production fills the
//! rest; a plan the army is nowhere near would be the permanent Conquest
//! posture the 2026-08-15 Babylon war was), then up to
//! [`CAMPAIGN_MAX_CITIES`] more of the same rival's cities, each within
//! [`CAMPAIGN_HOP`] of the last and fitting inside
//! [`CAMPAIGN_SEQUEL_FRACTION`] of the army, because the first city costs
//! bodies.
//!
//! The plan is read in three places. `assess` takes Conquest while a plan
//! stands and points the campaign at the plan's rival and its first city
//! still in enemy hands ([`AdvancedAi::campaign_target`],
//! [`AdvancedAi::campaign_objective_city`]). The declaration in
//! `advanced_diplomacy` replaces the empire ratio with the city's own bill
//! ([`AdvancedAi::campaign_launch_ready`]): the bodies on the staging ring
//! must carry [`CampaignPlan::requirement`] strength and
//! [`CampaignPlan::bodies`] bodies, one of them a capturer. And once every
//! planned city is ours the peace desk offers peace
//! ([`AdvancedAi::city_campaign_diplomacy`]), the way the raid closes when
//! it has paid. A Domination campaign on the active one-war front instead
//! leaves peace to the war desk, so taking a border city does not end the
//! advance toward a required capital. After peace, [`CAMPAIGN_REPEAT_COOLDOWN`]
//! turns pass before the next plan. A plan not launched within
//! [`CAMPAIGN_PATIENCE`] standard turns is
//! dropped and re-drawn; while at peace it is refreshed every turn so the
//! target follows the board, keeping its age when the rival is the same.
//!
//! ## The gene `campaign-pillage`
//!
//! [`AdvancedAi::campaign_pillage_step`]: a soldier at war standing on a
//! tile it may pillage spends the movement it was NOT going to use on the
//! pillage — when it cannot move any further this turn (the engine pays a
//! step only from full movement or from at least the step's cost, so a
//! leftover fraction is real and otherwise wasted), when its force is
//! holding, mustering or recovering, or when it stands in the siege ring
//! with its blow declined. It runs AFTER the attack scan — a blow always
//! comes first, and `consume_unit_attack` zeroes movement, so a unit that
//! struck never reaches it — and BEFORE the march, and it refuses whenever
//! the march could still carry an advancing unit, so no pillage costs a
//! tile of advance. The heal half of a pillage is `pillage-to-heal`'s and
//! the raid's prizes are `raid-pillage-prizes`'; this is the campaign's own
//! leftover movement, worth `plunder × (era + 1)` to us and the tile to
//! them.
//!
//! Both genes are off in `AdvancedAi::new()` and `legacy()`, `Kind::OptIn`
//! rows in `genes.rs`, byte-identical when off, and priced apart so the
//! screen says which half pays.

use super::{AdvancedAi, ForceGroup, ForcePosture, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{effective_strength, Action, City, Game};
use crate::think;
use crate::Pos;

/// A planned city must lie within this many tiles of one of ours — the
/// same reach the declaration's `close_enough` already asks for.
pub(crate) const CAMPAIGN_REACH: i32 = 18;
/// The next city of a plan lies within this many tiles of the one before
/// it: the army walks on, it does not re-deploy.
pub(crate) const CAMPAIGN_HOP: i32 = 8;
/// Our military power over the neighbour's, both public, for the neighbour
/// to count as weaker.
///
/// ## 🔴 MEASURED 2026-09-10: THIS BAR IS UNREACHABLE AT EMPEROR, AND THE
/// ## WHOLE GENE IS THEREFORE INERT AT THE RUNG THE LADDER PLAYS.
///
/// `city-campaign-2` ships **on** and ranks **17th**. It draws **zero plans**
/// in 270 recorded games — 30 at Emperor in the deployment shape
/// (`--difficulty emperor --rivals firaxis-mix --handicap rivals
/// --rival-chairs 5 --deployment-genome`, `docs/fidelity/`) and 240 at Prince.
/// `campaign:planned` is 0 in every one of them, so `campaign:declared` and
/// `campaign:taken` are 0 too.
///
/// The reason is this constant, and it is arithmetic rather than tuning.
/// Our military against the best rival's, at the end of the game:
///
/// | rung | median ratio | seats clearing 1.25 | clearing 2.0 |
/// |---|---:|---:|---:|
/// | Prince | 0.56 | 21 of 240 (9%) | 3 |
/// | **Emperor** | **0.36** | **0 of 30** | **0** |
///
/// At Emperor the best rival is roughly three times our size and the ratio
/// never once reaches 1.15, let alone 1.25. `weak_enough` can never answer
/// true, so `plan_city_campaign` never keeps a neighbour, so no plan is drawn
/// and no city is ever taken by this path — 0 captures in those 30 games
/// against 29 across the 240 Prince seats, which arrive by other routes.
///
/// ⚠⚠ **DO NOT LOWER THIS BAR.** The bar is not the defect; the army is. A
/// seat that attacks at 0.36 power does not take a city, it loses its units —
/// the live record already reads 0.45 kills per loss and 65 cities lost
/// against 2 taken. Lowering the admission would convert an inert gene into a
/// harmful one. What has to move is the size of the army, which is an economy
/// question, not a campaign-gating one.
///
/// ⚠ It also explains a null that looked like a strategy result:
/// `early-conquest-opening` screens negative and pairing it with
/// `conquest-takes-the-soft-city` did not help (240 seats, interaction
/// −8.33 pp at z −0.87, which `gene_screen` itself labels noise). Target
/// SELECTION cannot matter while no target is ever selected.
///
/// ⚠ And the gene's own ranking is a Prince number. Every standard screen runs
/// at `difficulty: "prince"`, so +9/+26/+21 wins per 10k were earned at the
/// one rung where this bar is sometimes reachable. See #3427 and #3430.
pub(crate) const CAMPAIGN_POWER_RATIO: f64 = 1.25;
/// At this ratio the neighbour is weaker whatever its science says.
pub(crate) const CAMPAIGN_OVERWHELMING_RATIO: f64 = 2.0;
/// A neighbour ahead of us by more techs than this is not weaker, whatever
/// its army counts today: its next units out-tier ours.
pub(crate) const CAMPAIGN_TECH_DEFICIT_MAX: usize = 3;
/// What a tech of lead is worth on every defender's strength: a unit tier
/// is ten points and six to eight techs apart.
pub(crate) const TECH_STRENGTH_PER_TECH: f64 = 1.5;
/// The tech edge saturates at a tier and a half.
pub(crate) const TECH_STRENGTH_CAP: f64 = 15.0;
/// A hundred points of wall count as this much defending strength: melee
/// blows land at 15% through walls and the city shoots back while they
/// stand.
pub(crate) const WALL_STRENGTH_PER_100_HP: f64 = 10.0;
/// ⭐ THE SPARE. The force at the city carries this much of the strength
/// against it: the bodies it can lose to the garrison and the walls and
/// still take the city.
pub(crate) const CAMPAIGN_SUPERIORITY: f64 = 1.5;
/// One body above what the strength arithmetic asks, so a loss on the
/// march does not send the force back to the ring.
pub(crate) const CAMPAIGN_SPARE_BODIES: usize = 1;
/// Never fewer bodies than the shipped formation floor.
pub(crate) const CAMPAIGN_MIN_BODIES: usize = 3;
/// A captured city whose projected loyalty per turn is at least this holds:
/// from 100 that is twenty-five turns before a flip, time enough for the
/// pressure of the cities we take beside it.
pub(crate) const CAMPAIGN_HOLD_LOYALTY_FLOOR: f64 = -4.0;
/// A plan names at most this many cities.
pub(crate) const CAMPAIGN_MAX_CITIES: usize = 3;
/// The field army must already carry this fraction of the first city's
/// bill for a plan to be drawn. ⚠ At one half the first probe parked the
/// empire in Conquest posture waiting for the other half — on-seats finished
/// with 0.56 fewer cities and a fifth less army (the war-freezes-expansion
/// trap); three quarters keeps the wait short.
pub(crate) const CAMPAIGN_PLAN_FRACTION: f64 = 0.75;
/// A later city of the plan must fit inside this fraction of the army the
/// plan was drawn with — the first city costs bodies.
pub(crate) const CAMPAIGN_SEQUEL_FRACTION: f64 = 0.8;
/// Version two is a finishable opportunity, not a fresh expedition: its sole
/// objective must be this close to the nearest city of ours. The original's
/// eighteen tiles is a sound outer campaign reach, but it lets a new plan pull
/// the whole field army across a frontier before the city is actually staged.
pub(crate) const CAMPAIGN_V2_REACH: i32 = 12;
/// No plan before this standard turn, matching the declaration's own floor.
pub(crate) const CAMPAIGN_MIN_TURN: u32 = 35;
/// A plan not launched within this many standard turns is dropped.
pub(crate) const CAMPAIGN_PATIENCE: u32 = 20;
/// The staged version has no reason to hold Conquest for a full expedition's
/// twenty turns: five turns cover a Formal War preparation and the force is
/// already on the ring. Ten gives that clock room while bounding a failed
/// opportunity before it freezes ordinary development.
pub(crate) const CAMPAIGN_V2_PATIENCE: u32 = 10;
/// `city-campaign-3`: a plan drawn in a war already open takes its city
/// within this many standard turns of the war, or the war reads no-go. The
/// operator's own horizon: "are we pushing in the next 20 turns?"
pub(crate) const CAMPAIGN_V3_CLOCK: u32 = 20;
/// After a campaign closes in peace — or a plan expires unlaunched — no plan
/// for this many standard turns (`campaign_retry_after`).
pub(crate) const CAMPAIGN_REPEAT_COOLDOWN: u32 = 15;
/// Defenders this close to a city are the city's.
pub(crate) const CAMPAIGN_DEFENDER_RADIUS: i32 = 6;
/// A unit this close to the objective city is in its siege ring.
pub(crate) const CAMPAIGN_RING: i32 = 2;
/// A body with no army to average has this strength: a Warrior's.
const DEFAULT_BODY_STRENGTH: f64 = 20.0;
/// `war-bill-prices-the-tier-gap`: a unit tier ahead on the field multiplies
/// the bill by `exp(gap / TIER_GAP_SCALE)`, where the gap is the strength by
/// which the rival's best land unit outclasses ours (melee against melee,
/// ranged against ranged). Twenty-five strength is roughly one era of land
/// units: Archer 25 to Crossbowman 40, Swordsman 36 to Musketman 55.
pub(crate) const TIER_GAP_SCALE: f64 = 25.0;
/// `war-bill-prices-the-tier-gap`: the bill is never raised more than this
/// many times over, so a gap read from a stale or partial roster cannot make
/// every city of a rival unaffordable forever.
pub(crate) const TIER_GAP_FACTOR_CAP: f64 = 3.0;
/// `war-bill-prices-the-tier-gap`: from this gap on, out-muscling a rival
/// [`CAMPAIGN_OVERWHELMING_RATIO`] times no longer waives its tech lead.
/// Fifteen strength is a Crossbowman over an Archer, a Musketman over a
/// Man-at-Arms: the margin by which one side one-shots the other's line.
pub(crate) const TIER_GAP_NO_WAIVER: f64 = 15.0;

/// The campaign this controller has drawn against one neighbour.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CampaignPlan {
    /// The rival whose cities these are.
    pub(crate) target: usize,
    /// The cities to take, in marching order; a city taken or lost to the
    /// rival is dropped at the start of every turn.
    pub(crate) cities: Vec<u32>,
    /// The friendly strength the first city asks on the staging ring, spare
    /// included.
    pub(crate) requirement: f64,
    /// The bodies the first city asks on the staging ring, spare included.
    pub(crate) bodies: usize,
    /// The turn the plan was drawn.
    pub(crate) planned: u32,
    /// The turn the war on `target` was found open under this plan.
    pub(crate) declared: Option<u32>,
    /// Planned cities captured so far.
    pub(crate) taken: usize,
}

/// A neighbour on public facts: military power and tech count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NeighbourAppraisal {
    pub(crate) rival: usize,
    /// Our military power over theirs.
    pub(crate) power_ratio: f64,
    /// Our tech count minus theirs.
    pub(crate) tech_lead: i64,
    /// The nearest pair of our city and theirs.
    pub(crate) distance: i32,
}

impl NeighbourAppraisal {
    /// A neighbour we can take a city from: in reach, out-muscled, and not
    /// out-teching us — or out-muscled outright.
    pub(crate) fn weak_enough(&self) -> bool {
        self.distance <= CAMPAIGN_REACH
            && (self.power_ratio >= CAMPAIGN_OVERWHELMING_RATIO
                || (self.power_ratio >= CAMPAIGN_POWER_RATIO
                    && self.tech_lead >= -(CAMPAIGN_TECH_DEFICIT_MAX as i64)))
    }

    /// The strength the tech gap takes off (or adds to) every defender.
    pub(crate) fn tech_strength_edge(&self) -> f64 {
        (self.tech_lead as f64 * TECH_STRENGTH_PER_TECH)
            .clamp(-TECH_STRENGTH_CAP, TECH_STRENGTH_CAP)
    }
}

/// What one city asks of the force that takes it, and whether it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CityRequirement {
    /// Friendly strength on the ring, spare included.
    pub(crate) strength: f64,
    /// Bodies on the ring, spare included.
    pub(crate) bodies: usize,
    /// The capture projects loyalty at or above the floor and is not
    /// deferred by the capital-first rule.
    pub(crate) holdable: bool,
}

impl AdvancedAi {
    /// Carry campaign and strategic city targets through a live rebuild.
    /// Native city IDs are reallocated even when the host city is unchanged.
    /// Keep location identity, including actual ownership changes, so normal
    /// campaign maintenance can distinguish captures from missing cities.
    pub fn remap_campaign_city_memory(&mut self, previous: &Game, next: &Game) {
        let remap = |id: u32| {
            previous
                .cities
                .get(&id)
                .and_then(|city| next.city_at(city.pos))
        };
        if let Some(plan) = self.plan.as_mut() {
            plan.target_city = plan.target_city.and_then(remap);
            plan.threatened_city = plan.threatened_city.and_then(remap);
        }
        if let Some(campaign) = self.campaign.as_mut() {
            let had_objectives = !campaign.cities.is_empty();
            campaign.cities = campaign.cities.iter().filter_map(|id| remap(*id)).collect();
            // A vanished objective is not a capture and cannot keep a stale
            // campaign pinned to whatever inherited its old numeric ID.
            // An already-completed plan keeps its capture history until the
            // normal war/peace maintenance retires it.
            if had_objectives && campaign.cities.is_empty() {
                self.campaign = None;
            }
        }
    }

    /// Either version of the city-campaign family owns the shared plan.  The
    /// treatment toggles make the versions exclusive, but spelling the family
    /// predicate here keeps every consumer of the plan on the same contract.
    pub(super) fn city_campaign_active(&self) -> bool {
        // `early-conquest-opening` hands its DECLARED campaign to this module
        // by writing the plan directly, so the plan readers below — which are
        // what `assess` consults — must accept it. The predicate widens only
        // while that opening owns the plan, not whenever its flag is on: a
        // bare flag here would send `maintain_city_campaign` below into
        // `plan_city_campaign`, and the gene would ship city-campaign v1's
        // planner with it. Exactly the shipped predicate with the gene off.
        // See `advanced/early_conquest.rs`.
        self.city_campaign
            || self.city_campaign_2
            || self.city_campaign_3
            || self.conquest_owns_the_campaign()
    }

    /// Version two's staged-only plan at peace. Version three keeps it and
    /// adds the war in hand, so both read this.
    fn campaign_staged_only(&self) -> bool {
        self.city_campaign_2 || self.city_campaign_3
    }

    /// Whether a plan stands to read: the gene is on, the rival is alive and
    /// a legal target, and a planned city is still theirs.
    pub(crate) fn city_campaign_stands(&self, g: &Game, pid: usize) -> bool {
        self.city_campaign_active()
            && self.campaign.as_ref().is_some_and(|plan| {
                g.players
                    .get(plan.target)
                    .is_some_and(|player| player.alive)
                    && self.campaign_target_legal(g, pid, plan.target)
                    && plan.cities.iter().any(|cid| {
                        g.cities
                            .get(cid)
                            .is_some_and(|city| city.owner == plan.target)
                    })
            })
    }

    /// The plan's rival, for `assess` to aim the campaign at.
    pub(crate) fn campaign_target(&self, g: &Game, pid: usize) -> Option<usize> {
        self.city_campaign_stands(g, pid)
            .then(|| self.campaign.as_ref().map(|plan| plan.target))
            .flatten()
    }

    /// The plan's first city still in the rival's hands, when `assess` has
    /// aimed the campaign at the plan's rival.
    pub(crate) fn campaign_objective_city(
        &self,
        g: &Game,
        pid: usize,
        target: Option<usize>,
    ) -> Option<u32> {
        if !self.city_campaign_stands(g, pid) {
            return None;
        }
        let plan = self.campaign.as_ref()?;
        if target != Some(plan.target) {
            return None;
        }
        plan.cities.iter().copied().find(|cid| {
            g.cities
                .get(cid)
                .is_some_and(|city| city.owner == plan.target)
        })
    }

    /// Our field army: land soldiers that can take or shell a city, above
    /// the withdraw line.
    pub(crate) fn campaign_field_army(&self, g: &Game, pid: usize) -> Vec<u32> {
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && (spec.is_melee_capable() || spec.has_ranged_attack())
                    && unit.hp as f64 > self.base.w.withdraw_hp
            })
            .collect()
    }

    /// The strength of a set of our units, wounds priced.
    pub(crate) fn campaign_strength_of(g: &Game, units: &[u32]) -> f64 {
        units
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .map(|unit| effective_strength(g.unit_strength(unit, true), unit.hp))
            .sum()
    }

    /// A neighbour on public facts: `None` for ourselves, the dead, minors,
    /// barbarians, a major we have not met and are not at war with, one the
    /// campaign may not legally target, and one with no cities.
    pub(crate) fn appraise_neighbour(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<NeighbourAppraisal> {
        let player = g.players.get(rival)?;
        if rival == pid || !player.alive || player.is_minor || player.is_barbarian {
            return None;
        }
        if !g.has_met(pid, rival) && !g.is_at_war(pid, rival) {
            return None;
        }
        if !self.campaign_target_legal(g, pid, rival) {
            return None;
        }
        let mine = g.player_city_ids(pid);
        let theirs = g.player_city_ids(rival);
        let distance = mine
            .iter()
            .flat_map(|a| {
                theirs
                    .iter()
                    .map(move |b| g.wdist(g.cities[a].pos, g.cities[b].pos))
            })
            .min()?;
        let power_ratio = g.military_power(pid) / g.military_power(rival).max(1.0);
        let tech_lead = g.players[pid].techs.len() as i64 - player.techs.len() as i64;
        Some(NeighbourAppraisal {
            rival,
            power_ratio,
            tech_lead,
            distance,
        })
    }

    /// What `city` asks of the force that takes it: the defenders within
    /// [`CAMPAIGN_DEFENDER_RADIUS`], the city's own strength and its walls,
    /// every one of them moved by the tech edge, times the spare — and
    /// whether the capture holds.
    pub(crate) fn campaign_city_requirement(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        appraisal: &NeighbourAppraisal,
        average_body: f64,
    ) -> CityRequirement {
        let city = &g.cities[&city_id];
        // See `war_bill_tier_factor`: exactly 1.0 with the gene off.
        let factor = self.war_bill_tier_factor(g, pid, city.owner);
        // `tier-gap-priced-once`: a tier factor above 1 already prices the
        // tech gap, so the tech edge does not add it again, and the factor
        // multiplies the field defenders only; the city's own strength is
        // its best unit's less 10 and carries the gap itself. Live King G129
        // (Mpinda): 304 = (city 39 + edge 15) x 1.5 x 3.0 x 1.25 with no
        // defender at all, held off at 220 power against 103.
        let once = self.tier_gap_priced_once && factor > 1.0;
        let edge = if once {
            0.0
        } else {
            appraisal.tech_strength_edge()
        };
        let defenders: f64 = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == city.owner && g.wdist(unit.pos, city.pos) <= CAMPAIGN_DEFENDER_RADIUS
            })
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .map(|unit| (effective_strength(g.unit_strength(unit, true), unit.hp) - edge).max(0.0))
            .sum();
        let walls = city.wall_hp.max(0) as f64 / 100.0 * WALL_STRENGTH_PER_100_HP;
        let at_city = (g.city_strength(city_id) - edge).max(0.0) + walls;
        let strength = if once {
            (defenders * factor + at_city) * CAMPAIGN_SUPERIORITY
        } else {
            (defenders + at_city) * CAMPAIGN_SUPERIORITY * factor
        };
        let bodies = ((strength / average_body.max(1.0)).ceil() as usize).max(CAMPAIGN_MIN_BODIES)
            + CAMPAIGN_SPARE_BODIES;
        let holdable = !Self::should_defer_city_capture(g, pid, city_id)
            && Self::population_loyalty_delta_with_capture(g, pid, city_id, true)
                >= CAMPAIGN_HOLD_LOYALTY_FLOOR;
        CityRequirement {
            strength,
            bodies,
            holdable,
        }
    }

    /// `war-bill-prices-the-tier-gap`: the strongest melee and ranged land
    /// strength `owner` has on the field: its own living land military
    /// units. A tier unlocked but not fielded fights no battle (live King
    /// civvis-20261005T045443Z, game 101, had Crossbowmen unlocked and
    /// fielded Archers).
    fn tier_fielded_land(g: &Game, owner: usize) -> (f64, f64) {
        let mut melee: f64 = 0.0;
        let mut ranged: f64 = 0.0;
        for unit in g.units.values().filter(|unit| unit.owner == owner) {
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || matches!(spec.domain.as_deref(), Some("sea" | "air")) {
                continue;
            }
            if spec.is_melee_capable() {
                melee = melee.max(spec.strength);
            }
            ranged = ranged.max(spec.ranged_strength);
        }
        (melee, ranged)
    }

    /// `war-bill-prices-the-tier-gap`: the strongest melee and ranged land
    /// strength `owner` can train now — its own catalogue (uniques for its
    /// civilization, foreign uniques dropped), unlocked by its techs and
    /// civics and not obsolete — or has already fielded, whichever is more.
    /// Strategic resources are not required: an AI with Gunpowder nearly
    /// always holds the Niter for its Musketmen.
    fn tier_unlocked_land(g: &Game, owner: usize) -> (f64, f64) {
        let (mut melee, mut ranged) = Self::tier_fielded_land(g, owner);
        for unit in Self::player_unit_catalog(g, owner) {
            let spec = &g.rules.units[unit];
            if spec.class != "military"
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || !Self::war_unit_unlocked(g, owner, unit)
            {
                continue;
            }
            if spec.is_melee_capable() {
                melee = melee.max(spec.strength);
            }
            ranged = ranged.max(spec.ranged_strength);
        }
        (melee, ranged)
    }

    /// `war-bill-prices-the-tier-gap`: the strength by which `rival`'s best
    /// land units outclass ours — the larger of melee over melee and ranged
    /// over ranged — or zero when we match or out-tier it. An army that
    /// fields no ranged unit meets the rival's ranged line with its melee
    /// line. Zero with the gene off.
    pub(crate) fn war_bill_tier_gap(&self, g: &Game, pid: usize, rival: usize) -> f64 {
        if !self.war_bill_prices_the_tier_gap || rival == pid || rival >= g.players.len() {
            return 0.0;
        }
        let (our_melee, our_ranged) = Self::tier_fielded_land(g, pid);
        // `tier-gap-reads-the-fielded-line`: the rival's line is what it
        // fields (its unlocked catalogue only when it fields no land
        // soldier), and ours is the better of our fielded ranged and melee
        // strength — a stale Archer beside our Musketmen is not our line.
        if self.tier_gap_reads_the_fielded_line {
            let (fielded_melee, fielded_ranged) = Self::tier_fielded_land(g, rival);
            let (their_melee, their_ranged) = if fielded_melee > 0.0 || fielded_ranged > 0.0 {
                (fielded_melee, fielded_ranged)
            } else {
                Self::tier_unlocked_land(g, rival)
            };
            let our_line = our_ranged.max(our_melee);
            return (their_melee - our_melee)
                .max(their_ranged - our_line)
                .max(0.0);
        }
        let (their_melee, their_ranged) = Self::tier_unlocked_land(g, rival);
        let our_ranged = if our_ranged > 0.0 {
            our_ranged
        } else {
            our_melee
        };
        (their_melee - our_melee)
            .max(their_ranged - our_ranged)
            .max(0.0)
    }

    /// `war-bill-prices-the-tier-gap`: what a city of `rival` costs over its
    /// tech-edge bill. Live King civvis-20261005T045443Z (game 101) planned
    /// Gwangju at 2.85 times Korea's power and five techs behind; the bill's
    /// tech edge (1.5 a tech, +7.5 a defender) priced a Musketman (55) and a
    /// Hwacha (60) as if they were our Men-at-Arms (45) and Archers (25).
    /// Hwachas one-shot four full-health Archers and the siege never brought
    /// Gwangju under 181. `exp(gap / 25)`, capped at [`TIER_GAP_FACTOR_CAP`];
    /// exactly 1.0 with the gene off or no gap.
    pub(crate) fn war_bill_tier_factor(&self, g: &Game, pid: usize, rival: usize) -> f64 {
        let gap = self.war_bill_tier_gap(g, pid, rival);
        if gap <= 0.0 {
            return 1.0;
        }
        (gap / TIER_GAP_SCALE).exp().min(TIER_GAP_FACTOR_CAP)
    }

    /// [`NeighbourAppraisal::weak_enough`], except that under
    /// `war-bill-prices-the-tier-gap` out-muscling a rival does not waive a
    /// tech deficit that stands a unit tier ([`TIER_GAP_NO_WAIVER`]) behind
    /// it: numbers do not answer a line that one-shots ours.
    pub(crate) fn campaign_weak_enough(
        &self,
        g: &Game,
        pid: usize,
        appraisal: &NeighbourAppraisal,
    ) -> bool {
        if !appraisal.weak_enough() {
            return false;
        }
        if self.war_bill_tier_gap(g, pid, appraisal.rival) < TIER_GAP_NO_WAIVER {
            return true;
        }
        appraisal.power_ratio >= CAMPAIGN_POWER_RATIO
            && appraisal.tech_lead >= -(CAMPAIGN_TECH_DEFICIT_MAX as i64)
    }

    /// The nearest of our cities to `pos`.
    fn campaign_core_distance(g: &Game, pid: usize, pos: Pos) -> i32 {
        g.player_city_ids(pid)
            .into_iter()
            .map(|cid| g.wdist(g.cities[&cid].pos, pos))
            .min()
            .unwrap_or(i32::MAX)
    }

    /// ⭐ THE PLAN: the cheapest holdable city of a weaker neighbour relative
    /// to the field army, then up to [`CAMPAIGN_MAX_CITIES`] of that rival's
    /// cities within a hop of the last, each fitting the army with the
    /// first city's cost taken out. `None` before the turn floor, with one
    /// city, with no weaker neighbour, or with no holdable city the army can
    /// already afford three quarters of.
    pub(crate) fn plan_city_campaign(&self, g: &Game, pid: usize) -> Option<CampaignPlan> {
        if g.turn < g.standard_duration(CAMPAIGN_MIN_TURN) || g.player_city_ids(pid).len() < 2 {
            return None;
        }
        let army = self.campaign_field_army(g, pid);
        let army_strength = Self::campaign_strength_of(g, &army);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            army_strength / army.len() as f64
        };
        let mut best: Option<((f64, i32, u32), NeighbourAppraisal, CityRequirement)> = None;
        for rival in 0..g.players.len() {
            let Some(appraisal) = self.appraise_neighbour(g, pid, rival) else {
                continue;
            };
            if !self.campaign_weak_enough(g, pid, &appraisal) {
                continue;
            }
            for city in g.cities.values().filter(|city| city.owner == rival) {
                let core_distance = Self::campaign_core_distance(g, pid, city.pos);
                if core_distance > CAMPAIGN_REACH {
                    continue;
                }
                let requirement =
                    self.campaign_city_requirement(g, pid, city.id, &appraisal, average_body);
                if !requirement.holdable
                    || army_strength < requirement.strength * CAMPAIGN_PLAN_FRACTION
                {
                    continue;
                }
                let key = (
                    requirement.strength / army_strength.max(1.0),
                    core_distance,
                    city.id,
                );
                if best.as_ref().is_none_or(|(held, _, _)| key < *held) {
                    best = Some((key, appraisal, requirement));
                }
            }
        }
        let ((_, _, first), appraisal, requirement) = best?;
        let mut cities = vec![first];
        let mut last = g.cities[&first].pos;
        let mut remaining: Vec<&City> = g
            .cities
            .values()
            .filter(|city| city.owner == appraisal.rival && city.id != first)
            .collect();
        while cities.len() < CAMPAIGN_MAX_CITIES {
            let next = remaining
                .iter()
                .enumerate()
                .filter(|(_, city)| g.wdist(last, city.pos) <= CAMPAIGN_HOP)
                .filter(|(_, city)| {
                    let bill =
                        self.campaign_city_requirement(g, pid, city.id, &appraisal, average_body);
                    bill.holdable && bill.strength <= army_strength * CAMPAIGN_SEQUEL_FRACTION
                })
                .min_by_key(|(_, city)| (g.wdist(last, city.pos), city.id))
                .map(|(index, _)| index);
            let Some(index) = next else {
                break;
            };
            let city = remaining.remove(index);
            cities.push(city.id);
            last = city.pos;
        }
        Some(CampaignPlan {
            target: appraisal.rival,
            cities,
            requirement: requirement.strength,
            bodies: requirement.bodies,
            planned: g.turn,
            declared: None,
            taken: 0,
        })
    }

    /// The only force version two accepts: the units already on the ordinary
    /// three-to-five staging ring. The existing `staged_campaign_units` owns
    /// the terrain, health, domain, and peacetime-access rules, so v2 cannot
    /// mistake an empire-wide roster or a merely nearby force for readiness.
    fn campaign_v2_staged_force(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        objective: Pos,
    ) -> Vec<u32> {
        self.staged_campaign_units(g, pid, target, objective)
    }

    /// Version two of `city-campaign`: convert an already staged generic
    /// Conquest objective into a single, nearby holdable city only when that
    /// ring clears the city's complete spare-included bill. It deliberately
    /// never starts an expedition or appends a sequel: v1's screens showed
    /// many plans and wars but almost no planned captures, so a city that has
    /// paid is the boundary of the operation rather than permission to extend
    /// it.
    pub(crate) fn plan_city_campaign_2(&self, g: &Game, pid: usize) -> Option<CampaignPlan> {
        if g.turn < g.standard_duration(CAMPAIGN_MIN_TURN) || g.player_city_ids(pid).len() < 2 {
            return None;
        }
        let strategic = self
            .plan
            .as_ref()
            .filter(|plan| plan.strategy == GrandStrategy::Conquest)?;
        let target = strategic.target_player?;
        let city_id = strategic.target_city?;
        let city = g.cities.get(&city_id).filter(|city| city.owner == target)?;
        if Self::campaign_core_distance(g, pid, city.pos) > CAMPAIGN_V2_REACH {
            return None;
        }
        let appraisal = self.appraise_neighbour(g, pid, target)?;
        if !self.campaign_weak_enough(g, pid, &appraisal) {
            return None;
        }
        let army = self.campaign_field_army(g, pid);
        let army_strength = Self::campaign_strength_of(g, &army);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            army_strength / army.len() as f64
        };
        let requirement = self.campaign_city_requirement(g, pid, city_id, &appraisal, average_body);
        let staged = self.campaign_v2_staged_force(g, pid, target, city.pos);
        let staged_strength = Self::campaign_strength_of(g, &staged);
        let has_capturer = staged
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable());
        if !requirement.holdable
            || staged_strength + 1e-9 < requirement.strength
            || staged.len() < requirement.bodies
            || !has_capturer
        {
            return None;
        }
        Some(CampaignPlan {
            target,
            cities: vec![city_id],
            requirement: requirement.strength,
            bodies: requirement.bodies,
            planned: g.turn,
            declared: None,
            taken: 0,
        })
    }

    /// Re-price a v2 objective from the current board before letting it keep
    /// the Conquest posture. The selected city never changes underneath its
    /// staged force; if its garrison, loyalty, or exact ring no longer clears
    /// the bill, the opportunity simply disappears instead of becoming the
    /// next long expedition.
    fn refresh_city_campaign_2(&self, g: &Game, pid: usize, plan: &mut CampaignPlan) -> bool {
        let [city_id] = plan.cities.as_slice() else {
            return false;
        };
        let Some(city) = g
            .cities
            .get(city_id)
            .filter(|city| city.owner == plan.target)
        else {
            return false;
        };
        if Self::campaign_core_distance(g, pid, city.pos) > CAMPAIGN_V2_REACH {
            return false;
        }
        let Some(appraisal) = self.appraise_neighbour(g, pid, plan.target) else {
            return false;
        };
        if !self.campaign_weak_enough(g, pid, &appraisal) {
            return false;
        }
        let army = self.campaign_field_army(g, pid);
        let army_strength = Self::campaign_strength_of(g, &army);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            army_strength / army.len() as f64
        };
        let requirement =
            self.campaign_city_requirement(g, pid, *city_id, &appraisal, average_body);
        let staged = self.campaign_v2_staged_force(g, pid, plan.target, city.pos);
        if !requirement.holdable
            || Self::campaign_strength_of(g, &staged) + 1e-9 < requirement.strength
            || staged.len() < requirement.bodies
            || !staged
                .iter()
                .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable())
        {
            return false;
        }
        plan.requirement = requirement.strength;
        plan.bodies = requirement.bodies;
        true
    }

    /// `city-campaign-3`: whether the war with `rival` is one the war in
    /// hand plans for — an open war with a living major we may target, not
    /// the launcher war (`advanced/launcher_war.rs` raids its pads and owns
    /// that front), and not on the Domination lane, whose war desk chooses
    /// capitals on its own.
    fn war_in_hand_rival(&self, g: &Game, pid: usize, rival: usize) -> bool {
        rival != pid
            && g.players
                .get(rival)
                .is_some_and(|player| player.alive && !player.is_minor && !player.is_barbarian)
            && g.is_at_war(pid, rival)
            && self.active_victory_target(g) != Some(VictoryTarget::Domination)
            && !self.launcher_keeps_the_war(g, pid, rival)
            && !self.launcher_war_opens(g, pid, rival)
    }

    /// `city-campaign-3`: the go/no-go on one war in hand. The cheapest city
    /// of `rival` within [`CAMPAIGN_V2_REACH`] of ours that holds after the
    /// capture and whose whole spare-included bill — strength, bodies and a
    /// capturer — the field army carries today: our rough total against
    /// their rough total at that city. `None` is a no-go.
    pub(crate) fn war_in_hand_pick(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<(u32, CityRequirement)> {
        if !self.war_in_hand_rival(g, pid, rival) {
            return None;
        }
        let appraisal = self.appraise_neighbour(g, pid, rival)?;
        let army = self.campaign_field_army(g, pid);
        if !army
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable())
        {
            return None;
        }
        let army_strength = Self::campaign_strength_of(g, &army);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            army_strength / army.len() as f64
        };
        let mut best: Option<((f64, i32, u32), CityRequirement)> = None;
        for city in g.cities.values().filter(|city| city.owner == rival) {
            let core_distance = Self::campaign_core_distance(g, pid, city.pos);
            if core_distance > CAMPAIGN_V2_REACH {
                continue;
            }
            let bill = self.campaign_city_requirement(g, pid, city.id, &appraisal, average_body);
            if !bill.holdable || army_strength + 1e-9 < bill.strength || army.len() < bill.bodies {
                continue;
            }
            let key = (
                bill.strength / army_strength.max(1.0),
                core_distance,
                city.id,
            );
            if best.as_ref().is_none_or(|(held, _)| key < *held) {
                best = Some((key, bill));
            }
        }
        best.map(|((_, _, city), bill)| (city, bill))
    }

    /// War-in-hand pick for `city-campaign` (v1) during an already open major
    /// war: names the cheapest holdable border city of `rival` whose actual
    /// local defense (garrison, nearby defenders, walls — without double-
    /// counting the tech deficit that `city_strength` and `unit_strength`
    /// already reflect) our standing field army can carry today.
    pub(crate) fn war_in_hand_pick_v1(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
    ) -> Option<(u32, CityRequirement)> {
        if rival == pid
            || !g
                .players
                .get(rival)
                .is_some_and(|player| player.alive && !player.is_minor && !player.is_barbarian)
            || !g.is_at_war(pid, rival)
            || !self.campaign_target_legal(g, pid, rival)
            || self.launcher_keeps_the_war(g, pid, rival)
            || self.launcher_war_opens(g, pid, rival)
        {
            return None;
        }
        let army = self.campaign_field_army(g, pid);
        if !army
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable())
        {
            return None;
        }
        let army_strength = Self::campaign_strength_of(g, &army);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            army_strength / army.len() as f64
        };
        let mut best: Option<((f64, i32, u32), CityRequirement)> = None;
        for city in g.cities.values().filter(|city| city.owner == rival) {
            let core_distance = Self::campaign_core_distance(g, pid, city.pos);
            if core_distance > CAMPAIGN_V2_REACH {
                continue;
            }
            let holdable = !Self::should_defer_city_capture(g, pid, city.id)
                && Self::population_loyalty_delta_with_capture(g, pid, city.id, true)
                    >= CAMPAIGN_HOLD_LOYALTY_FLOOR;
            if !holdable {
                continue;
            }
            let defenders: f64 = g
                .units
                .values()
                .filter(|unit| {
                    unit.owner == rival && g.wdist(unit.pos, city.pos) <= CAMPAIGN_DEFENDER_RADIUS
                })
                .filter(|unit| {
                    let spec = &g.rules.units[unit.kind];
                    spec.class == "military" && spec.domain.as_deref() != Some("air")
                })
                .map(|unit| effective_strength(g.unit_strength(unit, true), unit.hp))
                .sum();
            let walls = city.wall_hp.max(0) as f64 / 100.0 * WALL_STRENGTH_PER_100_HP;
            let superiority = if city.wall_hp > 0 {
                CAMPAIGN_SUPERIORITY
            } else {
                1.25
            };
            let strength = (defenders + g.city_strength(city.id) + walls) * superiority;
            let bodies = ((strength / average_body.max(1.0)).ceil() as usize)
                .max(CAMPAIGN_MIN_BODIES)
                + CAMPAIGN_SPARE_BODIES;
            if army_strength + 1e-9 < strength || army.len() < bodies {
                continue;
            }
            let bill = CityRequirement {
                strength,
                bodies,
                holdable: true,
            };
            let key = (strength / army_strength.max(1.0), core_distance, city.id);
            if best.as_ref().is_none_or(|(held, _)| key < *held) {
                best = Some((key, bill));
            }
        }
        best.map(|((_, _, city), bill)| (city, bill))
    }

    /// Plan a war-in-hand capture target for `city-campaign` (v1) across all
    /// open major wars when no home city is currently threatened.
    pub(crate) fn plan_war_in_hand_v1(&self, g: &Game, pid: usize) -> Option<CampaignPlan> {
        if g.turn < g.standard_duration(CAMPAIGN_MIN_TURN)
            || g.player_city_ids(pid).len() < 2
            || self.threatened_city(g, pid).is_some()
        {
            return None;
        }
        let army_strength = Self::campaign_strength_of(g, &self.campaign_field_army(g, pid));
        let mut best: Option<((f64, usize), usize, u32, CityRequirement)> = None;
        for rival in 0..g.players.len() {
            if let Some((city, bill)) = self.war_in_hand_pick_v1(g, pid, rival) {
                let key = (bill.strength / army_strength.max(1.0), rival);
                if best.as_ref().is_none_or(|(held, ..)| key < *held) {
                    best = Some((key, rival, city, bill));
                }
            }
        }
        let (_, target, city, bill) = best?;
        Some(CampaignPlan {
            target,
            cities: vec![city],
            requirement: bill.strength,
            bodies: bill.bodies,
            planned: g.turn,
            declared: Some(g.turn),
            taken: 0,
        })
    }

    /// `city-campaign-3`: the war in hand. Version one and two refuse to plan
    /// while any major war is open, so a war that is already paid for — the
    /// faith strike's, the launcher's, the one a rival opened on us — never
    /// gets a city to take. This draws the one city the field army can take
    /// and hold against the best of those wars, already declared.
    pub(crate) fn plan_city_campaign_3(&self, g: &Game, pid: usize) -> Option<CampaignPlan> {
        if g.turn < g.standard_duration(CAMPAIGN_MIN_TURN) || g.player_city_ids(pid).len() < 2 {
            return None;
        }
        let army_strength = Self::campaign_strength_of(g, &self.campaign_field_army(g, pid));
        let mut best: Option<((f64, usize), usize, u32, CityRequirement)> = None;
        for rival in 0..g.players.len() {
            if let Some((city, bill)) = self.war_in_hand_pick(g, pid, rival) {
                let key = (bill.strength / army_strength.max(1.0), rival);
                if best.as_ref().is_none_or(|(held, ..)| key < *held) {
                    best = Some((key, rival, city, bill));
                }
            }
        }
        let (_, target, city, bill) = best?;
        Some(CampaignPlan {
            target,
            cities: vec![city],
            requirement: bill.strength,
            bodies: bill.bodies,
            planned: g.turn,
            declared: Some(g.turn),
            taken: 0,
        })
    }

    /// `city-campaign-3`: record this turn's no-go verdicts — every war in
    /// hand whose rival has no city the army can take, other than the plan's
    /// own target. A verdict from an expired clock keeps its longer date.
    fn record_war_no_go(&mut self, g: &Game, pid: usize) {
        let planned = self.campaign.as_ref().map(|plan| plan.target);
        let no_go: Vec<usize> = (0..g.players.len())
            .filter(|rival| Some(*rival) != planned)
            .filter(|rival| self.war_in_hand_rival(g, pid, *rival))
            .filter(|rival| self.war_in_hand_pick(g, pid, *rival).is_none())
            .collect();
        for rival in no_go {
            let until = self.campaign_war_no_go.entry(rival).or_insert(g.turn);
            *until = (*until).max(g.turn);
        }
    }

    /// `city-campaign-3`: whether the Objective Board leaves out the Siege
    /// row on `city`. At war with its owner, a plan that names another city
    /// of that owner keeps the army on its one objective, so everything
    /// strikes one city at once; and a war that reads no-go raises no Siege
    /// row at all, so the army holds where the enemy has to come to it
    /// instead of walking into the walls a unit at a time. `false` with the
    /// gene off, in an arena, and on the Domination lane.
    pub(crate) fn campaign_withholds_the_siege(&self, g: &Game, pid: usize, city: u32) -> bool {
        if !self.city_campaign_3
            || g.is_arena()
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
        {
            return false;
        }
        let Some(owner) = g.cities.get(&city).map(|city| city.owner) else {
            return false;
        };
        if owner == pid || !g.is_at_war(pid, owner) {
            return false;
        }
        if let Some(plan) = self
            .campaign
            .as_ref()
            .filter(|plan| plan.target == owner && !plan.cities.is_empty())
        {
            return !plan.cities.contains(&city);
        }
        self.campaign_war_no_go
            .get(&owner)
            .is_some_and(|until| *until >= g.turn)
    }

    /// One of the `campaign:*` counters the probe rows read.
    fn campaign_count(g: &mut Game, pid: usize, key: &str, by: i64) {
        *g.players[pid].counters.entry(key.to_string()).or_insert(0) += by;
    }

    /// Start of turn: drop the cities the plan has taken or lost, expire a
    /// plan never launched (and hold off the next for the cooldown), and
    /// draw or refresh one while at peace.
    pub(crate) fn maintain_city_campaign(&mut self, g: &mut Game, pid: usize) {
        // `early-conquest-opening`: while the opening's own war is under way
        // it owns the plan outright — it has already written this turn's
        // objective and does its own bookkeeping. Exactly `false` with that
        // gene off. See `advanced/early_conquest.rs`.
        if self.conquest_owns_the_campaign() {
            return;
        }
        if !self.city_campaign_active() {
            self.campaign = None;
            return;
        }
        let turn = g.turn;
        self.campaign_war_no_go.retain(|_, until| *until >= turn);
        let mut previous = self.campaign.take();
        let mut taken_this_turn = 0;
        if let Some(plan) = previous.as_mut() {
            let taken_now = plan
                .cities
                .iter()
                .filter(|cid| g.cities.get(cid).is_some_and(|city| city.owner == pid))
                .count();
            taken_this_turn = taken_now;
            if taken_now > 0 {
                plan.taken += taken_now;
                Self::campaign_count(g, pid, "campaign:taken", taken_now as i64);
            }
            plan.cities.retain(|cid| {
                g.cities
                    .get(cid)
                    .is_some_and(|city| city.owner == plan.target)
            });
            if g.is_at_war(pid, plan.target) && plan.declared.is_none() {
                plan.declared = Some(g.turn);
                Self::campaign_count(g, pid, "campaign:declared", 1);
            }
        }
        let at_war_with = |plan: &CampaignPlan| {
            g.players
                .get(plan.target)
                .is_some_and(|player| player.alive)
                && g.is_at_war(pid, plan.target)
        };
        let cooldown = g
            .turn
            .saturating_add(g.standard_duration(CAMPAIGN_REPEAT_COOLDOWN));
        // `city-campaign-3` and `city-campaign` (v1 war-in-hand): a plan whose
        // city fell on an earlier turn has had its peace offer
        // (`city_campaign_diplomacy` runs the turn the capture is counted). A
        // war that goes on after it is a war in hand again, and the next city
        // is planned below.
        if (self.city_campaign_3 || self.city_campaign)
            && taken_this_turn == 0
            && previous
                .as_ref()
                .is_some_and(|plan| at_war_with(plan) && plan.taken > 0 && plan.cities.is_empty())
        {
            previous = None;
        }
        if let Some(plan) = previous.as_ref().filter(|plan| at_war_with(plan)) {
            // `city-campaign-3` and `city-campaign` (v1 war-in-hand): the
            // war's clock. A plan that has taken nothing twenty turns into its
            // war expires and enters cooldown so the army stops feeding a
            // stalled siege.
            let clock_out = (self.city_campaign_3 || self.city_campaign)
                && plan.taken == 0
                && plan.declared.is_some_and(|declared| {
                    g.turn.saturating_sub(declared) >= g.standard_duration(CAMPAIGN_V3_CLOCK)
                });
            if clock_out {
                let target = plan.target;
                if self.city_campaign_3 {
                    let until = self.campaign_war_no_go.entry(target).or_insert(cooldown);
                    *until = (*until).max(cooldown);
                }
                self.campaign_retry_after = self.campaign_retry_after.max(cooldown);
                Self::campaign_count(g, pid, "campaign:clock_expired", 1);
                think!(self.journal(), Military, Strategy,
                       "The campaign against {} is a no-go", g.players[target].civ;
                       "{} turns into the war and no planned city taken; pausing the siege until turn {}",
                       g.turn.saturating_sub(plan.declared.unwrap_or(g.turn)), cooldown);
                self.campaign = None;
                if self.city_campaign_3 {
                    self.record_war_no_go(g, pid);
                }
                return;
            }
            // A war under way is a commitment: the plan holds until every
            // city is taken and the peace desk has closed it.
            self.campaign = Some(plan.clone());
            if self.city_campaign_3 {
                self.record_war_no_go(g, pid);
            }
            return;
        }
        if previous
            .as_ref()
            .is_some_and(|plan| plan.declared.is_some())
        {
            // The war this plan opened is over: the plan is spent, and the
            // next one waits out the cooldown.
            self.peace_until = self.peace_until.max(cooldown);
            self.campaign_retry_after = self.campaign_retry_after.max(cooldown);
            previous = None;
        }
        let major_war = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && !player.is_minor
                && !player.is_barbarian
                && g.is_at_war(pid, player.id)
        });
        if self.city_campaign && !self.city_campaign_2 && !self.city_campaign_3 && major_war {
            // Core war-in-hand planning for `city-campaign` (v1): when already
            // fighting a major war and home is not under threat, name the
            // softest holdable border city the field army can take today.
            self.campaign = if g.turn >= self.campaign_retry_after {
                self.plan_war_in_hand_v1(g, pid)
            } else {
                None
            };
            if let Some(plan) = self.campaign.clone() {
                Self::campaign_count(g, pid, "campaign:planned", 1);
                Self::campaign_count(g, pid, "campaign:war_planned", 1);
                if self.journal().wants(crate::reasoning::Level::Strategy) {
                    let name = plan
                        .cities
                        .first()
                        .and_then(|cid| g.cities.get(cid))
                        .map_or_else(String::new, |city| city.name.clone());
                    think!(self.journal(), Military, Strategy,
                           "Planning the war in hand against {}", g.players[plan.target].civ;
                           "war-in-hand: {name} asks {:.0} strength in {} bodies and the field army carries it; taken within {} turns or paused",
                           plan.requirement, plan.bodies, g.standard_duration(CAMPAIGN_V3_CLOCK));
                }
            }
            return;
        }
        if self.city_campaign_3 && major_war {
            // `city-campaign-3`: the war in hand. Versions one and two stop
            // here; this one plans inside the war it is already paying for.
            self.campaign = if g.turn >= self.campaign_retry_after {
                self.plan_city_campaign_3(g, pid)
            } else {
                None
            };
            if let Some(plan) = self.campaign.clone() {
                Self::campaign_count(g, pid, "campaign:planned", 1);
                Self::campaign_count(g, pid, "campaign:war_planned", 1);
                if self.journal().wants(crate::reasoning::Level::Strategy) {
                    let name = plan
                        .cities
                        .first()
                        .and_then(|cid| g.cities.get(cid))
                        .map_or_else(String::new, |city| city.name.clone());
                    think!(self.journal(), Military, Strategy,
                           "Planning the war in hand against {}", g.players[plan.target].civ;
                           "city-campaign-3: {name} asks {:.0} strength in {} bodies with the spare, and the field army carries it; taken within {} turns or the war is a no-go, then peace",
                           plan.requirement, plan.bodies, g.standard_duration(CAMPAIGN_V3_CLOCK));
                }
            }
            self.record_war_no_go(g, pid);
            return;
        }
        if major_war || g.turn < self.peace_until || g.turn < self.campaign_retry_after {
            self.campaign = None;
            return;
        }
        if self.campaign_staged_only() {
            if let Some(mut plan) = previous.take() {
                if self.refresh_city_campaign_2(g, pid, &mut plan) {
                    if g.turn.saturating_sub(plan.planned)
                        >= g.standard_duration(CAMPAIGN_V2_PATIENCE)
                    {
                        self.campaign_retry_after = self.campaign_retry_after.max(cooldown);
                        self.campaign = None;
                    } else {
                        self.campaign = Some(plan);
                    }
                    return;
                }
            }
        }
        let Some(mut fresh) = (if self.campaign_staged_only() {
            self.plan_city_campaign_2(g, pid)
        } else {
            self.plan_city_campaign(g, pid)
        }) else {
            self.campaign = None;
            return;
        };
        if !self.campaign_staged_only() {
            if let Some(plan) = previous.filter(|plan| plan.target == fresh.target) {
                fresh.planned = plan.planned;
            }
        }
        let patience = if self.campaign_staged_only() {
            CAMPAIGN_V2_PATIENCE
        } else {
            CAMPAIGN_PATIENCE
        };
        if g.turn.saturating_sub(fresh.planned) >= g.standard_duration(patience) {
            // The opportunity did not launch before its version's patience
            // window. Not again for the cooldown — a plan redrawn the next
            // turn would hold the Conquest posture forever.
            self.campaign_retry_after = self.campaign_retry_after.max(cooldown);
            self.campaign = None;
            return;
        }
        if fresh.planned == g.turn {
            Self::campaign_count(g, pid, "campaign:planned", 1);
        }
        if self.journal().wants(crate::reasoning::Level::Strategy) && fresh.planned == g.turn {
            let names: Vec<String> = fresh
                .cities
                .iter()
                .filter_map(|cid| g.cities.get(cid))
                .map(|city| city.name.clone())
                .collect();
            let appraisal = self.appraise_neighbour(g, pid, fresh.target);
            think!(self.journal(), Military, Strategy,
                   "Planning a campaign against {}", g.players[fresh.target].civ;
                   "{} — power {:.2}× theirs, {:+} techs; the first city asks {:.0} strength in {} bodies with the spare",
                   names.join(", then "),
                   appraisal.map(|a| a.power_ratio).unwrap_or(0.0),
                   appraisal.map(|a| a.tech_lead).unwrap_or(0),
                   fresh.requirement, fresh.bodies);
        }
        self.campaign = Some(fresh);
    }

    /// The declaration's readiness under a plan: `None` when no plan names
    /// `target`, else whether the bodies on the staging ring carry the
    /// first city's bill — strength, bodies and a capturer.
    pub(crate) fn campaign_launch_ready(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        plan: &StrategicPlan,
    ) -> Option<bool> {
        if !self.city_campaign_stands(g, pid) {
            return None;
        }
        let campaign = self.campaign.as_ref()?;
        if campaign.target != target {
            return None;
        }
        let objective = plan.target_city.and_then(|cid| g.cities.get(&cid))?.pos;
        let staged = self.staged_campaign_units(g, pid, target, objective);
        let strength = Self::campaign_strength_of(g, &staged);
        let has_capturer = staged
            .iter()
            .any(|uid| g.rules.units[g.units[uid].kind].is_melee_capable());
        Some(
            strength + 1e-9 >= campaign.requirement
                && staged.len() >= campaign.bodies
                && has_capturer,
        )
    }

    /// Whether a completed campaign's target is a Diplomatic Victory
    /// contender the seat must eliminate rather than make peace with: the
    /// `diplomatic_contender_to_eliminate` pick, or any rival at
    /// [`super::one_war::ELIMINATION_CONTENDER_DVP`] points or more that we
    /// outgun [`super::one_war::ELIMINATION_POWER_RATIO`] times over its
    /// steady power.
    fn campaign_target_is_a_contender_to_eliminate(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
    ) -> bool {
        if self.diplomatic_contender_to_eliminate(g, pid) == Some(target) {
            return true;
        }
        g.players.get(target).is_some_and(|rival| {
            rival.alive
                && !rival.is_minor
                && !rival.is_barbarian
                && rival.dvp >= super::one_war::ELIMINATION_CONTENDER_DVP
        }) && g.military_power(pid)
            >= super::one_war::ELIMINATION_POWER_RATIO * self.steady_rival_power(g, target).max(1.0)
    }

    /// The peace desk: a completed campaign offers peace until it is
    /// accepted. On the active Domination front, the war desk's fatigue,
    /// rout, and capital handoff checks decide when to stop instead.
    pub(crate) fn city_campaign_diplomacy(&mut self, g: &mut Game, pid: usize) {
        if !self.city_campaign_active() {
            return;
        }
        let Some(campaign) = self.campaign.clone() else {
            return;
        };
        if !g.is_at_war(pid, campaign.target)
            || campaign.taken == 0
            || campaign.cities.iter().any(|cid| {
                g.cities
                    .get(cid)
                    .is_some_and(|city| city.owner == campaign.target)
            })
        {
            return;
        }
        // A one-city plan is only the first foothold in a Domination war.
        // The next enemy city may still be behind fog when that foothold
        // falls. Do not sue for peace before the army can see its next
        // objective: the ordinary war desk already handles a stalled front,
        // a rout, or a secured capital.
        if self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && (self.one_war_front() == Some(campaign.target)
                // Nor while the capital it took bleeds Loyalty: peace hands
                // it back. See `holds_bleeding_capital_of`.
                || self.holds_bleeding_capital_of(g, pid, campaign.target)
                // Nor while the rest of the rival is in the fog. See
                // `unseen_prey`.
                || self.unseen_prey(g, pid, campaign.target))
        {
            return;
        }
        // Nor with a Diplomatic Victory contender we outgun: only its
        // elimination takes its points off the board, and peace switches off
        // both elimination fronts (`diplomatic_contender_to_eliminate` needs
        // the war; `diplomatic_contender_at_peace` needs no other war). Live
        // King civvis-20261005T212727Z (game 165) offered Indonesia peace at
        // turn 228 at 16 points, 1,191 power against 666, because the turn-100
        // campaign "has taken its 1 city"; Indonesia won on Diplomacy at 266.
        if self.campaign_target_is_a_contender_to_eliminate(g, pid, campaign.target) {
            return;
        }
        let peace_pending = g.pending_deals.iter().any(|deal| {
            deal.peace
                && ((deal.from == pid && deal.to == campaign.target)
                    || (deal.from == campaign.target && deal.to == pid))
                && deal.expires >= g.turn
        });
        if peace_pending || self.peace_offers.contains(&campaign.target) {
            return;
        }
        think!(self.journal(), Diplomacy, Decision,
               "Offering peace to {}", g.players[campaign.target].civ;
               "the campaign planned on turn {} has taken its {} cit{}",
               campaign.planned, campaign.taken, if campaign.taken == 1 { "y" } else { "ies" });
        self.peace_offers.insert(campaign.target);
        let _ = g.apply(
            pid,
            &Action::ProposeDeal {
                player: campaign.target,
                give_gold: 0.0,
                request_gold: 0.0,
                open_borders: false,
                friendship: false,
                peace: true,
                alliance: None,
            },
        );
    }

    // ------------------------------------------------------------------
    // campaign-pillage
    // ------------------------------------------------------------------

    /// Whether the unit can still leave its tile this turn.
    fn can_still_march(g: &Game, uid: u32) -> bool {
        let here = g.units[&uid].pos;
        g.approach_reach(uid).keys().any(|pos| *pos != here)
    }

    /// The gene: after the attack scan has declined and before the march, a
    /// soldier at war on a tile it may pillage spends movement it was not
    /// going to use — because it cannot move on, because its force is
    /// holding, mustering or recovering, or because it stands in the siege
    /// ring with its blow declined. `None` whenever the march could still
    /// carry it.
    pub(crate) fn campaign_pillage_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        group: Option<&ForceGroup>,
    ) -> Option<bool> {
        if !self.campaign_pillage {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military"
            || matches!(spec.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
            || unit.moves_left <= 0.0
            || !g.pillageable_at(pid, unit.pos)
        {
            return None;
        }
        let here = unit.pos;
        let waiting = group.is_some_and(|orders| {
            matches!(
                orders.posture,
                ForcePosture::Hold | ForcePosture::Muster | ForcePosture::Recover
            )
        });
        let in_the_ring = plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| {
                g.is_at_war(pid, city.owner)
                    && g.wdist(here, city.pos) <= CAMPAIGN_RING
                    && g.units[&uid].attacks_left > 0
            });
        if !waiting && !in_the_ring && Self::can_still_march(g, uid) {
            return None;
        }
        let pillaged = g.apply(pid, &Action::Pillage { unit: uid }).is_ok();
        if pillaged {
            Self::campaign_count(g, pid, "campaign:pillaged", 1);
        }
        if pillaged && self.journal().wants(crate::reasoning::Level::Detail) {
            let why = if waiting {
                "the force is waiting here"
            } else if in_the_ring {
                "it stands in the siege ring with no blow to land"
            } else {
                "it could not have moved on this turn"
            };
            think!(self.journal(), Military, Detail,
                   "{} pillages the tile it stands on", crate::reasoning::plain(&g.units[&uid].kind);
                   "{why}, and the movement was going unused"; here);
        }
        Some(pillaged)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::GrandStrategy;
    use super::*;
    use crate::game::Game;
    use crate::name;

    #[test]
    fn city_campaign_versions_are_native_opt_ins_and_select_one_version() {
        opt_in_off_in_both_controllers("city-campaign", |ai| ai.city_campaign);
        opt_in_off_in_both_controllers("city-campaign-2", |ai| ai.city_campaign_2);

        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign();
        assert!(ai.city_campaign);
        assert!(!ai.city_campaign_2);
        ai.enable_city_campaign_2();
        assert!(!ai.city_campaign);
        assert!(ai.city_campaign_2);
    }

    #[test]
    fn campaign_pillage_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("campaign-pillage", |ai| ai.campaign_pillage);
    }

    /// A weaker neighbour is one we out-muscle and do not trail in science;
    /// an out-muscled one is weaker whatever it researches.
    #[test]
    fn a_weaker_neighbour_is_read_from_power_and_science() {
        let read = |power_ratio: f64, tech_lead: i64, distance: i32| NeighbourAppraisal {
            rival: 1,
            power_ratio,
            tech_lead,
            distance,
        };
        assert!(read(1.3, 0, 10).weak_enough());
        assert!(read(1.3, -3, 10).weak_enough());
        assert!(
            !read(1.3, -4, 10).weak_enough(),
            "four techs behind is not weaker"
        );
        assert!(
            read(2.0, -9, 10).weak_enough(),
            "twice the army is weaker whatever they research"
        );
        assert!(
            !read(1.2, 5, 10).weak_enough(),
            "a tech lead does not make a peer weaker"
        );
        assert!(!read(1.3, 0, 19).weak_enough(), "out of reach");
        assert_eq!(read(1.0, 4, 1).tech_strength_edge(), 6.0);
        assert_eq!(read(1.0, 40, 1).tech_strength_edge(), TECH_STRENGTH_CAP);
        assert_eq!(read(1.0, -40, 1).tech_strength_edge(), -TECH_STRENGTH_CAP);
    }

    /// A flat board of `majors` empires, every starting unit cleared, the
    /// map explored and everyone met; each capital founded at the position
    /// given, nobody at war, turn 60.
    fn flat_board(seed: u64, capitals: &[Pos]) -> Game {
        let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        game.barb_camps.clear();
        game.barb_naval_camps.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        for (pid, pos) in capitals.iter().enumerate() {
            game.found_city_for(pid, *pos, None);
        }
        for pid in 0..capitals.len() {
            for other in 0..capitals.len() {
                if pid != other {
                    game.players[pid].met.insert(other);
                }
            }
            game.players[pid]
                .explored
                .extend(game.map.tiles.keys().copied());
        }
        game.at_war.clear();
        game.turn = 60;
        game.current = 0;
        game
    }

    fn fresh(game: &mut Game, uid: u32) {
        let moves = game.unit_max_moves(uid);
        let unit = game.units.get_mut(&uid).unwrap();
        unit.moves_left = moves;
        unit.attacks_left = 1;
        unit.moved = false;
        unit.acted = false;
    }

    fn warriors(game: &mut Game, pid: usize, around: Pos, count: usize) -> Vec<u32> {
        let mut spawned = Vec::new();
        let ring: Vec<Pos> = game
            .wring(around, 2)
            .into_iter()
            .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
            .collect();
        for pos in ring.into_iter().take(count) {
            let uid = game.spawn_test_unit("warrior", pid, pos);
            fresh(game, uid);
            spawned.push(uid);
        }
        assert_eq!(spawned.len(), count);
        spawned
    }

    fn give_techs(game: &mut Game, pid: usize, count: usize) {
        for tech in [
            name!("pottery"),
            name!("animal_husbandry"),
            name!("mining"),
            name!("sailing"),
            name!("astrology"),
            name!("irrigation"),
            name!("archery"),
            name!("writing"),
            name!("masonry"),
            name!("bronze_working"),
        ]
        .into_iter()
        .take(count)
        {
            game.players[pid].techs.insert(tech);
        }
    }

    /// Three empires: ours with six Warriors and a second city, a weak
    /// neighbour with one Warrior, a strong one with six and eight techs of
    /// lead. The plan names the weak neighbour's capital, asks the spare,
    /// and the gene off draws nothing.
    #[test]
    fn the_plan_names_the_weaker_neighbour_and_asks_the_spare() {
        let mut game = flat_board(80_301, &[(6, 10), (16, 10), (28, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 5), None);
        let army = warriors(&mut game, 0, home, 6);
        let weak = game.cities[&game.player_city_ids(1)[0]].pos;
        warriors(&mut game, 1, weak, 1);
        let strong = game.cities[&game.player_city_ids(2)[0]].pos;
        warriors(&mut game, 2, strong, 6);
        give_techs(&mut game, 2, 8);

        let mut ai = AdvancedAi::new();
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None, "off, nothing is planned");

        ai.enable_city_campaign();
        let weak_reading = ai.appraise_neighbour(&game, 0, 1).unwrap();
        assert!(weak_reading.weak_enough(), "{weak_reading:?}");
        let strong_reading = ai.appraise_neighbour(&game, 0, 2).unwrap();
        assert!(!strong_reading.weak_enough(), "{strong_reading:?}");
        assert_eq!(strong_reading.tech_lead, -8);

        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai
            .campaign
            .clone()
            .expect("a plan against the weak neighbour");
        assert_eq!(plan.target, 1);
        assert_eq!(plan.cities, vec![game.player_city_ids(1)[0]]);
        assert_eq!(plan.planned, 60);
        assert_eq!(plan.declared, None);
        // The bill: one Warrior (20) plus the city's own strength, times the
        // spare, in bodies of our own average plus one.
        let average = AdvancedAi::campaign_strength_of(&game, &army) / army.len() as f64;
        let hostile = 20.0 + game.city_strength(game.player_city_ids(1)[0]);
        assert!(
            (plan.requirement - hostile * CAMPAIGN_SUPERIORITY).abs() < 1e-9,
            "{plan:?}"
        );
        assert_eq!(
            plan.bodies,
            ((plan.requirement / average).ceil() as usize).max(CAMPAIGN_MIN_BODIES)
                + CAMPAIGN_SPARE_BODIES
        );
        assert!(ai.city_campaign_stands(&game, 0));
        assert_eq!(ai.campaign_target(&game, 0), Some(1));
        assert_eq!(
            ai.campaign_objective_city(&game, 0, Some(1)),
            Some(game.player_city_ids(1)[0])
        );
        assert_eq!(ai.campaign_objective_city(&game, 0, Some(2)), None);

        // The same plan a turn later keeps its age; thirty turns on with no
        // war it is dropped.
        game.turn = 61;
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign.as_ref().map(|plan| plan.planned), Some(60));
        assert_eq!(game.players[0].counters.get("campaign:planned"), Some(&1));
        game.turn = 60 + game.standard_duration(CAMPAIGN_PATIENCE);
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None, "a plan never launched expires");
        assert!(
            ai.campaign_retry_after > game.turn,
            "and holds off the next"
        );
        game.turn += 1;
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None, "no plan inside the cooldown");
        game.turn = ai.campaign_retry_after;
        ai.maintain_city_campaign(&mut game, 0);
        assert!(ai.campaign.is_some(), "and a fresh one after it");
        assert_eq!(game.players[0].counters.get("campaign:planned"), Some(&2));
    }

    /// Units of `kind` for `pid` on the free tiles two out from `around`.
    fn units_of(game: &mut Game, kind: &str, pid: usize, around: Pos, count: usize) {
        let ring: Vec<Pos> = game
            .wring(around, 2)
            .into_iter()
            .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
            .collect();
        assert!(ring.len() >= count);
        for pos in ring.into_iter().take(count) {
            let uid = game.spawn_test_unit(kind, pid, pos);
            fresh(game, uid);
        }
    }

    /// `war-bill-prices-the-tier-gap`, live King civvis-20261005T045443Z
    /// (game 101) in miniature: we field Warriors and Archers at more than
    /// twice the rival's power, the rival fields a Musketman and a
    /// Crossbowman and leads by ten techs. Off, the bill is the tech-edge
    /// bill and numbers waive the deficit; on, the 35-strength tier gap
    /// (Musketman 55 over Warrior 20) triples the bill and withholds the
    /// waiver.
    #[test]
    fn a_rival_a_tier_ahead_triples_the_bill_and_is_not_weak_enough() {
        let mut game = flat_board(80_331, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 4), None);
        warriors(&mut game, 0, home, 10);
        units_of(&mut game, "archer", 0, (6, 4), 2);
        let theirs = game.cities[&game.player_city_ids(1)[0]].pos;
        units_of(&mut game, "musketman", 1, theirs, 1);
        units_of(&mut game, "crossbowman", 1, theirs, 1);
        give_techs(&mut game, 1, 10);
        let target = game.player_city_ids(1)[0];

        let mut ai = AdvancedAi::new();
        let appraisal = ai.appraise_neighbour(&game, 0, 1).unwrap();
        assert!(
            appraisal.power_ratio >= CAMPAIGN_OVERWHELMING_RATIO,
            "the fixture out-muscles the rival: {appraisal:?}"
        );
        assert_eq!(appraisal.tech_lead, -10);
        assert!(appraisal.weak_enough(), "numbers waive the deficit");

        // Off: no gap, no factor, the shipped verdict and bill.
        assert_eq!(ai.war_bill_tier_gap(&game, 0, 1), 0.0);
        assert_eq!(ai.war_bill_tier_factor(&game, 0, 1), 1.0);
        assert!(ai.campaign_weak_enough(&game, 0, &appraisal));
        let off = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);

        ai.enable_war_bill_prices_the_tier_gap();
        assert_eq!(ai.war_bill_tier_gap(&game, 0, 1), 55.0 - 20.0);
        assert_eq!(ai.war_bill_tier_factor(&game, 0, 1), TIER_GAP_FACTOR_CAP);
        let on = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        assert!(
            (on.strength - off.strength * TIER_GAP_FACTOR_CAP).abs() < 1e-9,
            "{} vs {}",
            on.strength,
            off.strength
        );
        assert!(on.bodies > off.bodies, "{on:?} vs {off:?}");
        assert!(
            !ai.campaign_weak_enough(&game, 0, &appraisal),
            "a tier behind, numbers no longer waive ten techs"
        );
    }

    /// `tier-gap-priced-once`: live King G129's shape. The rival stands a tier
    /// ahead (a fielded Musketman over our Warriors) with no defender near the
    /// target, so the bill is the city's own strength and walls at the
    /// superiority spare: the tech edge does not add the gap and the factor
    /// does not triple a city strength that already carries it. Without the
    /// tier factor the gene changes nothing.
    #[test]
    fn tier_gap_priced_once_prices_the_gap_once() {
        assert!(!AdvancedAi::new().tier_gap_priced_once);
        assert!(!AdvancedAi::legacy().tier_gap_priced_once);
        assert!(super::super::GENES
            .iter()
            .any(|gene| gene.tag == "tier-gap-priced-once" && gene.opt_in()));
        let mut game = flat_board(80_331, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 4), None);
        warriors(&mut game, 0, home, 10);
        units_of(&mut game, "archer", 0, (6, 4), 2);
        // Twelve tiles from the target: the tier is fielded, no defender counts.
        units_of(&mut game, "musketman", 1, (30, 10), 1);
        units_of(&mut game, "crossbowman", 1, (30, 10), 1);
        give_techs(&mut game, 1, 10);
        let target = game.player_city_ids(1)[0];
        let mut ai = AdvancedAi::new();
        let appraisal = ai.appraise_neighbour(&game, 0, 1).unwrap();
        assert!(appraisal.tech_lead < 0, "{appraisal:?}");

        ai.enable_tier_gap_priced_once();
        let alone = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        ai.disable_tier_gap_priced_once();
        let shipped = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        assert_eq!(
            alone.strength, shipped.strength,
            "no tier factor, no change"
        );

        ai.enable_war_bill_prices_the_tier_gap();
        let factor = ai.war_bill_tier_factor(&game, 0, 1);
        assert!(factor > 1.0);
        let tripled = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        ai.enable_tier_gap_priced_once();
        let once = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        let city = &game.cities[&target];
        let expected = (game.city_strength(target)
            + city.wall_hp.max(0) as f64 / 100.0 * WALL_STRENGTH_PER_100_HP)
            * CAMPAIGN_SUPERIORITY;
        assert!(
            (once.strength - expected).abs() < 1e-9,
            "{once:?} vs {expected}"
        );
        assert!(once.strength < tripled.strength, "{once:?} vs {tripled:?}");
    }

    /// A small gap scales the bill smoothly and keeps the waiver; no gap, or
    /// a rival we out-tier, leaves both exactly as shipped.
    #[test]
    fn a_small_or_no_tier_gap_keeps_the_bill_and_the_waiver() {
        // A Spearman (25) over our Warrior (20): the rival's best ranged is
        // its Slinger (15) against our Archer (25), so the gap is 5.
        let mut game = flat_board(80_333, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 4), None);
        warriors(&mut game, 0, home, 10);
        units_of(&mut game, "archer", 0, (6, 4), 1);
        let theirs = game.cities[&game.player_city_ids(1)[0]].pos;
        units_of(&mut game, "spearman", 1, theirs, 1);
        let target = game.player_city_ids(1)[0];
        let mut ai = AdvancedAi::new();
        let appraisal = ai.appraise_neighbour(&game, 0, 1).unwrap();
        let off = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        ai.enable_war_bill_prices_the_tier_gap();
        assert_eq!(ai.war_bill_tier_gap(&game, 0, 1), 5.0);
        let factor = ai.war_bill_tier_factor(&game, 0, 1);
        assert!((factor - (5.0f64 / TIER_GAP_SCALE).exp()).abs() < 1e-12);
        let on = ai.campaign_city_requirement(&game, 0, target, &appraisal, 20.0);
        assert!((on.strength - off.strength * factor).abs() < 1e-9);
        assert_eq!(
            ai.campaign_weak_enough(&game, 0, &appraisal),
            appraisal.weak_enough(),
            "under the waiver threshold the verdict is the shipped one"
        );

        // We out-tier the rival: Musketmen and Crossbowmen against its
        // Warriors. No gap, no factor.
        let mut game = flat_board(80_335, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        units_of(&mut game, "musketman", 0, home, 2);
        units_of(&mut game, "crossbowman", 0, home, 2);
        let theirs = game.cities[&game.player_city_ids(1)[0]].pos;
        warriors(&mut game, 1, theirs, 2);
        let mut ai = AdvancedAi::new();
        ai.enable_war_bill_prices_the_tier_gap();
        assert_eq!(ai.war_bill_tier_gap(&game, 0, 1), 0.0);
        assert_eq!(ai.war_bill_tier_factor(&game, 0, 1), 1.0);
    }

    /// `tier-gap-reads-the-fielded-line`, live King G179
    /// (civvis-20261006T011806Z) in miniature: we field Archers (25) beside
    /// Musketmen (55); the rival fields Crossbowmen (40) and leads in techs.
    /// The shipped gap reads its unlocked line against our Archer; under the
    /// gene it reads its fielded Crossbows against our Musketmen, and there
    /// is no gap. A rival that fields no land soldier still prices its
    /// unlocked catalogue.
    #[test]
    fn the_tier_gap_reads_the_fielded_line_under_the_gene() {
        let mut game = flat_board(80_341, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        units_of(&mut game, "archer", 0, home, 2);
        units_of(&mut game, "musketman", 0, home, 2);
        let theirs = game.cities[&game.player_city_ids(1)[0]].pos;
        units_of(&mut game, "crossbowman", 1, theirs, 2);
        give_techs(&mut game, 1, 10);
        let mut ai = AdvancedAi::new();
        ai.enable_war_bill_prices_the_tier_gap();
        let shipped_gap = ai.war_bill_tier_gap(&game, 0, 1);
        let shipped_factor = ai.war_bill_tier_factor(&game, 0, 1);
        assert!(
            shipped_gap >= 40.0 - 25.0,
            "the shipped gap reads our Archer: {shipped_gap}"
        );
        assert!(shipped_factor > 1.0);

        ai.enable_tier_gap_reads_the_fielded_line();
        let gap = ai.war_bill_tier_gap(&game, 0, 1);
        assert_eq!(gap, 0.0, "Crossbows (40) meet our Musketmen (55)");
        assert_eq!(ai.war_bill_tier_factor(&game, 0, 1), 1.0);
        assert!(ai.war_bill_tier_factor(&game, 0, 1) <= shipped_factor);
        ai.disable_tier_gap_reads_the_fielded_line();
        assert_eq!(
            ai.war_bill_tier_gap(&game, 0, 1),
            shipped_gap,
            "off is the shipped gap"
        );

        // A rival with no land soldier on the field: its unlocked catalogue
        // stands in for its line.
        let mut game = flat_board(80_343, &[(6, 10), (18, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        units_of(&mut game, "archer", 0, home, 2);
        give_techs(&mut game, 1, 10);
        let mut ai = AdvancedAi::new();
        ai.enable_war_bill_prices_the_tier_gap();
        ai.enable_tier_gap_reads_the_fielded_line();
        let (their_melee, their_ranged) = AdvancedAi::tier_unlocked_land(&game, 1);
        let (our_melee, our_ranged) = AdvancedAi::tier_fielded_land(&game, 0);
        let expected = (their_melee - our_melee)
            .max(their_ranged - our_ranged.max(our_melee))
            .max(0.0);
        assert_eq!(ai.war_bill_tier_gap(&game, 0, 1), expected);
    }

    /// The gene is a native opt-in, off in both controllers.
    #[test]
    fn tier_gap_reads_the_fielded_line_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("tier-gap-reads-the-fielded-line", |ai| {
            ai.tier_gap_reads_the_fielded_line
        });
    }

    /// The gene is a native opt-in, off in both controllers.
    #[test]
    fn war_bill_prices_the_tier_gap_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("war-bill-prices-the-tier-gap", |ai| {
            ai.war_bill_prices_the_tier_gap
        });
    }

    /// Version two refuses a merely empire-wide or nearby army: it needs the
    /// whole spare-included bill on the existing target's staging ring, then
    /// names exactly one city even when the neighbour has another nearby city
    /// to take.
    #[test]
    fn v2_requires_a_staged_complete_bill_and_stops_at_one_city() {
        let mut game = flat_board(80_305, &[(6, 10), (16, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 5), None);
        warriors(&mut game, 0, home, 6);
        let first = game.player_city_ids(1)[0];
        let first_pos = game.cities[&first].pos;
        warriors(&mut game, 1, first_pos, 1);
        // This city is close enough to be an ordinary v1 sequel and to prove
        // that the one-city result is deliberate rather than accidental.
        let second = game.found_city_for(1, (17, 14), None);

        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_2();
        assert!(!ai.city_campaign);
        assert!(ai.city_campaign_2);
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(first),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: 60,
            rush: false,
        });
        assert!(
            ai.plan_city_campaign_2(&game, 0).is_none(),
            "the global army is not a force on the target's staging ring"
        );

        let appraisal = ai.appraise_neighbour(&game, 0, 1).unwrap();
        let army = ai.campaign_field_army(&game, 0);
        let average = AdvancedAi::campaign_strength_of(&game, &army) / army.len() as f64;
        let bill = ai.campaign_city_requirement(&game, 0, first, &appraisal, average);
        let ring: Vec<Pos> = game
            .wring(first_pos, 4)
            .into_iter()
            .filter(|pos| {
                game.wdist(*pos, home) < game.wdist(first_pos, home)
                    && game.map.tiles[pos].owner_city.is_none()
                    && game.unit_ids_at(*pos).is_empty()
            })
            .collect();
        assert!(
            ring.len() >= bill.bodies,
            "{} staging tiles for {} bodies",
            ring.len(),
            bill.bodies
        );
        for pos in ring.iter().take(bill.bodies) {
            let uid = game.spawn_test_unit("warrior", 0, *pos);
            fresh(&mut game, uid);
        }
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("the staged complete bill plans");
        assert_eq!(plan.target, 1);
        assert_eq!(
            plan.cities,
            vec![first],
            "v2 has no automatic sequel to nearby city {second}: {plan:?}"
        );
        let staged = ai.campaign_v2_staged_force(&game, 0, plan.target, first_pos);
        assert!(
            AdvancedAi::campaign_strength_of(&game, &staged) + 1e-9 >= plan.requirement
                && staged.len() >= plan.bodies,
            "the selected objective carries its complete bill on the ring: {plan:?}"
        );
    }

    /// A city the capture cannot hold — the rival's population beside it
    /// and none of ours — is not planned; the same city beside a big city
    /// of ours is.
    #[test]
    fn a_city_that_would_flip_back_is_not_planned() {
        let mut game = flat_board(80_302, &[(6, 10), (14, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 4), None);
        let army = warriors(&mut game, 0, home, 6);
        let rival_capital = game.player_city_ids(1)[0];
        // A second rival city three tiles on, populous: its pressure on the
        // capital outweighs ours at eight tiles.
        let second = game.found_city_for(1, (17, 10), None);
        game.cities.get_mut(&second).unwrap().pop = 8;
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign();
        let appraisal = ai.appraise_neighbour(&game, 0, 1).unwrap();
        assert!(appraisal.weak_enough());
        let average = AdvancedAi::campaign_strength_of(&game, &army) / army.len() as f64;
        let bill = ai.campaign_city_requirement(&game, 0, rival_capital, &appraisal, average);
        assert!(!bill.holdable, "{bill:?}");
        // The populous second city holds itself — a captured city's own
        // citizens are domestic pressure — so the plan names it and leaves
        // the capital that would flip back.
        let second_bill = ai.campaign_city_requirement(&game, 0, second, &appraisal, average);
        assert!(second_bill.holdable, "{second_bill:?}");
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("the city that holds is planned");
        assert_eq!(plan.target, 1);
        assert!(plan.cities.contains(&second), "{plan:?}");
        assert!(
            !plan.cities.contains(&rival_capital),
            "a capital that flips back is not planned: {plan:?}"
        );

        // Our capital grown to twelve and a populous city of ours four tiles
        // from theirs: the capture holds, and the capital joins the plan.
        game.cities
            .get_mut(&game.player_city_ids(0)[0])
            .unwrap()
            .pop = 12;
        let near = game.found_city_for(0, (10, 10), None);
        game.cities.get_mut(&near).unwrap().pop = 10;
        let bill = ai.campaign_city_requirement(&game, 0, rival_capital, &appraisal, average);
        assert!(bill.holdable, "{bill:?}");
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("a holdable capital is planned");
        assert_eq!(plan.target, 1);
        assert!(plan.cities.contains(&rival_capital), "{plan:?}");
        assert!(plan.cities.contains(&second), "{plan:?}");
        assert!(plan.cities.len() <= CAMPAIGN_MAX_CITIES);
    }

    /// Launch waits for the bill on the staging ring: strength, bodies and a
    /// capturer.
    #[test]
    fn the_launch_waits_for_the_bill_on_the_staging_ring() {
        let mut game = flat_board(80_303, &[(6, 10), (16, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 5), None);
        warriors(&mut game, 0, home, 6);
        let objective = game.player_city_ids(1)[0];
        let weak = game.cities[&objective].pos;
        warriors(&mut game, 1, weak, 1);
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign();
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("planned");
        let strategic = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(objective),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: 60,
            rush: false,
        };
        assert_eq!(
            ai.campaign_launch_ready(&game, 0, 1, &strategic),
            Some(false),
            "nothing staged"
        );
        assert_eq!(
            ai.campaign_launch_ready(&game, 0, 2, &strategic),
            None,
            "no plan names player 2"
        );
        // Stage the bill on the ring, four tiles out on our side.
        let ring: Vec<Pos> = game
            .wring(weak, 4)
            .into_iter()
            .filter(|pos| {
                game.wdist(*pos, home) < game.wdist(weak, home)
                    && game.map.tiles[pos].owner_city.is_none()
                    && game.unit_ids_at(*pos).is_empty()
            })
            .collect();
        assert!(
            ring.len() >= plan.bodies,
            "{} ring tiles for {} bodies",
            ring.len(),
            plan.bodies
        );
        for pos in ring.iter().take(plan.bodies - 1) {
            let uid = game.spawn_test_unit("warrior", 0, *pos);
            fresh(&mut game, uid);
        }
        assert_eq!(
            ai.campaign_launch_ready(&game, 0, 1, &strategic),
            Some(false),
            "one body short of the bill"
        );
        let uid = game.spawn_test_unit("warrior", 0, ring[plan.bodies - 1]);
        fresh(&mut game, uid);
        assert_eq!(
            ai.campaign_launch_ready(&game, 0, 1, &strategic),
            Some(true)
        );
    }

    /// A warrior at war on an enemy Farm: with a holding force it pillages;
    /// advancing with a march still in it, it does not; with half a move
    /// left it cannot step and pillages; off, never.
    #[test]
    fn leftover_movement_pillages_and_a_march_does_not() {
        let mut game = flat_board(80_304, &[(6, 10), (16, 10)]);
        game.at_war.insert((0, 1));
        let rival_city = game.player_city_ids(1)[0];
        let rival = game.cities[&rival_city].pos;
        let farms: Vec<Pos> = game
            .wring(rival, 1)
            .into_iter()
            .filter(|pos| {
                game.map.tiles[pos].owner_city == Some(rival_city)
                    && game.city_at(*pos).is_none()
                    && game.map.tiles[pos].district.is_none()
            })
            .collect();
        assert!(farms.len() >= 3, "{farms:?}");
        for farm in &farms {
            game.map.tiles.get_mut(farm).unwrap().improvement = Some(name!("farm"));
            assert!(game.pillageable_at(0, *farm));
        }
        let strategic = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: 60,
            rush: false,
        };
        let group = |posture: ForcePosture, unit: u32, at: Pos| ForceGroup {
            id: unit,
            domain: super::super::ForceDomain::Land,
            units: vec![unit],
            anchor: at,
            objective: rival,
            focus_target: None,
            posture,
            readiness: 1.0,
            local_strength_ratio: 1.0,
        };

        let warrior = game.spawn_test_unit("warrior", 0, farms[0]);
        fresh(&mut game, warrior);
        let mut stock = AdvancedAi::new();
        let hold = group(ForcePosture::Hold, warrior, farms[0]);
        assert_eq!(
            stock.campaign_pillage_step(&mut game, 0, warrior, &strategic, Some(&hold)),
            None,
            "off, nothing"
        );
        assert!(!game.map.tiles[&farms[0]].pillaged);

        let mut ai = AdvancedAi::new();
        ai.enable_campaign_pillage();
        let advance = group(ForcePosture::Advance, warrior, farms[0]);
        assert_eq!(
            ai.campaign_pillage_step(&mut game, 0, warrior, &strategic, Some(&advance)),
            None,
            "an advancing unit with a march in it keeps marching"
        );
        assert!(!game.map.tiles[&farms[0]].pillaged);
        assert_eq!(
            ai.campaign_pillage_step(&mut game, 0, warrior, &strategic, Some(&hold)),
            Some(true),
            "a holding force pillages where it stands"
        );
        assert!(game.map.tiles[&farms[0]].pillaged);
        assert_eq!(game.units[&warrior].moves_left, 0.0);
        assert_eq!(game.players[0].counters.get("campaign:pillaged"), Some(&1));

        // Half a move left cannot pay a step and is spent on the pillage.
        let stuck = game.spawn_test_unit("warrior", 0, farms[1]);
        fresh(&mut game, stuck);
        game.units.get_mut(&stuck).unwrap().moves_left = 0.5;
        assert!(!AdvancedAi::can_still_march(&game, stuck));
        assert_eq!(
            ai.campaign_pillage_step(&mut game, 0, stuck, &strategic, None),
            Some(true)
        );
        assert!(game.map.tiles[&farms[1]].pillaged);

        // In the siege ring with its blow declined, it pillages too.
        let besieging = game.spawn_test_unit("warrior", 0, farms[2]);
        fresh(&mut game, besieging);
        let siege = StrategicPlan {
            target_city: Some(rival_city),
            ..strategic.clone()
        };
        assert_eq!(
            ai.campaign_pillage_step(&mut game, 0, besieging, &siege, None),
            Some(true)
        );
        assert!(game.map.tiles[&farms[2]].pillaged);
    }

    // ------------------------------------------------------------------
    // city-campaign-3: the war in hand
    // ------------------------------------------------------------------

    /// Ours at (6, 10) with a second city and six Warriors; a neighbour ten
    /// tiles east with one Warrior; a strong empire out of reach. At war with
    /// the neighbour, as a faith strike or a rival's declaration leaves us.
    fn war_in_hand_board(seed: u64) -> Game {
        let mut game = flat_board(seed, &[(6, 10), (16, 10), (28, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 5), None);
        warriors(&mut game, 0, home, 6);
        let weak = game.cities[&game.player_city_ids(1)[0]].pos;
        warriors(&mut game, 1, weak, 1);
        let strong = game.cities[&game.player_city_ids(2)[0]].pos;
        warriors(&mut game, 2, strong, 6);
        give_techs(&mut game, 2, 8);
        game.at_war.insert((0, 1));
        game
    }

    #[test]
    fn city_campaign_3_is_a_native_opt_in_and_one_version_plays() {
        opt_in_off_in_both_controllers("city-campaign-3", |ai| ai.city_campaign_3);
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_2();
        ai.enable_city_campaign_3();
        assert!(ai.city_campaign_3 && !ai.city_campaign_2 && !ai.city_campaign);
        ai.enable_city_campaign_2();
        assert!(ai.city_campaign_2 && !ai.city_campaign_3);
        ai.enable_city_campaign_3();
        ai.enable_city_campaign();
        assert!(ai.city_campaign && !ai.city_campaign_3);
    }

    /// The defect: version two — the one the live seat plays — returns at the
    /// first open major war, so a war already paid for never names a city.
    /// Version three names the neighbour's city the army can carry, already
    /// declared, and the Board keeps its Siege row.
    #[test]
    fn the_war_in_hand_gets_a_plan_that_version_two_never_draws() {
        let mut game = war_in_hand_board(80_331);
        let theirs = game.player_city_ids(1)[0];

        let mut v2 = AdvancedAi::new();
        v2.enable_city_campaign_2();
        v2.maintain_city_campaign(&mut game, 0);
        assert_eq!(v2.campaign, None, "version two never plans inside a war");
        assert!(!v2.campaign_withholds_the_siege(&game, 0, theirs));

        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_3();
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("the war in hand is planned");
        assert_eq!(plan.target, 1);
        assert_eq!(plan.cities, vec![theirs]);
        assert_eq!(plan.planned, 60);
        assert_eq!(plan.declared, Some(60), "the war is already open");
        assert_eq!(
            game.players[0].counters.get("campaign:war_planned"),
            Some(&1)
        );
        assert!(ai.city_campaign_stands(&game, 0));
        assert_eq!(ai.campaign_target(&game, 0), Some(1));
        assert!(!ai.campaign_withholds_the_siege(&game, 0, theirs));
        assert!(ai.campaign_war_no_go.is_empty());

        // At peace with nobody planned against, version three is version two.
        let mut calm = war_in_hand_board(80_331);
        calm.at_war.clear();
        let mut v3 = AdvancedAi::new();
        v3.enable_city_campaign_3();
        let mut v2 = AdvancedAi::new();
        v2.enable_city_campaign_2();
        v3.maintain_city_campaign(&mut calm, 0);
        v2.maintain_city_campaign(&mut calm, 0);
        assert_eq!(v3.campaign, v2.campaign);
    }

    /// A war against an empire whose cities the field army cannot carry is a
    /// no-go: no plan, and no Siege row walks our units into its walls.
    #[test]
    fn a_war_none_of_whose_cities_the_army_can_take_is_a_no_go() {
        let mut game = flat_board(80_332, &[(6, 10), (16, 10)]);
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        game.found_city_for(0, (6, 5), None);
        warriors(&mut game, 0, home, 4);
        let theirs = game.player_city_ids(1)[0];
        let their_pos = game.cities[&theirs].pos;
        warriors(&mut game, 1, their_pos, 8);
        give_techs(&mut game, 1, 8);
        game.at_war.insert((0, 1));

        let mut v2 = AdvancedAi::new();
        v2.enable_city_campaign_2();
        v2.maintain_city_campaign(&mut game, 0);
        assert!(
            !v2.campaign_withholds_the_siege(&game, 0, theirs),
            "off, nothing held"
        );

        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_3();
        assert_eq!(ai.war_in_hand_pick(&game, 0, 1), None);
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None);
        assert_eq!(ai.campaign_war_no_go.get(&1), Some(&60));
        assert!(ai.campaign_withholds_the_siege(&game, 0, theirs));
        // The verdict is read again every turn: peace clears it.
        game.at_war.clear();
        game.turn = 61;
        ai.maintain_city_campaign(&mut game, 0);
        assert!(!ai.campaign_withholds_the_siege(&game, 0, theirs));
        assert!(ai.campaign_war_no_go.is_empty());
    }

    /// Everything strikes one city: a plan against a rival with two cities
    /// leaves the Siege row off the one it does not name.
    #[test]
    fn the_plan_holds_the_army_on_one_city_of_theirs() {
        let mut game = war_in_hand_board(80_333);
        game.found_city_for(1, (16, 16), None);
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_3();
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("a plan");
        assert_eq!(plan.cities.len(), 1);
        let other = game
            .player_city_ids(1)
            .into_iter()
            .find(|cid| !plan.cities.contains(cid))
            .expect("a second city of theirs");
        assert!(!ai.campaign_withholds_the_siege(&game, 0, plan.cities[0]));
        assert!(ai.campaign_withholds_the_siege(&game, 0, other));
        // A city of another empire at peace with us is no business of this.
        let neutral = game.player_city_ids(2)[0];
        assert!(!ai.campaign_withholds_the_siege(&game, 0, neutral));
    }

    /// Twenty turns into the war with nothing taken the plan is a no-go and
    /// the rival is not planned again for the cooldown; a capture inside the
    /// clock ends in the peace offer instead.
    #[test]
    fn the_clock_turns_an_untaken_war_into_a_no_go_and_a_capture_into_peace() {
        let mut game = war_in_hand_board(80_334);
        let theirs = game.player_city_ids(1)[0];
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_3();
        ai.maintain_city_campaign(&mut game, 0);
        assert!(ai.campaign.is_some());

        game.turn = 60 + game.standard_duration(CAMPAIGN_V3_CLOCK) - 1;
        ai.maintain_city_campaign(&mut game, 0);
        assert!(ai.campaign.is_some(), "inside the clock the plan holds");
        game.turn += 1;
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None, "the clock has run out");
        assert_eq!(
            game.players[0].counters.get("campaign:clock_expired"),
            Some(&1)
        );
        assert!(ai.campaign_retry_after > game.turn);
        assert!(ai.campaign_withholds_the_siege(&game, 0, theirs));
        game.turn += 1;
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(ai.campaign, None, "no fresh plan inside the cooldown");
        assert!(ai.campaign_withholds_the_siege(&game, 0, theirs));

        // The same war, the city taken inside the clock: peace is offered.
        let mut game = war_in_hand_board(80_334);
        let theirs = game.player_city_ids(1)[0];
        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign_3();
        ai.maintain_city_campaign(&mut game, 0);
        game.turn = 65;
        game.cities.get_mut(&theirs).unwrap().owner = 0;
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai.campaign.clone().expect("the plan holds until peace");
        assert_eq!(plan.taken, 1);
        ai.city_campaign_diplomacy(&mut game, 0);
        assert!(ai.peace_offers.contains(&1), "the capture asks for peace");
        // Peace refused, the war goes on: the next turn plans the next city
        // rather than holding the whole front on a spent plan.
        let next = game.found_city_for(1, (16, 4), None);
        game.turn = 66;
        ai.maintain_city_campaign(&mut game, 0);
        let fresh = ai.campaign.clone().expect("the war in hand moves on");
        assert_eq!(fresh.taken, 0);
        assert_eq!(fresh.cities, vec![next]);
        assert!(!ai.campaign_withholds_the_siege(&game, 0, next));
    }

    #[test]
    fn v1_war_in_hand_plans_holdable_border_city_even_behind_in_techs() {
        let mut game = war_in_hand_board(80_339);
        let theirs = game.player_city_ids(1)[0];
        give_techs(&mut game, 1, 10);

        let mut legacy = AdvancedAi::legacy();
        legacy.maintain_city_campaign(&mut game, 0);
        assert_eq!(legacy.campaign, None, "legacy anchor never plans campaigns");

        let mut ai = AdvancedAi::new();
        ai.enable_city_campaign();
        ai.maintain_city_campaign(&mut game, 0);
        let plan = ai
            .campaign
            .clone()
            .expect("v1 war-in-hand names the holdable border city");
        assert_eq!(plan.target, 1);
        assert_eq!(plan.cities, vec![theirs]);
        assert_eq!(plan.declared, Some(60));
        assert_eq!(
            game.players[0].counters.get("campaign:war_planned"),
            Some(&1)
        );

        // Clock expires after 20 standard turns with no capture.
        game.turn = 60 + game.standard_duration(CAMPAIGN_V3_CLOCK);
        ai.maintain_city_campaign(&mut game, 0);
        assert_eq!(
            ai.campaign, None,
            "v1 war-in-hand respects the 20-turn clock"
        );
        assert!(ai.campaign_retry_after > game.turn);
    }
}

#[cfg(test)]
mod rebuild_tests;
